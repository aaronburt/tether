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

    fn shared_line(
        &self,
        glyph: &str,
        words: Vec<View>,
        actions: Vec<(&str, &str, Sharing)>,
        ctx: &ViewContext<Self>,
    ) -> View {
        Grid::new()
            .min_height(56.0)
            .columns([GridLength::Pixel(20.0), GridLength::STAR, GridLength::Auto])
            .column_spacing(12.0)
            .children((
                parts::icon(glyph, 16.0, self.p.soft),
                parts::down(0.0)
                    .grid_column(1)
                    .margin(Thickness::xy(0.0, 8.0))
                    .vertical_alignment(VerticalAlignment::Center)
                    .children(words),
                parts::across(4.0)
                    .grid_column(2)
                    .vertical_alignment(VerticalAlignment::Center)
                    .children(
                        actions
                            .into_iter()
                            .map(|(glyph, name, act)| {
                                parts::icon_button(glyph, name, true)
                                    .on_click(ctx.message(Message::Sharing(act)))
                                    .tooltip(name)
                            })
                            .collect::<Vec<_>>(),
                    ),
            ))
            .into()
    }

    fn shared_row(&self, ctx: &ViewContext<Self>, item: &SharedText, now: i64) -> View {
        let p = &self.p;
        let private = self.private();
        let when = clock::when(item.time as i64, now);
        let ink = if item.status == TextStatus::Failed {
            p.on_danger
        } else {
            p.soft
        };
        let mut actions = Vec::new();
        if !private {
            if item.link {
                actions.push((glyphs::EXTERNAL, "Open in browser", Sharing::Open(item.id)));
            }
            actions.push((glyphs::COPY, "Copy", Sharing::Copy(item.id)));
        }
        self.shared_line(
            if item.link {
                glyphs::LINK
            } else {
                glyphs::TEXT
            },
            vec![
                ScrollViewer::new()
                    .max_height(118.0)
                    .content(parts::text(&item.text, p.ink).is_text_selection_enabled(!private))
                    .into(),
                parts::across(4.0)
                    .children((
                        parts::caption(text::shared(item.status), ink),
                        parts::caption(format!("· {when}"), p.soft),
                    ))
                    .into(),
            ],
            actions,
            ctx,
        )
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
        let ink = match file.status {
            FileStatus::Ended(result) if result != FileResult::Saved => p.on_danger,
            _ => p.soft,
        };
        let moving = file.status == FileStatus::Moving;
        let when = clock::when(file.time as i64, now);
        let size = text::file_progress(file);
        let rest = if size.is_empty() {
            format!("· {when}")
        } else {
            format!("· {size} · {when}")
        };
        let action = if file.active() {
            Some((glyphs::CLOSE, "Cancel", Sharing::CancelFile(file.id)))
        } else if file.arrived() && !self.private() {
            Some((glyphs::FOLDER, "Show in folder", Sharing::ShowFile(file.id)))
        } else {
            None
        };
        self.shared_line(
            glyphs::FILE,
            parts::shown([
                Some(parts::line(&file.name, p.ink).into()),
                moving.then(|| {
                    ProgressBar::new()
                        .maximum(file.size.max(1) as f64)
                        .value(file.done as f64)
                        .margin(Thickness::xy(0.0, 6.0))
                        .automation_name(format!("Progress of {}", file.name))
                        .into()
                }),
                Some(
                    parts::across(4.0)
                        .children((
                            parts::caption(text::file(file, self.secured()), ink),
                            parts::caption(rest, p.soft),
                        ))
                        .into(),
                ),
            ]),
            action.into_iter().collect(),
            ctx,
        )
    }

    pub fn links(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let now = clock::now();
        let send = ctx.forward();
        let form = Border::new()
            .margin(Thickness::new(self.side(), 4.0, self.side(), 20.0))
            .on_preview_key_down(RoutedCallback::new(move |event: KeyEventInfo| {
                let sends = event.key == VirtualKey::ENTER
                    && event.modifiers.contains(InputModifiers::CONTROL);
                if sends && !event.status.was_down {
                    send.call(Message::Sharing(Sharing::Send));
                }
                sends
            }))
            .content(
                parts::down(8.0).children((
                    TextBox::new()
                        .text(&self.share_text)
                        .placeholder_text("Type or paste a link or text for your phone")
                        .accepts_return(true)
                        .text_wrapping(TextWrapping::Wrap)
                        .height(88.0)
                        .automation_id("share-text")
                        .automation_name("Text or link to send to your phone")
                        .on_text_changed(ctx.callback(|text: Rc<str>| {
                            Message::Sharing(Sharing::Edit(text.to_string()))
                        })),
                    Grid::new()
                        .columns([GridLength::STAR, GridLength::Auto, GridLength::Auto])
                        .column_spacing(8.0)
                        .children((
                            parts::caption(text::share_hint(&self.state), p.soft)
                                .text_wrapping(TextWrapping::Wrap)
                                .vertical_alignment(VerticalAlignment::Center)
                                .automation_live_setting(AutomationLiveSetting::Polite),
                            parts::labelled_button(
                                Kind::Standard,
                                glyphs::FILE,
                                "Send files",
                                text::can_send_files(&self.state),
                            )
                            .grid_column(1)
                            .automation_id("share-files")
                            .on_click(ctx.message(Message::Sharing(Sharing::Choose))),
                            parts::button(
                                Kind::Accent,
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
            let recent = keyed("recent", parts::section("Recent", p));
            self.scroll(
                parts::down(0.0)
                    .automation_id("shared")
                    .automation_name("Shared links, text and files")
                    .keyed_children(
                        [recent]
                            .into_iter()
                            .chain(rows.into_iter().map(|(_, row)| row)),
                    )
                    .into(),
            )
        };
        self.sheet(self.header("Links, text and files", Vec::new()), form, list)
    }
}
