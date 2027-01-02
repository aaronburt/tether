use std::{
    ffi::c_void,
    mem::{ManuallyDrop, transmute},
    ptr::{null_mut, slice_from_raw_parts},
    sync::{
        Arc, OnceLock,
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
            CLSID_MSH264DecoderMFT, IMFMediaBuffer, IMFMediaType, IMFSample, IMFTransform,
            MF_E_NOTACCEPTING, MF_E_TRANSFORM_NEED_MORE_INPUT, MF_E_TRANSFORM_STREAM_CHANGE,
            MF_LOW_LATENCY, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE,
            MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_YUV_MATRIX,
            MF_VERSION, MFMediaType_Video, MFNominalRange_0_255, MFSTARTUP_LITE,
            MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, MFT_MESSAGE_NOTIFY_START_OF_STREAM,
            MFT_OUTPUT_DATA_BUFFER, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES, MFVideoFormat_H264,
            MFVideoFormat_NV12, MFVideoInterlace_Progressive, MFVideoTransferMatrix_BT601,
        },
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
    },
    core::{HRESULT, Interface, Result},
};
use windows_sys::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::{
            GetProcAddress, LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_FLAGS,
            LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
        },
    },
    core::{PCSTR, PCWSTR},
    s, w,
};

use crate::bridge;

const WAITING_PACKETS: usize = 60;
const TICKS_PER_PICTURE: i64 = 333_333;
const SILENT_PACKETS: u32 = 30;
const MAX_FAILURES: u32 = 3;

type Found = unsafe extern "system" fn() -> isize;
type Start = unsafe extern "system" fn(u32, u32) -> HRESULT;
type Stop = unsafe extern "system" fn() -> HRESULT;
type Create = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
type CreateSized = unsafe extern "system" fn(u32, *mut *mut c_void) -> HRESULT;

struct MediaLibrary {
    start: Start,
    stop: Stop,
    new_type: Create,
    new_sample: Create,
    new_buffer: CreateSized,
}

fn load(name: PCWSTR, flags: LOAD_LIBRARY_FLAGS) -> Option<HMODULE> {
    let library = unsafe { LoadLibraryExW(name, null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32 | flags) };
    (!library.is_null()).then_some(library)
}

fn installed(name: PCWSTR) -> bool {
    load(name, LOAD_LIBRARY_AS_DATAFILE)
        .map(|library| unsafe { FreeLibrary(library) })
        .is_some()
}

pub fn player() -> Option<Player> {
    (installed(w!("mfplat.dll")) && installed(w!("msmpeg2vdec.dll"))).then_some(play as Player)
}

impl MediaLibrary {
    fn get() -> Result<&'static Self> {
        static LIBRARY: OnceLock<Option<MediaLibrary>> = OnceLock::new();
        LIBRARY
            .get_or_init(Self::open)
            .as_ref()
            .ok_or_else(|| E_FAIL.into())
    }

    fn open() -> Option<Self> {
        let library = load(w!("mfplat.dll"), 0)?;
        let find = |name: PCSTR| unsafe { GetProcAddress(library, name) };
        unsafe {
            Some(Self {
                start: transmute::<Found, Start>(find(s!("MFStartup"))?),
                stop: transmute::<Found, Stop>(find(s!("MFShutdown"))?),
                new_type: transmute::<Found, Create>(find(s!("MFCreateMediaType"))?),
                new_sample: transmute::<Found, Create>(find(s!("MFCreateSample"))?),
                new_buffer: transmute::<Found, CreateSized>(find(s!("MFCreateMemoryBuffer"))?),
            })
        }
    }

    fn media_type(&self) -> Result<IMFMediaType> {
        create(|out| unsafe { (self.new_type)(out) })
    }

    fn sample(&self, buffer: &IMFMediaBuffer) -> Result<IMFSample> {
        let sample: IMFSample = create(|out| unsafe { (self.new_sample)(out) })?;
        unsafe { sample.AddBuffer(buffer)? };
        Ok(sample)
    }

    fn buffer(&self, length: u32) -> Result<IMFMediaBuffer> {
        create(|out| unsafe { (self.new_buffer)(length, out) })
    }
}

fn create<T: Interface>(make: impl FnOnce(*mut *mut c_void) -> HRESULT) -> Result<T> {
    let mut made = null_mut();
    make(&mut made).ok()?;
    if made.is_null() {
        return Err(E_FAIL.into());
    }
    Ok(unsafe { T::from_raw(made) })
}

struct MediaSession(&'static MediaLibrary);

impl MediaSession {
    fn start() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        let started = MediaLibrary::get().and_then(|library| {
            unsafe { (library.start)(MF_VERSION, MFSTARTUP_LITE) }.ok()?;
            Ok(Self(library))
        });
        if started.is_err() {
            unsafe { CoUninitialize() };
        }
        started
    }
}

impl Drop for MediaSession {
    fn drop(&mut self) {
        unsafe {
            let _ = (self.0.stop)();
            CoUninitialize();
        }
    }
}

struct Decoder<'a> {
    library: &'a MediaLibrary,
    transform: IMFTransform,
    size: (u16, u16),
    layout: Layout,
    ticks: i64,
}

impl<'a> Decoder<'a> {
    fn new(session: &'a MediaSession, size: (u16, u16)) -> Result<Self> {
        let library = session.0;
        unsafe {
            let transform: IMFTransform =
                CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)?;
            transform.GetAttributes()?.SetUINT32(&MF_LOW_LATENCY, 1)?;
            let input = library.media_type()?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            input.SetUINT64(
                &MF_MT_FRAME_SIZE,
                u64::from(size.0) << 32 | u64::from(size.1),
            )?;
            input.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            transform.SetInputType(0, &input, 0)?;
            let layout = choose_output(&transform)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(Self {
                library,
                transform,
                size,
                layout,
                ticks: 0,
            })
        }
    }

    fn decode(&mut self, packet: &VideoPacket) -> Result<Option<VideoPicture>> {
        let sample = self.packed(&packet.data)?;
        let accept = |sample: &IMFSample| unsafe { self.transform.ProcessInput(0, sample, 0) };
        match accept(&sample) {
            Err(problem) if problem.code() == MF_E_NOTACCEPTING => {
                let earlier = self.pictures(packet.fps)?;
                unsafe { self.transform.ProcessInput(0, &sample, 0)? };
                Ok(self.pictures(packet.fps)?.or(earlier))
            }
            accepted => {
                accepted?;
                self.pictures(packet.fps)
            }
        }
    }

    fn packed(&mut self, data: &[u8]) -> Result<IMFSample> {
        let length = data.len() as u32;
        let buffer = self.library.buffer(length)?;
        let mut bytes = null_mut();
        unsafe {
            buffer.Lock(&mut bytes, None, None)?;
            bytes.copy_from_nonoverlapping(data.as_ptr(), data.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(length)?;
        }
        let sample = self.library.sample(&buffer)?;
        unsafe {
            sample.SetSampleTime(self.ticks)?;
            sample.SetSampleDuration(TICKS_PER_PICTURE)?;
        }
        self.ticks += TICKS_PER_PICTURE;
        Ok(sample)
    }

    fn pictures(&mut self, fps: u32) -> Result<Option<VideoPicture>> {
        let mut latest = None;
        loop {
            match self.output() {
                Ok(sample) => latest = Some(self.unpacked(&sample, fps)?),
                Err(problem) if problem.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                    self.layout = choose_output(&self.transform)?;
                }
                Err(problem) if problem.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => {
                    return Ok(latest);
                }
                Err(problem) => return Err(problem),
            }
        }
    }

    fn output(&self) -> Result<IMFSample> {
        let needs = unsafe { self.transform.GetOutputStreamInfo(0)? };
        let brings_its_own = needs.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 != 0;
        let sample = if brings_its_own {
            None
        } else {
            Some(self.library.sample(&self.library.buffer(needs.cbSize)?)?)
        };
        let mut outputs = [MFT_OUTPUT_DATA_BUFFER {
            pSample: ManuallyDrop::new(sample),
            ..MFT_OUTPUT_DATA_BUFFER::default()
        }];
        let mut status = 0;
        let done = unsafe { self.transform.ProcessOutput(0, &mut outputs, &mut status) };
        let [output] = outputs;
        drop(ManuallyDrop::into_inner(output.pEvents));
        let sample = ManuallyDrop::into_inner(output.pSample);
        done?;
        sample.ok_or_else(|| E_FAIL.into())
    }

    fn unpacked(&self, sample: &IMFSample, fps: u32) -> Result<VideoPicture> {
        let data: Arc<[u8]> = unsafe {
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut bytes, mut length) = (null_mut(), 0);
            buffer.Lock(&mut bytes, None, Some(&mut length))?;
            let data = (&*slice_from_raw_parts(bytes, length as usize)).into();
            buffer.Unlock()?;
            data
        };
        VideoPicture::new(self.size, fps, self.layout, data).ok_or_else(|| E_FAIL.into())
    }
}

fn choose_output(transform: &IMFTransform) -> Result<Layout> {
    let mut index = 0;
    loop {
        let output = unsafe { transform.GetOutputAvailableType(0, index)? };
        if unsafe { output.GetGUID(&MF_MT_SUBTYPE)? } == MFVideoFormat_NV12 {
            unsafe { transform.SetOutputType(0, &output, 0)? };
            return layout(&output);
        }
        index += 1;
    }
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
            None => Ok(None),
        });
        match decoded {
            Ok(Some(picture)) => {
                failures = 0;
                silent = 0;
                show(picture);
                continue;
            }
            Ok(None) if silent < SILENT_PACKETS => {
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
    fn measure_when_pictures_come_out() {
        use std::io::Write;

        let say = |line: String| {
            let _ = std::io::stderr().write_all(format!("MEASURED {line}\n").as_bytes());
        };
        let begun = std::time::Instant::now();
        let mut sent = recorded();
        sent.truncate(10);
        sent.extend(recorded());
        thread::scope(|scope| {
            for busy in 0..8 {
                let (say, sent) = (&say, &sent);
                scope.spawn(move || {
                    let (mut rounds, mut odd) = (0, 0);
                    while begun.elapsed().as_secs() < 45 {
                        rounds += 1;
                        let session = MediaSession::start().unwrap();
                        let mut decoder = Decoder::new(&session, SIZE).unwrap();
                        let mut notes = Vec::new();
                        let mut total = 0;
                        let mut drain = |decoder: &mut Decoder| {
                            let mut count = 0;
                            loop {
                                match decoder.output() {
                                    Ok(_) => count += 1,
                                    Err(problem)
                                        if problem.code() == MF_E_TRANSFORM_STREAM_CHANGE =>
                                    {
                                        decoder.layout = choose_output(&decoder.transform).unwrap();
                                    }
                                    Err(_) => break,
                                }
                            }
                            total += count;
                            count
                        };
                        for (at, packet) in sent.iter().enumerate() {
                            let sample = decoder.packed(&packet.data).unwrap();
                            let accepted = unsafe { decoder.transform.ProcessInput(0, &sample, 0) };
                            if accepted.is_err() {
                                notes.push(format!("{at}: refused, held {}", drain(&mut decoder)));
                                unsafe { decoder.transform.ProcessInput(0, &sample, 0) }.unwrap();
                            }
                            let count = drain(&mut decoder);
                            if count != 1 {
                                notes.push(format!("{at}: gave {count}"));
                            }
                        }
                        thread::sleep(std::time::Duration::from_millis(50));
                        let late = drain(&mut decoder);
                        if !notes.is_empty() || late > 0 {
                            odd += 1;
                            if odd <= 4 {
                                say(format!(
                                    "{busy}/{rounds}: {notes:?}, late {late}, total {total}"
                                ));
                            }
                        }
                    }
                    say(format!("{busy}: {odd} odd of {rounds} rounds"));
                });
            }
        });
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
