use std::collections::HashMap;

use tether_core::ReplyResult;

use crate::{NotificationView, ReplyEvent, View};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Editing,
    Sending,
    Sent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub app: String,
    pub title: String,
    pub text: String,
    pub time: i64,
    pub phase: Phase,
    pub problem: String,
}

#[derive(Debug, Clone, Copy)]
enum Outcome {
    Gone,
    Off,
    Failed,
    Unconfirmed,
}

impl Outcome {
    fn text(self) -> &'static str {
        match self {
            Self::Gone => "That notification has changed or gone, so your reply wasn't sent.",
            Self::Off => "Replies are turned off on your phone, so your reply wasn't sent.",
            Self::Failed => "Your phone couldn't send your reply.",
            Self::Unconfirmed => {
                "Couldn't confirm your reply was sent. Check your phone before sending it again."
            }
        }
    }

    fn report(self, draft: &Draft, private: bool) -> String {
        if private {
            return self.text().into();
        }
        let to = if draft.title.is_empty() {
            &draft.app
        } else {
            &draft.title
        };
        format!("{} To {to}: “{}”", self.text(), draft.text)
    }
}

#[derive(Debug, Default)]
pub struct Replies(HashMap<String, Draft>);

fn target<'a>(view: &'a View, key: &str) -> Option<&'a NotificationView> {
    view.notifications
        .iter()
        .find(|item| item.notification.key == key)
}

impl Replies {
    pub fn get(&self, key: &str) -> Option<&Draft> {
        self.0.get(key)
    }

    pub fn open(&mut self, item: &NotificationView) {
        let entry = &item.notification;
        if self
            .0
            .get(&entry.key)
            .is_some_and(|draft| draft.phase == Phase::Sent)
        {
            self.0.remove(&entry.key);
        }
        self.0.entry(entry.key.clone()).or_insert_with(|| Draft {
            app: entry.app.clone(),
            title: entry.title.clone(),
            text: String::new(),
            time: entry.time,
            phase: Phase::Editing,
            problem: String::new(),
        });
    }

    pub fn close(&mut self, key: &str) {
        self.0.remove(key);
    }

    pub fn edit(&mut self, key: &str, text: String) {
        if let Some(draft) = self.0.get_mut(key)
            && draft.phase == Phase::Editing
            && draft.text != text
        {
            draft.text = text;
            draft.problem.clear();
        }
    }

    pub fn send(&mut self, view: &View, key: &str) -> Option<(i64, String)> {
        let draft = self.0.get_mut(key)?;
        let target = target(view, key).filter(|target| target.can_reply)?;
        if draft.phase != Phase::Editing || draft.text.trim().is_empty() {
            return None;
        }
        if draft.title != target.notification.title {
            draft.title.clone_from(&target.notification.title);
            draft.problem = "This notification changed. Check it, then send again.".into();
            return None;
        }
        draft.time = target.notification.time;
        draft.phase = Phase::Sending;
        draft.problem.clear();
        Some((draft.time, draft.text.clone()))
    }

    pub fn refused(&mut self, key: &str, problem: String) {
        if let Some(draft) = self.0.get_mut(key) {
            draft.phase = Phase::Editing;
            draft.problem = problem;
        }
    }

    pub fn forget_sent(&mut self, key: &str) {
        if self
            .0
            .get(key)
            .is_some_and(|draft| draft.phase == Phase::Sent)
        {
            self.0.remove(key);
        }
    }

    pub fn finish(&mut self, view: &View, event: &ReplyEvent, visible: bool) -> Option<String> {
        let draft = self.0.get_mut(&event.key)?;
        if draft.phase != Phase::Sending || draft.time != event.time {
            return None;
        }
        let outcome = match event.result {
            Some(ReplyResult::Sent) => {
                draft.phase = Phase::Sent;
                return None;
            }
            Some(ReplyResult::Gone) => Outcome::Gone,
            Some(ReplyResult::Off) => Outcome::Off,
            Some(ReplyResult::Failed) => Outcome::Failed,
            None => Outcome::Unconfirmed,
        };
        draft.phase = Phase::Editing;
        draft.problem = outcome.text().into();
        let present = target(view, &event.key).is_some();
        let report =
            (!visible || !present).then(|| outcome.report(draft, view.preferences.privacy));
        if !present {
            self.0.remove(&event.key);
        }
        report
    }

    pub fn review(&mut self, view: &View, visible: bool) -> Option<String> {
        let mut report = None;
        let keys: Vec<String> = self.0.keys().cloned().collect();
        for key in keys {
            let draft = &self.0[&key];
            if draft.phase == Phase::Sending {
                if view.link != "secured" {
                    let event = ReplyEvent {
                        time: draft.time,
                        key,
                        result: None,
                    };
                    report = self.finish(view, &event, visible).or(report);
                }
            } else if view.preferences.privacy || !view.paired {
                self.0.remove(&key);
            } else if target(view, &key).is_none() {
                if draft.phase == Phase::Editing && !draft.text.trim().is_empty() {
                    report = Some(Outcome::Gone.report(draft, false));
                }
                self.0.remove(&key);
            }
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use tether_core::Notification;

    use super::*;

    fn view() -> View {
        let mut view = View::empty();
        view.link = "secured";
        view.paired = true;
        view.notifications.push(NotificationView {
            notification: Notification {
                key: "k".into(),
                app: "Chat".into(),
                title: "Alex".into(),
                text: "Hi".into(),
                time: 1,
            },
            can_reply: true,
            code: None,
        });
        view
    }

    fn drafted(view: &View) -> Replies {
        let mut replies = Replies::default();
        replies.open(&view.notifications[0]);
        replies.edit("k", "Hello".into());
        replies
    }

    fn event(result: Option<ReplyResult>) -> ReplyEvent {
        ReplyEvent {
            key: "k".into(),
            time: 1,
            result,
        }
    }

    #[test]
    fn a_reply_is_sent_once_and_never_to_a_changed_conversation() {
        let mut view = view();
        let mut replies = drafted(&view);
        view.notifications[0].notification.title = "Sam".into();
        assert_eq!(replies.send(&view, "k"), None);
        assert!(!replies.get("k").unwrap().problem.is_empty());
        assert_eq!(replies.send(&view, "k"), Some((1, "Hello".into())));
        assert_eq!(replies.send(&view, "k"), None);
        assert_eq!(
            replies.finish(&view, &event(Some(ReplyResult::Sent)), true),
            None
        );
        assert_eq!(replies.get("k").unwrap().phase, Phase::Sent);
        replies.forget_sent("k");
        assert!(replies.get("k").is_none());
    }

    #[test]
    fn a_lost_link_or_notification_reports_the_unsent_text() {
        let mut view = view();
        let mut replies = drafted(&view);
        replies.send(&view, "k").unwrap();
        view.link = "offline";
        assert_eq!(replies.review(&view, true), None);
        assert!(
            replies
                .get("k")
                .unwrap()
                .problem
                .starts_with("Couldn't confirm")
        );
        view.link = "secured";
        view.notifications.clear();
        let report = replies.review(&view, true).unwrap();
        assert!(report.ends_with("To Alex: “Hello”"));
        assert!(replies.get("k").is_none());
    }

    #[test]
    fn privacy_drops_drafts_and_keeps_text_out_of_reports() {
        let mut view = view();
        let mut replies = drafted(&view);
        replies.send(&view, "k").unwrap();
        view.preferences.privacy = true;
        let report = replies
            .finish(&view, &event(Some(ReplyResult::Failed)), false)
            .unwrap();
        assert!(!report.contains("Hello") && !report.contains("Alex"));
        assert_eq!(replies.review(&view, true), None);
        assert!(replies.get("k").is_none());
    }
}
