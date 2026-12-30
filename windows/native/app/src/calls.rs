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
    ("All calls", None),
    ("Missed calls", Some(CallKind::Missed)),
    ("Incoming calls", Some(CallKind::Incoming)),
    ("Outgoing calls", Some(CallKind::Outgoing)),
    ("Rejected calls", Some(CallKind::Rejected)),
];

fn glyph(kind: CallKind) -> &'static str {
    match kind {
        CallKind::Incoming => glyphs::CALL_INCOMING,
        CallKind::Outgoing => glyphs::CALL_OUTGOING,
        CallKind::Missed => glyphs::CALL_MISSED,
        CallKind::Rejected => glyphs::CLOSE,
        CallKind::Blocked => glyphs::CALL_BLOCKED,
        CallKind::Voicemail => glyphs::CALL_VOICEMAIL,
        CallKind::Other => glyphs::CALL,
    }
}

impl Window {
    fn call_row(p: &Palette, private: bool, call: &CallView, now: i64) -> View {
        let missed = call.kind == CallKind::Missed;
        let (back, ink) = if missed {
            (p.danger, p.on_danger)
        } else {
            (p.sel, p.soft)
        };
        let name = if private {
            "Caller hidden".to_owned()
        } else {
            text::caller(call)
        };
        let quiet = |value: String| -> View {
            parts::mono(value, p.soft)
                .vertical_alignment(VerticalAlignment::Center)
                .into()
        };
        let length = text::duration(call.duration);
        let meta = parts::across(8.0).children(parts::shown([
            Some(parts::strong(name, p.ink).max_width(320.0).into()),
            Some(parts::middle(parts::pill(text::call(call.kind), back, ink))),
            Some(quiet(clock::when(call.time, now))),
            (!length.is_empty()).then(|| quiet(length.clone())),
        ]));
        let number = !private && !call.name.is_empty() && !call.number.is_empty();
        parts::card(p)
            .margin(Thickness::new(0.0, 0.0, 0.0, 8.0))
            .padding(Thickness::xy(16.0, 12.0))
            .content(
                Grid::new()
                    .columns([GridLength::Auto, GridLength::STAR])
                    .column_spacing(16.0)
                    .children((
                        parts::round(40.0, back, parts::icon(glyph(call.kind), 18.0, ink)),
                        parts::down(4.0)
                            .grid_column(1)
                            .vertical_alignment(VerticalAlignment::Center)
                            .children(parts::shown([
                                Some(meta.into()),
                                number.then(|| {
                                    parts::mono(&call.number, p.soft)
                                        .is_text_selection_enabled(true)
                                        .into()
                                }),
                            ])),
                    )),
            )
            .into()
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
            let (p, private) = (self.p, self.private());
            self.scroll(
                Border::new()
                    .automation_id("calls")
                    .automation_name("Calls")
                    .content(ItemsRepeater::new().virtual_source(VirtualSource::new(
                        parts::revision(rows.iter().map(|call| &call.key)),
                        rows.len(),
                        move |index| Key::from(keys[index].key.clone()),
                        move |index| Self::call_row(&p, private, &rows[index], now),
                    )))
                    .into(),
            )
        } else if filtered {
            parts::centred(
                p,
                "No matching calls",
                "",
                parts::button(p, Kind::Quiet, "Clear filters", true)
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
        let chosen = KINDS
            .iter()
            .position(|(_, kind)| *kind == self.call_filter)
            .unwrap_or(0);
        let tools = Grid::new()
            .columns([GridLength::STAR, GridLength::Auto])
            .column_spacing(12.0)
            .margin(self.tools_margin())
            .children((
                self.search_field(
                    &self.call_search,
                    "Search name or number",
                    "Search calls",
                    ctx.callback(|text: Rc<str>| Message::CallSearch(text.to_string())),
                ),
                ComboBox::new()
                    .grid_column(1)
                    .min_width(150.0)
                    .height(36.0)
                    .automation_name("Filter calls")
                    .items_source(KINDS.map(|(name, _)| name.to_owned()).to_vec())
                    .selected_index(chosen)
                    .on_selection_changed(ctx.callback(|index: Option<usize>| {
                        Message::CallFilter(
                            index
                                .and_then(|index| KINDS.get(index))
                                .and_then(|(_, kind)| *kind),
                        )
                    })),
            ));
        self.sheet(self.header(glyphs::CALL, "Calls", Vec::new()), tools, list)
    }
}
