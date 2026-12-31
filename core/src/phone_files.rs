use std::collections::VecDeque;

use crate::{Error, FileResult, Incoming, Message, MessageId, Outgoing, Received, Session, Step};

const REMEMBERED: usize = 64;
const QUIET_CHECKS: u8 = 2;

struct Sending {
    token: u64,
    outgoing: Outgoing,
    quiet: u8,
}

struct Receiving {
    incoming: Incoming,
    ready: bool,
    unwritten: u32,
    wants_more: bool,
    finishing: bool,
    quiet: u8,
}

#[derive(Default)]
pub struct PhoneFiles {
    allowed: bool,
    agreed: bool,
    sending: VecDeque<Sending>,
    receiving: Option<Receiving>,
    ended: VecDeque<(MessageId, FileResult)>,
}

fn seal(session: Option<&mut Session>, message: Result<Message, Error>) -> Option<Step> {
    let session = session?;
    let sealed = message.and_then(|message| session.send(&message));
    Some(sealed.map_or(Step::Reconnect, |frame| Step::Send { frame }))
}

impl PhoneFiles {
    pub fn disconnected(&mut self) {
        self.agreed = false;
        for sending in &mut self.sending {
            sending.outgoing.interrupt();
            sending.quiet = 0;
        }
        if let Some(receiving) = &mut self.receiving {
            receiving.wants_more = false;
            receiving.quiet = 0;
        }
    }

    pub fn is_agreed(&self) -> bool {
        self.agreed
    }

    pub fn agree(&mut self, session: &mut Session) -> Vec<Step> {
        self.agreed = true;
        let state = seal(Some(session), Message::file_state(self.allowed));
        let offer = self.offer(Some(session));
        state.into_iter().chain(offer).collect()
    }

    fn offer(&mut self, session: Option<&mut Session>) -> Option<Step> {
        let front = self.sending.front_mut()?;
        front.quiet = 0;
        seal(session, front.outgoing.offer())
    }

    pub fn allow(&mut self, session: Option<&mut Session>, allowed: bool) -> Vec<Step> {
        if self.allowed == allowed {
            return Vec::new();
        }
        self.allowed = allowed;
        let Some(session) = session else {
            return self.stop_receiving(None, FileResult::Off);
        };
        let mut steps = Vec::new();
        steps.extend(seal(Some(session), Message::file_state(allowed)));
        if !allowed {
            steps.extend(self.stop_receiving(Some(session), FileResult::Off));
        }
        steps
    }

    pub fn send(
        &mut self,
        session: Option<&mut Session>,
        token: u64,
        name: &str,
        size: u64,
    ) -> Vec<Step> {
        let Ok(outgoing) = Outgoing::new(name, size) else {
            return vec![Step::FileSent {
                token,
                result: FileResult::Failed,
            }];
        };
        self.sending.push_back(Sending {
            token,
            outgoing,
            quiet: 0,
        });
        if self.sending.len() > 1 {
            return Vec::new();
        }
        self.offer(session).into_iter().collect()
    }

    fn finish_sending(
        &mut self,
        session: Option<&mut Session>,
        at: usize,
        result: FileResult,
        tell: bool,
    ) -> Vec<Step> {
        let Some(sending) = self.sending.remove(at) else {
            return Vec::new();
        };
        let mut steps = vec![Step::FileSent {
            token: sending.token,
            result,
        }];
        let Some(session) = session.filter(|_| at == 0) else {
            return steps;
        };
        if tell {
            let end = Message::file_end(sending.outgoing.file().clone(), result);
            steps.extend(seal(Some(session), end));
        }
        steps.extend(self.offer(Some(session)));
        steps
    }

    pub fn cancel_sending(&mut self, session: Option<&mut Session>, token: u64) -> Vec<Step> {
        match self.sending.iter().position(|entry| entry.token == token) {
            Some(at) => self.finish_sending(session, at, FileResult::Cancelled, true),
            None => Vec::new(),
        }
    }

    pub fn read(
        &mut self,
        session: Option<&mut Session>,
        token: u64,
        offset: u64,
        data: Option<&[u8]>,
    ) -> Vec<Step> {
        let Some(front) = self.sending.front_mut().filter(|s| s.token == token) else {
            return Vec::new();
        };
        front.quiet = 0;
        let Some(Ok(messages)) = data.map(|data| front.outgoing.answer(offset, data)) else {
            return self.finish_sending(session, 0, FileResult::Failed, true);
        };
        let Some(session) = session else {
            front.outgoing.interrupt();
            return Vec::new();
        };
        messages
            .into_iter()
            .filter_map(|message| seal(Some(session), Ok(message)))
            .collect()
    }

    fn remember(&mut self, file: MessageId, result: FileResult) {
        self.ended.push_back((file, result));
        if self.ended.len() > REMEMBERED {
            self.ended.pop_front();
        }
    }

    fn stop_receiving(&mut self, session: Option<&mut Session>, result: FileResult) -> Vec<Step> {
        let Some(receiving) = self.receiving.take() else {
            return Vec::new();
        };
        let file = receiving.incoming.file().clone();
        self.remember(file.clone(), result);
        let mut steps = vec![Step::DropFile {
            file: file.as_str().to_owned(),
            result,
        }];
        steps.extend(seal(session, Message::file_end(file, result)));
        steps
    }

    fn receiving(&mut self, file: &str) -> Option<&mut Receiving> {
        let receiving = self.receiving.as_mut()?;
        if receiving.incoming.file().as_str() != file {
            return None;
        }
        receiving.quiet = 0;
        Some(receiving)
    }

    fn ask_if_ready(&mut self, session: Option<&mut Session>) -> Vec<Step> {
        let Some(receiving) = self.receiving.as_mut().filter(|receiving| {
            receiving.ready && receiving.wants_more && receiving.unwritten == 0
        }) else {
            return Vec::new();
        };
        if session.is_none() {
            return Vec::new();
        }
        receiving.wants_more = false;
        seal(session, receiving.incoming.ask())
            .into_iter()
            .collect()
    }

    pub fn cancel_receiving(&mut self, session: Option<&mut Session>, file: &str) -> Vec<Step> {
        if self.receiving(file).is_none() {
            return Vec::new();
        }
        self.stop_receiving(session, FileResult::Cancelled)
    }

    pub fn created(
        &mut self,
        session: Option<&mut Session>,
        file: &str,
        problem: Option<FileResult>,
    ) -> Vec<Step> {
        let Some(receiving) = self.receiving(file) else {
            return Vec::new();
        };
        if let Some(problem) = problem {
            return self.stop_receiving(session, problem);
        }
        receiving.ready = true;
        self.ask_if_ready(session)
    }

    pub fn written(
        &mut self,
        session: Option<&mut Session>,
        file: &str,
        problem: Option<FileResult>,
    ) -> Vec<Step> {
        let Some(receiving) = self.receiving(file) else {
            return Vec::new();
        };
        if let Some(problem) = problem {
            return self.stop_receiving(session, problem);
        }
        receiving.unwritten = receiving.unwritten.saturating_sub(1);
        self.ask_if_ready(session)
    }

    pub fn finished(
        &mut self,
        session: Option<&mut Session>,
        file: &str,
        problem: Option<FileResult>,
    ) -> Vec<Step> {
        let Some(receiving) = self.receiving(file) else {
            return Vec::new();
        };
        if !receiving.finishing {
            return Vec::new();
        }
        if let Some(problem) = problem {
            return self.stop_receiving(session, problem);
        }
        let Some(receiving) = self.receiving.take() else {
            return Vec::new();
        };
        let file = receiving.incoming.file().clone();
        self.remember(file.clone(), FileResult::Saved);
        seal(session, Message::file_end(file, FileResult::Saved))
            .into_iter()
            .collect()
    }

    pub fn check(&mut self, session: &mut Session) -> Vec<Step> {
        let mut steps = Vec::new();
        if let Some(receiving) = self.receiving.as_mut() {
            receiving.quiet += 1;
            if receiving.quiet > QUIET_CHECKS {
                let told = self.agreed.then_some(&mut *session);
                steps.extend(self.stop_receiving(told, FileResult::Failed));
            }
        }
        if let Some(front) = self.sending.front_mut() {
            front.quiet += 1;
            if front.quiet > QUIET_CHECKS {
                let told = self.agreed.then_some(session);
                steps.extend(self.finish_sending(told, 0, FileResult::Failed, true));
            }
        }
        steps
    }

    pub fn receive(&mut self, session: &mut Session, message: Message) -> Vec<Step> {
        match message {
            Message::FileOffer {
                file, name, size, ..
            } => self.offered(session, file, name, size),
            Message::FileGet {
                file, from, count, ..
            } => self.asked(session, file, from, count),
            Message::FileChunk {
                file, chunk, data, ..
            } => self.chunk(session, &file, chunk, &data),
            Message::FileDigest { file, sha256, .. } => self.digest(session, &file, &sha256),
            Message::FileEnd { file, result, .. } => self.end(session, &file, result),
            _ => vec![Step::Reconnect],
        }
    }

    fn offered(
        &mut self,
        session: &mut Session,
        file: MessageId,
        name: String,
        size: u64,
    ) -> Vec<Step> {
        if let Some((_, result)) = self.ended.iter().find(|(ended, _)| *ended == file) {
            return seal(Some(session), Message::file_end(file, *result))
                .into_iter()
                .collect();
        }
        if !self.allowed {
            return seal(Some(session), Message::file_end(file, FileResult::Off))
                .into_iter()
                .collect();
        }
        if let Some(receiving) = self.receiving.as_mut()
            && receiving.incoming.matches(&file, &name, size)
        {
            receiving.quiet = 0;
            receiving.wants_more = !receiving.finishing;
            return self.ask_if_ready(Some(session));
        }
        let mut steps = self.stop_receiving(None, FileResult::Failed);
        steps.push(Step::CreateFile {
            file: file.as_str().to_owned(),
            name: name.clone(),
            size,
        });
        self.receiving = Some(Receiving {
            incoming: Incoming::new(file, name, size),
            ready: false,
            unwritten: 0,
            wants_more: true,
            finishing: false,
            quiet: 0,
        });
        steps
    }

    fn asked(
        &mut self,
        session: &mut Session,
        file: MessageId,
        from: u32,
        count: u16,
    ) -> Vec<Step> {
        let Some(front) = self
            .sending
            .front_mut()
            .filter(|sending| *sending.outgoing.file() == file)
        else {
            return seal(
                Some(session),
                Message::file_end(file, FileResult::Cancelled),
            )
            .into_iter()
            .collect();
        };
        front.quiet = 0;
        match front.outgoing.asked(from, count) {
            Ok(span) => vec![Step::ReadFile {
                token: front.token,
                offset: span.offset,
                length: span.length,
            }],
            Err(_) => self.finish_sending(Some(session), 0, FileResult::Failed, true),
        }
    }

    fn chunk(
        &mut self,
        session: &mut Session,
        file: &MessageId,
        chunk: u32,
        data: &str,
    ) -> Vec<Step> {
        let Some(receiving) = self.receiving(file.as_str()) else {
            return Vec::new();
        };
        let Some(data) = Message::file_chunk_bytes(data) else {
            return vec![Step::Reconnect];
        };
        match receiving.incoming.chunk(chunk, &data) {
            Ok(got) => {
                receiving.unwritten += 1;
                receiving.wants_more = got == Received::WindowDone;
                vec![Step::WriteFile {
                    file: file.as_str().to_owned(),
                    data,
                    received: receiving.incoming.received(),
                }]
            }
            Err(_) => self.stop_receiving(Some(session), FileResult::Failed),
        }
    }

    fn digest(&mut self, session: &mut Session, file: &MessageId, sha256: &str) -> Vec<Step> {
        let Some(receiving) = self.receiving(file.as_str()) else {
            return Vec::new();
        };
        if receiving.finishing {
            return Vec::new();
        }
        if !receiving.ready || !receiving.incoming.is_whole(sha256) {
            return self.stop_receiving(Some(session), FileResult::Failed);
        }
        receiving.finishing = true;
        vec![Step::FinishFile {
            file: file.as_str().to_owned(),
        }]
    }

    fn end(&mut self, session: &mut Session, file: &MessageId, result: FileResult) -> Vec<Step> {
        if self
            .sending
            .front()
            .is_some_and(|front| front.outgoing.file() == file)
        {
            return self.finish_sending(Some(session), 0, result, false);
        }
        if self.receiving(file.as_str()).is_none() {
            return Vec::new();
        }
        let result = match result {
            FileResult::Saved => FileResult::Failed,
            other => other,
        };
        self.stop_receiving(None, result)
    }
}
