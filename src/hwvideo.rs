//! H.264 decoded by the graphics card, through Windows' own decoder (Media Foundation's
//! H.264 transform on a Direct3D 11 device). Which card is Windows' per-app choice, as for
//! the window. Anything that fails here leaves the video to the software decoder.

use std::mem::ManuallyDrop;

use anyhow::{Context, Result, bail};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1};
use windows::Win32::Graphics::Direct3D10::ID3D10Multithread;
use windows::Win32::Graphics::Direct3D11::{D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::core::Interface;

/// COM for this thread, let go of after everything made with it.
struct Com;

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: pairs with the successful CoInitializeEx that made this.
        unsafe { CoUninitialize() }
    }
}

/// A decoded picture: NV12 (a plane of light, then one of colour pairs), `stride` bytes a row.
pub struct Picture<'a> {
    pub y: &'a [u8],
    pub uv: &'a [u8],
    pub stride: usize,
    pub width: usize,
    pub height: usize,
}

/// Takes each picture as it comes out: when it shows, and its pixels if it was wanted.
pub type Take<'a> = dyn FnMut(f64, Option<Picture>) + 'a;

/// Fields drop in this order: the transform before the device it draws on, COM last.
pub struct Decoder {
    transform: IMFTransform,
    _manager: IMFDXGIDeviceManager,
    _device: ID3D11Device,
    _com: Com,
    /// The picture as the decoder stores it, and the part of it to show.
    coded: (usize, usize),
    shown: (usize, usize),
    copy: Vec<u8>,
}

/// Sample times are in 100 ns.
const SECOND: f64 = 10_000_000.0;

fn video_type(subtype: &windows::core::GUID, width: u32, height: u32) -> Result<IMFMediaType> {
    // SAFETY: plain calls on a type just made.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, (u64::from(width) << 32) | u64::from(height))?;
        Ok(t)
    }
}

impl Decoder {
    pub fn new(width: u32, height: u32) -> Result<Self> {
        // SAFETY: COM and Media Foundation are started before anything is made with them,
        // and every pointer handed in lives past its call.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().context("COM")?;
            let com = Com;
            MFStartup(MF_VERSION, MFSTARTUP_LITE).context("Media Foundation")?;
            let mut device = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
            .context("a Direct3D device for video")?;
            let device: ID3D11Device = device.context("no device")?;
            // The decoder works it from its own threads.
            let _ = device.cast::<ID3D10Multithread>()?.SetMultithreadProtected(true);
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager: IMFDXGIDeviceManager = manager.context("no device manager")?;
            manager.ResetDevice(&device, token)?;
            let transform: IMFTransform = CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER).context("Windows' H.264 decoder")?;
            if transform.GetAttributes()?.GetUINT32(&MF_SA_D3D11_AWARE).unwrap_or(0) == 0 {
                bail!("the decoder can't use Direct3D 11");
            }
            transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize).context("handing the decoder the device")?;
            transform.SetInputType(0, &video_type(&MFVideoFormat_H264, width, height)?, 0).context("H.264 in")?;
            let mut this = Self { transform, _manager: manager, _device: device, _com: com, coded: (0, 0), shown: (0, 0), copy: Vec::new() };
            this.choose_output()?;
            // Without a picture buffer of the decoder's own, it isn't decoding on the card.
            let flags = this.transform.GetOutputStreamInfo(0)?.dwFlags;
            if flags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 == 0 {
                bail!("the card doesn't decode this");
            }
            this.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            this.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(this)
        }
    }

    /// NV12 out, and the size it comes at.
    fn choose_output(&mut self) -> Result<()> {
        // SAFETY: types the transform offers, and a blob read into a buffer of its size.
        unsafe {
            for i in 0.. {
                let t = self.transform.GetOutputAvailableType(0, i).context("no NV12 out")?;
                if t.GetGUID(&MF_MT_SUBTYPE)? != MFVideoFormat_NV12 {
                    continue;
                }
                self.transform.SetOutputType(0, &t, 0)?;
                let size = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
                self.coded = ((size >> 32) as usize, size as u32 as usize);
                // An MFVideoArea: two offsets, then the width and height shown.
                let mut area = [0u8; 16];
                self.shown = match t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut area, None) {
                    Ok(()) => {
                        let n = |at: usize| i32::from_le_bytes([area[at], area[at + 1], area[at + 2], area[at + 3]]).max(0) as usize;
                        (n(8).min(self.coded.0), n(12).min(self.coded.1))
                    }
                    Err(_) => self.coded,
                };
                return Ok(());
            }
        }
        unreachable!("the loop ends by returning")
    }

    /// Forget what's inside, to go on from somewhere else.
    pub fn reset(&mut self) -> Result<()> {
        // SAFETY: a message with no parameter.
        unsafe { self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0)? };
        Ok(())
    }

    /// Take in one access unit (start codes between its NAL units) and hand `take` the
    /// pictures that are ready, in the order they show. Those from before `from` aren't
    /// brought back from the card.
    pub fn decode(&mut self, data: &[u8], pts: f64, from: f64, take: &mut Take) -> Result<()> {
        // SAFETY: the buffer is locked while written, for no more than its size.
        unsafe {
            let buffer = MFCreateMemoryBuffer(data.len() as u32)?;
            let mut at = std::ptr::null_mut();
            buffer.Lock(&mut at, None, None)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), at, data.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(data.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime((pts * SECOND) as i64)?;
            // Full: take pictures out first.
            for _ in 0..4 {
                match self.transform.ProcessInput(0, &sample, 0) {
                    Ok(()) => return self.drain(from, take),
                    Err(e) if e.code() == MF_E_NOTACCEPTING => self.drain(from, take)?,
                    Err(e) => return Err(e.into()),
                }
            }
        }
        bail!("the decoder stopped taking video")
    }

    fn drain(&mut self, from: f64, take: &mut Take) -> Result<()> {
        // More than a decoder ever holds: a guard against asking for ever.
        for _ in 0..64 {
            let mut buffers = [MFT_OUTPUT_DATA_BUFFER::default()];
            let mut status = 0;
            // SAFETY: the transform provides the sample; it and any events are taken out of
            // the struct, so each is released once.
            let (result, sample) = unsafe {
                let result = self.transform.ProcessOutput(0, &mut buffers, &mut status);
                let sample = ManuallyDrop::take(&mut buffers[0].pSample);
                drop(ManuallyDrop::take(&mut buffers[0].pEvents));
                (result, sample)
            };
            match result {
                Ok(()) => {
                    let sample = sample.context("no picture")?;
                    // SAFETY: a plain read of the sample's time.
                    let pts = unsafe { sample.GetSampleTime()? } as f64 / SECOND;
                    // Done with the sample before the next is asked for.
                    if pts < from {
                        take(pts, None);
                    } else {
                        take(pts, Some(self.picture(&sample)?));
                    }
                }
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => self.choose_output()?,
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }

    /// The pixels of `sample`, brought back from the card.
    fn picture(&mut self, sample: &IMFSample) -> Result<Picture<'_>> {
        let (cw, ch) = self.coded;
        // SAFETY: ContiguousCopyTo writes no more than the slice holds.
        unsafe {
            let buffer: IMF2DBuffer = sample.GetBufferByIndex(0)?.cast()?;
            let len = buffer.GetContiguousLength()? as usize;
            if len < cw * ch * 3 / 2 {
                bail!("a short picture ({len} bytes for {cw}x{ch})");
            }
            self.copy.resize(len, 0);
            buffer.ContiguousCopyTo(&mut self.copy)?;
        }
        let (y, uv) = self.copy.split_at(cw * ch);
        Ok(Picture { y, uv, stride: cw, width: self.shown.0, height: self.shown.1 })
    }
}
