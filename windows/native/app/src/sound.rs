use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::null,
    sync::mpsc::{SyncSender, sync_channel},
    thread,
    time::{Duration, Instant},
};

use tether_native_engine::{
    Loudness, SoundPackets, Speaker,
    ui::sound::{self, Frame, RATE, SoundBuffer},
};
use windows::{
    Win32::{
        Foundation::{E_FAIL, HANDLE},
        Media::{
            Audio::{
                AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
                AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                IAudioClient, IAudioRenderClient, IMMDevice, IMMDeviceEnumerator,
                MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
            },
            MediaFoundation::{
                CLSID_MSAACDecMFT, IMFMediaType, MF_MT_AAC_PAYLOAD_TYPE, MF_MT_AUDIO_NUM_CHANNELS,
                MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_USER_DATA, MFAudioFormat_AAC,
                MFAudioFormat_Float, MFMediaType_Audio,
            },
        },
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree},
    },
    core::{GUID, HSTRING, Result},
};
use windows_sys::{
    Win32::{
        Foundation::WAIT_OBJECT_0,
        System::Threading::{
            CreateEventW, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
            WaitForSingleObject,
        },
    },
    w,
};

use crate::media::{self, Decoded, MediaSession, Transform};

const WAITING_MESSAGES: usize = 16;
const CHANNELS: usize = size_of::<Frame>() / size_of::<f32>();
const TICKS_PER_PACKET: i64 = 213_333;
const OUTPUT_TICKS: i64 = 300_000;
const OUTPUT_TIMEOUT_MS: u32 = 1_000;
const DEVICE_CHECK: Duration = Duration::from_secs(1);
const FLOAT_SAMPLES: u16 = 3;
const RAW_AAC: u32 = 0;
const AAC_HEADER: [u8; 14] = [0, 0, 0x2a, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x11, 0x90];

pub fn speaker() -> Option<Speaker> {
    media::can_decode_with(w!("msauddecmft.dll")).then_some(play as Speaker)
}

fn play(loudness: Loudness) -> SyncSender<SoundPackets> {
    let (sender, packets) = sync_channel(WAITING_MESSAGES);
    let speaker = thread::Builder::new().name("phone-sound".into());
    let _ = speaker.spawn(move || {
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
        if let Ok(session) = MediaSession::start() {
            let mut decoder = Decoder::new(&session);
            sound::speak(
                &packets,
                |packet| decoder.decode(packet),
                || Output::open().ok(),
                || loudness.gain(),
            );
        }
        packets.iter().for_each(drop);
    });
    sender
}

struct Decoder<'a> {
    session: &'a MediaSession,
    transform: Option<Transform<'a>>,
}

impl<'a> Decoder<'a> {
    fn new(session: &'a MediaSession) -> Self {
        Self {
            session,
            transform: None,
        }
    }

    fn decode(&mut self, packet: &[u8]) -> Vec<Frame> {
        let mut heard = Vec::new();
        let decoded = self.ready().and_then(|transform| {
            transform.feed(packet, |transform, decoded| {
                match decoded {
                    Decoded::Changed => choose_output(transform)?,
                    Decoded::Sample(sample) => {
                        media::unpacked(&sample, |bytes| heard.extend(frames(bytes)))?;
                    }
                }
                Ok(())
            })
        });
        if decoded.is_err() {
            self.transform = None;
        }
        heard
    }

    fn ready(&mut self) -> Result<&mut Transform<'a>> {
        let transform = match self.transform.take() {
            Some(transform) => transform,
            None => aac(self.session)?,
        };
        Ok(self.transform.insert(transform))
    }
}

fn aac(session: &MediaSession) -> Result<Transform<'_>> {
    let transform = Transform::new(session, &CLSID_MSAACDecMFT, TICKS_PER_PACKET)?;
    let input = session.media_type(&MFMediaType_Audio, &MFAudioFormat_AAC)?;
    unsafe {
        input.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE as u32)?;
        input.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, CHANNELS as u32)?;
        input.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, RAW_AAC)?;
        input.SetBlob(&MF_MT_USER_DATA, &AAC_HEADER)?;
        transform.inner.SetInputType(0, &input, 0)?;
    }
    choose_output(&transform)?;
    transform.begin()?;
    Ok(transform)
}

fn choose_output(transform: &Transform) -> Result<()> {
    let is = |output: &IMFMediaType, name: &GUID, wanted: usize| {
        unsafe { output.GetUINT32(name) }.is_ok_and(|found| found == wanted as u32)
    };
    transform
        .choose_output(&MFAudioFormat_Float, |output| {
            is(output, &MF_MT_AUDIO_NUM_CHANNELS, CHANNELS)
                && is(output, &MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)
        })
        .map(drop)
}

fn frames(bytes: &[u8]) -> impl Iterator<Item = Frame> + '_ {
    let (samples, _) = bytes.as_chunks();
    let (frames, _) = samples.as_chunks::<CHANNELS>();
    frames.iter().map(|frame| frame.map(f32::from_le_bytes))
}

struct Output {
    devices: IMMDeviceEnumerator,
    device: HSTRING,
    checked: Instant,
    client: IAudioClient,
    speaker: IAudioRenderClient,
    ready: OwnedHandle,
    room: u32,
}

impl Output {
    fn open() -> Result<Self> {
        let ready = unsafe { CreateEventW(null(), 0, 0, null()) };
        if ready.is_null() {
            return Err(E_FAIL.into());
        }
        let ready = unsafe { OwnedHandle::from_raw_handle(ready) };
        let bytes = size_of::<Frame>();
        let format = WAVEFORMATEX {
            wFormatTag: FLOAT_SAMPLES,
            nChannels: CHANNELS as u16,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: (RATE * bytes) as u32,
            nBlockAlign: bytes as u16,
            wBitsPerSample: (bytes / CHANNELS * 8) as u16,
            cbSize: 0,
        };
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_INPROC_SERVER, None)?;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                OUTPUT_TICKS,
                0,
                &format,
                None,
            )?;
            client.SetEventHandle(HANDLE(ready.as_raw_handle()))?;
            let output = Self {
                device: name(&device)?,
                devices,
                checked: Instant::now(),
                speaker: client.GetService()?,
                room: client.GetBufferSize()?,
                client,
                ready,
            };
            output.client.Start()?;
            Ok(output)
        }
    }

    fn still_chosen(&mut self) -> bool {
        if self.checked.elapsed() < DEVICE_CHECK {
            return true;
        }
        self.checked = Instant::now();
        unsafe { self.devices.GetDefaultAudioEndpoint(eRender, eConsole) }
            .and_then(|device| name(&device))
            .is_ok_and(|name| name == self.device)
    }

    fn write(&self, sound: &mut SoundBuffer) -> Result<()> {
        let count = self.room - unsafe { self.client.GetCurrentPadding()? };
        if count == 0 {
            return Ok(());
        }
        let mut frames = vec![Frame::default(); count as usize];
        let space = unsafe { self.speaker.GetBuffer(count)? };
        sound.fill(&mut frames);
        unsafe {
            space.copy_from_nonoverlapping(frames.as_ptr().cast(), size_of_val(&*frames));
            self.speaker.ReleaseBuffer(count, 0)
        }
    }
}

impl sound::Output for Output {
    fn play(&mut self, sound: &mut SoundBuffer) -> bool {
        let ready = self.ready.as_raw_handle();
        self.still_chosen()
            && unsafe { WaitForSingleObject(ready, OUTPUT_TIMEOUT_MS) } == WAIT_OBJECT_0
            && self.write(sound).is_ok()
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

fn name(device: &IMMDevice) -> Result<HSTRING> {
    unsafe {
        let id = device.GetId()?;
        let name = id.to_hstring();
        CoTaskMemFree(Some(id.as_ptr().cast()));
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORDING: &[u8] = include_bytes!("../../stage/src/sound.aac");
    const HEADER: usize = 7;
    const PACKET: usize = 1_024;
    const LEFT: f32 = 421.875;
    const RIGHT: f32 = 843.75;

    fn recorded() -> Vec<&'static [u8]> {
        let mut left = RECORDING;
        let mut packets = Vec::new();
        while let Some(header) = left.first_chunk::<HEADER>() {
            let [_, _, _, high, middle, low, _] = header.map(usize::from);
            let (packet, rest) = left.split_at((high & 3) << 11 | middle << 3 | low >> 5);
            packets.push(&packet[HEADER..]);
            left = rest;
        }
        packets
    }

    fn strength(heard: &[Frame], side: usize, pitch: f32) -> f32 {
        let turn = std::f32::consts::TAU * pitch / RATE as f32;
        let (mut across, mut up) = (0.0, 0.0);
        for (at, frame) in heard.iter().enumerate() {
            let angle = (turn * at as f32) % std::f32::consts::TAU;
            across += frame[side] * angle.cos();
            up += frame[side] * angle.sin();
        }
        across.hypot(up) * 2.0 / heard.len() as f32
    }

    #[test]
    fn this_pc_offers_a_speaker() {
        assert!(speaker().is_some());
    }

    #[test]
    fn every_packet_comes_out_at_once_with_each_side_in_its_place() {
        let session = MediaSession::start().unwrap();
        let mut decoder = Decoder::new(&session);
        let mut heard = Vec::new();
        for (at, packet) in recorded().iter().cycle().take(100).enumerate() {
            let sound = decoder.decode(packet);
            assert!(at == 0 || sound.len() == PACKET, "{at}: {}", sound.len());
            heard.extend(sound);
        }
        let heard = &heard[4 * PACKET..][..90 * PACKET];
        for (side, own, other) in [(0, LEFT, RIGHT), (1, RIGHT, LEFT)] {
            let (own, other) = (strength(heard, side, own), strength(heard, side, other));
            assert!((0.2..0.3).contains(&own), "side {side} is {own}");
            assert!(other < 0.01, "side {side} also has {other}");
        }
    }

    #[test]
    fn a_broken_packet_does_not_stop_the_ones_after_it() {
        let session = MediaSession::start().unwrap();
        let mut decoder = Decoder::new(&session);
        let noise: Vec<u8> = (0..=255).cycle().take(600).collect();
        for _ in 0..3 {
            decoder.decode(&noise);
        }
        let mut heard = Vec::new();
        for packet in recorded().iter().cycle().take(20) {
            heard.extend(decoder.decode(packet));
        }
        assert!(heard.len() >= 15 * PACKET, "{}", heard.len());
        let heard = &heard[heard.len() - 8 * PACKET..];
        assert!(strength(heard, 0, LEFT) > 0.2);
    }
}
