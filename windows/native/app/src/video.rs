use std::{
    sync::{
        Arc,
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    thread,
};

use tether_native_engine::{
    self as engine, AppHandle, Player, VideoPacket,
    ui::video::{Layout, Matrix, Range, VideoPicture},
};
use windows::{
    Win32::{
        Foundation::E_FAIL,
        Media::MediaFoundation::{
            CLSID_MSH264DecoderMFT, IMFMediaType, IMFSample, MF_LOW_LATENCY, MF_MT_DEFAULT_STRIDE,
            MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_YUV_MATRIX,
            MFMediaType_Video, MFNominalRange_0_255, MFVideoFormat_H264, MFVideoFormat_NV12,
            MFVideoInterlace_Progressive, MFVideoTransferMatrix_BT601,
        },
    },
    core::Result,
};
use windows_sys::w;

use crate::{
    bridge,
    media::{self, Decoded, MediaSession, Transform},
};

const WAITING_PACKETS: usize = 60;
const TICKS_PER_PICTURE: i64 = 333_333;
const SILENT_PACKETS: u32 = 30;
const MAX_FAILURES: u32 = 3;

pub fn player() -> Option<Player> {
    media::can_decode_with(w!("msmpeg2vdec.dll")).then_some(play as Player)
}

struct Decoder<'a> {
    transform: Transform<'a>,
    size: (u16, u16),
    layout: Layout,
}

impl<'a> Decoder<'a> {
    fn new(session: &'a MediaSession, size: (u16, u16)) -> Result<Self> {
        let transform = Transform::new(session, &CLSID_MSH264DecoderMFT, TICKS_PER_PICTURE)?;
        let input = session.media_type(&MFMediaType_Video, &MFVideoFormat_H264)?;
        unsafe {
            input.SetUINT64(
                &MF_MT_FRAME_SIZE,
                u64::from(size.0) << 32 | u64::from(size.1),
            )?;
            input.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            let attributes = transform.inner.GetAttributes()?;
            attributes.SetUINT32(&MF_LOW_LATENCY, 1)?;
            transform.inner.SetInputType(0, &input, 0)?;
        }
        let layout = choose_output(&transform)?;
        transform.begin()?;
        Ok(Self {
            transform,
            size,
            layout,
        })
    }

    fn decode(&mut self, packet: &VideoPacket) -> Result<Vec<VideoPicture>> {
        let (size, layout) = (self.size, &mut self.layout);
        let mut pictures = Vec::new();
        self.transform.feed(&packet.data, |transform, decoded| {
            match decoded {
                Decoded::Changed => *layout = choose_output(transform)?,
                Decoded::Sample(sample) => {
                    pictures.push(picture(&sample, size, packet.fps, *layout)?);
                }
            }
            Ok(())
        })?;
        Ok(pictures)
    }
}

fn picture(sample: &IMFSample, size: (u16, u16), fps: u32, layout: Layout) -> Result<VideoPicture> {
    let data = media::unpacked(sample, |bytes| bytes.into())?;
    VideoPicture::new(size, fps, layout, data).ok_or_else(|| E_FAIL.into())
}

fn choose_output(transform: &Transform) -> Result<Layout> {
    layout(&transform.choose_output(&MFVideoFormat_NV12, |_| true)?)
}

fn layout(output: &IMFMediaType) -> Result<Layout> {
    let number = |name| unsafe { output.GetUINT32(name) }.ok();
    let size = unsafe { output.GetUINT64(&MF_MT_FRAME_SIZE)? };
    let (width, rows) = ((size >> 32) as usize, (size & 0xffff_ffff) as usize);
    let stride = number(&MF_MT_DEFAULT_STRIDE).map_or(width, |stride| stride as usize);
    let old = number(&MF_MT_YUV_MATRIX) == Some(MFVideoTransferMatrix_BT601.0 as u32);
    let full = number(&MF_MT_VIDEO_NOMINAL_RANGE) == Some(MFNominalRange_0_255.0 as u32);
    Ok(Layout {
        stride,
        rows,
        matrix: if old { Matrix::Bt601 } else { Matrix::Bt709 },
        range: if full { Range::Full } else { Range::Limited },
    })
}

fn play(app: AppHandle) -> SyncSender<VideoPacket> {
    let (sender, packets) = sync_channel(WAITING_PACKETS);
    let player = thread::Builder::new().name("phone-video".into());
    let _ = player.spawn(move || {
        let watched = MediaSession::start().map(|session| {
            watch(
                &session,
                &packets,
                |picture| bridge::show(Arc::new(picture)),
                || {
                    let _ = engine::screen_refresh(app.clone());
                },
            )
        });
        if !matches!(watched, Ok(Ending::Closed)) {
            engine::give_up_on_video(app);
        }
    });
    sender
}

#[derive(Debug, PartialEq, Eq)]
enum Ending {
    Closed,
    Unplayable,
}

fn watch(
    session: &MediaSession,
    packets: &Receiver<VideoPacket>,
    show: impl Fn(VideoPicture),
    refresh: impl Fn(),
) -> Ending {
    let mut decoder: Option<Decoder> = None;
    let mut failures = 0;
    let mut silent = 0;
    for packet in packets {
        let size = (packet.width, packet.height);
        let fits = decoder.as_ref().is_some_and(|decoder| decoder.size == size);
        if !fits && !packet.key {
            continue;
        }
        let decoded = if fits {
            Ok(())
        } else {
            decoder = None;
            Decoder::new(session, size).map(|new| decoder = Some(new))
        }
        .and_then(|()| match &mut decoder {
            Some(decoder) => decoder.decode(&packet),
            None => Ok(Vec::new()),
        });
        match decoded {
            Ok(pictures) if !pictures.is_empty() => {
                failures = 0;
                silent = 0;
                pictures.into_iter().for_each(&show);
                continue;
            }
            Ok(_) if silent < SILENT_PACKETS => {
                silent += 1;
                continue;
            }
            _ => {}
        }
        decoder = None;
        silent = 0;
        failures += 1;
        if failures == MAX_FAILURES {
            return Ending::Unplayable;
        }
        refresh();
    }
    Ending::Closed
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    const RECORDING: &[u8] = include_bytes!("../../stage/src/screen.h264");
    const SIZE: (u16, u16) = (720, 1560);

    fn packet(data: &[u8], key: bool, (width, height): (u16, u16)) -> VideoPacket {
        VideoPacket {
            width,
            height,
            fps: 30,
            key,
            data: data.into(),
        }
    }

    fn recorded() -> Vec<VideoPacket> {
        let starts: Vec<usize> = RECORDING
            .windows(5)
            .enumerate()
            .filter(|(_, bytes)| *bytes == b"\0\0\0\x01\x09")
            .map(|(at, _)| at)
            .chain([RECORDING.len()])
            .collect();
        starts
            .windows(2)
            .enumerate()
            .map(|(at, ends)| packet(&RECORDING[ends[0]..ends[1]], at == 0, SIZE))
            .collect()
    }

    struct Watched {
        ending: Ending,
        pictures: Vec<VideoPicture>,
        refreshes: u32,
    }

    fn watched(sent: Vec<VideoPacket>) -> Watched {
        let (sender, packets) = sync_channel(sent.len());
        for packet in sent {
            sender.send(packet).unwrap();
        }
        drop(sender);
        let pictures = RefCell::<Vec<VideoPicture>>::default();
        let refreshes = Cell::new(0);
        let session = MediaSession::start().unwrap();
        let ending = watch(
            &session,
            &packets,
            |picture| pictures.borrow_mut().push(picture),
            || refreshes.set(refreshes.get() + 1),
        );
        Watched {
            ending,
            pictures: pictures.take(),
            refreshes: refreshes.get(),
        }
    }

    fn sky(picture: &VideoPicture) -> [u8; 3] {
        let whole = picture.whole();
        let at = (8 * whole.width as usize + 8) * 4;
        [whole.bgra[at + 2], whole.bgra[at + 1], whole.bgra[at]]
    }

    #[test]
    fn this_pc_offers_a_player() {
        assert!(player().is_some());
    }

    #[test]
    fn every_picture_comes_out_at_once_in_order_and_in_its_colors() {
        let seen = watched(recorded());
        assert_eq!(seen.ending, Ending::Closed);
        assert_eq!(seen.refreshes, 0);
        assert_eq!(seen.pictures.len(), 30);
        for (at, picture) in seen.pictures.iter().enumerate() {
            assert_eq!((picture.width, picture.height), SIZE);
            let wanted = [60 + 2 * at as u8, 120, 220];
            let got = sky(picture);
            let near = got
                .iter()
                .zip(wanted)
                .all(|(got, want)| got.abs_diff(want) <= 5);
            assert!(near, "picture {at} shows {got:?} instead of {wanted:?}");
        }
    }

    #[test]
    fn nothing_is_shown_before_the_first_key_picture() {
        let mut sent = recorded().split_off(1);
        sent.extend(recorded());
        let seen = watched(sent);
        assert_eq!(seen.ending, Ending::Closed);
        assert_eq!(seen.pictures.len(), 30);
        assert_eq!(sky(&seen.pictures[0])[0].abs_diff(60) / 6, 0);
    }

    #[test]
    fn a_video_that_starts_again_keeps_playing() {
        let mut sent = recorded();
        sent.truncate(10);
        sent.extend(recorded());
        let seen = watched(sent);
        assert_eq!((seen.ending, seen.refreshes), (Ending::Closed, 0));
        assert_eq!(seen.pictures.len(), 40);
    }

    #[test]
    fn a_video_that_never_plays_is_given_up_after_asking_for_fresh_pictures() {
        let noise: Vec<u8> = b"\0\0\0\x01\x67".iter().copied().chain(0..200).collect();
        let sent = (0..4 * SILENT_PACKETS).map(|_| packet(&noise, true, SIZE));
        let seen = watched(sent.collect());
        assert_eq!(seen.ending, Ending::Unplayable);
        assert_eq!(seen.refreshes, MAX_FAILURES - 1);
        assert!(seen.pictures.is_empty());
    }
}
