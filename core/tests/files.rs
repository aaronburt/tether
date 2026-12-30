use std::sync::Arc;

use tether_core::{
    COLORS, ChannelId, FILE_CHUNK, FILE_WINDOW, FILES, FileResult, KeyPair, Message, MessageId,
    Outgoing, PairingCode, PhoneChannel, Responder, Secret, Session, Step, generate_phone_keys,
};

const PRESENT: &str = r#"{"type":"joined","peer_present":true}"#;

struct Bench {
    desktop: KeyPair,
    code: PairingCode,
    channel: Arc<PhoneChannel>,
    session: Session,
}

fn frames(steps: &[Step]) -> impl Iterator<Item = &Vec<u8>> {
    steps.iter().filter_map(|step| match step {
        Step::Send { frame } => Some(frame),
        _ => None,
    })
}

fn acts(steps: Vec<Step>) -> Vec<Step> {
    steps
        .into_iter()
        .filter(|step| !matches!(step, Step::Send { .. }))
        .collect()
}

fn secure(desktop: &KeyPair, code: &PairingCode, channel: &PhoneChannel) -> Session {
    let greeting = channel.received_text(PRESENT.into());
    let first = frames(&greeting).next().unwrap();
    let (pending, reply) =
        Responder::accept(desktop, &code.psk, &code.channel, None, first).unwrap();
    let steps = channel.received_frame(reply);
    let mut sent = frames(&steps);
    let (mut session, _, _) = pending.confirm(sent.next().unwrap()).unwrap();
    let later = session.receive(sent.next().unwrap()).unwrap();
    assert!(
        matches!(later, Message::Hello { features, .. } if features.iter().any(|name| name == FILES))
    );
    session
}

impl Bench {
    fn new() -> Self {
        let desktop = KeyPair::generate().unwrap();
        let code = PairingCode {
            relay: "ws://relay.invalid/".into(),
            channel: ChannelId::generate().unwrap(),
            token: Secret::generate().unwrap(),
            desktop_key: *desktop.public(),
            psk: Secret::generate().unwrap(),
        };
        let keys = generate_phone_keys().unwrap();
        let channel = PhoneChannel::new(code.encode(), keys.private_key, keys.public_key).unwrap();
        let session = secure(&desktop, &code, &channel);
        Self {
            desktop,
            code,
            channel,
            session,
        }
    }

    fn agreed() -> Self {
        let mut bench = Self::new();
        let steps = bench.tell(Message::welcome(vec![FILES.into()]).unwrap());
        assert!(matches!(
            bench.read(&steps).as_slice(),
            [Message::FileState { receive: false, .. }]
        ));
        bench
    }

    fn receiving() -> Self {
        let mut bench = Self::agreed();
        let steps = bench.channel.allow_files(true);
        assert!(matches!(
            bench.read(&steps).as_slice(),
            [Message::FileState { receive: true, .. }]
        ));
        bench
    }

    fn reconnect(&mut self) -> Vec<Message> {
        self.session = secure(&self.desktop, &self.code, &self.channel);
        let steps = self.tell(Message::welcome(vec![FILES.into()]).unwrap());
        self.read(&steps)
    }

    fn tell(&mut self, message: Message) -> Vec<Step> {
        let frame = self.session.send(&message).unwrap();
        self.channel.received_frame(frame)
    }

    fn read(&mut self, steps: &[Step]) -> Vec<Message> {
        frames(steps)
            .map(|frame| self.session.receive(frame).unwrap())
            .collect()
    }

    fn store(&mut self, steps: Vec<Step>, disk: &mut Vec<u8>) -> Vec<Message> {
        let mut answers = self.read(&steps);
        for step in acts(steps) {
            let next = match step {
                Step::CreateFile { file, .. } => self.channel.file_created(file, None),
                Step::WriteFile {
                    file,
                    data,
                    received,
                } => {
                    disk.extend(data);
                    assert_eq!(received, disk.len() as u64);
                    self.channel.file_written(file, None)
                }
                Step::FinishFile { file } => self.channel.file_finished(file, None),
                other => panic!("unexpected {other:?}"),
            };
            answers.extend(self.read(&next));
        }
        answers
    }
}

fn bytes(length: usize) -> Vec<u8> {
    (0..length).map(|at| (at * 7 % 253) as u8).collect()
}

fn answer(outgoing: &mut Outgoing, source: &[u8], get: &Message) -> Vec<Message> {
    let Message::FileGet { from, count, .. } = get else {
        panic!("expected a request, got {get:?}");
    };
    let span = outgoing.asked(*from, *count).unwrap();
    let at = span.offset as usize;
    outgoing
        .answer(span.offset, &source[at..at + span.length as usize])
        .unwrap()
}

fn offered(bench: &mut Bench, size: usize) -> (Outgoing, Vec<Step>) {
    let outgoing = Outgoing::new("photo.raw", size as u64).unwrap();
    let steps = bench.tell(outgoing.offer().unwrap());
    (outgoing, steps)
}

#[test]
fn a_file_from_the_pc_survives_a_dropped_connection() {
    let mut bench = Bench::receiving();
    let source = bytes(FILE_CHUNK * 30 + 11);
    let (mut outgoing, steps) = offered(&mut bench, source.len());
    let mut disk = Vec::new();
    let mut asked = bench.store(steps, &mut disk).remove(0);

    for message in answer(&mut outgoing, &source, &asked).into_iter().take(5) {
        let steps = bench.tell(message);
        assert!(bench.store(steps, &mut disk).is_empty());
    }
    outgoing.interrupt();
    assert!(matches!(
        bench.reconnect().as_slice(),
        [Message::FileState { receive: true, .. }]
    ));

    let steps = bench.tell(outgoing.offer().unwrap());
    asked = bench.store(steps, &mut disk).remove(0);
    assert!(matches!(asked, Message::FileGet { from: 5, .. }));
    let end = loop {
        let mut answers = Vec::new();
        for message in answer(&mut outgoing, &source, &asked) {
            let steps = bench.tell(message);
            answers.extend(bench.store(steps, &mut disk));
        }
        asked = answers.remove(0);
        if matches!(asked, Message::FileEnd { .. }) {
            break asked;
        }
    };
    assert!(
        matches!(end, Message::FileEnd { result: FileResult::Saved, file, .. } if file == *outgoing.file())
    );
    assert_eq!(disk, source);

    bench.reconnect();
    let steps = bench.tell(outgoing.offer().unwrap());
    assert!(matches!(
        bench.read(&steps).as_slice(),
        [Message::FileEnd {
            result: FileResult::Saved,
            ..
        }]
    ));
    assert!(acts(steps).is_empty());
}

#[test]
fn the_next_window_waits_until_everything_is_on_disk() {
    let mut bench = Bench::receiving();
    let source = bytes(FILE_CHUNK * 20);
    let (mut outgoing, steps) = offered(&mut bench, source.len());
    let file = outgoing.file().as_str().to_owned();
    let asked = bench.store(steps, &mut Vec::new()).remove(0);
    for message in answer(&mut outgoing, &source, &asked) {
        let steps = bench.tell(message);
        assert_eq!(frames(&steps).count(), 0);
    }
    for _ in 1..FILE_WINDOW {
        assert!(bench.channel.file_written(file.clone(), None).is_empty());
    }
    let steps = bench.channel.file_written(file, None);
    assert!(matches!(
        bench.read(&steps).as_slice(),
        [Message::FileGet { from: 12, .. }]
    ));
}

#[test]
fn a_phone_that_does_not_receive_files_refuses_them() {
    let mut bench = Bench::agreed();
    let (_, steps) = offered(&mut bench, 5);
    assert!(matches!(
        bench.read(&steps).as_slice(),
        [Message::FileEnd {
            result: FileResult::Off,
            ..
        }]
    ));
    assert!(acts(steps).is_empty());

    let mut bench = Bench::receiving();
    let (outgoing, _) = offered(&mut bench, 5);
    let steps = bench.channel.allow_files(false);
    assert!(matches!(
        bench.read(&steps).as_slice(),
        [
            Message::FileState { receive: false, .. },
            Message::FileEnd {
                result: FileResult::Off,
                ..
            }
        ]
    ));
    assert_eq!(
        acts(steps),
        vec![Step::DropFile {
            file: outgoing.file().as_str().into(),
            result: FileResult::Off
        }]
    );
}

#[test]
fn a_file_that_arrives_altered_or_cannot_be_written_is_dropped() {
    let mut bench = Bench::receiving();
    let (outgoing, steps) = offered(&mut bench, 3);
    let file = outgoing.file().clone();
    bench.store(steps, &mut Vec::new());
    bench.tell(Message::file_chunk(file.clone(), 0, b"abc").unwrap());
    let steps = bench.tell(Message::file_digest(file.clone(), "0".repeat(64)).unwrap());
    assert!(matches!(
        bench.read(&steps).as_slice(),
        [Message::FileEnd {
            result: FileResult::Failed,
            ..
        }]
    ));
    assert!(matches!(
        acts(steps).as_slice(),
        [Step::DropFile {
            result: FileResult::Failed,
            ..
        }]
    ));
    assert!(
        bench
            .tell(Message::file_chunk(file, 1, b"abc").unwrap())
            .is_empty()
    );

    let (outgoing, _) = offered(&mut bench, 3);
    let steps = bench
        .channel
        .file_created(outgoing.file().as_str().into(), Some(FileResult::NoSpace));
    assert!(matches!(
        bench.read(&steps).as_slice(),
        [Message::FileEnd {
            result: FileResult::NoSpace,
            ..
        }]
    ));
}

#[test]
fn a_chunk_that_was_not_asked_for_ends_only_that_file() {
    let mut bench = Bench::receiving();
    let (outgoing, steps) = offered(&mut bench, FILE_CHUNK * 3);
    bench.store(steps, &mut Vec::new());
    let steps =
        bench.tell(Message::file_chunk(outgoing.file().clone(), 2, &bytes(FILE_CHUNK)).unwrap());
    assert!(matches!(
        acts(steps).as_slice(),
        [Step::DropFile {
            result: FileResult::Failed,
            ..
        }]
    ));
    let (_, steps) = offered(&mut bench, 1);
    assert!(matches!(acts(steps).as_slice(), [Step::CreateFile { .. }]));
}

#[test]
fn a_new_offer_replaces_one_that_was_left_behind() {
    let mut bench = Bench::receiving();
    let (first, _) = offered(&mut bench, 5);
    let (second, steps) = offered(&mut bench, 6);
    let steps = acts(steps);
    assert_eq!(
        steps[0],
        Step::DropFile {
            file: first.file().as_str().into(),
            result: FileResult::Failed
        }
    );
    assert!(matches!(&steps[1], Step::CreateFile { file, .. } if file == second.file().as_str()));
}

fn send_offered(bench: &mut Bench, token: u64, size: u64) -> MessageId {
    let steps = bench.channel.send_file(token, "note.txt".into(), size);
    match bench.read(&steps).remove(0) {
        Message::FileOffer { file, .. } => file,
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn a_file_from_the_phone_goes_out_only_as_it_is_asked_for_and_carries_on() {
    let mut bench = Bench::agreed();
    let source = bytes(FILE_CHUNK * 13);
    let file = send_offered(&mut bench, 7, source.len() as u64);
    let get = |from| Message::file_get(file.clone(), from, FILE_WINDOW).unwrap();

    let steps = bench.tell(get(0));
    let Step::ReadFile {
        token: 7,
        offset: 0,
        length,
    } = steps[0]
    else {
        panic!("unexpected {steps:?}");
    };
    let data = source[..length as usize].to_vec();
    let steps = bench.channel.file_read(7, 0, Some(data.clone()));
    assert_eq!(bench.read(&steps).len(), usize::from(FILE_WINDOW));
    assert!(bench.channel.file_read(7, 0, Some(data)).is_empty());

    assert!(matches!(
        bench.reconnect().as_slice(),
        [Message::FileState { .. }, Message::FileOffer { file: again, .. }] if *again == file
    ));
    let steps = bench.tell(get(12));
    let Step::ReadFile { offset, length, .. } = steps[0] else {
        panic!("unexpected {steps:?}");
    };
    assert_eq!(length as usize, FILE_CHUNK);
    let data = source[offset as usize..].to_vec();
    let steps = bench.channel.file_read(7, offset, Some(data));
    assert!(matches!(
        bench.read(&steps).as_slice(),
        [
            Message::FileChunk { chunk: 12, .. },
            Message::FileDigest { .. }
        ]
    ));
    assert_eq!(
        bench.tell(Message::file_end(file.clone(), FileResult::Saved).unwrap()),
        vec![Step::FileSent {
            token: 7,
            result: FileResult::Saved
        }]
    );
    let steps = bench.tell(get(0));
    assert!(matches!(
        bench.read(&steps).as_slice(),
        [Message::FileEnd {
            result: FileResult::Cancelled,
            ..
        }]
    ));
}

#[test]
fn a_pc_reads_nothing_that_was_not_offered() {
    let mut bench = Bench::agreed();
    let stranger = MessageId::generate().unwrap();
    let steps = bench.tell(Message::file_get(stranger, 0, 1).unwrap());
    assert!(matches!(
        bench.read(&steps).as_slice(),
        [Message::FileEnd {
            result: FileResult::Cancelled,
            ..
        }]
    ));
    assert!(acts(steps).is_empty());

    let file = send_offered(&mut bench, 1, 100);
    let steps = bench.tell(Message::file_get(file, 1, 1).unwrap());
    assert_eq!(
        acts(steps),
        vec![Step::FileSent {
            token: 1,
            result: FileResult::Failed
        }]
    );
}

#[test]
fn files_go_one_after_another_and_can_be_cancelled() {
    let mut bench = Bench::agreed();
    let first = send_offered(&mut bench, 1, 10);
    assert!(bench.channel.send_file(2, "b".into(), 10).is_empty());
    assert!(bench.channel.send_file(3, "c".into(), 10).is_empty());
    assert_eq!(
        bench.channel.cancel_sending(2),
        vec![Step::FileSent {
            token: 2,
            result: FileResult::Cancelled
        }]
    );
    let steps = bench.channel.cancel_sending(1);
    assert!(matches!(
        bench.read(&steps).as_slice(),
        [
            Message::FileEnd { file, result: FileResult::Cancelled, .. },
            Message::FileOffer { name, .. }
        ] if *file == first && name == "c"
    ));
}

#[test]
fn silence_ends_a_transfer_only_while_connected() {
    let mut bench = Bench::receiving();
    offered(&mut bench, 10);
    send_offered(&mut bench, 1, 10);
    bench
        .channel
        .received_text(r#"{"type":"peer","present":false}"#.into());
    for _ in 0..10 {
        assert!(bench.channel.check_files().is_empty());
    }
    bench.reconnect();
    assert!(bench.channel.check_files().is_empty());
    assert!(bench.channel.check_files().is_empty());
    let ended = acts(bench.channel.check_files());
    assert!(matches!(
        ended.as_slice(),
        [
            Step::DropFile {
                result: FileResult::Failed,
                ..
            },
            Step::FileSent {
                token: 1,
                result: FileResult::Failed
            }
        ]
    ));
}

#[test]
fn an_older_pc_gets_no_file_messages_and_may_send_none() {
    let mut bench = Bench::new();
    bench.channel.allow_files(true);
    bench.tell(Message::welcome(vec![COLORS.into()]).unwrap());
    assert!(bench.channel.send_file(1, "a".into(), 1).is_empty());
    for _ in 0..2 {
        assert!(bench.channel.check_files().is_empty());
    }
    assert_eq!(
        bench.channel.check_files(),
        vec![Step::FileSent {
            token: 1,
            result: FileResult::Failed
        }]
    );
    let (_, steps) = offered(&mut bench, 1);
    assert_eq!(steps, vec![Step::Reconnect]);
}
