use std::rc::Rc;

use tether_core::CallKind;
use tether_native_engine::{
    CallView,
    ui::{clock, inbox as lists, text},
};
use windows_reactor::*;

use crate::{
    glyphs,
    parts::{self, Kind},
    theme::Palette,
    window::{Message, Window},
};

const KINDS: [(&str, Option<CallKind>); 5] = [
    ("All", None),
    ("Missed", Some(CallKind::Missed)),
    ("Incoming", Some(CallKind::Incoming)),
    ("Outgoing", Some(CallKind::Outgoing)),
    ("Rejected", Some(CallKind::Rejected)),
];

fn glyph(kind: CallKind) -> &'static str {
    match kind {
        CallKind::Incoming => glyphs::CALL_INCOMING,
        CallKind::Outgoing => glyphs::CALL_OUTGOING,
        CallKind::Rejected => glyphs::CALL_REJECTED,
        CallKind::Blocked => glyphs::CALL_BLOCKED,
        CallKind::Missed | CallKind::Voicemail | CallKind::Other => glyphs::CALL,
    }
}

impl Window {
    fn call_row(p: &Palette, private: bool, call: &CallView, day: Option<&str>) -> View {
        let missed = call.kind == CallKind::Missed;
        let name = if private {
            "Caller hidden".to_owned()
        } else {
            text::caller(call)
        };
        let named = !private && !call.name.is_empty();
        let face: View = if named {
            parts::strong(lists::initial(&call.name), p.ink)
                .horizontal_alignment(HorizontalAlignment::Center)
                .vertical_alignment(VerticalAlignment::Center)
                .into()
        } else {
            parts::icon(glyphs::PERSON, 16.0, p.soft).into()
        };
        let quiet = |value: &str| -> View { parts::caption(value, p.soft).into() };
        let kind = parts::across(4.0).children(parts::shown([
            Some(parts::icon(glyph(call.kind), 12.0, p.soft).into()),
            Some(quiet(text::call(call.kind))),
            (named && !call.number.is_empty()).then(|| quiet("·")),
            (named && !call.number.is_empty()).then(|| {
                parts::caption(&call.number, p.soft)
                    .is_text_selection_enabled(true)
                    .into()
            }),
        ]));
        let right = |value: String| {
            parts::caption(value, p.soft).horizontal_alignment(HorizontalAlignment::Right)
        };
        let row = Grid::new()
            .columns([GridLength::Auto, GridLength::STAR, GridLength::Auto])
            .column_spacing(12.0)
            .min_height(56.0)
            .children((
                parts::round(36.0, p.sel, face)
                    .border_brush(p.stroke)
                    .border_thickness(1.0)
                    .vertical_alignment(VerticalAlignment::Center),
                parts::down(0.0)
                    .grid_column(1)
                    .vertical_alignment(VerticalAlignment::Center)
                    .children((
                        parts::strong(name, if missed { p.on_danger } else { p.ink }),
                        kind,
                    )),
                parts::down(0.0)
                    .grid_column(2)
                    .vertical_alignment(VerticalAlignment::Center)
                    .children((
                        right(clock::at(call.time)).automation_help_text(clock::full(call.time)),
                        right(text::duration(call.duration)),
                    )),
            ));
        match day {
            Some(day) => parts::down(0.0)
                .children((
                    parts::section(day, p).margin(Thickness::new(0.0, 12.0, 0.0, 4.0)),
                    row,
                ))
                .into(),
            None => row.into(),
        }
    }

    pub fn calls(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let now = clock::now();
        let shown = lists::calls(&self.state.calls, &self.call_search, self.call_filter);
        let filtered = !self.call_search.trim().is_empty() || self.call_filter.is_some();
        let list = if !shown.is_empty() {
            let rows: Rc<Vec<CallView>> =
                Rc::new(shown.iter().map(|call| (*call).clone()).collect());
            let keys = Rc::clone(&rows);
            let days: Vec<String> = rows.iter().map(|call| clock::day(call.time, now)).collect();
            let (p, private) = (self.p, self.private());
            self.scroll(
                Border::new()
                    .automation_id("calls")
                    .automation_name("Calls")
                    .content(ItemsRepeater::new().virtual_source(VirtualSource::new(
                        parts::revision(rows.iter().map(|call| &call.key).zip(&days)),
                        rows.len(),
                        move |index| Key::from(keys[index].key.clone()),
                        move |index| {
                            let day = &days[index];
                            let first = index == 0 || days[index - 1] != *day;
                            Self::call_row(&p, private, &rows[index], first.then_some(day.as_str()))
                        },
                    )))
                    .into(),
            )
        } else if filtered {
            parts::centred(
                p,
                "No matching calls",
                "",
                parts::button(Kind::Standard, "Clear filters", true)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .on_click(ctx.message(Message::ClearCallFilters))
                    .into(),
            )
        } else {
            parts::centred(
                p,
                "No recent calls yet",
                "Recent calls appear here once you turn on Share call log on your phone.",
                parts::nothing(),
            )
        };
        let chosen = self.call_filter;
        let tools = SelectorBar::new()
            .margin(Thickness::new(self.side() - 12.0, 0.0, self.side(), 0.0))
            .automation_name("Filter calls")
            .on_selection_changed(ctx.callback(|name: Option<Rc<str>>| {
                Message::CallFilter(
                    KINDS
                        .iter()
                        .find(|(known, _)| name.as_deref() == Some(*known))
                        .and_then(|(_, kind)| *kind),
                )
            }))
            .keyed_items(KINDS.iter().map(|(name, kind)| {
                keyed(
                    *name,
                    SelectorBarItem::new()
                        .text(name)
                        .is_selected(*kind == chosen),
                )
            }));
        let search = self.search(
            ctx,
            (&self.call_search, "Search name or number", 240.0),
            &self.call_search_box,
            Message::CallSearch,
        );
        self.sheet(self.header("Calls", vec![search]), tools, list)
    }
}
