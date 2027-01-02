use std::{cmp::Reverse, path::PathBuf, rc::Rc};

use tether_core::FileResult;

use tether_native_engine::{
    self as engine,
    files::{FileStatus, FileView},
    sharing::{SharedText, TextStatus},
    ui::{clock, text},
};
use windows_pickers::OpenFilePicker;
use windows_reactor::*;

use crate::{
    bridge, glyphs,
    parts::{self, Kind},
    window::{Message, Section, Window},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Sharing {
    Edit(String),
    Send,
    Open(u64),
    Copy(u64),
    Choose,
    SendFiles(Vec<PathBuf>),
    NotChosen(String),
    CancelFile(u64),
    ShowFile(u64),
}

fn dropped(data: DroppedData) -> Message {
    let paths = match data {
        DroppedData::StorageItems(items) => {
            items.into_iter().map(|item| item.path.into()).collect()
        }
        _ => Vec::new(),
    };
    Message::Sharing(Sharing::SendFiles(paths))
}

impl Window {
    pub fn send_waiting_files(&mut self) {
        let paths = bridge::take_files();
        if !paths.is_empty() {
            let sent = engine::send_files_when_ready(self.app(), paths);
            self.run(sent);
            self.go(Section::Shared);
            self.count();
        }
    }

    pub fn share(&mut self, act: Sharing, context: &ComponentContext<Self>) {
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
                    let copied = engine::clipboard::copy(&text);
                    self.run(copied);
                }
            }
            Sharing::Choose => {
                let _ = OpenFilePicker::new()
                    .title("Send files to your phone")
                    .commit_label("Send")
                    .request_multiple(context, |chosen| {
                        Message::Sharing(match chosen {
                            Ok(paths) => Sharing::SendFiles(paths),
                            Err(problem) => Sharing::NotChosen(problem.message()),
                        })
                    });
            }
            Sharing::SendFiles(paths) if paths.is_empty() => {}
            Sharing::SendFiles(paths) => {
                let sent = engine::send_files(self.app(), paths);
                self.run(sent);
                self.go(Section::Shared);
                self.count();
            }
            Sharing::NotChosen(problem) => {
                self.run::<()>(Err(format!("Could not choose a file: {problem}")));
            }
            Sharing::CancelFile(id) => {
                let cancelled = engine::cancel_file(self.app(), id);
                self.run(cancelled);
            }
            Sharing::ShowFile(id) => {
                let shown = engine::show_file(self.app(), id);
                self.run(shown);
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
                            .children(parts::shown([
                                (item.link && !private).then(|| {
                                    action(glyphs::OPEN, "Open in browser", Sharing::Open(item.id))
                                }),
                                (!private)
                                    .then(|| action(glyphs::COPY, "Copy", Sharing::Copy(item.id))),
                            ])),
                    )),
            )
            .into()
    }

    pub fn takes_files(&self, ctx: &ViewContext<Self>, window: Border) -> Border {
        if !text::can_send_files(&self.state) {
            return window;
        }
        let action = DragDropAction::new(DragDropOperation::Copy).caption("Send to your phone");
        window
            .drop_policy(DragDropPolicy::new().storage_items(action))
            .on_drop(ctx.callback(dropped))
    }

    fn file_row(&self, ctx: &ViewContext<Self>, file: &FileView, now: i64) -> View {
        let p = &self.p;
        let (back, ink) = match file.status {
            FileStatus::Ended(result) if result != FileResult::Saved => (p.danger, p.on_danger),
            _ => (p.sel, p.soft),
        };
        let moving = file.status == FileStatus::Moving;
        let action = |glyph, name: &str, act| -> View {
            parts::icon_button(p, glyph, 36.0, name, true)
                .on_click(ctx.message(Message::Sharing(act)))
                .tooltip(name)
        };
        parts::card(p)
            .padding(Thickness::xy(16.0, 12.0))
            .content(
                Grid::new()
                    .columns([GridLength::STAR, GridLength::Auto])
                    .column_spacing(16.0)
                    .children((
                        parts::down(4.0).children(parts::shown([
                            Some(
                                parts::across(8.0)
                                    .children((
                                        parts::middle(parts::pill(
                                            text::file(file, self.secured()),
                                            back,
                                            ink,
                                        )),
                                        parts::mono(clock::when(file.time as i64, now), p.soft)
                                            .vertical_alignment(VerticalAlignment::Center),
                                        parts::mono(text::file_progress(file), p.soft)
                                            .vertical_alignment(VerticalAlignment::Center),
                                    ))
                                    .into(),
                            ),
                            Some(parts::strong(&file.name, p.ink).into()),
                            moving.then(|| {
                                ProgressBar::new()
                                    .maximum(file.size.max(1) as f64)
                                    .value(file.done as f64)
                                    .automation_name(format!("Progress of {}", file.name))
                                    .into()
                            }),
                        ])),
                        Border::new()
                            .grid_column(1)
                            .vertical_alignment(VerticalAlignment::Center)
                            .content(if file.active() {
                                action(glyphs::CLOSE, "Cancel", Sharing::CancelFile(file.id))
                            } else if file.arrived() && !self.private() {
                                action(glyphs::OPEN, "Show in folder", Sharing::ShowFile(file.id))
                            } else {
                                parts::nothing()
                            }),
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
            .width(self.sheet_width())
            .horizontal_alignment(HorizontalAlignment::Left)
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
                        .columns([GridLength::STAR, GridLength::Auto, GridLength::Auto])
                        .column_spacing(12.0)
                        .children((
                            parts::small(text::share_hint(&self.state), p.soft)
                                .text_wrapping(TextWrapping::Wrap)
                                .vertical_alignment(VerticalAlignment::Center)
                                .automation_live_setting(AutomationLiveSetting::Polite),
                            parts::button(
                                p,
                                Kind::Quiet,
                                "Send files",
                                text::can_send_files(&self.state),
                            )
                            .grid_column(1)
                            .automation_id("share-files")
                            .on_click(ctx.message(Message::Sharing(Sharing::Choose))),
                            parts::button(
                                p,
                                Kind::Primary,
                                "Send to phone",
                                text::can_share(&self.state),
                            )
                            .grid_column(2)
                            .automation_id("share-send")
                            .on_click(ctx.message(Message::Sharing(Sharing::Send))),
                        )),
                )),
            );
        let texts = self.state.sharing.items.iter().map(|item| {
            let row = keyed(format!("text-{}", item.id), self.shared_row(ctx, item, now));
            (item.time, row)
        });
        let files = self.state.files.items.iter().map(|file| {
            let row = keyed(format!("file-{}", file.id), self.file_row(ctx, file, now));
            (file.time, row)
        });
        let mut rows: Vec<_> = texts.chain(files).collect();
        rows.sort_by_key(|(time, _)| Reverse(*time));
        let list = if rows.is_empty() {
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
                    .automation_name("Shared links, text and files")
                    .keyed_children(rows.into_iter().map(|(_, row)| row))
                    .into(),
            )
        };
        self.sheet(
            self.header(glyphs::SHARE, "Links, text and files", Vec::new()),
            form,
            list,
        )
    }
}
