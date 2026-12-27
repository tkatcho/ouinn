//! Real pictures: screens, windows and cameras, and the sound that goes with a share.
//! Each one works on a thread of its own and wakes the window up when there is something new to draw.
use crate::audio::hold;
use eframe::egui::{Color32, ColorImage, Context};
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What { Screen, Window, Camera }

/// Something that can be looked at.
#[derive(Clone, PartialEq, Debug)]
pub struct Source { pub what: What, /// How the system knows it.
    pub key: String, pub name: String, /// The program a window belongs to.
    pub app: String, pub pid: u32, pub size: [usize; 2] }

/// The most a picture may be: how tall, for a wide screen, and how many a second.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Quality { pub tall: usize, pub fps: u32 }
pub const TALL: [usize; 4] = [720, 1080, 1440, 0];
pub const FPS: [u32; 4] = [15, 30, 60, 120];
impl Quality {
    pub fn pick(tall: usize, fps: usize) -> Self { Self { tall: TALL[tall.min(3)], fps: FPS[fps.min(3)] } }
    fn room(self) -> [usize; 2] { if self.tall == 0 { [usize::MAX; 2] } else { [self.tall * 16 / 9, self.tall] } }
}

#[derive(Default)]
struct Inner { latest: Mutex<Option<Arc<ColorImage>>>, slot: Arc<crate::video::Slot>, stop: AtomicBool, over: AtomicBool, err: Mutex<Option<String>>, size: Mutex<[usize; 2]>, /// When my own window last showed it, how often it wants a new one, and when it last got one.
    seen: Mutex<Option<(Instant, Duration)>>, shown: Mutex<Option<Instant>>, /// When a picture last went anywhere.
    #[cfg_attr(not(windows), allow(dead_code))]
    gave: Mutex<Option<Instant>> }

impl Inner {
    fn put(&self, ctx: &Context, img: ColorImage) {
        self.size(img.resolution());
        let img = Arc::new(img);
        self.slot.put(crate::video::Shot::Here(img.clone()));
        if self.preview_due() { self.preview(ctx, img) }
    }
    fn size(&self, s: [usize; 2]) {
        *hold(&self.size) = s;
        let now = Instant::now();
        *hold(&self.gave) = Some(now);
    }
    /// Whether my own window shows this at the moment.
    fn looked(&self) -> bool { hold(&self.seen).is_some_and(|s| s.0.elapsed() < Duration::from_millis(1500)) }
    /// My own window gets a few pictures a second at most. Each one makes it draw itself again, which costs a game more than
    /// the stream does.
    fn preview_due(&self) -> bool { self.looked() && hold(&self.shown).is_none_or(|t| t.elapsed() + Duration::from_millis(4) >= hold(&self.seen).map_or(Duration::ZERO, |s| s.1)) }
    fn preview(&self, ctx: &Context, img: Arc<ColorImage>) {
        *hold(&self.shown) = Some(Instant::now());
        *hold(&self.gave) = Some(Instant::now());
        *hold(&self.latest) = Some(img);
        ctx.request_repaint();
    }
    fn fail(&self, ctx: &Context, why: String) { *hold(&self.err) = Some(why); self.over.store(true, Relaxed); ctx.request_repaint() }
    fn stopped(&self) -> bool { self.stop.load(Relaxed) }
}

/// Moving pictures from one source. They stop when this is dropped.
pub struct Feed { me: Arc<Inner>, pub from: Source, pub quality: Quality, pub cursor: bool }
impl Drop for Feed { fn drop(&mut self) { self.me.stop.store(true, Relaxed) } }

impl Feed {
    pub fn open(ctx: &Context, from: &Source, quality: Quality, cursor: bool) -> Self {
        let me = Arc::new(Inner::default());
        let (m, c, f) = (me.clone(), ctx.clone(), from.clone());
        std::thread::spawn(move || {
            let r = if f.what == What::Camera { sys::camera(&c, &f, quality, &m) } else { sys::screen(&c, &f, quality, cursor, &m) };
            match r { Err(e) if !m.stopped() => m.fail(&c, e), _ => { m.over.store(true, Relaxed); c.request_repaint() } }
        });
        Self { me, from: from.clone(), quality, cursor }
    }
    /// The newest picture, if there is one that was not drawn yet.
    /// Where whoever sends the pictures finds them.
    pub fn slot(&self) -> Arc<crate::video::Slot> { self.me.slot.clone() }
    pub fn fresh(&self) -> Option<Arc<ColorImage>> { hold(&self.me.latest).take() }
    /// It is on screen here, and a new picture is welcome this often.
    pub fn looked(&self, every: Duration) { *hold(&self.me.seen) = Some((Instant::now(), every)) }
    pub fn error(&self) -> Option<String> { hold(&self.me.err).clone() }
    /// The window was closed, or the camera unplugged.
    pub fn over(&self) -> bool { self.me.over.load(Relaxed) }
    pub fn size(&self) -> [usize; 2] { *hold(&self.me.size) }
}

/// Four bytes to a pixel, rows `pitch` bytes apart, made to fit into `room` without ever being stretched.
fn fit(src: &[u8], pitch: usize, w: usize, h: usize, blue_first: bool, room: [usize; 2]) -> ColorImage {
    let by = (w as f32 / room[0] as f32).max(h as f32 / room[1] as f32).max(1.0);
    let (ow, oh) = (((w as f32 / by).round() as usize).clamp(1, w), ((h as f32 / by).round() as usize).clamp(1, h));
    let mut px = vec![Color32::BLACK; ow * oh];
    let (r, b) = if blue_first { (2, 0) } else { (0, 2) };
    if (ow, oh) == (w, h) {
        crate::video::light(|| px.par_chunks_mut(ow).enumerate().for_each(|(y, row)| {
            let line = &src[y * pitch..][..w * 4];
            for (o, s) in row.iter_mut().zip(line.chunks_exact(4)) { *o = Color32::from_rgb(s[r], s[1], s[b]) }
        }));
    } else {
        // Enough samples in each direction that thin lines and small text do not drop out.
        let n = by.ceil() as usize;
        let at = |k: usize, j: usize, len: usize| (((k as f32 + (j as f32 + 0.5) / n as f32) * by) as usize).min(len - 1);
        let xs: Vec<usize> = (0..ow).flat_map(|x| (0..n).map(move |j| at(x, j, w) * 4)).collect();
        let div = (n * n) as u32;
        crate::video::light(|| px.par_chunks_mut(ow).enumerate().for_each(|(y, row)| {
            let mut sum = vec![[0u32; 3]; ow];
            for j in 0..n {
                let line = &src[at(y, j, h) * pitch..][..w * 4];
                for (s, xs) in sum.iter_mut().zip(xs.chunks_exact(n)) { for &x in xs { let q = &line[x..x + 4]; s[0] += q[r] as u32; s[1] += q[1] as u32; s[2] += q[b] as u32 } }
            }
            for (o, s) in row.iter_mut().zip(&sum) { *o = Color32::from_rgb((s[0] / div) as u8, (s[1] / div) as u8, (s[2] / div) as u8) }
        }));
    }
    ColorImage::new([ow, oh], px)
}

/// How big the little previews are.
const THUMB: [usize; 2] = [560, 315];

/// Keeps a list of what there is to share, looked up away from the window's own thread.
#[derive(Default)]
pub struct Finder { list: Arc<Mutex<Vec<(Source, Option<ColorImage>)>>>, cams: Arc<Mutex<Option<Vec<Source>>>>, busy: Arc<AtomicBool>, turn: Arc<AtomicU32> }
impl Finder {
    pub fn look(&self, ctx: &Context) {
        if self.busy.swap(true, Relaxed) { return }
        let (list, busy, turn, ctx) = (self.list.clone(), self.busy.clone(), self.turn.clone(), ctx.clone());
        std::thread::spawn(move || {
            let v = sys::sources();
            *hold(&list) = v;
            turn.fetch_add(1, Relaxed);
            busy.store(false, Relaxed);
            ctx.request_repaint();
        });
    }
    /// Goes up each time the list was looked up again.
    pub fn turn(&self) -> u32 { self.turn.load(Relaxed) }
    pub fn take(&self) -> Vec<(Source, Option<ColorImage>)> { std::mem::take(&mut *hold(&self.list)) }
    pub fn look_cams(&self, ctx: &Context) {
        let (cams, ctx) = (self.cams.clone(), ctx.clone());
        std::thread::spawn(move || { let v = sys::cameras(); *hold(&cams) = Some(v); ctx.request_repaint() });
    }
    /// `None` until the first look is done.
    pub fn cams(&self) -> Option<Vec<Source>> { hold(&self.cams).clone() }
}

/// Which sound goes with a share.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Sound { #[default] Off, /// Everything this computer plays, except this app, so nobody hears themselves.
    All, /// One program, by its process and name.
    App(u32, String), /// A microphone or line in, by name.
    Device(String) }
impl Sound {
    pub fn name(&self) -> String { match self { Sound::Off => "No sound".into(), Sound::All => "Everything on this computer".into(), Sound::App(_, n) => format!("Only {n}"), Sound::Device(n) => n.clone() } }
}

/// Sound on its way into a share. It stops when this is dropped.
pub struct Tap { me: Arc<TapInner>, pub from: Sound }
#[derive(Default)]
struct TapInner { line: Mutex<Option<Arc<porchlight_core::voice::Voices>>>, stop: AtomicBool, level: Mutex<f32>, err: Mutex<Option<String>> }
impl TapInner {
    /// On to a friend: left and right taking turns, at 48 kHz.
    fn send(&self, pcm: &[f32]) { if let Some(v) = &*hold(&self.line) { v.play(pcm) } }
    /// Loudness of the last few milliseconds, the way ears hear it.
    fn heard(&self, sum: f32, n: usize) {
        let now = ((10.0 * (sum / n.max(1) as f32).max(1e-9).log10() + 60.0) / 55.0).clamp(0.0, 1.0);
        let mut l = hold(&self.level);
        *l = if now > *l { now } else { *l * 0.85 + now * 0.15 };
    }
}
impl Drop for Tap { fn drop(&mut self) { self.me.stop.store(true, Relaxed) } }
impl Tap {
    pub fn open(from: &Sound) -> Self {
        let me = Arc::new(TapInner::default());
        let (m, f) = (me.clone(), from.clone());
        if f != Sound::Off { std::thread::spawn(move || {
            let r = match &f { Sound::Device(n) => device(n, &m), Sound::All => sys::sound(None, &m), Sound::App(pid, _) => sys::sound(Some(*pid), &m), Sound::Off => Ok(()) };
            if let Err(e) = r { *hold(&m.err) = Some(e) }
        }); }
        Self { me, from: from.clone() }
    }
    /// Who gets to hear it.
    pub fn line(&self, v: Option<Arc<porchlight_core::voice::Voices>>) { *hold(&self.me.line) = v }
    pub fn level(&self) -> f32 { *hold(&self.me.level) }
    pub fn error(&self) -> Option<String> { hold(&self.me.err).clone() }
}

fn device(name: &str, me: &Arc<TapInner>) -> Result<(), String> {
    let m = me.clone();
    let s = crate::audio::raw_input(name, move |b, two| { m.heard(b.iter().map(|x| x * x).sum(), b.len()); m.send(two) }).map_err(|e| format!("Couldn't use {name}: {e}"))?;
    while !me.stop.load(Relaxed) { std::thread::sleep(Duration::from_millis(60)) }
    drop(s);
    Ok(())
}

#[cfg(windows)]
mod sys {
    use super::*;
    use std::ffi::c_void;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize};
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsHungAppWindow, IsIconic, PW_RENDERFULLCONTENT};
    use windows::core::{GUID, Interface, PWSTR};
    use windows_capture::capture::{Context as Begin, GraphicsCaptureApiHandler};
    use windows_capture::frame::Frame;
    use windows_capture::graphics_capture_api::InternalCaptureControl;
    use windows_capture::monitor::Monitor;
    use windows_capture::settings::*;
    use windows_capture::window::Window;

    struct Grab { me: Arc<Inner>, ctx: Context, quality: Quality, due: Option<Instant>, card: Option<crate::gpu::Card> }
    impl GraphicsCaptureApiHandler for Grab {
        type Flags = (Arc<Inner>, Context, Quality);
        type Error = String;
        fn new(b: Begin<Self::Flags>) -> Result<Self, String> { let (me, ctx, quality) = b.flags; Ok(Self { me, ctx, quality, due: None, card: None }) }
        fn on_frame_arrived(&mut self, f: &mut Frame, ctl: InternalCaptureControl) -> Result<(), String> {
            if self.me.stopped() { ctl.stop(); return Ok(()) }
            let (want, peek) = (self.me.slot.wanted(), self.me.preview_due());
            if !want && !peek { return Ok(()) }
            // Screens change more often than was asked for. Being a little early is fine, or 60 would turn into 30.
            let (now, gap) = (Instant::now(), Duration::from_secs(1) / self.quality.fps);
            if self.due.is_some_and(|d| now + gap / 4 < d) { return Ok(()) }
            self.due = Some(self.due.map_or(now, |d| (d + gap).max(now)));
            if hold(&self.me.slot.no_card).is_none() || self.card.is_some() {
                match self.with_card(f, want, peek) { Ok(()) => return Ok(()), Err(e) => { self.card = None; self.me.slot.card_failed(e) } }
            }
            let mut b = f.buffer().map_err(|e| e.to_string())?;
            let (w, h, pitch) = (b.width() as usize, b.height() as usize, b.row_pitch() as usize);
            let raw = b.as_raw_buffer();
            if w == 0 || h == 0 || raw.len() < pitch * (h - 1) + w * 4 { return Ok(()) }
            self.me.put(&self.ctx, fit(raw, pitch, w, h, true, self.quality.room()));
            Ok(())
        }
        fn on_closed(&mut self) -> Result<(), String> {  self.me.over.store(true, Relaxed); self.ctx.request_repaint(); Ok(()) }
    }

    impl Grab {
        /// The picture never leaves the graphics card, except for the small one that my own window shows.
        fn with_card(&mut self, f: &Frame, want: bool, peek: bool) -> Result<(), String> {
            if self.card.is_none() { self.card = Some(crate::gpu::Card::new(f.device(), f.device_context())?) }
            let c = self.card.as_mut().unwrap();
            let less = self.me.slot.less.load(Relaxed).max(1);
            let mut room = self.quality.room();
            // The most that cards pack is 4096 across.
            room = [room[0].min(3840), room[1].min(2160)];
            let full = crate::gpu::fitting([f.width() as usize, f.height() as usize], room);
            if want && let Some(p) = c.take(f.as_raw_texture(), [full[0] / less, full[1] / less])? { self.me.size([p.w, p.h]); self.me.slot.put(crate::video::Shot::Card(p)) }
            if peek { if !want { *hold(&self.me.size) = full } let i = c.preview(f.as_raw_texture(), [1280, 720])?; self.me.preview(&self.ctx, Arc::new(i)) }
            Ok(())
        }
    }

    /// Keeps going until it is stopped. A still screen says nothing, so someone who starts looking would see nothing: then
    /// it is begun again, because the first thing that brings is a picture.
    fn begin<T: TryInto<GraphicsCaptureItemType> + Clone + Send + 'static>(item: T, ctx: &Context, q: Quality, cursor: bool, me: &Arc<Inner>) -> Result<(), String> {
        while !me.stopped() && !me.over.load(Relaxed) { once(item.clone(), ctx, q, cursor, me)? }
        Ok(())
    }
    fn once<T: TryInto<GraphicsCaptureItemType> + Clone + Send + 'static>(item: T, ctx: &Context, q: Quality, cursor: bool, me: &Arc<Inner>) -> Result<(), String> {
        let mut why = String::new();
        // Older versions of Windows cannot leave out the yellow frame, or hide the pointer. Ask for less each time.
        for go in 0..3 {
            let border = if go == 0 { DrawBorderSettings::WithoutBorder } else { DrawBorderSettings::Default };
            let pointer = match (go, cursor) { (2, _) => CursorCaptureSettings::Default, (_, true) => CursorCaptureSettings::WithCursor, _ => CursorCaptureSettings::WithoutCursor };
            let s = Settings::new(item.clone(), pointer, border, SecondaryWindowSettings::Default, MinimumUpdateIntervalSettings::Default, DirtyRegionSettings::Default, ColorFormat::Bgra8, (me.clone(), ctx.clone(), q));
            match Grab::start_free_threaded(s) {
                Ok(c) => {
                    // A still window sends no pictures, so stopping cannot wait for one.
                    let now = || (me.slot.wanted(), me.looked());
                    let (mut had, mut rose) = (now(), None::<Instant>);
                    while !me.stopped() && !me.over.load(Relaxed) && !c.is_finished() {
                        std::thread::sleep(Duration::from_millis(40));
                        let is = now();
                        if is.0 && !had.0 || is.1 && !had.1 { rose = Some(Instant::now()) }
                        if let Some(r) = rose && r.elapsed() > Duration::from_millis(150) { if (is.0 || is.1) && hold(&me.gave).is_none_or(|g| g < r) { break } rose = None }
                        had = is;
                    }
                    return c.stop().map_err(|e| format!("The picture stopped: {e}"));
                }
                Err(e) => why = e.to_string(),
            }
        }
        Err(format!("Windows wouldn't share this: {why}"))
    }

    fn handle(s: &str) -> *mut c_void { s.parse::<usize>().unwrap_or(0) as *mut c_void }

    pub fn screen(ctx: &Context, f: &Source, q: Quality, cursor: bool, me: &Arc<Inner>) -> Result<(), String> {
        if f.what == What::Screen { begin(Monitor::from_raw_hmonitor(handle(&f.key)), ctx, q, cursor, me) } else { begin(Window::from_raw_hwnd(handle(&f.key)), ctx, q, cursor, me) }
    }

    /// Draw something into a bitmap and make it small.
    fn sketch(w: i32, h: i32, draw: impl FnOnce(HDC, HDC) -> bool) -> Option<ColorImage> {
        if w <= 0 || h <= 0 || w > 16000 || h > 16000 { return None }
        unsafe {
            let all = GetDC(None);
            let dc = CreateCompatibleDC(Some(all));
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let mut out = None;
            if let Ok(bmp) = CreateDIBSection(Some(all), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                let old = SelectObject(dc, bmp.into());
                if draw(dc, all) && !bits.is_null() {
                    let _ = GdiFlush();
                    let raw = std::slice::from_raw_parts(bits as *const u8, w as usize * h as usize * 4);
                    // Some windows draw nothing when asked this way. A black box helps nobody.
                    if raw.chunks_exact(4).step_by(97).any(|p| p[0] > 8 || p[1] > 8 || p[2] > 8) { out = Some(fit(raw, w as usize * 4, w as usize, h as usize, true, THUMB)) }
                }
                SelectObject(dc, old);
                let _ = DeleteObject(bmp.into());
            }
            let _ = DeleteDC(dc);
            ReleaseDC(None, all);
            out
        }
    }

    pub fn sources() -> Vec<(Source, Option<ColorImage>)> {
        let mut v = vec![];
        for (k, m) in Monitor::enumerate().unwrap_or_default().into_iter().enumerate() {
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !unsafe { GetMonitorInfoW(HMONITOR(m.as_raw_hmonitor()), &mut i) }.as_bool() { continue }
            let r = i.rcMonitor;
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let img = sketch(w, h, |dc, all| unsafe { BitBlt(dc, 0, 0, w, h, Some(all), r.left, r.top, SRCCOPY).is_ok() });
            v.push((Source { what: What::Screen, key: (m.as_raw_hmonitor() as usize).to_string(), name: format!("Screen {}", k + 1), app: m.name().unwrap_or_default(), pid: 0, size: [w.max(0) as usize, h.max(0) as usize] }, img));
        }
        let me = std::process::id();
        for x in Window::enumerate().unwrap_or_default() {
            let (Ok(name), Ok(pid)) = (x.title(), x.process_id()) else { continue };
            if name.trim().is_empty() || pid == me { continue }
            let at = HWND(x.as_raw_hwnd());
            // Apps that sleep in the background, and other desktops, count as open but show nothing.
            let mut hidden = 0u32;
            let _ = unsafe { DwmGetWindowAttribute(at, DWMWA_CLOAKED, &mut hidden as *mut u32 as *mut c_void, 4) };
            if hidden != 0 { continue }
            let app = x.process_name().unwrap_or_default();
            let app = app.strip_suffix(".exe").or(app.strip_suffix(".EXE")).unwrap_or(&app).to_owned();
            if app.eq_ignore_ascii_case("explorer") && name == "Program Manager" || app.eq_ignore_ascii_case("TextInputHost") { continue }
            let mut r = RECT::default();
            let _ = unsafe { GetWindowRect(at, &mut r) };
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let away = unsafe { IsIconic(at).as_bool() || IsHungAppWindow(at).as_bool() };
            let img = if away { None } else { sketch(w, h, |dc, _| unsafe { PrintWindow(at, dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool() }) };
            v.push((Source { what: What::Window, key: (x.as_raw_hwnd() as usize).to_string(), name, app, pid, size: if away { [0, 0] } else { [w.max(0) as usize, h.max(0) as usize] } }, img));
        }
        v
    }

    /// Media Foundation has to be started and stopped on whichever thread uses it.
    struct Media;
    impl Media { fn on() -> Result<Self, String> { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); MFStartup(MF_VERSION, MFSTARTUP_LITE).map_err(|e| { CoUninitialize(); format!("Windows has no camera support: {e}") })? } Ok(Self) } }
    impl Drop for Media { fn drop(&mut self) { unsafe { let _ = MFShutdown(); CoUninitialize() } } }

    fn text(a: &IMFActivate, key: &GUID) -> String {
        let (mut s, mut n) = (PWSTR::null(), 0u32);
        unsafe {
            if a.GetAllocatedString(key, &mut s, &mut n).is_err() || s.is_null() { return String::new() }
            let out = s.to_string().unwrap_or_default();
            CoTaskMemFree(Some(s.0 as *const c_void));
            out
        }
    }

    fn devices() -> Vec<IMFActivate> {
        unsafe {
            let mut a = None;
            if MFCreateAttributes(&mut a, 1).is_err() { return vec![] }
            let Some(a) = a else { return vec![] };
            if a.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID).is_err() { return vec![] }
            let (mut list, mut n) = (std::ptr::null_mut::<Option<IMFActivate>>(), 0u32);
            if MFEnumDeviceSources(&a, &mut list, &mut n).is_err() || list.is_null() { return vec![] }
            let v = (0..n as usize).filter_map(|k| (*list.add(k)).take()).collect();
            CoTaskMemFree(Some(list as *const c_void));
            v
        }
    }

    pub fn cameras() -> Vec<Source> {
        let Ok(_on) = Media::on() else { return vec![] };
        devices().iter().map(|a| Source { what: What::Camera, key: text(a, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK), name: text(a, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME), app: String::new(), pid: 0, size: [0, 0] }).collect()
    }

    fn why(e: windows::core::Error) -> String {
        match e.code().0 as u32 {
            0x80070005 => "Windows is blocking the camera. Check Settings, Privacy and security, Camera".into(),
            0xC00D3EA3 | 0xC00D3704 | 0x80070020 | 0xC00D3E85 => "Another app is using your camera".into(),
            0xC00D3EA2 | 0x8007001F => "Your camera was unplugged".into(),
            _ => format!("Couldn't use your camera: {}", e.message()),
        }
    }

    pub fn camera(ctx: &Context, f: &Source, q: Quality, me: &Arc<Inner>) -> Result<(), String> {
        let _on = Media::on()?;
        let all = devices();
        let dev = all.iter().find(|a| text(a, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK) == f.key).or(all.first()).ok_or("No camera found")?;
        let src: IMFMediaSource = unsafe { dev.ActivateObject() }.map_err(why)?;
        let r = roll(ctx, &src, q, me).map_err(why);
        // The light on the camera goes out here.
        unsafe { let _ = src.Shutdown(); let _ = dev.ShutdownObject(); }
        r
    }

    fn roll(ctx: &Context, src: &IMFMediaSource, q: Quality, me: &Arc<Inner>) -> windows::core::Result<()> {
        const ONE: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 1)?;
            // Let Windows unpack whatever format the camera speaks.
            if let Some(a) = &a { a.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)? }
            let rd = MFCreateSourceReaderFromMediaSource(src, a.as_ref())?;
            let halves = |x: u64| ((x >> 32) as u32, x as u32);
            // The closest there is to what was asked for: size first, then speed.
            let mut best: Option<(i64, IMFMediaType)> = None;
            for k in 0.. {
                let Ok(t) = rd.GetNativeMediaType(ONE, k) else { break };
                let ((w, h), (n, d)) = (halves(t.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0)), halves(t.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0)));
                if w == 0 || h == 0 { continue }
                let (fps, tall) = (n as f64 / d.max(1) as f64, q.tall as i64);
                let score = (h as i64 - tall).abs() * if h as i64 > tall { 3 } else { 2 } + ((q.fps as f64 - fps).max(0.0) * 40.0) as i64 + ((fps - q.fps as f64).max(0.0) * 4.0) as i64 + if w * 3 == h * 4 { 60 } else { 0 };
                if best.as_ref().is_none_or(|b| score < b.0) { best = Some((score, t)) }
            }
            if let Some((_, t)) = &best { let _ = rd.SetCurrentMediaType(ONE, None, t); }
            let want = MFCreateMediaType()?;
            want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            want.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            rd.SetCurrentMediaType(ONE, None, &want)?;
            let size = || rd.GetCurrentMediaType(ONE).and_then(|t| t.GetUINT64(&MF_MT_FRAME_SIZE)).map(halves);
            let (mut w, mut h) = size()?;
            while !me.stopped() {
                let (mut flags, mut s) = (0u32, None);
                rd.ReadSample(ONE, 0, None, Some(&mut flags), None, Some(&mut s))?;
                if flags & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0) as u32 != 0 { return Err(MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED.into()) }
                if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 { (w, h) = size()? }
                let Some(s) = s else { continue };
                let buf = s.ConvertToContiguousBuffer()?;
                let (wu, hu, row) = (w as usize, h as usize, w as usize * 4);
                let mut tidy = vec![0u8; row * hu];
                if let Ok(two) = buf.cast::<IMF2DBuffer>() {
                    // Rows may run from the bottom up, and then the step between them is negative.
                    let (mut top, mut pitch) = (std::ptr::null_mut::<u8>(), 0i32);
                    two.Lock2D(&mut top, &mut pitch)?;
                    if !top.is_null() && pitch.unsigned_abs() as usize >= row { for (y, o) in tidy.chunks_exact_mut(row).enumerate() { std::ptr::copy_nonoverlapping(top.offset(y as isize * pitch as isize), o.as_mut_ptr(), row) } }
                    two.Unlock2D()?;
                } else {
                    let (mut p, mut n) = (std::ptr::null_mut::<u8>(), 0u32);
                    buf.Lock(&mut p, None, Some(&mut n))?;
                    if !p.is_null() { std::ptr::copy_nonoverlapping(p, tidy.as_mut_ptr(), (n as usize).min(tidy.len())) }
                    buf.Unlock()?;
                }
                me.put(ctx, fit(&tidy, row, wu, hu, true, q.room()));
            }
            Ok(())
        }
    }

    /// What one program plays, or everything except this app.
    pub fn sound(pid: Option<u32>, me: &Arc<TapInner>) -> Result<(), String> {
        use wasapi::*;
        let _ = initialize_mta();
        let go = || -> Result<(), Box<dyn std::error::Error>> {
            let mut c = AudioClient::new_application_loopback_client(pid.unwrap_or(std::process::id()), pid.is_some())?;
            c.initialize_client(&WaveFormat::new(32, 32, SampleType::Float, 48000, 2, None), Direction::Capture, StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 }, None)?;
            let (ev, cap) = (c.set_get_eventhandle()?, c.get_audiocaptureclient()?);
            let mut q = std::collections::VecDeque::<u8>::new();
            c.start_stream()?;
            while !me.stop.load(Relaxed) {
                // Silence sends nothing at all, so running out of time here is fine.
                if ev.wait_for_event(200).is_err() { me.heard(0.0, 1); continue }
                while cap.get_next_packet_size()?.unwrap_or(0) > 0 { cap.read_from_device_to_deque(&mut q)?; }
                let n = q.len() / 4;
                let b: Vec<u8> = q.drain(..n * 4).collect();
                let pcm: Vec<f32> = b.chunks_exact(4).map(|x| f32::from_le_bytes([x[0], x[1], x[2], x[3]])).collect();
                me.heard(pcm.iter().map(|x| x * x).sum(), n);
                me.send(&pcm);
            }
            c.stop_stream()?;
            Ok(())
        };
        let r = go();
        unsafe { deinitialize() }
        r.map_err(|e| format!("Windows couldn't pick up the sound: {e}"))
    }
}

/// Linux with X11: the whole screen, asked for one picture at a time.
#[cfg(target_os = "linux")]
mod sys {
    use super::*;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, ImageFormat};

    fn grab(c: &impl Connection, win: u32, room: [usize; 2]) -> Option<ColorImage> {
        let g = c.get_geometry(win).ok()?.reply().ok()?;
        let i = c.get_image(ImageFormat::Z_PIXMAP, win, 0, 0, g.width, g.height, !0).ok()?.reply().ok()?;
        let (w, h) = (g.width as usize, g.height as usize);
        (i.data.len() >= w * h * 4).then(|| fit(&i.data, w * 4, w, h, true, room))
    }
    pub fn sources() -> Vec<(Source, Option<ColorImage>)> {
        let Ok((c, n)) = x11rb::connect(None) else { return vec![] };
        let s = &c.setup().roots[n];
        let mut v = vec![(Source { what: What::Screen, key: s.root.to_string(), name: "Screen 1".into(), app: String::new(), pid: 0, size: [s.width_in_pixels as usize, s.height_in_pixels as usize] }, grab(&c, s.root, THUMB))];
        for w in c.query_tree(s.root).ok().and_then(|r| r.reply().ok()).map(|t| t.children).unwrap_or_default() {
            let name = c.get_property(false, w, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 200).ok().and_then(|r| r.reply().ok()).map(|p| String::from_utf8_lossy(&p.value).into_owned()).unwrap_or_default();
            if name.is_empty() || name == "Porchlight" { continue }
            if let Some(g) = c.get_geometry(w).ok().and_then(|r| r.reply().ok()) && g.width > 60 && g.height > 60 { v.push((Source { what: What::Window, key: w.to_string(), app: name.clone(), name, pid: w, size: [g.width as usize, g.height as usize] }, grab(&c, w, THUMB))) }
        }
        v
    }
    pub fn screen(ctx: &Context, f: &Source, q: Quality, _: bool, me: &Arc<Inner>) -> Result<(), String> {
        let (c, _) = x11rb::connect(None).map_err(|e| e.to_string())?;
        while !me.stopped() {
            let t = Instant::now();
            me.put(ctx, grab(&c, f.key.parse().unwrap_or(0), q.room()).ok_or("That window was closed")?);
            std::thread::sleep((Duration::from_secs(1) / q.fps).saturating_sub(t.elapsed()));
        }
        Ok(())
    }
    /// A made-up camera, only for trying the app out.
    pub fn cameras() -> Vec<Source> { if std::env::var_os("PORCHLIGHT_TEST_CAMERA").is_none() { return vec![] } ["Test camera", "Second test camera"].iter().map(|n| Source { what: What::Camera, key: n.to_string(), name: n.to_string(), app: String::new(), pid: 0, size: [0, 0] }).collect() }
    pub fn camera(ctx: &Context, f: &Source, q: Quality, me: &Arc<Inner>) -> Result<(), String> {
        if f.key == "Second test camera" { return Err("Another app is using your camera".into()) }
        let (w, h, mut k) = (640usize, 360usize, 0usize);
        while !me.stopped() {
            k += 1;
            let raw: Vec<u8> = (0..w * h).flat_map(|p| { let (x, y) = (p % w, p / w); if (x + k * 4) % w < 60 && y > 120 && y < 180 { [255, 255, 255, 255] } else { [(x * 255 / w) as u8, (y * 255 / h) as u8, 90, 255] } }).collect();
            me.put(ctx, fit(&raw, w * 4, w, h, false, q.room()));
            std::thread::sleep(Duration::from_secs(1) / q.fps.min(30));
        }
        Ok(())
    }
    pub fn sound(_: Option<u32>, _: &Arc<TapInner>) -> Result<(), String> { Err("Sound from programs only works on Windows for now. Pick a device instead".into()) }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod sys {
    use super::*;
    pub fn sources() -> Vec<(Source, Option<ColorImage>)> { vec![] }
    pub fn cameras() -> Vec<Source> { vec![] }
    pub fn screen(_: &Context, _: &Source, _: Quality, _: bool, _: &Arc<Inner>) -> Result<(), String> { Err("Sharing a screen isn't ready for this system yet".into()) }
    pub fn camera(_: &Context, _: &Source, _: Quality, _: &Arc<Inner>) -> Result<(), String> { Err("Cameras aren't ready for this system yet".into()) }
    pub fn sound(_: Option<u32>, _: &Arc<TapInner>) -> Result<(), String> { Err("Sound from programs isn't ready for this system yet".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pictures_fit_and_keep_their_colors() {
        // Left half red, right half blue, blue byte first, with a gap after each row.
        let (w, h, pitch) = (2560usize, 1440usize, 2560 * 4 + 256);
        let mut raw = vec![0u8; pitch * h];
        for y in 0..h { for x in 0..w { let p = y * pitch + x * 4; if x < w / 2 { raw[p + 2] = 255 } else { raw[p] = 255 } } }
        let t = Instant::now();
        let img = fit(&raw, pitch, w, h, true, Quality::pick(1, 2).room());
        println!("1440p to 1080p took {:?}", t.elapsed());
        assert_eq!(img.resolution(), [1920, 1080]);
        assert_eq!(img[(5, 0)], Color32::from_rgb(255, 0, 0));
        assert_eq!(img[(1919, 0)], Color32::from_rgb(0, 0, 255));
        assert_eq!(fit(&raw, pitch, w, h, true, Quality::pick(3, 2).room()).resolution(), [w, h], "native stays as it is");
        assert_eq!(fit(&raw, pitch, w, 600, true, [1280, 720]).resolution(), [1280, 300], "wide windows keep their shape");
        assert_eq!(fit(&raw, pitch, 300, 200, true, [1280, 720]).resolution(), [300, 200], "small ones are not blown up");
    }
}
