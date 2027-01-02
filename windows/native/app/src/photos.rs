use std::{rc::Rc, sync::Arc};

use tether_native_engine::{
    self as engine,
    photos::{OpenView, PhotoStatus, PhotoView},
    ui::{clock, text},
};
use windows_reactor::*;

use crate::{
    glyphs,
    parts::{self, Kind},
    window::{Message, Section, Window},
};

const GAP: f64 = 8.0;
const SMALLEST: f64 = 144.0;

type PhotoRow = (Option<String>, Vec<(PhotoView, Callback<()>)>);

#[derive(Clone, Debug, PartialEq)]
pub enum Browsing {
    Refresh,
    Open(u64),
    Close,
    Save,
}

#[derive(Default)]
pub struct Album {
    status: PhotoStatus,
    listed: Option<(u32, bool)>,
    items: Vec<PhotoView>,
    shown: Option<(u64, Arc<[u8]>)>,
    saved: String,
}

impl Window {
    fn opened(&self) -> Option<&OpenView> {
        self.album.status.open.as_ref().filter(|_| !self.private())
    }

    pub fn browse(&mut self, act: Browsing) {
        match act {
            Browsing::Refresh => {
                let done = engine::photos_refresh(self.app());
                self.run(done);
            }
            Browsing::Open(id) => {
                self.album.saved.clear();
                let done = engine::photo_open(self.app(), id);
                self.run(done);
            }
            Browsing::Close => {
                self.album.saved.clear();
                engine::photo_close(self.app());
            }
            Browsing::Save => {
                if let Some(id) = self.opened().map(|photo| photo.id) {
                    let done = engine::photo_save(self.app(), id);
                    if let Ok(path) = &done {
                        self.album.saved = format!("Saved to {path}");
                    }
                    self.run(done);
                }
            }
        }
        self.look_at_photos();
    }

    pub fn look_at_photos(&mut self) {
        self.album.status = engine::photo_status(self.app());
        if self.section() != Section::Photos {
            self.album.listed = None;
            self.album.items.clear();
            self.album.shown = None;
            return;
        }
        let private = self.private();
        let status = &self.album.status;
        if status.stale && !status.loading && !private {
            let done = engine::photos_refresh(self.app());
            self.run(done);
            self.album.status = engine::photo_status(self.app());
        }
        let list = (self.album.status.revision, private);
        if self.album.listed != Some(list) {
            self.album.items = engine::photo_list(self.app());
            self.album.listed = Some(list);
        }
        let ready = self
            .opened()
            .filter(|photo| photo.ready)
            .map(|photo| photo.id);
        match ready {
            None => self.album.shown = None,
            Some(id)
                if self
                    .album
                    .shown
                    .as_ref()
                    .is_some_and(|(shown, _)| *shown == id) => {}
            Some(id) => match engine::photo_data(self.app(), id) {
                Ok(jpeg) => self.album.shown = Some((id, jpeg)),
                Err(problem) => {
                    self.album.shown = None;
                    self.run::<()>(Err(problem));
                }
            },
        }
    }

    fn photo_note(&self, photo: &OpenView) -> String {
        if photo.failed {
            "Your phone couldn't send this photo. Go back and try again.".into()
        } else if self.album.shown.is_none() {
            let percent = (u32::from(photo.received) * 100)
                .checked_div(photo.total.into())
                .unwrap_or(0);
            format!("Getting the full photo… {percent}%")
        } else {
            self.album.saved.clone()
        }
    }

    fn grid(&self, ctx: &ViewContext<Self>) -> View {
        let p = self.p;
        let width = self.sheet_width().max(SMALLEST);
        let columns = ((width + GAP) / (SMALLEST + GAP)).floor().max(1.0);
        let size = ((width + GAP) / columns - GAP).floor();
        let now = clock::now();
        let mut rows: Vec<PhotoRow> = Vec::new();
        let mut shown = String::new();
        for photo in &self.album.items {
            let day = clock::day(photo.time, now);
            let open = ctx.message(Message::Photos(Browsing::Open(photo.id)));
            let entry = (photo.clone(), open);
            if day != shown {
                shown.clone_from(&day);
                rows.push((Some(day), vec![entry]));
            } else if let Some((_, row)) = rows.last_mut()
                && row.len() < columns as usize
            {
                row.push(entry);
            } else {
                rows.push((None, vec![entry]));
            }
        }
        let rows = Rc::new(rows);
        let keys = Rc::clone(&rows);
        let row = move |index: usize| -> View {
            let (day, photos) = &rows[index];
            let tiles = parts::across(GAP)
                .margin(Thickness::new(0.0, 0.0, 0.0, GAP))
                .keyed_children(photos.iter().map(|(photo, open)| {
                    let taken = clock::when(photo.time, now);
                    let tile = parts::plain_button(Kind::Standard, true)
                        .width(size)
                        .height(size)
                        .padding(0.0)
                        .automation_name(format!("Open photo from {taken}"))
                        .on_click(open.clone())
                        .content(
                            Image::new()
                                .source_data(EncodedImage::new(photo.thumbnail.clone()))
                                .stretch(Stretch::UniformToFill)
                                .width(size - 2.0)
                                .height(size - 2.0),
                        )
                        .tooltip(taken);
                    keyed(photo.id.to_string(), tile)
                }));
            match day {
                Some(day) => {
                    let above = if index == 0 { 0.0 } else { 12.0 };
                    parts::down(0.0)
                        .children((
                            parts::section(day, &p).margin(Thickness::new(0.0, above, 0.0, 8.0)),
                            tiles,
                        ))
                        .into()
                }
                None => tiles.into(),
            }
        };
        self.scroll(
            Border::new()
                .automation_id("photo-grid")
                .automation_name("Recent photos")
                .content(ItemsRepeater::new().virtual_source(VirtualSource::new(
                    parts::revision(keys.iter().map(|(day, row)| (day, row[0].0.id, row.len()))),
                    keys.len(),
                    move |index| Key::from(keys[index].1[0].0.id),
                    row,
                )))
                .into(),
        )
    }

    pub fn photos(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let status = &self.album.status;
        let tell = |act| ctx.message(Message::Photos(act));
        let (tools, page) = if let Some(photo) = self.opened() {
            let ready = self.album.shown.is_some();
            (
                vec![
                    parts::caption(self.photo_note(photo), p.soft)
                        .text_trimming(TextTrimming::CharacterEllipsis)
                        .max_width(320.0)
                        .vertical_alignment(VerticalAlignment::Center)
                        .automation_id("photo-note")
                        .automation_live_setting(AutomationLiveSetting::Polite)
                        .into(),
                    parts::button(Kind::Accent, "Save", ready)
                        .automation_id("photo-save")
                        .on_click(tell(Browsing::Save))
                        .into(),
                ],
                self.album
                    .shown
                    .as_ref()
                    .map_or_else(parts::nothing, |(_, jpeg)| {
                        Image::new()
                            .source_data(EncodedImage::new(jpeg.clone()))
                            .stretch(Stretch::Uniform)
                            .margin(Thickness::new(self.side(), 4.0, self.side(), 24.0))
                            .automation_id("photo-image")
                            .automation_name("Photo from your phone")
                            .into()
                    }),
            )
        } else {
            let page = match text::photos(&self.state, status, !self.album.items.is_empty()) {
                Some((title, body)) => parts::centred(p, title, body, parts::nothing()),
                None => self.grid(ctx),
            };
            let ready = status.available && !status.loading && !self.private();
            (
                vec![
                    parts::labelled_button(Kind::Standard, glyphs::REFRESH, "Refresh", ready)
                        .on_click(tell(Browsing::Refresh))
                        .into(),
                ],
                page,
            )
        };
        let back = self.opened().is_some().then(|| {
            parts::icon_button(glyphs::ARROW_BACK, "Back to photos", true)
                .automation_id("photo-back")
                .on_click(tell(Browsing::Close))
                .tooltip("Back")
        });
        self.sheet(
            self.header_after(back, "Photos", tools),
            parts::nothing(),
            page,
        )
    }
}
