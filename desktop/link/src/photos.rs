use std::time::Duration;

use tether_core::{
    Error, MAX_PHOTO_BYTES, MAX_PHOTO_CHUNKS, MAX_PHOTOS, Message, MessageId, PHOTO_WINDOW, Photo,
};
use tokio::time::Instant;

pub const WINDOW_PACE: Duration = Duration::from_millis(200);
const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhotoCommand {
    List,
    Fetch(u64),
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhotoUpdate {
    Available(bool),
    List(Option<Vec<Photo>>),
    Progress {
        photo: u64,
        received: u16,
        total: u16,
    },
    Data {
        photo: u64,
        bytes: Vec<u8>,
    },
    Failed {
        photo: u64,
    },
}

struct Listing {
    request: MessageId,
    items: Vec<Photo>,
    deadline: Instant,
}

struct Download {
    request: MessageId,
    photo: u64,
    data: Vec<u8>,
    total: Option<u16>,
    next: u16,
    window_end: u16,
    asked_at: Instant,
    resume_at: Option<Instant>,
}

impl Download {
    fn ask(photo: u64, from: u16, now: Instant) -> Result<(Message, Self), Error> {
        let message = Message::photos_get(photo, from, PHOTO_WINDOW)?;
        let download = Self {
            request: message.id().clone(),
            photo,
            data: Vec::new(),
            total: None,
            next: from,
            window_end: from.saturating_add(PHOTO_WINDOW),
            asked_at: now,
            resume_at: None,
        };
        Ok((message, download))
    }

    fn deadline(&self) -> Instant {
        self.resume_at.unwrap_or(self.asked_at + PATIENCE)
    }
}

#[derive(Default)]
pub struct Photos {
    listing: Option<Listing>,
    download: Option<Download>,
}

pub struct Unexpected;

impl Photos {
    pub fn command(
        &mut self,
        command: PhotoCommand,
        now: Instant,
    ) -> Result<Option<Message>, Error> {
        match command {
            PhotoCommand::List => {
                if self.listing.is_some() {
                    return Ok(None);
                }
                let message = Message::photos_pull()?;
                self.listing = Some(Listing {
                    request: message.id().clone(),
                    items: Vec::new(),
                    deadline: now + PATIENCE,
                });
                Ok(Some(message))
            }
            PhotoCommand::Fetch(photo) => {
                let (message, download) = Download::ask(photo, 0, now)?;
                self.download = Some(download);
                Ok(Some(message))
            }
            PhotoCommand::Cancel => {
                self.download = None;
                Ok(None)
            }
        }
    }

    pub fn state(&mut self, available: bool) -> PhotoUpdate {
        if !available {
            self.listing = None;
            self.download = None;
        }
        PhotoUpdate::Available(available)
    }

    pub fn item(&mut self, of: &MessageId, photo: Photo) -> Result<(), Unexpected> {
        let Some(listing) = self.listing.as_mut().filter(|l| &l.request == of) else {
            return Ok(());
        };
        if listing.items.len() == MAX_PHOTOS {
            return Err(Unexpected);
        }
        listing.items.push(photo);
        Ok(())
    }

    pub fn complete(&mut self, of: &MessageId, available: bool) -> Option<PhotoUpdate> {
        let listing = self.listing.take_if(|listing| &listing.request == of)?;
        Some(PhotoUpdate::List(available.then_some(listing.items)))
    }

    pub fn chunk(
        &mut self,
        of: &MessageId,
        chunk: u16,
        total: u16,
        data: &[u8],
        now: Instant,
    ) -> Option<PhotoUpdate> {
        let download = self.download.as_mut().filter(|d| &d.request == of)?;
        let photo = download.photo;
        if chunk != download.next
            || total > MAX_PHOTO_CHUNKS
            || download.total.is_some_and(|expected| expected != total)
            || download.data.len() + data.len() > MAX_PHOTO_BYTES
        {
            self.download = None;
            return Some(PhotoUpdate::Failed { photo });
        }
        download.total = Some(total);
        download.data.extend_from_slice(data);
        download.next += 1;
        if download.next == total {
            let bytes = self.download.take()?.data;
            return Some(PhotoUpdate::Data { photo, bytes });
        }
        if download.next == download.window_end {
            download.resume_at = Some((download.asked_at + WINDOW_PACE).max(now));
        } else {
            return None;
        }
        Some(PhotoUpdate::Progress {
            photo,
            received: download.next,
            total,
        })
    }

    pub fn failed(&mut self, of: &MessageId) -> Option<PhotoUpdate> {
        let download = self.download.take_if(|download| &download.request == of)?;
        Some(PhotoUpdate::Failed {
            photo: download.photo,
        })
    }

    pub fn deadline(&self) -> Option<Instant> {
        let listing = self.listing.as_ref().map(|listing| listing.deadline);
        let download = self.download.as_ref().map(Download::deadline);
        listing.into_iter().chain(download).min()
    }

    pub fn expire(&mut self, now: Instant) -> Result<(Option<Message>, Vec<PhotoUpdate>), Error> {
        let mut updates = Vec::new();
        if self
            .listing
            .take_if(|listing| listing.deadline <= now)
            .is_some()
        {
            updates.push(PhotoUpdate::List(None));
        }
        let Some(download) = self.download.take_if(|d| d.deadline() <= now) else {
            return Ok((None, updates));
        };
        if download.resume_at.is_none() {
            updates.push(PhotoUpdate::Failed {
                photo: download.photo,
            });
            return Ok((None, updates));
        }
        let (message, mut next) = Download::ask(download.photo, download.next, now)?;
        next.data = download.data;
        next.total = download.total;
        self.download = Some(next);
        Ok((Some(message), updates))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fetching(now: Instant) -> (Photos, MessageId) {
        let mut photos = Photos::default();
        let request = photos
            .command(PhotoCommand::Fetch(7), now)
            .unwrap()
            .unwrap();
        (photos, request.id().clone())
    }

    #[test]
    fn a_download_asks_for_the_next_window_only_after_the_pace_has_passed() {
        let now = Instant::now();
        let (mut photos, mut request) = fetching(now);
        let total = PHOTO_WINDOW + 1;
        for chunk in 0..PHOTO_WINDOW {
            let update = photos.chunk(&request, chunk, total, b"x", now);
            assert_eq!(update.is_some(), chunk + 1 == PHOTO_WINDOW);
        }
        assert_eq!(photos.deadline(), Some(now + WINDOW_PACE));
        assert!(photos.expire(now).unwrap().0.is_none());
        let next = photos.expire(now + WINDOW_PACE).unwrap().0.unwrap();
        assert!(matches!(
            next,
            Message::PhotosGet { from, .. } if from == PHOTO_WINDOW
        ));
        assert_eq!(photos.chunk(&request, PHOTO_WINDOW, total, b"y", now), None);
        request = next.id().clone();
        let done = photos.chunk(&request, PHOTO_WINDOW, total, b"y", now);
        let mut bytes = vec![b'x'; PHOTO_WINDOW.into()];
        bytes.push(b'y');
        assert_eq!(done, Some(PhotoUpdate::Data { photo: 7, bytes }));
        assert_eq!(photos.deadline(), None);
    }

    #[test]
    fn chunks_out_of_order_or_of_a_changed_size_end_the_download() {
        let now = Instant::now();
        for (chunk, total) in [(1, 3), (0, MAX_PHOTO_CHUNKS + 1)] {
            let (mut photos, request) = fetching(now);
            assert_eq!(
                photos.chunk(&request, chunk, total, b"x", now),
                Some(PhotoUpdate::Failed { photo: 7 })
            );
        }
        let (mut photos, request) = fetching(now);
        assert_eq!(photos.chunk(&request, 0, 3, b"x", now), None);
        assert_eq!(
            photos.chunk(&request, 1, 4, b"x", now),
            Some(PhotoUpdate::Failed { photo: 7 })
        );
    }

    #[test]
    fn silence_fails_a_listing_and_a_download() {
        let now = Instant::now();
        let (mut photos, _) = fetching(now);
        photos.command(PhotoCommand::List, now).unwrap().unwrap();
        assert!(photos.command(PhotoCommand::List, now).unwrap().is_none());
        let (message, updates) = photos.expire(now + PATIENCE).unwrap();
        assert!(message.is_none());
        assert_eq!(
            updates,
            vec![PhotoUpdate::List(None), PhotoUpdate::Failed { photo: 7 }]
        );
    }

    #[test]
    fn turning_sharing_off_drops_everything_in_flight() {
        let now = Instant::now();
        let (mut photos, request) = fetching(now);
        photos.command(PhotoCommand::List, now).unwrap();
        photos.state(false);
        assert_eq!(photos.chunk(&request, 0, 1, b"x", now), None);
        assert_eq!(photos.deadline(), None);
    }

    #[test]
    fn a_listing_holds_no_more_than_the_limit() {
        let mut photos = Photos::default();
        let request = photos
            .command(PhotoCommand::List, Instant::now())
            .unwrap()
            .unwrap();
        let photo = Photo {
            id: 1,
            time: 1,
            thumbnail: vec![0xff, 0xd8],
        };
        for _ in 0..MAX_PHOTOS {
            assert!(photos.item(request.id(), photo.clone()).is_ok());
        }
        assert!(photos.item(request.id(), photo).is_err());
    }
}
