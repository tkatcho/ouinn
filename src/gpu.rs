//! The work of a stream done by the graphics card: making the picture smaller, changing its colours for video, and packing
//! it. The picture never has to pass through ordinary memory, so a game next to it keeps the processor for itself.
//! Everything here can fail on some computer. Whoever calls it then does the same work with the processor.
use eframe::egui::{Color32, ColorImage};
use std::collections::VecDeque;
use std::mem::ManuallyDrop;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{Error, GUID, Interface, PWSTR};

type Res<T> = Result<T, String>;
fn no(what: &str) -> impl Fn(Error) -> String + '_ { move |e| format!("{what}: {}", e.message()) }

/// A picture that stays on the graphics card, in the colours video uses.
pub struct Pic { tex: ID3D11Texture2D, pub w: usize, pub h: usize }
// SAFETY: the device these belong to is told to take care of several threads, in `Card::new`.
unsafe impl Send for Pic {}
unsafe impl Sync for Pic {}

fn texture(dev: &ID3D11Device, w: u32, h: u32, format: DXGI_FORMAT, read: bool) -> Res<ID3D11Texture2D> {
    let d = D3D11_TEXTURE2D_DESC {
        Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: format, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: if read { D3D11_USAGE_STAGING } else { D3D11_USAGE_DEFAULT }, BindFlags: if read { 0 } else { D3D11_BIND_RENDER_TARGET.0 as u32 },
        CPUAccessFlags: if read { D3D11_CPU_ACCESS_READ.0 as u32 } else { 0 }, MiscFlags: 0,
    };
    let mut t = None;
    unsafe { dev.CreateTexture2D(&d, None, Some(&mut t)) }.map_err(no("no room for a picture"))?;
    t.ok_or_else(|| "no picture was made".into())
}
/// Look at a texture made for reading. `f` gets its rows and how far apart they start.
fn look<T>(ctx: &ID3D11DeviceContext, t: &ID3D11Texture2D, rows: usize, f: impl FnOnce(&[u8], usize) -> T) -> Res<T> {
    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
    unsafe { ctx.Map(t, 0, D3D11_MAP_READ, 0, Some(&mut m)) }.map_err(no("a picture could not be read"))?;
    let pitch = m.RowPitch as usize;
    // SAFETY: that many rows are there until `Unmap`, and nobody writes to them meanwhile.
    let out = (!m.pData.is_null() && pitch > 0).then(|| f(unsafe { std::slice::from_raw_parts(m.pData.cast::<u8>(), pitch * rows) }, pitch));
    unsafe { ctx.Unmap(t, 0) };
    out.ok_or_else(|| "a picture was empty".into())
}

/// Turns pictures of one size and kind into another.
struct Turn { list: ID3D11VideoProcessorEnumerator, by: ID3D11VideoProcessor, from: [u32; 2], to: [u32; 2] }

pub struct Card { dev: ID3D11Device, ctx: ID3D11DeviceContext, video: ID3D11VideoDevice, vctx: ID3D11VideoContext1, main: Option<Turn>, side: Option<Turn>, pool: Vec<Arc<Pic>>, /// For the preview: where it is made, and where it is read from.
    peek: Option<(ID3D11Texture2D, ID3D11Texture2D)> }
unsafe impl Send for Card {}

impl Card {
    pub fn new(dev: &ID3D11Device, ctx: &ID3D11DeviceContext) -> Res<Self> {
        let many: ID3D11Multithread = ctx.cast().map_err(no("threads"))?;
        unsafe {
            let _ = many.SetMultithreadProtected(true);
            // A game keeps the card busy. These few small jobs would otherwise wait behind all of it.
            if let Ok(d) = dev.cast::<IDXGIDevice>() { let _ = d.SetGPUThreadPriority(4); }
        }
        Ok(Self { video: dev.cast().map_err(no("this card has no video part"))?, vctx: ctx.cast().map_err(no("this card is too old"))?, dev: dev.clone(), ctx: ctx.clone(), main: None, side: None, pool: vec![], peek: None })
    }
    fn turn(&self, from: [u32; 2], to: [u32; 2], video: bool) -> Res<Turn> {
        let r = DXGI_RATIONAL { Numerator: 60, Denominator: 1 };
        let d = D3D11_VIDEO_PROCESSOR_CONTENT_DESC { InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, InputFrameRate: r, InputWidth: from[0], InputHeight: from[1], OutputFrameRate: r, OutputWidth: to[0], OutputHeight: to[1], Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL };
        unsafe {
            let list = self.video.CreateVideoProcessorEnumerator(&d).map_err(no("the card can't resize"))?;
            let by = self.video.CreateVideoProcessor(&list, 0).map_err(no("the card can't resize"))?;
            // What a card would do to films, such as smoothing, spoils text.
            self.vctx.VideoProcessorSetStreamAutoProcessingMode(&by, 0, false);
            self.vctx.VideoProcessorSetStreamFrameFormat(&by, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
            self.vctx.VideoProcessorSetStreamColorSpace1(&by, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
            self.vctx.VideoProcessorSetOutputColorSpace1(&by, if video { DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P601 } else { DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709 });
            Ok(Turn { list, by, from, to })
        }
    }
    fn run(&self, t: &Turn, from: &ID3D11Texture2D, to: &ID3D11Texture2D) -> Res<()> {
        unsafe {
            let di = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { FourCC: 0, ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPIV { MipSlice: 0, ArraySlice: 0 } } };
            let d_o = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 } } };
            let (mut a, mut b) = (None, None);
            self.video.CreateVideoProcessorInputView(from, &t.list, &di, Some(&mut a)).map_err(no("the card can't read the screen"))?;
            self.video.CreateVideoProcessorOutputView(to, &t.list, &d_o, Some(&mut b)).map_err(no("the card can't write video"))?;
            let b = b.ok_or("no place to write")?;
            let mut s = D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: ManuallyDrop::new(a), ..Default::default() };
            let r = self.vctx.VideoProcessorBlt(&t.by, &b, 0, std::slice::from_ref(&s));
            ManuallyDrop::drop(&mut s.pInputSurface);
            r.map_err(no("the card can't convert"))
        }
    }
    fn size(t: &ID3D11Texture2D) -> [u32; 2] { let mut d = D3D11_TEXTURE2D_DESC::default(); unsafe { t.GetDesc(&mut d) }; [d.Width, d.Height] }

    /// The picture for the stream, no larger than `room`.
    pub fn take(&mut self, from: &ID3D11Texture2D, room: [usize; 2]) -> Res<Option<Arc<Pic>>> {
        let [w, h] = Self::size(from);
        let to = fitting([w as usize, h as usize], room).map(|x| x as u32);
        if to[0] < 160 || to[1] < 64 { return Err("too small for the card".into()) }
        if self.main.as_ref().is_none_or(|t| t.from != [w, h] || t.to != to) { self.main = Some(self.turn([w, h], to, true)?); self.pool.clear() }
        // One that nobody holds any more. When all are taken, the encoder is behind and this one is left out.
        let p = match self.pool.iter().find(|p| Arc::strong_count(p) == 1) {
            Some(p) => p.clone(),
            None if self.pool.len() >= 8 => return Ok(None),
            None => { let p = Arc::new(Pic { tex: texture(&self.dev, to[0], to[1], DXGI_FORMAT_NV12, false)?, w: to[0] as usize, h: to[1] as usize }); self.pool.push(p.clone()); p }
        };
        self.run(self.main.as_ref().unwrap(), from, &p.tex)?;
        unsafe { self.ctx.Flush() };
        Ok(Some(p))
    }
    /// A small copy for my own window. This waits for the card, so it is for a few times a second.
    pub fn preview(&mut self, from: &ID3D11Texture2D, room: [usize; 2]) -> Res<ColorImage> {
        let [w, h] = Self::size(from);
        let to = fitting([w as usize, h as usize], room).map(|x| x as u32);
        if self.side.as_ref().is_none_or(|t| t.from != [w, h] || t.to != to) {
            self.side = Some(self.turn([w, h], to, false)?);
            self.peek = Some((texture(&self.dev, to[0], to[1], DXGI_FORMAT_B8G8R8A8_UNORM, false)?, texture(&self.dev, to[0], to[1], DXGI_FORMAT_B8G8R8A8_UNORM, true)?));
        }
        let (at, read) = self.peek.as_ref().ok_or("no preview")?;
        let (pw, ph) = (to[0] as usize, to[1] as usize);
        self.run(self.side.as_ref().unwrap(), from, at)?;
        unsafe { self.ctx.CopyResource(read, at) }
        look(&self.ctx, read, ph, |b, pitch| {
            let mut px = Vec::with_capacity(pw * ph);
            for y in 0..ph { px.extend(b[y * pitch..][..pw * 4].chunks_exact(4).map(|c| Color32::from_rgb(c[2], c[1], c[0]))) }
            ColorImage::new([pw, ph], px)
        })
    }
}

/// The largest size in `room` with the same shape. Video needs even numbers.
pub fn fitting(size: [usize; 2], room: [usize; 2]) -> [usize; 2] {
    let by = (size[0] as f64 / room[0] as f64).max(size[1] as f64 / room[1] as f64).max(1.0);
    size.map(|x| ((x as f64 / by).round() as usize & !1).max(2))
}

impl Pic {
    /// Bring it into ordinary memory: brightness, then two colours, each a quarter as many.
    pub fn read(&self) -> Res<Vec<u8>> {
        let (w, h) = (self.w, self.h);
        unsafe {
            let dev = self.tex.GetDevice().map_err(no("no device"))?;
            let ctx = dev.GetImmediateContext().map_err(no("no device"))?;
            let t = texture(&dev, w as u32, h as u32, DXGI_FORMAT_NV12, true)?;
            ctx.CopyResource(&t, &self.tex);
            look(&ctx, &t, h * 3 / 2, |b, pitch| {
                let mut out = vec![0u8; w * h * 3 / 2];
                let (y, uv) = out.split_at_mut(w * h);
                let (u, v) = uv.split_at_mut(w * h / 4);
                for (k, l) in y.chunks_exact_mut(w).enumerate() { l.copy_from_slice(&b[k * pitch..][..w]) }
                for k in 0..h / 2 { for (x, c) in b[(h + k) * pitch..][..w].chunks_exact(2).enumerate() { u[k * w / 2 + x] = c[0]; v[k * w / 2 + x] = c[1] } }
                out
            })
        }
    }
}

/// Windows' own video parts, ready for the thread that made this. It has to outlive every `Packer` on that thread.
pub struct Media;
impl Media { pub fn start() -> Res<Self> { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); MFStartup(MF_VERSION, MFSTARTUP_LITE).map_err(no("Windows' video parts are missing"))?; } Ok(Self) } }
impl Drop for Media { fn drop(&mut self) { unsafe { let _ = MFShutdown(); CoUninitialize(); } } }

/// The part of the graphics card that packs video. It works by itself and says when it wants a picture and when one is done.
pub struct Packer { mft: ManuallyDrop<IMFTransform>, knobs: Option<ICodecAPI>, news: ManuallyDrop<IMFMediaEventGenerator>, from: ManuallyDrop<IMFActivate>, _share: IMFDXGIDeviceManager, pub w: usize, pub h: usize, rate: u32, fps: u32, /// How many pictures it asked for.
    wants: u32, /// It may still be reading these.
    held: VecDeque<Arc<Pic>>, head: Vec<u8>, stuck: Option<Instant>, born: Instant, pub name: String }

fn flag(m: &GUID, a: &IMFAttributes, v: u32) { unsafe { let _ = a.SetUINT32(m, v); } }
fn two(a: u32, b: u32) -> u64 { (a as u64) << 32 | b as u64 }

impl Packer {
    pub fn new(_: &Media, p: &Pic, fps: u32, rate: u32) -> Res<Self> {
        let mut why = "this computer's graphics card has no video encoder".to_owned();
        // A computer with two cards lists the encoders of both, and only one of them can reach the picture.
        for a in Self::list()? {
            let name = Self::name(&a);
            match Self::with(p, a, fps, rate, name.clone()) { Ok(s) => return Ok(s), Err(e) => why = format!("{name}: {e}") }
        }
        Err(why)
    }
    fn list() -> Res<Vec<IMFActivate>> {
        let kind = |g: GUID| MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: g };
        let (mut p, mut n) = (std::ptr::null_mut::<Option<IMFActivate>>(), 0u32);
        unsafe {
            MFTEnumEx(MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER, Some(&kind(MFVideoFormat_NV12)), Some(&kind(MFVideoFormat_H264)), &mut p, &mut n).map_err(no("no list of encoders"))?;
            if p.is_null() { return Ok(vec![]) }
            // Each entry is ours from here on, and so is the list itself.
            let v = (0..n as usize).filter_map(|k| (*p.add(k)).take()).collect();
            CoTaskMemFree(Some(p.cast()));
            Ok(v)
        }
    }
    fn name(a: &IMFActivate) -> String {
        let (mut p, mut n) = (PWSTR::null(), 0);
        unsafe { if a.GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut p, &mut n).is_err() { return "Graphics card".into() } let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0.cast())); s }
    }
    fn with(p: &Pic, from: IMFActivate, fps: u32, rate: u32, name: String) -> Res<Self> {
        unsafe {
            let mft: IMFTransform = from.ActivateObject().map_err(no("it doesn't start"))?;
            let dev = p.tex.GetDevice().map_err(no("no device"))?;
            let (mut token, mut share) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut share).map_err(no("no device"))?;
            let share = share.ok_or("no device")?;
            share.ResetDevice(&dev, token).map_err(no("the card won't be shared"))?;
            let a = mft.GetAttributes().map_err(no("it says nothing about itself"))?;
            flag(&MF_TRANSFORM_ASYNC_UNLOCK, &a, 1);
            flag(&MF_LOW_LATENCY, &a, 1);
            mft.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, share.as_raw() as usize).map_err(no("it belongs to another card"))?;
            let news = mft.cast().map_err(no("it works in an unknown way"))?;
            let s = Self { knobs: mft.cast().ok(), mft: ManuallyDrop::new(mft), news: ManuallyDrop::new(news), from: ManuallyDrop::new(from), _share: share, w: p.w, h: p.h, rate, fps: fps.max(1), wants: 0, held: VecDeque::new(), head: vec![], stuck: None, born: Instant::now(), name };
            s.set(&CODECAPI_AVEncCommonRateControlMode, (eAVEncCommonRateControlMode_CBR.0 as u32).into());
            s.set(&CODECAPI_AVLowLatencyMode, true.into());
            s.set(&CODECAPI_AVEncMPVDefaultBPictureCount, 0u32.into());
            // Whole pictures come when somebody asks for one. This is only for safety.
            s.set(&CODECAPI_AVEncMPVGOPSize, (s.fps * 60).into());
            s.tell_rate();
            let kind = |g: &GUID| -> windows::core::Result<IMFMediaType> {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, g)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, two(s.w as u32, s.h as u32))?;
                t.SetUINT64(&MF_MT_FRAME_RATE, two(s.fps, 1))?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, two(1, 1))?;
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                Ok(t)
            };
            let out = kind(&MFVideoFormat_H264).map_err(no("format"))?;
            flag(&MF_MT_AVG_BITRATE, &out, rate);
            // The plain profile: whoever watches can show each picture at once, with none held back.
            flag(&MF_MT_MPEG2_PROFILE, &out, eAVEncH264VProfile_Base.0 as u32);
            s.mft.SetOutputType(0, &out, 0).map_err(no("it can't do this size"))?;
            s.mft.SetInputType(0, &kind(&MFVideoFormat_NV12).map_err(no("format"))?, 0).map_err(no("it can't take these pictures"))?;
            s.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0).map_err(no("it doesn't begin"))?;
            s.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0).map_err(no("it doesn't begin"))?;
            Ok(s)
        }
    }
    /// Not every card knows every setting, and none of them is worth giving up for.
    fn set(&self, what: &GUID, v: VARIANT) { if let Some(k) = &self.knobs { unsafe { let _ = k.SetValue(what, &v); } } }
    fn tell_rate(&self) {
        self.set(&CODECAPI_AVEncCommonMeanBitRate, self.rate.into());
        // How far a busy moment may run over, in bytes: a quarter of a second.
        self.set(&CODECAPI_AVEncCommonBufferSize, (self.rate / 32).into());
    }
    pub fn rate(&mut self, r: u32) { if r.abs_diff(self.rate) * 20 >= self.rate { self.rate = r; self.tell_rate() } }

    /// Whether there was something new.
    fn hear(&mut self, out: &mut Vec<(bool, Vec<u8>)>) -> Res<bool> {
        let e = match unsafe { self.news.GetEvent(MF_EVENT_FLAG_NO_WAIT) } { Ok(e) => e, Err(e) if e.code() == MF_E_NO_EVENTS_AVAILABLE => return Ok(false), Err(e) => return Err(no("the encoder stopped")(e)) };
        let k = unsafe { e.GetType() }.map_err(no("the encoder stopped"))?;
        if k == METransformNeedInput.0 as u32 { self.wants += 1 } else if k == METransformHaveOutput.0 as u32 && let Some(p) = self.fetch()? { out.push(p) }
        Ok(true)
    }
    /// Give it one picture. Back come all that are done, usually this one.
    pub fn run(&mut self, p: &Arc<Pic>, whole: bool) -> Res<Vec<(bool, Vec<u8>)>> {
        let mut out = vec![];
        if (p.w, p.h) != (self.w, self.h) { return Err("wrong size".into()) }
        let t = Instant::now();
        while self.wants == 0 {
            if self.hear(&mut out)? { continue }
            // The card is busy with something else. Leave this one out rather than fall behind.
            if t.elapsed() > Duration::from_millis(60) { return if self.stuck.get_or_insert(t).elapsed() > Duration::from_secs(3) { Err("the encoder doesn't answer".into()) } else { Ok(out) } }
            std::thread::sleep(Duration::from_millis(1));
        }
        self.stuck = None;
        if whole { self.set(&CODECAPI_AVEncVideoForceKeyFrame, 1u32.into()) }
        unsafe {
            let e = no("a picture was refused");
            let b = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, &p.tex, 0, false).map_err(&e)?;
            if let Ok(d) = b.cast::<IMF2DBuffer>() && let Ok(n) = d.GetContiguousLength() { let _ = b.SetCurrentLength(n); }
            let s = MFCreateSample().map_err(&e)?;
            s.AddBuffer(&b).map_err(&e)?;
            s.SetSampleTime(self.born.elapsed().as_micros() as i64 * 10).map_err(&e)?;
            s.SetSampleDuration(10_000_000 / self.fps as i64).map_err(&e)?;
            self.mft.ProcessInput(0, &s, 0).map_err(&e)?;
        }
        self.wants -= 1;
        self.held.push_back(p.clone());
        while self.held.len() > 3 { self.held.pop_front(); }
        let (t, had) = (Instant::now(), out.len());
        while out.len() == had && t.elapsed() < Duration::from_millis(30) { if !self.hear(&mut out)? { std::thread::sleep(Duration::from_millis(1)) } }
        Ok(out)
    }
    fn fetch(&mut self) -> Res<Option<(bool, Vec<u8>)>> {
        unsafe {
            let e = no("nothing came out");
            let i = self.mft.GetOutputStreamInfo(0).map_err(&e)?;
            // Some bring their own place to put it, others want one.
            let own = i.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32 != 0;
            let give = if own { None } else { let s = MFCreateSample().map_err(&e)?; s.AddBuffer(&MFCreateMemoryBuffer(i.cbSize.max(2 << 20)).map_err(&e)?).map_err(&e)?; Some(s) };
            let mut b = [MFT_OUTPUT_DATA_BUFFER { pSample: ManuallyDrop::new(give), ..Default::default() }];
            let mut status = 0;
            let r = self.mft.ProcessOutput(0, &mut b, &mut status);
            let s = ManuallyDrop::take(&mut b[0].pSample);
            ManuallyDrop::drop(&mut b[0].pEvents);
            match r {
                Err(x) if x.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(None),
                Err(x) if x.code() == MF_E_TRANSFORM_STREAM_CHANGE => { let t = self.mft.GetOutputAvailableType(0, 0).map_err(&e)?; self.mft.SetOutputType(0, &t, 0).map_err(&e)?; self.head.clear(); return Ok(None) }
                Err(x) => return Err(e(x)),
                Ok(()) => {}
            }
            let Some(s) = s else { return Ok(None) };
            let buf = s.ConvertToContiguousBuffer().map_err(&e)?;
            let (mut p, mut n) = (std::ptr::null_mut(), 0u32);
            buf.Lock(&mut p, None, Some(&mut n)).map_err(&e)?;
            let mut d = if p.is_null() { vec![] } else { std::slice::from_raw_parts(p, n as usize).to_vec() };
            let _ = buf.Unlock();
            if d.is_empty() { return Ok(None) }
            let k = parts(&d);
            let whole = k.contains(&5);
            // Nobody can begin without the description of the picture. Some cards only say it once.
            if whole && !k.contains(&7) { if self.head.is_empty() { self.head = self.header() } d.splice(0..0, self.head.iter().copied()); }
            Ok(Some((whole, d)))
        }
    }
    fn header(&self) -> Vec<u8> {
        unsafe {
            let Ok(t) = self.mft.GetOutputCurrentType(0) else { return vec![] };
            let mut v = vec![0u8; t.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER).unwrap_or(0) as usize];
            if v.is_empty() || t.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut v, None).is_err() { return vec![] }
            v
        }
    }
}
impl Drop for Packer {
    fn drop(&mut self) {
        // A card has only a few of these, so it is handed back properly.
        unsafe {
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
            let _ = self.from.ShutdownObject();
            self.knobs = None;
            ManuallyDrop::drop(&mut self.news);
            ManuallyDrop::drop(&mut self.mft);
            ManuallyDrop::drop(&mut self.from);
        }
    }
}

/// What kinds of pieces a packed picture has. 5 is a whole picture, 7 its description.
fn parts(d: &[u8]) -> Vec<u8> { d.windows(4).filter(|w| w[..3] == [0, 0, 1]).map(|w| w[3] & 31).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    use openh264::formats::YUVSource;
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;

    /// Runs on whatever card this computer has, the same way a stream does, and looks at what a friend would see.
    #[test]
    fn the_graphics_card_makes_a_picture_a_friend_can_see() {
        let (mut d, mut c) = (None, None);
        // Made the way the screen capture makes it.
        let r = unsafe { D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d), None, Some(&mut c)) };
        let (Ok(()), Some(d), Some(c)) = (r, d, c) else { return println!("proof: no graphics card here, so streams use the processor") };
        let mut card = match Card::new(&d, &c) { Ok(x) => x, Err(e) => return println!("proof: streams use the processor here ({e})") };
        let (w, h) = (1920u32, 1080u32);
        let screen = texture(&d, w, h, DXGI_FORMAT_B8G8R8A8_UNORM, false).unwrap();
        // Red on the left, blue on the right.
        let draw = |k: usize| { let px: Vec<u8> = (0..(w * h) as usize).flat_map(|p| if p % (w as usize) < 960 { [20, 30, 200 + (k % 9) as u8, 255] } else { [220, 40, 10, 255] }).collect(); unsafe { c.UpdateSubresource(&screen, 0, None, px.as_ptr().cast(), w * 4, 0) } };
        draw(0);
        let p = match card.take(&screen, [1280, 720]) { Ok(Some(p)) => p, Ok(None) => panic!("no room"), Err(e) => return println!("proof: streams use the processor here ({e})") };
        assert_eq!((p.w, p.h), (1280, 720));
        let y = p.read().unwrap();
        assert_eq!(y.len(), 1280 * 720 * 3 / 2);
        let small = card.preview(&screen, [640, 360]).unwrap();
        let (l, r) = (small[(100, 100)], small[(500, 100)]);
        assert!(l.r() > 180 && l.b() < 60 && r.b() > 180 && r.r() < 60, "{l:?} {r:?}");
        let media = Media::start().unwrap();
        let mut pack = match Packer::new(&media, &p, 60, 4_000_000) { Ok(x) => x, Err(e) => return println!("proof: the card resizes, but the processor packs streams here ({e})") };
        let (mut dec, mut seen, mut spent, mut key) = (openh264::decoder::Decoder::new().unwrap(), 0, Duration::ZERO, false);
        for k in 0..60 {
            draw(k);
            let t = Instant::now();
            let Some(p) = card.take(&screen, [1280, 720]).unwrap() else { continue };
            let out = pack.run(&p, k == 0 || k == 30).unwrap();
            spent += t.elapsed();
            for (whole, d) in out {
                key |= whole;
                if let Ok(Some(i)) = dec.decode(&d) {
                    seen += 1;
                    let (dw, _) = i.dimensions();
                    let mut px = vec![0u8; 1280 * 720 * 4];
                    i.write_rgba8(&mut px);
                    let at = |x: usize, y: usize| { let o = (y * dw + x) * 4; [px[o], px[o + 1], px[o + 2]] };
                    let (l, r) = (at(300, 300), at(1000, 300));
                    assert!(l[0] > 160 && l[2] < 80 && r[2] > 160 && r[0] < 80, "{l:?} {r:?}");
                }
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        println!("proof: {} packs streams here, {:.1} ms a picture, {seen} of 60 seen", pack.name, spent.as_secs_f64() * 1000.0 / 60.0);
        assert!(key && seen > 40, "{seen} seen");
    }
    #[test]
    fn sizes_keep_their_shape() {
        assert_eq!(fitting([2560, 1440], [1280, 720]), [1280, 720]);
        assert_eq!(fitting([3440, 1440], [1920, 1080]), [1920, 804]);
        assert_eq!(fitting([801, 601], [usize::MAX; 2]), [800, 600]);
        assert_eq!(parts(&[0, 0, 0, 1, 0x67, 1, 0, 0, 1, 0x65, 9]), [7, 5]);
    }
}
