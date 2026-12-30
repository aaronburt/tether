use std::collections::{HashMap, HashSet};

use tether_core::{CallKind, NotificationRef};

use crate::{CallView, NotificationView};

pub fn matching<'a>(
    items: &'a [NotificationView],
    query: &str,
    app: Option<&str>,
) -> Vec<&'a NotificationView> {
    let query = query.trim().to_lowercase();
    items
        .iter()
        .filter(|item| {
            let entry = &item.notification;
            app.is_none_or(|app| entry.app == app)
                && [&entry.app, &entry.title, &entry.text]
                    .into_iter()
                    .any(|field| field.to_lowercase().contains(&query))
        })
        .collect()
}

pub fn groups<'a>(items: &[&'a NotificationView]) -> Vec<Vec<&'a NotificationView>> {
    let mut order: Vec<Vec<&NotificationView>> = Vec::new();
    let mut places: HashMap<&str, usize> = HashMap::new();
    for item in items {
        let place = *places.entry(&item.notification.app).or_insert_with(|| {
            order.push(Vec::new());
            order.len() - 1
        });
        order[place].push(item);
    }
    order
}

pub fn apps(items: &[NotificationView], selected: Option<&str>) -> Vec<String> {
    let names: HashSet<&str> = items
        .iter()
        .map(|item| item.notification.app.as_str())
        .chain(selected)
        .collect();
    let mut names: Vec<String> = names.into_iter().map(str::to_owned).collect();
    names.sort_by_key(|name| (name.to_lowercase(), name.clone()));
    names
}

pub fn reference(item: &NotificationView) -> NotificationRef {
    NotificationRef {
        key: item.notification.key.clone(),
        time: item.notification.time,
    }
}

pub fn calls<'a>(calls: &'a [CallView], query: &str, kind: Option<CallKind>) -> Vec<&'a CallView> {
    let query = query.trim().to_lowercase();
    let numeric = !query.is_empty()
        && query
            .chars()
            .all(|letter| letter.is_ascii_digit() || "+(). -".contains(letter));
    let digits = digits(&query);
    calls
        .iter()
        .filter(|call| {
            kind.is_none_or(|kind| call.kind == kind)
                && (call.name.to_lowercase().contains(&query)
                    || call.number.contains(&query)
                    || (numeric
                        && !digits.is_empty()
                        && self::digits(&call.number).contains(&digits)))
        })
        .collect()
}

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

pub fn tint(app: &str) -> usize {
    app.chars().map(|letter| letter as usize).sum::<usize>() % 5
}

pub fn initial(app: &str) -> String {
    app.chars()
        .next()
        .map_or_else(|| "?".into(), |letter| letter.to_uppercase().collect())
}

#[derive(Debug, Default)]
pub struct Seen(HashMap<String, i64>);

impl Seen {
    pub fn unread<'a>(
        &mut self,
        entries: impl IntoIterator<Item = (&'a str, i64)>,
        looked_at: impl IntoIterator<Item = (&'a str, i64)>,
    ) -> usize {
        let entries: HashMap<&str, i64> = entries.into_iter().collect();
        self.0.retain(|key, _| entries.contains_key(key.as_str()));
        for (key, time) in looked_at {
            self.0.insert(key.into(), time);
        }
        entries
            .iter()
            .filter(|(key, time)| self.0.get(**key) != Some(time))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use tether_core::Notification;

    use super::*;

    fn item(app: &str, key: &str, text: &str) -> NotificationView {
        NotificationView {
            notification: Notification {
                key: key.into(),
                app: app.into(),
                title: String::new(),
                text: text.into(),
                time: 1,
            },
            can_reply: false,
            code: None,
        }
    }

    fn call(name: &str, number: &str, kind: CallKind) -> CallView {
        CallView {
            key: number.into(),
            number: number.into(),
            name: name.into(),
            kind,
            time: 1,
            duration: 0,
        }
    }

    #[test]
    fn search_covers_app_title_and_text_and_keeps_groups_in_arrival_order() {
        let items = [
            item("Mail", "1", "Lunch"),
            item("Chat", "2", "hello"),
            item("Mail", "3", "Dinner"),
        ];
        let all = matching(&items, " ", None);
        let grouped = groups(&all);
        assert_eq!(grouped.len(), 2);
        assert_eq!(grouped[0].len(), 2);
        assert_eq!(grouped[0][1].notification.key, "3");
        assert_eq!(matching(&items, "LUNCH", None).len(), 1);
        assert_eq!(matching(&items, "mail", None).len(), 2);
        assert!(matching(&items, "lunch", Some("Chat")).is_empty());
        assert_eq!(apps(&items, Some("Zoo")), ["Chat", "Mail", "Zoo"]);
    }

    #[test]
    fn calls_match_by_name_kind_or_digits_in_any_format() {
        let list = [
            call("Alex", "+44 555-0142", CallKind::Missed),
            call("", "555 0199", CallKind::Incoming),
        ];
        assert_eq!(calls(&list, "(555) 01", None).len(), 2);
        assert_eq!(calls(&list, "5550142", None).len(), 1);
        assert_eq!(calls(&list, "alex", None).len(), 1);
        assert!(calls(&list, "a5", None).is_empty());
        assert_eq!(calls(&list, "", Some(CallKind::Incoming)).len(), 1);
    }

    #[test]
    fn badges_count_what_was_not_looked_at_and_updates_count_again() {
        let mut seen = Seen::default();
        assert_eq!(seen.unread([("a", 1), ("b", 1)], []), 2);
        assert_eq!(seen.unread([("a", 1), ("b", 1)], [("a", 1)]), 1);
        assert_eq!(seen.unread([("a", 2), ("b", 1)], []), 2);
        assert_eq!(seen.unread([], []), 0);
        assert_eq!(seen.unread([("a", 1)], []), 1);
    }
}
