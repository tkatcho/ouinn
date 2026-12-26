//! Pictures made small and large again, for sending. H.264 through OpenH264, on threads of its own.
//!
//! The sender watches how far behind the friend is. When pictures pile up it leaves some out before they are made small,
//! so nothing is wasted and what arrives is always recent, and it asks for less until the line keeps up.
use crate::audio::hold;
use eframe::egui::{Color32, ColorImage, Context};
use openh264::OpenH264API;
use openh264::formats::YUVSource;
use openh264_sys2::{self as raw, API};
use porchlight_core::Key;
use porchlight_core::show::{Eyes, Pack, Show};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Brightness for every pixel, and two colours for every four.
struct Yuv { w: usize, h: usize, d: Vec<u8> }
impl Yuv {
    /// `by` is how many pixels in each direction become one.
    fn from(img: &ColorImage, by: usize) -> Self {
        let (iw, ih) = (img.width(), img.height());
        let (w, h) = ((iw / by) & !1, (ih / by) & !1);
        let px = img.pixels();
        let mut d = vec![0u8; w * h * 3 / 2];
        if w == 0 || h == 0 { return Self { w, h, d } }
        let (y, uv) = d.split_at_mut(w * h);
        let (u, v) = uv.split_at_mut(w * h / 4);
        let half = w / 2;
        y.par_chunks_mut(w * 2).zip(u.par_chunks_mut(half)).zip(v.par_chunks_mut(half)).enumerate().for_each(|(k, ((yy, u), v))| {
            let mut two = [[0i32; 3]; 2].map(|_| vec![[0i32; 3]; w]);
            for (j, line) in two.iter_mut().enumerate() {
                let top = (k * 2 + j) * by;
                if by == 1 { for (o, c) in line.iter_mut().zip(&px[top * iw..][..w]) { *o = [c.r() as i32, c.g() as i32, c.b() as i32] } }
                else {
                    for l in 0..by { for (o, c) in line.iter_mut().zip(px[(top + l) * iw..][..w * by].chunks_exact(by)) { for c in c { o[0] += c.r() as i32; o[1] += c.g() as i32; o[2] += c.b() as i32 } } }
                    let n = (by * by) as i32;
                    for o in line.iter_mut() { *o = [o[0] / n, o[1] / n, o[2] / n] }
                }
                for (o, c) in yy[j * w..][..w].iter_mut().zip(line.iter()) { *o = ((66 * c[0] + 129 * c[1] + 25 * c[2] + 128) / 256 + 16) as u8 }
            }
            for x in 0..half {
                let s = |c: usize| two[0][x * 2][c] + two[0][x * 2 + 1][c] + two[1][x * 2][c] + two[1][x * 2 + 1][c];
                let (r, g, b) = (s(0), s(1), s(2));
                u[x] = ((-38 * r - 74 * g + 112 * b + 512) / 1024 + 128).clamp(0, 255) as u8;
                v[x] = ((112 * r - 94 * g - 18 * b + 512) / 1024 + 128).clamp(0, 255) as u8;
            }
        });
        Self { w, h, d }
    }
}

struct Small { p: *mut raw::ISVCEncoder, api: OpenH264API, w: usize, h: usize, rate: u32, born: Instant }
unsafe impl Send for Small {}
impl Small {
    fn new(w: usize, h: usize, fps: u32, rate: u32) -> Option<Self> {
        let api = OpenH264API::from_source();
        let mut p = std::ptr::null_mut();
        unsafe {
            if api.WelsCreateSVCEncoder(&mut p) != 0 || p.is_null() { return None }
            let s = Self { p, api, w, h, rate, born: Instant::now() };
            let f = &**p;
            let mut quiet = raw::WELS_LOG_QUIET as i32;
            (f.SetOption?)(p, raw::ENCODER_OPTION_TRACE_LEVEL, (&raw mut quiet).cast());
            let mut o = raw::SEncParamExt::default();
            (f.GetDefaultParams?)(p, &mut o);
            let many = std::thread::available_parallelism().map_or(2, |n| n.get()).div_ceil(2).clamp(1, 4);
            (o.iPicWidth, o.iPicHeight, o.iTargetBitrate, o.iMaxBitrate, o.fMaxFrameRate) = (w as i32, h as i32, rate as i32, raw::UNSPECIFIED_BIT_RATE as i32, fps as f32);
            // There is a mode for screens too, but it sends four times too much as soon as something on them moves.
            o.iUsageType = raw::CAMERA_VIDEO_REAL_TIME;
            o.iRCMode = raw::RC_BITRATE_MODE;
            o.iComplexityMode = raw::LOW_COMPLEXITY;
            (o.bEnableFrameSkip, o.bEnableAdaptiveQuant, o.bEnableBackgroundDetection, o.bEnableSceneChangeDetect) = (false, false, true, true);
            (o.uiIntraPeriod, o.iSpatialLayerNum, o.iTemporalLayerNum, o.iMultipleThreadIdc) = (0, 1, 1, many as u16);
            (o.iMinQp, o.iMaxQp) = (14, 48);
            let l = &mut o.sSpatialLayers[0];
            (l.iVideoWidth, l.iVideoHeight, l.fFrameRate, l.iSpatialBitrate, l.iMaxSpatialBitrate) = (w as i32, h as i32, fps as f32, rate as i32, raw::UNSPECIFIED_BIT_RATE as i32);
            (l.sSliceArgument.uiSliceMode, l.sSliceArgument.uiSliceNum) = if many > 1 { (raw::SM_FIXEDSLCNUM_SLICE, many as u32) } else { (raw::SM_SINGLE_SLICE, 1) };
            ((f.InitializeExt?)(p, &o) == 0).then_some(s)
        }
    }
    fn rate(&mut self, rate: u32) {
        if rate.abs_diff(self.rate) * 20 < self.rate { return }
        self.rate = rate;
        let mut b = raw::SBitrateInfo { iLayer: raw::SPATIAL_LAYER_ALL, iBitrate: rate as i32 };
        unsafe { if let Some(f) = (**self.p).SetOption { f(self.p, raw::ENCODER_OPTION_BITRATE, (&raw mut b).cast()); } }
    }
    fn run(&mut self, y: &Yuv, key: bool) -> Option<(bool, Vec<u8>)> {
        if (y.w, y.h) != (self.w, self.h) || y.d.len() != y.w * y.h * 3 / 2 { return None }
        let (w, n) = (y.w as i32, y.w * y.h);
        unsafe {
            let f = &**self.p;
            if key { (f.ForceIntraFrame?)(self.p, true); }
            // It only reads from these.
            let at = |k: usize| y.d.as_ptr().add(k).cast_mut();
            let pic = raw::SSourcePicture { iColorFormat: raw::videoFormatI420, iStride: [w, w / 2, w / 2, 0], pData: [at(0), at(n), at(n * 5 / 4), std::ptr::null_mut()], iPicWidth: w, iPicHeight: y.h as i32, uiTimeStamp: self.born.elapsed().as_millis() as i64, bPsnrY: false, bPsnrU: false, bPsnrV: false };
            let mut i = raw::SFrameBSInfo::default();
            if (f.EncodeFrame?)(self.p, &pic, &mut i) != 0 { return None }
            let mut out = vec![];
            for l in &i.sLayerInfo[..(i.iLayerNum.max(0) as usize).min(i.sLayerInfo.len())] {
                let len: i32 = (0..l.iNalCount.max(0) as usize).map(|k| *l.pNalLengthInByte.add(k)).sum();
                if len > 0 && !l.pBsBuf.is_null() { out.extend_from_slice(std::slice::from_raw_parts(l.pBsBuf, len as usize)) }
            }
            (!out.is_empty()).then_some((i.eFrameType == raw::videoFrameTypeIDR, out))
        }
    }
}
impl Drop for Small { fn drop(&mut self) { unsafe { if let Some(f) = (**self.p).Uninitialize { f(self.p); } self.api.WelsDestroySVCEncoder(self.p) } } }

/// How much to send. It goes down at once when the friend falls behind, and back up bit by bit.
struct Rate { now: f32, most: f32, down: f64, up: f64 }
impl Rate {
    fn new(most: f32) -> Self { Self { now: most * 0.6, most, down: -9.0, up: 0.0 } }
    /// Whether there is room for one more picture. Times are in seconds.
    fn go(&mut self, t: f64, behind: f64, trip: f64) -> bool {
        let late = behind - trip;
        if late > 0.14 {
            if t - self.down > 0.5 { self.now = (self.now * if late > 0.35 { 0.6 } else { 0.8 }).max(150_000.0); self.down = t }
        } else if late < 0.07 && t - self.down > 2.0 && t - self.up > 0.5 { self.now = (self.now * 1.07).min(self.most); self.up = t }
        late < 0.22
    }
    /// Fewer pixels look better than a full picture made of mush.
    fn by(&self, last: usize) -> usize { let r = self.now / self.most; if r < 0.16 { 2 } else if r > 0.3 { 1 } else { last } }
}
/// The most worth sending, in bits a second.
pub fn most(w: usize, h: usize, fps: u32) -> f32 { let px = (w * h) as f32 / (1920.0 * 1080.0); (6_000_000.0 * px.powf(0.8) * (fps as f32 / 30.0).powf(0.6)).clamp(500_000.0, 24_000_000.0) }

/// The newest picture, waiting for whoever sends it.
#[derive(Default)]
pub struct Slot { on: AtomicBool, img: Mutex<Option<Arc<ColorImage>>>, bell: Condvar }
impl Slot {
    pub fn put(&self, i: &Arc<ColorImage>) { if self.on.load(Relaxed) { *hold(&self.img) = Some(i.clone()); self.bell.notify_one() } }
    fn take(&self, wait: Duration) -> Option<Arc<ColorImage>> {
        let g = hold(&self.img);
        self.bell.wait_timeout_while(g, wait, |i| i.is_none()).unwrap_or_else(|e| e.into_inner()).0.take()
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Stats { pub w: usize, pub h: usize, pub fps: usize, /// Bits in the last second.
    pub bits: usize, pub held: bool }

/// Keeps sending what appears in a slot until dropped.
pub struct Sending { stop: Arc<AtomicBool>, stats: Arc<Mutex<Stats>>, slot: Arc<Slot> }
impl Drop for Sending { fn drop(&mut self) { self.stop.store(true, Relaxed); self.slot.on.store(false, Relaxed); self.slot.bell.notify_all() } }
impl Sending {
    pub fn start(slot: Arc<Slot>, show: Arc<Show>, fps: u32) -> Self {
        slot.on.store(true, Relaxed);
        let me = Self { stop: Arc::default(), stats: Arc::default(), slot: slot.clone() };
        let (stop, stats) = (me.stop.clone(), me.stats.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let (mut enc, mut rate, mut last, mut by): (Option<Small>, Option<Rate>, Option<Arc<ColorImage>>, usize) = (None, None, None, 1);
            // A picture that was held back, and how often to go over a still one to make it sharper.
            let (mut owed, mut polish, mut key) = (false, 0, true);
            let mut sent: Vec<(Instant, usize)> = vec![];
            while !stop.load(Relaxed) {
                let new = slot.take(Duration::from_millis(if owed { 12 } else { 180 }));
                let fresh = new.is_some();
                if fresh { last = new; polish = 6 }
                key |= show.wants_key();
                sent.retain(|s| s.0.elapsed() < Duration::from_secs(1));
                { let mut s = hold(&stats); (s.fps, s.bits) = (sent.len(), sent.iter().map(|s| s.1 * 8).sum()) }
                if !fresh && !owed && !key { if polish == 0 { continue } polish -= 1 }
                let Some(img) = &last else { continue };
                let [w, h] = img.resolution();
                let top = most(w, h, fps);
                let r = rate.get_or_insert_with(|| Rate::new(top));
                r.most = top;
                r.now = r.now.min(top);
                let go = r.go(t0.elapsed().as_secs_f64(), show.behind().as_secs_f64(), show.trip() as f64 / 1000.0);
                hold(&stats).held = r.now < top * 0.35;
                if !go { owed = true; continue }
                owed = false;
                // The largest H.264 that this can make is 3840 across.
                let need = w.div_ceil(3840).max(h.div_ceil(2160)).max(1);
                by = need.max(r.by(by));
                let y = Yuv::from(img, by);
                if y.w < 16 || y.h < 16 { continue }
                if enc.as_ref().is_none_or(|e| (e.w, e.h) != (y.w, y.h)) { enc = Small::new(y.w, y.h, fps, r.now as u32); key = true }
                let Some(e) = &mut enc else { std::thread::sleep(Duration::from_millis(300)); continue };
                e.rate(r.now as u32);
                match e.run(&y, key) {
                    Some((k, d)) => { { let mut s = hold(&stats); (s.w, s.h) = (y.w, y.h) } sent.push((Instant::now(), d.len())); show.push(k, d); key = false }
                    None => { enc = None; key = true }
                }
            }
        });
        me
    }
    pub fn stats(&self) -> Stats { *hold(&self.stats) }
}

/// What friends show, unpacked and ready to draw. One thread for each row of pictures.
#[derive(Clone, Default)]
pub struct Theirs { new: Arc<Mutex<HashMap<(Key, u8), Arc<ColorImage>>>> }
impl Theirs {
    pub fn take(&self) -> Vec<((Key, u8), Arc<ColorImage>)> { hold(&self.new).drain().collect() }
    /// Hands over pictures as they arrive.
    pub fn viewer(&self, ctx: &Context, eyes: Eyes) -> impl Fn(Key, Pack) + Send + Sync + 'static {
        let (new, ctx) = (self.new.clone(), ctx.clone());
        let rows = Mutex::new(HashMap::<(Key, u8), Sender<Pack>>::new());
        move |who, p| {
            let mut r = hold(&rows);
            let k = (who, p.kind);
            let tx = r.entry(k).or_insert_with(|| start(k, new.clone(), ctx.clone(), eyes.clone()));
            if let Err(e) = tx.send(p) { let tx = start(k, new.clone(), ctx.clone(), eyes.clone()); let _ = tx.send(e.0); r.insert(k, tx); }
        }
    }
}
fn start(k: (Key, u8), new: Arc<Mutex<HashMap<(Key, u8), Arc<ColorImage>>>>, ctx: Context, eyes: Eyes) -> Sender<Pack> {
    let (tx, rx): (_, Receiver<Pack>) = channel();
    std::thread::spawn(move || {
        let (mut dec, mut ready, mut asked) = (None, false, Instant::now() - Duration::from_secs(9));
        let mut next = None;
        // Quiet for a while means it is over. The next picture starts a new thread.
        while let Some(p) = next.take().or_else(|| rx.recv_timeout(Duration::from_secs(20)).ok()) {
            if p.first || dec.is_none() { dec = openh264::decoder::Decoder::new().ok(); ready = false }
            next = rx.try_recv().ok();
            let Some(d) = &mut dec else { continue };
            ready |= p.key;
            let ok = ready && match d.decode(&p.data) {
                Ok(Some(y)) => {
                    // When more are waiting already, only the last one is worth drawing.
                    let (w, h) = y.dimensions();
                    if next.is_none() && w > 0 && h > 0 && w <= 4096 && h <= 4096 {
                        let mut px = vec![Color32::BLACK; w * h];
                        // SAFETY: a colour is four bytes in the order red, green, blue, alpha.
                        y.write_rgba8(unsafe { std::slice::from_raw_parts_mut(px.as_mut_ptr().cast::<u8>(), w * h * 4) });
                        hold(&new).insert(k, Arc::new(ColorImage::new([w, h], px)));
                        ctx.request_repaint();
                    }
                    true
                }
                Ok(None) => true,
                Err(_) => false,
            };
            if !ok { ready = false; if asked.elapsed() > Duration::from_millis(400) { asked = Instant::now(); eyes.afresh(&k.0, k.1) } }
            eyes.seen(&k.0, k.1, p.n);
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    fn picture(k: usize) -> ColorImage {
        let (w, h) = (640, 360);
        ColorImage::new([w, h], (0..w * h).map(|p| { let (x, y) = (p % w, p / w); if (x + k * 5) % 90 < 20 { Color32::from_rgb(250, 60, 40) } else { Color32::from_rgb((x / 3) as u8, (y / 2) as u8, 120) } }).collect())
    }
    #[test]
    fn colours_survive_the_trip() {
        {
            let mut e = Small::new(640, 360, 30, 2_000_000).unwrap();
            let mut d = openh264::decoder::Decoder::new().unwrap();
            let mut size = 0;
            for k in 0..30 {
                let img = picture(k);
                let (key, b) = e.run(&Yuv::from(&img, 1), k == 0).unwrap();
                assert_eq!(key, k == 0);
                if k > 0 { size += b.len() }
                let y = d.decode(&b).unwrap().expect("no picture came out");
                let mut out = vec![0u8; 640 * 360 * 4];
                y.write_rgba8(&mut out);
                let off: f64 = out.chunks_exact(4).zip(img.pixels()).map(|(a, b)| (a[0].abs_diff(b.r()) as f64 + a[1].abs_diff(b.g()) as f64 + a[2].abs_diff(b.b()) as f64) / 3.0).sum::<f64>() / (640.0 * 360.0);
                assert!(off < 6.0, "picture {k} is off by {off:.1}");
            }
            assert!(size / 29 * 8 * 30 < 4_000_000, "it takes {} bits a second", size / 29 * 240);
        }
    }
    #[test]
    fn it_sends_less_when_the_friend_falls_behind_and_more_again_later() {
        let mut r = Rate::new(6e6);
        for k in 0..200 { assert!(r.go(k as f64 * 0.05, 0.03, 0.03)); }
        assert!(r.now > 5.9e6);
        assert!(!r.go(10.0, 0.5, 0.03));
        for k in 0..100 { r.go(10.0 + k as f64 * 0.05, 0.5, 0.03); }
        assert!(r.now < 1e6 && r.by(1) == 2, "{}", r.now);
        for k in 0..1200 { r.go(15.0 + k as f64 * 0.05, 0.02, 0.03); }
        assert!(r.now > 5.9e6 && r.by(2) == 1);
    }
    #[test]
    #[ignore]
    fn a_slow_line_gets_less_but_recent() {
        use porchlight_core::{Core, Opts};
        let d = std::env::temp_dir().join(format!("porchlight-slow-{}", std::process::id()));
        let open = |n: &str| Core::open(&d.join(n), None, Opts { folder: Some(d.join("book")) }, |_| {}).unwrap();
        let (a, b) = (open("a"), open("b"));
        a.ask(&b.code()).unwrap();
        b.ask(&a.code()).unwrap();
        let t = Instant::now();
        while !(a.online(&b.me()) && b.online(&a.me())) { assert!(t.elapsed().as_secs() < 20); std::thread::sleep(Duration::from_millis(50)) }
        a.line(&[b.me()]);
        b.line(&[a.me()]);
        // The friend's line: so many bits a second, and everything waits its turn.
        let line = Arc::new(Mutex::new(1_200_000.0f64));
        let (tx, rx) = channel::<(Key, u32, Instant, usize)>();
        b.on_pictures(move |who, p| { let _ = tx.send((who, p.n, Instant::now(), p.data.len())); });
        let (eyes, l2, late) = (b.eyes(), line.clone(), Arc::new(Mutex::new((0.0f32, 0usize))));
        let l3 = late.clone();
        std::thread::spawn(move || { let mut free = Instant::now(); while let Ok((who, n, at, len)) = rx.recv() {
            free = free.max(at) + Duration::from_secs_f64(len as f64 * 8.0 / *hold(&l2));
            std::thread::sleep(free.saturating_duration_since(Instant::now()));
            { let mut l = hold(&l3); l.0 = l.0.max(at.elapsed().as_secs_f32()); l.1 += len }
            eyes.seen(&who, 0, n);
        } });
        let slot = Arc::new(Slot::default());
        let s = Sending::start(slot.clone(), a.show(0), 30);
        let pics: Vec<_> = (0..40).map(|k| { let (w, h) = (1280, 720); Arc::new(ColorImage::new([w, h], (0..w * h).map(|p| { let (x, y) = (p % w + k * 11, p / w + k * 4); let n = (x.wrapping_mul(y) ^ (x >> 2)) as u8; Color32::from_rgb(n / 2 + (y / 12) as u8, (x / 8) as u8, n / 3) }).collect())) }).collect();
        let run = |secs: u64, name: &str| {
            let t = Instant::now();
            let mut k = 0;
            while t.elapsed() < Duration::from_secs(secs) { slot.put(&pics[k % 40]); k += 1; std::thread::sleep(Duration::from_millis(33)); if t.elapsed() < Duration::from_secs(secs / 2) { *hold(&late) = (0.0, 0) } }
            let l = *hold(&late);
            let st = s.stats();
            println!("{name}: {:.2} Mbit/s, at worst {:.2} s late, {} x {}, {} pictures a second", l.1 as f32 * 8.0 / (secs as f32 / 2.0) / 1e6, l.0, st.w, st.h, st.fps);
            (l, st)
        };
        let (l, _) = run(16, "slow line");
        assert!(l.0 < 0.9 && l.1 > 300_000, "{l:?}");
        *hold(&line) = 20_000_000.0;
        let (l, st) = run(24, "good line");
        assert!(l.0 < 0.3 && st.w == 1280 && st.fps > 15, "{l:?} {st:?}");
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    #[ignore]
    fn how_fast() {
        let big = |k: usize| { let (w, h) = (1920, 1080); ColorImage::new([w, h], (0..w * h).map(|p| { let (x, y) = (p % w + k * 9, p / w + k * 3); let n = (x.wrapping_mul(y) ^ (x >> 2)) as u8; Color32::from_rgb((n / 3).saturating_add((x / 16) as u8), (y / 6) as u8, n / 4) }).collect()) };
        let v: Vec<_> = (0..40).map(big).collect();
        {
            let mut e = Small::new(1920, 1080, 60, 9_000_000).unwrap();
            let (mut a, mut b, mut n) = (0.0, 0.0, 0);
            for (k, i) in v.iter().enumerate() { let t = Instant::now(); let y = Yuv::from(i, 1); a += t.elapsed().as_secs_f64(); let t = Instant::now(); let o = e.run(&y, k == 0).unwrap(); b += t.elapsed().as_secs_f64(); if k > 0 { n += o.1.len() } }
            println!("colour {:.1} ms, small {:.1} ms, {:.1} Mbit/s at 60", a * 25.0, b * 25.0, n as f64 / 39.0 * 480.0 / 1e6);
        }
    }
}
