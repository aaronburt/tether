use std::rc::Rc;

use tether_native_engine::{
    self as engine,
    sharing::{SharedText, TextStatus},
    ui::{clock, text},
};
use windows_reactor::*;

use crate::{
    desktop, glyphs,
    parts::{self, Kind},
    window::{Message, Window},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Sharing {
    Edit(String),
    Send,
    Open(u64),
    Copy(u64),
}

impl Window {
    pub fn share(&mut self, act: Sharing) {
        match act {
            Sharing::Edit(text) => self.share_text = text,
            Sharing::Send => {
                if text::can_share(&self.state) && !self.share_text.trim().is_empty() {
                    let sent = engine::send_text(self.app(), self.share_text.clone());
                    if self.run(sent) {
                        self.share_text.clear();
                    }
                }
            }
            Sharing::Open(id) => {
                let opened = engine::open_shared_link(self.app(), id);
                self.run(opened);
            }
            Sharing::Copy(id) => {
                let text = self
                    .state
                    .sharing
                    .items
                    .iter()
                    .find(|item| item.id == id)
                    .map(|item| item.text.clone());
                if let Some(text) = text {
                    let copied = desktop::copy(&text);
                    self.run(copied);
                }
            }
        }
    }

    fn shared_row(&self, ctx: &ViewContext<Self>, item: &SharedText, now: i64) -> View {
        let p = &self.p;
        let (back, ink) = if item.status == TextStatus::Failed {
            (p.danger, p.on_danger)
        } else {
            (p.sel, p.soft)
        };
        let action = |glyph, name: &str, act| -> View {
            parts::icon_button(p, glyph, 36.0, name, true)
                .on_click(ctx.message(Message::Sharing(act)))
                .tooltip(name)
        };
        let private = self.private();
        parts::card(p)
            .padding(Thickness::xy(16.0, 12.0))
            .content(
                Grid::new()
                    .columns([GridLength::STAR, GridLength::Auto])
                    .column_spacing(16.0)
                    .children((
                        parts::down(4.0).children((
                            parts::across(8.0).children((
                                parts::middle(parts::pill(text::shared(item.status), back, ink)),
                                parts::mono(clock::when(item.time as i64, now), p.soft)
                                    .vertical_alignment(VerticalAlignment::Center),
                            )),
                            ScrollViewer::new().max_height(118.0).content(
                                parts::text(&item.text, p.ink).is_text_selection_enabled(!private),
                            ),
                        )),
                        parts::across(4.0)
                            .grid_column(1)
                            .vertical_alignment(VerticalAlignment::Center)
                            .children((
                                parts::when(item.link && !private, || {
                                    action(glyphs::OPEN, "Open in browser", Sharing::Open(item.id))
                                }),
                                parts::when(!private, || {
                                    action(glyphs::COPY, "Copy", Sharing::Copy(item.id))
                                }),
                            )),
                    )),
            )
            .into()
    }

    pub fn links(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let now = clock::now();
        let send = ctx.forward();
        let form = parts::card(p)
            .padding(16.0)
            .max_width(848.0)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .margin(Thickness::xy(self.side(), 16.0))
            .on_preview_key_down(RoutedCallback::new(move |event: KeyEventInfo| {
                let sends = event.key == VirtualKey::ENTER
                    && event.modifiers.contains(InputModifiers::CONTROL);
                if sends && !event.status.was_down {
                    send.call(Message::Sharing(Sharing::Send));
                }
                sends
            }))
            .content(
                parts::down(12.0).children((
                    TextBox::new()
                        .text(&self.share_text)
                        .placeholder_text("Type or paste a link or text for your phone")
                        .accepts_return(true)
                        .text_wrapping(TextWrapping::Wrap)
                        .height(if self.short() { 64.0 } else { 86.0 })
                        .automation_id("share-text")
                        .automation_name("Text or link to send to your phone")
                        .on_text_changed(ctx.callback(|text: Rc<str>| {
                            Message::Sharing(Sharing::Edit(text.to_string()))
                        })),
                    Grid::new()
                        .columns([GridLength::STAR, GridLength::Auto])
                        .column_spacing(12.0)
                        .children((
                            parts::small(text::share_hint(&self.state), p.soft)
                                .vertical_alignment(VerticalAlignment::Center)
                                .automation_live_setting(AutomationLiveSetting::Polite),
                            parts::button(
                                p,
                                Kind::Primary,
                                "Send to phone",
                                text::can_share(&self.state),
                            )
                            .grid_column(1)
                            .automation_id("share-send")
                            .on_click(ctx.message(Message::Sharing(Sharing::Send))),
                        )),
                )),
            );
        let items = &self.state.sharing.items;
        let list =
            if items.is_empty() {
                parts::centred(
                    p,
                    "Nothing shared yet",
                    "On your phone, choose Share and then Tether to send something here.",
                    parts::nothing(),
                )
            } else {
                self.scroll(
                    parts::down(8.0)
                        .automation_id("shared")
                        .automation_name("Shared links and text")
                        .keyed_children(items.iter().map(|item| {
                            keyed(item.id.to_string(), self.shared_row(ctx, item, now))
                        }))
                        .into(),
                )
            };
        self.sheet(
            self.header(glyphs::SHARE, "Links and text", Vec::new()),
            form,
            list,
        )
    }
}
