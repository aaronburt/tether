use std::{
    ffi::c_void,
    mem::{ManuallyDrop, transmute},
    ptr::{null_mut, slice_from_raw_parts},
    sync::OnceLock,
};

use windows::{
    Win32::{
        Foundation::E_FAIL,
        Media::MediaFoundation::{
            IMFMediaBuffer, IMFMediaType, IMFSample, IMFTransform, MF_E_NOTACCEPTING,
            MF_E_TRANSFORM_NEED_MORE_INPUT, MF_E_TRANSFORM_STREAM_CHANGE, MF_MT_MAJOR_TYPE,
            MF_MT_SUBTYPE, MF_VERSION, MFSTARTUP_LITE, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
            MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_OUTPUT_DATA_BUFFER,
            MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
        },
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
    },
    core::{GUID, HRESULT, Interface, Result},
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

pub fn can_decode_with(decoder: PCWSTR) -> bool {
    [w!("mfplat.dll"), decoder].into_iter().all(|name| {
        load(name, LOAD_LIBRARY_AS_DATAFILE)
            .map(|library| unsafe { FreeLibrary(library) })
            .is_some()
    })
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

pub struct MediaSession(&'static MediaLibrary);

impl MediaSession {
    pub fn start() -> Result<Self> {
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

    pub fn media_type(&self, major: &GUID, subtype: &GUID) -> Result<IMFMediaType> {
        let made: IMFMediaType = create(|out| unsafe { (self.0.new_type)(out) })?;
        unsafe {
            made.SetGUID(&MF_MT_MAJOR_TYPE, major)?;
            made.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        }
        Ok(made)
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

pub enum Decoded {
    Changed,
    Sample(IMFSample),
}

pub struct Transform<'a> {
    library: &'a MediaLibrary,
    pub inner: IMFTransform,
    ticks: i64,
    each: i64,
}

impl<'a> Transform<'a> {
    pub fn new(session: &'a MediaSession, class: &GUID, each: i64) -> Result<Self> {
        Ok(Self {
            library: session.0,
            inner: unsafe { CoCreateInstance(class, None, CLSCTX_INPROC_SERVER)? },
            ticks: 0,
            each,
        })
    }

    pub fn begin(&self) -> Result<()> {
        unsafe {
            self.inner
                .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            self.inner
                .ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
        }
    }

    pub fn choose_output(
        &self,
        subtype: &GUID,
        fits: impl Fn(&IMFMediaType) -> bool,
    ) -> Result<IMFMediaType> {
        let mut index = 0;
        loop {
            let output = unsafe { self.inner.GetOutputAvailableType(0, index)? };
            if unsafe { output.GetGUID(&MF_MT_SUBTYPE)? } == *subtype && fits(&output) {
                unsafe { self.inner.SetOutputType(0, &output, 0)? };
                return Ok(output);
            }
            index += 1;
        }
    }

    pub fn feed(
        &mut self,
        data: &[u8],
        mut take: impl FnMut(&Self, Decoded) -> Result<()>,
    ) -> Result<()> {
        let sample = self.packed(data)?;
        let accept = || unsafe { self.inner.ProcessInput(0, &sample, 0) };
        match accept() {
            Err(problem) if problem.code() == MF_E_NOTACCEPTING => {
                self.drain(&mut take)?;
                accept()?;
            }
            accepted => accepted?,
        }
        self.drain(&mut take)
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
            sample.SetSampleDuration(self.each)?;
        }
        self.ticks += self.each;
        Ok(sample)
    }

    fn drain(&self, take: &mut impl FnMut(&Self, Decoded) -> Result<()>) -> Result<()> {
        loop {
            match self.output() {
                Ok(sample) => take(self, Decoded::Sample(sample))?,
                Err(problem) if problem.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                    take(self, Decoded::Changed)?;
                }
                Err(problem) if problem.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                Err(problem) => return Err(problem),
            }
        }
    }

    fn output(&self) -> Result<IMFSample> {
        let needs = unsafe { self.inner.GetOutputStreamInfo(0)? };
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
        let done = unsafe { self.inner.ProcessOutput(0, &mut outputs, &mut status) };
        let [output] = outputs;
        drop(ManuallyDrop::into_inner(output.pEvents));
        let sample = ManuallyDrop::into_inner(output.pSample);
        done?;
        sample.ok_or_else(|| E_FAIL.into())
    }
}

pub fn unpacked<T>(sample: &IMFSample, read: impl FnOnce(&[u8]) -> T) -> Result<T> {
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer()?;
        let (mut bytes, mut length) = (null_mut(), 0);
        buffer.Lock(&mut bytes, None, Some(&mut length))?;
        let data = read(&*slice_from_raw_parts(bytes, length as usize));
        buffer.Unlock()?;
        Ok(data)
    }
}
