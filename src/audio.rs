//! Real sound for voice messages. Devices are opened on their own thread, so the window never waits for one.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use crate::clean::{BLOCK, Cleaner, Noise, Wish};
use porchlight_core::voice::{Decoder, Encoder, FRAME, Voices};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

/// A voice message.
pub struct Voice { pub rate: u32, pub secs: f32, /// How tall each bar of the waveform is, from 0 to 1.
    pub bars: Vec<f32>, pcm: OnceLock<Vec<i16>>, seed: u32, /// Made small, for keeping and sending.
    small: OnceLock<Vec<u8>> }

const BARS: usize = 42;
pub const RAIN: u32 = 0;
/// Samples a second once the microphone has been cleaned.
const RATE: u32 = 48000;
/// Samples a second in short sounds.
const FX: f32 = 48000.0;
/// Longest recording, in seconds.
pub const LIMIT: f32 = 300.0;

impl Voice {
    /// Stands in for a recording in the demo messages: a quiet plucked tune.
    pub fn demo(secs: u32, seed: u32) -> Arc<Self> {
        let bars = (0..BARS).map(|k| { let k = k as f32; ((k * 0.9 + seed as f32).sin() * (k * 0.37 + 1.0).cos()).abs() }).collect();
        Arc::new(Self { rate: 24000, secs: secs as f32, bars, pcm: OnceLock::new(), seed, small: OnceLock::new() })
    }

    /// What it takes up in memory, in bytes.
    pub fn weight(&self) -> usize { self.pcm.get().map_or(0, |p| p.len() * 2) + self.small.get().map_or(0, |s| s.len()) }
    pub fn packed(&self) -> Vec<u8> {
        self.small.get_or_init(|| {
            let mut e = Encoder::new(48_000);
            let (mut step, mut pcm, mut out) = (Step::new(self.rate, RATE), vec![], vec![]);
            for s in self.samples() { step.feed(*s as f32 / 32768.0, |s| pcm.push(s)) }
            pcm.resize(pcm.len().div_ceil(FRAME) * FRAME, 0.0);
            for f in pcm.chunks_exact(FRAME) { if let Some(p) = e.run(f) { out.extend((p.len() as u16).to_le_bytes()); out.extend(p) } }
            out
        }).clone()
    }
    pub fn unpack(secs: f32, bars: Vec<f32>, small: Vec<u8>) -> Arc<Self> {
        let (mut d, mut pcm, mut at) = (Decoder::default(), Vec::<i16>::new(), &small[..]);
        while at.len() > 2 && pcm.len() < (LIMIT as usize + 2) * RATE as usize {
            let n = u16::from_le_bytes([at[0], at[1]]) as usize;
            let Some(p) = at.get(2..2 + n) else { break };
            pcm.extend(d.run(Some(p)).iter().map(|s| (s * 32767.0) as i16));
            at = &at[2 + n..];
        }
        let bars = if bars.is_empty() { vec![0.2; BARS] } else { bars };
        Arc::new(Self { rate: RATE, secs, bars, pcm: OnceLock::from(pcm), seed: 0, small: OnceLock::from(small) })
    }

    fn samples(&self) -> &[i16] {
        self.pcm.get_or_init(|| {
            let (rate, n) = (self.rate as f32, (self.secs * self.rate as f32) as usize);
            let mut out = vec![0.0f32; n];
            let mut x = self.seed.wrapping_mul(2_654_435_761) | 1;
            if self.seed == RAIN {
                // Soft noise with a slow swell, and a drop now and then.
                let (mut low, mut drop) = (0.0f32, 0.0f32);
                return (0..n).map(|k| {
                    x ^= x << 13; x ^= x >> 17; x ^= x << 5;
                    let r = x as f32 / u32::MAX as f32 * 2.0 - 1.0;
                    low += (r - low) * 0.18;
                    if x % 2600 == 0 { drop = 0.5 }
                    drop *= 0.994;
                    let t = k as f32 / rate;
                    ((low * 0.42 * (0.8 + 0.2 * (t * 0.7).sin()) + drop * r * 0.35).clamp(-1.0, 1.0) * 32767.0) as i16
                }).collect();
            }
            let mut at = 0.0f32;
            while at < self.secs - 0.6 {
                x ^= x << 13; x ^= x >> 17; x ^= x << 5;
                let f = 196.0 * 2f32.powf([0, 3, 5, 7, 10, 12, 15][x as usize % 7] as f32 / 12.0);
                let from = (at * rate) as usize;
                for (k, s) in out[from..].iter_mut().take((rate * 1.4) as usize).enumerate() {
                    let t = k as f32 / rate;
                    let w = t * f * std::f32::consts::TAU;
                    *s += (w.sin() + 0.35 * (w * 2.0).sin()) * (-3.4 * t).exp() * (t * 300.0).min(1.0) * 0.16;
                }
                at += [0.3, 0.3, 0.6, 0.45][(x >> 8) as usize % 4];
            }
            out.iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16).collect()
        })
    }

    /// Turn raw microphone samples into a message, bringing a quiet voice up to a comfortable level.
    fn from_take(rate: u32, pcm: &[f32], levels: &[f32]) -> Option<Arc<Self>> {
        let secs = pcm.len() as f32 / rate.max(1) as f32;
        if secs < 0.4 { return None }
        let peak = pcm.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        let gain = (0.85 / peak.max(1e-4)).clamp(0.5, 8.0);
        let top = levels.iter().fold(0.05f32, |a, b| a.max(*b));
        let n = levels.len().max(1);
        let bars = (0..BARS).map(|k| {
            let (a, b) = (k * n / BARS, ((k + 1) * n / BARS).max(k * n / BARS + 1).min(n));
            levels.get(a..b).unwrap_or_default().iter().fold(0.0f32, |a, b| a.max(*b)) / top
        }).collect();
        let v: Vec<i16> = pcm.iter().map(|s| ((s * gain).clamp(-1.0, 1.0) * 32767.0) as i16).collect();
        Some(Arc::new(Self { rate, secs, bars, pcm: OnceLock::from(v), seed: 0, small: OnceLock::new() }))
    }
}

/// What the person chose. An empty device name means whatever the system uses.
#[derive(Clone, PartialEq)]
pub struct Choice { pub mic: String, pub speaker: String, pub wish: Wish, pub mic_gain: f32 }
impl Default for Choice { fn default() -> Self { Self { mic: String::new(), speaker: String::new(), wish: Wish { echo: true, noise: Noise::Strong, even: true }, mic_gain: 1.0 } } }

/// The microphone right now: loudness from 0 to 1, and how sure it is that somebody is speaking.
#[derive(Default, Clone, Copy)]
struct Live { level: f32, voice: f32 }

#[derive(Default)]
struct Take { on: bool, rate: u32, pcm: Vec<f32>, levels: Vec<f32>, sum: f32, n: u32 }

struct Playing { id: usize, voice: Arc<Voice>, at: f64, paused: bool, gain: f32 }

#[derive(Default)]
struct Shared { /// Short sounds on their way out, and how far along each one is.
    fx: Mutex<Vec<(Vec<f32>, f64)>>, /// Keep the speakers open, so sounds during a call start at once.
    keep: AtomicBool, /// Listening for a call, and for a microphone test.
    call: AtomicBool, test: AtomicBool,
    choice: Mutex<Choice>, live: Mutex<Live>, /// Microphones and speakers found, by name.
    found: Mutex<(Vec<String>, Vec<String>)>, /// The voices of a call with a friend, and how loud they are.
    line: Mutex<Option<(Arc<Voices>, f32)>>, /// The thread that cleans, and the microphone it is working for.
    wash: OnceLock<Sender<Wash>>,
    /// What the speakers are about to play, for echo removal, and the microphone on its way back to the ears.
    heard: Mutex<VecDeque<f32>>, back: Mutex<VecDeque<f32>>, take: Mutex<Take>, play: Mutex<Option<Playing>>, err: Mutex<Option<String>> }

pub fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

enum Wash { New, Sound(Vec<f32>) }

enum Cmd { /// Open or close the microphone to match what is wanted.
    Mic, /// Another device was chosen.
    Swap(bool), Play, Look }

#[derive(Default)]
pub struct Audio { sh: Arc<Shared>, tx: OnceLock<Sender<Cmd>> }

impl Audio {
    fn send(&self, c: Cmd) {
        let tx = self.tx.get_or_init(|| {
            let (tx, rx) = channel();
            let sh = self.sh.clone();
            std::thread::spawn(move || {
                let (mut mic, mut out) = (None, None);
                let want = |sh: &Shared| hold(&sh.take).on || sh.call.load(Ordering::Relaxed) || sh.test.load(Ordering::Relaxed);
                loop {
                    let mut tune = false;
                    match rx.recv_timeout(Duration::from_millis(250)) {
                        Ok(Cmd::Mic) => tune = true,
                        Ok(Cmd::Swap(true)) => { drop(mic.take()); tune = true }
                        Ok(Cmd::Swap(false)) => if out.take().is_some() { match open_speaker(&sh) { Ok(s) => out = Some(s), Err(e) => fail(&sh, &e, false) } },
                        Ok(Cmd::Play) => if out.is_none() { match open_speaker(&sh) { Ok(s) => out = Some(s), Err(e) => fail(&sh, &e, false) } },
                        Ok(Cmd::Look) => {
                            let host = cpal::default_host();
                            let name = |d: cpal::Device| d.description().ok().map(|d| d.name().to_owned());
                            let a = host.input_devices().map(|d| worth_showing(d.filter_map(name))).unwrap_or_default();
                            let b = host.output_devices().map(|d| worth_showing(d.filter_map(name))).unwrap_or_default();
                            *hold(&sh.found) = (a, b);
                        }
                        Err(RecvTimeoutError::Timeout) => {
                            // Give the devices back as soon as they are not needed.
                            if out.is_some() && !sh.keep.load(Ordering::Relaxed) && !sh.test.load(Ordering::Relaxed) && hold(&sh.play).as_ref().is_none_or(|p| p.paused) && hold(&sh.fx).is_empty() { drop(out.take()) }
                            if mic.is_some() && !want(&sh) { drop(mic.take()); *hold(&sh.live) = Live::default() }
                        }
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                    if tune {
                        if !want(&sh) { drop(mic.take()); *hold(&sh.live) = Live::default() }
                        else if mic.is_none() { match open_mic(&sh) { Ok(s) => mic = Some(s), Err(e) => fail(&sh, &e, true) } }
                    }
                }
            });
            tx
        });
        let _ = tx.send(c);
    }

    pub fn error(&self) -> Option<String> { hold(&self.sh.err).take() }

    pub fn record(&self) {
        self.pause();
        *hold(&self.sh.take) = Take { on: true, rate: RATE, ..Default::default() };
        self.send(Cmd::Mic);
    }
    /// Stop listening but keep what was said so far.
    pub fn stop(&self) { let mut t = hold(&self.sh.take); if t.on { t.on = false; drop(t); self.send(Cmd::Mic) } }
    pub fn discard(&self) { self.stop(); *hold(&self.sh.take) = Take::default(); }
    pub fn finish(&self) -> Option<Arc<Voice>> {
        self.stop();
        let t = std::mem::take(&mut *hold(&self.sh.take));
        Voice::from_take(t.rate, &t.pcm, &t.levels)
    }
    /// Whether the microphone is on, seconds so far, and the latest loudness values.
    pub fn taking(&self, last: usize) -> (bool, f32, Vec<f32>) {
        let t = hold(&self.sh.take);
        (t.on, t.pcm.len() as f32 / t.rate.max(1) as f32, t.levels[t.levels.len().saturating_sub(last)..].to_vec())
    }

    /// Whether this message is sounding right now, and how far in it is. `None` if it is not loaded.
    pub fn state(&self, id: usize) -> Option<(bool, f32)> {
        hold(&self.sh.play).as_ref().filter(|p| p.id == id).map(|p| (!p.paused, (p.at / p.voice.rate as f64) as f32))
    }
    pub fn play(&self, id: usize, voice: &Arc<Voice>, from: f32, gain: f32) {
        *hold(&self.sh.play) = Some(Playing { id, voice: voice.clone(), at: from as f64 * voice.rate as f64, paused: false, gain });
        self.send(Cmd::Play);
    }
    /// Change how loud the current sound is while it plays.
    pub fn gain(&self, g: f32) { if let Some(p) = &mut *hold(&self.sh.play) { p.gain = g } }
    /// What was stopped halfway.
    pub fn paused(&self) -> Option<usize> { hold(&self.sh.play).as_ref().filter(|p| p.paused).map(|p| p.id) }
    /// What is sounding right now.
    pub fn current(&self) -> Option<usize> { hold(&self.sh.play).as_ref().filter(|p| !p.paused).map(|p| p.id) }

    pub fn in_call(&self, on: bool) { if self.sh.keep.swap(on, Ordering::Relaxed) != on && on { self.send(Cmd::Play) } }
    /// Connect the microphone and speakers to a call with a friend.
    pub fn line(&self, v: Option<Arc<Voices>>, gain: f32) { *hold(&self.sh.line) = v.map(|v| (v, gain)) }
    /// Listen for speech during a call. Off while muted, so the microphone really is off.
    pub fn listen(&self, on: bool) { if self.sh.call.swap(on, Ordering::Relaxed) != on { self.send(Cmd::Mic) } }
    pub fn testing(&self) -> bool { self.sh.test.load(Ordering::Relaxed) }
    pub fn test(&self, on: bool) {
        if self.sh.test.swap(on, Ordering::Relaxed) == on { return }
        hold(&self.sh.back).clear();
        if on { self.pause() }
        self.send(Cmd::Mic);
        if on { self.send(Cmd::Play) }
    }
    /// Loudness from 0 to 1, and whether somebody is speaking.
    pub fn mic(&self) -> (f32, bool) { let l = *hold(&self.sh.live); (l.level, l.voice > 0.6 && l.level > 0.12) }
    pub fn look(&self) { self.send(Cmd::Look) }
    pub fn found(&self) -> (Vec<String>, Vec<String>) { hold(&self.sh.found).clone() }
    pub fn choose(&self, c: Choice) {
        let mut now = hold(&self.sh.choice);
        if *now == c { return }
        let (a, b) = (now.mic != c.mic, now.speaker != c.speaker);
        *now = c;
        drop(now);
        if a { self.send(Cmd::Swap(true)) }
        if b { self.send(Cmd::Swap(false)) }
    }

    /// A short tune made of (pitch, start) notes, like a small wooden bell.
    pub fn chime(&self, notes: &[(f32, f32)], gain: f32) {
        let n = ((notes.iter().fold(0.0f32, |a, x| a.max(x.1)) + 0.5) * FX) as usize;
        let mut out = vec![0.0f32; n];
        for (f, at) in notes {
            for (k, s) in out[(at * FX) as usize..].iter_mut().enumerate() {
                let t = k as f32 / FX;
                let w = t * f * std::f32::consts::TAU;
                *s += (w.sin() + 0.3 * (w * 3.0).sin() * (-30.0 * t).exp()) * (-11.0 * t).exp() * (t * 400.0).min(1.0) * 0.3 * gain;
            }
        }
        hold(&self.sh.fx).push((out, 0.0));
        self.send(Cmd::Play);
    }

    pub fn pause(&self) { if let Some(p) = &mut *hold(&self.sh.play) { p.paused = true } }
}

fn fail(sh: &Shared, e: &cpal::Error, mic: bool) {
    // Without speakers the small sounds are simply skipped.
    if !mic { hold(&sh.fx).clear(); if hold(&sh.play).is_none() { return } }
    let what = if mic { "microphone" } else { "speakers" };
    *hold(&sh.err) = Some(match e.kind() {
        ErrorKind::DeviceNotAvailable => format!("No {what} found"),
        ErrorKind::PermissionDenied if mic => "Your system is blocking the microphone. Check its privacy settings".into(),
        ErrorKind::DeviceBusy => format!("Another app is using your {what}"),
        _ => format!("Couldn't use your {what}: {e}"),
    });
    if mic { hold(&sh.take).on = false; sh.test.store(false, Ordering::Relaxed) } else { *hold(&sh.play) = None }
}

/// Short hiccups are not worth stopping for.
fn trouble(sh: Arc<Shared>, mic: bool) -> impl FnMut(cpal::Error) + Send + 'static {
    move |e| if !matches!(e.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged) { fail(&sh, &e, mic) }
}

fn named(list: Option<impl Iterator<Item = cpal::Device>>, want: &str) -> Option<cpal::Device> {
    if want.is_empty() { return None }
    list?.find(|d| d.description().is_ok_and(|d| tidy(d.name()) == tidy(want)))
}
/// Linux leaves the comma for a detail that isn't there.
fn tidy(name: &str) -> &str { name.trim().trim_end_matches(',').trim_end() }
/// Every device once. Linux lists the same one for each way to reach it, and some that are no devices at all: one that
/// swallows everything, and another name for the system default.
fn worth_showing(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for n in names { let n = tidy(&n); if !n.is_empty() && !n.starts_with("Discard all samples") && !n.starts_with("Default ALSA Output") && !v.iter().any(|x| x == n) { v.push(n.to_owned()) } }
    v
}

/// Steady steps from one sample rate to another.
struct Step { at: f64, by: f64, last: f32 }
impl Step {
    fn new(from: u32, to: u32) -> Self { Self { at: 0.0, by: from.max(1) as f64 / to as f64, last: 0.0 } }
    fn feed(&mut self, s: f32, mut out: impl FnMut(f32)) {
        while self.at < 1.0 { out(self.last + (s - self.last) * self.at as f32); self.at += self.by }
        self.at -= 1.0;
        self.last = s;
    }
}

fn open_mic(sh: &Arc<Shared>) -> Result<cpal::Stream, cpal::Error> {
    let host = cpal::default_host();
    let want = hold(&sh.choice).mic.clone();
    // A device that was unplugged falls back to the usual one.
    let dev = named(host.input_devices().ok(), &want).or_else(|| host.default_input_device()).ok_or(ErrorKind::DeviceNotAvailable)?;
    let c = dev.default_input_config()?;
    let (f, cfg) = (c.sample_format(), StreamConfig::from(c));
    let s = match f {
        SampleFormat::F32 => listen::<f32>(&dev, cfg, sh),
        SampleFormat::I16 => listen::<i16>(&dev, cfg, sh),
        SampleFormat::I32 => listen::<i32>(&dev, cfg, sh),
        SampleFormat::I24 => listen::<cpal::I24>(&dev, cfg, sh),
        SampleFormat::U8 => listen::<u8>(&dev, cfg, sh),
        _ => Err(ErrorKind::UnsupportedConfig.into()),
    }?;
    s.play()?;
    Ok(s)
}

/// Sound straight from a device, as it is and as left and right at 48 kHz. Used for what goes along with a share.
pub fn raw_input(name: &str, mut f: impl FnMut(&[f32], &[f32]) + Send + 'static) -> Result<cpal::Stream, cpal::Error> {
    let host = cpal::default_host();
    let dev = named(host.input_devices().ok(), name).ok_or(ErrorKind::DeviceNotAvailable)?;
    let c = dev.default_input_config()?;
    let (kind, cfg) = (c.sample_format(), StreamConfig::from(c));
    let ch = cfg.channels.max(1) as usize;
    let (mut l, mut r) = (Step::new(cfg.sample_rate, RATE), Step::new(cfg.sample_rate, RATE));
    let s = dev.build_input_stream_raw(cfg, kind, move |d, _| {
        fn all<T: SizedSample>(d: &cpal::Data) -> Vec<f32> where f32: FromSample<T> { d.as_slice::<T>().unwrap_or_default().iter().map(|x| f32::from_sample_(*x)).collect() }
        let v = match kind { SampleFormat::F32 => all::<f32>(d), SampleFormat::I16 => all::<i16>(d), SampleFormat::I32 => all::<i32>(d), SampleFormat::I24 => all::<cpal::I24>(d), SampleFormat::U8 => all::<u8>(d), _ => vec![] };
        let (mut a, mut b) = (vec![], vec![]);
        for x in v.chunks_exact(ch) { l.feed(x[0], |s| a.push(s)); r.feed(x[1.min(ch - 1)], |s| b.push(s)) }
        let two: Vec<f32> = a.into_iter().zip(b).flat_map(|(a, b)| [a, b]).collect();
        f(&v, &two)
    }, |_| {}, None)?;
    s.play()?;
    Ok(s)
}

fn listen<T: SizedSample>(dev: &cpal::Device, cfg: StreamConfig, sh: &Arc<Shared>) -> Result<cpal::Stream, cpal::Error> where f32: FromSample<T> {
    let (ch, me) = (cfg.channels.max(1) as usize, sh.clone());
    let mut step = Step::new(cfg.sample_rate, RATE);
    let tx = washer(sh);
    let _ = tx.send(Wash::New);
    dev.build_input_stream(cfg, move |data: &[T], _: &_| {
        let mut out = Vec::with_capacity(data.len() / ch + 8);
        for f in data.chunks_exact(ch) { step.feed(f.iter().map(|x| f32::from_sample_(*x)).sum::<f32>() / ch as f32, |s| out.push(s)) }
        let _ = tx.send(Wash::Sound(out));
    }, trouble(me, true), None)
}

/// Cleaning takes more care than a sound device waits for, so it has a thread of its own.
fn washer(sh: &Arc<Shared>) -> Sender<Wash> {
    sh.wash.get_or_init(|| {
        let (tx, rx) = channel();
        let sh = Arc::downgrade(sh);
        std::thread::spawn(move || {
            let (mut clean, mut buf) = (Cleaner::new(), Vec::<f32>::new());
            while let Ok(w) = rx.recv() {
                let Some(sh) = sh.upgrade() else { return };
                match w {
                    Wash::New => { clean.fresh(); buf.clear(); hold(&sh.heard).clear() }
                    Wash::Sound(s) => {
                        buf.extend(s);
                        // Everything that has gone to the speakers counts from now on. Holding any of it back would
                        // let the echo arrive before the sound it belongs to, and then it cannot be found.
                        let heard: Vec<f32> = { let mut q = hold(&sh.heard); let n = q.len() / BLOCK * BLOCK; q.drain(..n).collect() };
                        for b in heard.chunks_exact(BLOCK) { clean.heard(b) }
                        let whole = buf.len() / BLOCK * BLOCK;
                        let mut now: Vec<f32> = buf.drain(..whole).collect();
                        for b in now.chunks_exact_mut(BLOCK) { block(&sh, &mut clean, b) }
                    }
                }
            }
        });
        tx
    }).clone()
}

/// Ten milliseconds of microphone, cleaned and handed to whoever is listening.
fn block(sh: &Shared, clean: &mut Cleaner, b: &mut [f32]) {
    let c = hold(&sh.choice).clone();
    let testing = sh.test.load(Ordering::Relaxed);
    let voice = clean.run(c.wish, b);
    let mut sum = 0.0;
    for s in b.iter_mut() { *s = (*s * c.mic_gain).clamp(-1.0, 1.0); sum += *s * *s }
    // Loudness the way ears hear it, so ordinary speech fills the bars.
    let level = |mean: f32| ((10.0 * mean.max(1e-9).log10() + 55.0) / 45.0).clamp(0.0, 1.0);
    { let mut l = hold(&sh.live); let now = level(sum / BLOCK as f32); *l = Live { level: if now > l.level { now } else { l.level * 0.88 + now * 0.12 }, voice } }
    let mut t = hold(&sh.take);
    if t.on {
        t.pcm.extend_from_slice(b);
        t.sum += sum;
        t.n += BLOCK as u32;
        if t.n >= RATE / 20 { let l = level(t.sum / t.n as f32); t.levels.push(l); t.sum = 0.0; t.n = 0 }
        if t.pcm.len() as f32 > LIMIT * RATE as f32 { t.on = false }
    }
    drop(t);
    // Nobody hears a microphone test.
    if !testing && sh.call.load(Ordering::Relaxed) { let v = hold(&sh.line).as_ref().map(|l| l.0.clone()); if let Some(v) = v { v.say(b) } }
    if testing {
        let mut q = hold(&sh.back);
        q.extend(b.iter());
        // Never let the delay build up.
        while q.len() > RATE as usize / 10 { q.pop_front(); }
    }
}

fn open_speaker(sh: &Arc<Shared>) -> Result<cpal::Stream, cpal::Error> {
    // Build the sound before the device starts asking for it.
    let v = hold(&sh.play).as_ref().map(|p| p.voice.clone());
    if let Some(v) = v { v.samples(); }
    let host = cpal::default_host();
    let want = hold(&sh.choice).speaker.clone();
    let dev = named(host.output_devices().ok(), &want).or_else(|| host.default_output_device()).ok_or(ErrorKind::DeviceNotAvailable)?;
    let c = dev.default_output_config()?;
    let (f, cfg) = (c.sample_format(), StreamConfig::from(c));
    let s = match f {
        SampleFormat::F32 => speak::<f32>(&dev, cfg, sh),
        SampleFormat::I16 => speak::<i16>(&dev, cfg, sh),
        SampleFormat::I32 => speak::<i32>(&dev, cfg, sh),
        SampleFormat::I24 => speak::<cpal::I24>(&dev, cfg, sh),
        SampleFormat::U8 => speak::<u8>(&dev, cfg, sh),
        _ => Err(ErrorKind::UnsupportedConfig.into()),
    }?;
    s.play()?;
    Ok(s)
}

fn speak<T: SizedSample + FromSample<f32>>(dev: &cpal::Device, cfg: StreamConfig, sh: &Arc<Shared>) -> Result<cpal::Stream, cpal::Error> {
    let (ch, rate, me) = (cfg.channels.max(1) as usize, cfg.sample_rate as f64, sh.clone());
    let (mut theirs, mut talk) = (Step::new(RATE, cfg.sample_rate), VecDeque::<f32>::new());
    // What a friend shares keeps its left and right.
    let (mut left, mut right, mut show) = (Step::new(RATE, cfg.sample_rate), Step::new(RATE, cfg.sample_rate), (VecDeque::<f32>::new(), VecDeque::<f32>::new()));
    let (mut down, mut played, mut from, mut mon, mut ready) = (Step::new(cfg.sample_rate, RATE), Vec::<f32>::new(), Step::new(RATE, cfg.sample_rate), VecDeque::<f32>::new(), false);
    dev.build_output_stream(cfg, move |out: &mut [T], _: &_| {
        let mut g = hold(&me.play);
        let mut fx = hold(&me.fx);
        let mut over = false;
        {
            let mut q = hold(&me.back);
            // Wait for a little to gather first, so it does not crackle.
            if q.len() > RATE as usize / 50 { ready = true } else if q.is_empty() { ready = false }
            if ready { let need = (out.len() / ch) as f64 * RATE as f64 / rate; for _ in 0..need as usize + 2 { if mon.len() > out.len() / ch { break } let Some(s) = q.pop_front() else { break }; from.feed(s, |s| mon.push_back(s)) } }
        }
        let line = hold(&me.line).as_ref().map(|l| (l.0.clone(), l.1));
        if let Some((v, gain)) = &line {
            while talk.len() < out.len() / ch { let mut b = [0.0; FRAME]; v.hear(&mut b); for s in b { theirs.feed(s * gain, |s| talk.push_back(s)) } }
            while show.0.len() < out.len() / ch {
                let mut b = [0.0; FRAME * 2];
                if !v.hear_shares(&mut b) && show.0.is_empty() { break }
                for s in b.chunks_exact(2) { left.feed(s[0] * gain, |s| show.0.push_back(s)); right.feed(s[1] * gain, |s| show.1.push_back(s)) }
            }
        } else { talk.clear(); show.0.clear(); show.1.clear() }
        for f in out.chunks_mut(ch) {
            // Friends count as what the speakers play, so they do not hear themselves back.
            let mut s = talk.pop_front().unwrap_or(0.0);
            if let Some(p) = g.as_mut().filter(|p| !p.paused) {
                let pcm = p.voice.samples();
                let k = p.at as usize;
                if k + 1 < pcm.len() {
                    let u = p.at.fract() as f32;
                    s += (pcm[k] as f32 * (1.0 - u) + pcm[k + 1] as f32 * u) / 32768.0 * p.gain;
                    p.at += p.voice.rate as f64 / rate;
                } else { over = true }
            }
            for (b, at) in fx.iter_mut() { s += b.get(*at as usize).copied().unwrap_or(0.0); *at += FX as f64 / rate }
            // The test voice is left out of what echo removal hears, or it would remove the voice itself.
            let (l, r) = (show.0.pop_front().unwrap_or(0.0), show.1.pop_front().unwrap_or(0.0));
            down.feed(s + (l + r) * 0.5, |s| played.push(s));
            s += mon.pop_front().unwrap_or(0.0);
            for (k, x) in f.iter_mut().enumerate() { *x = T::from_sample_((s + if ch == 1 { (l + r) * 0.5 } else { match k { 0 => l, 1 => r, _ => 0.0 } }).clamp(-1.0, 1.0)) }
        }
        { let mut q = hold(&me.heard); q.extend(played.drain(..)); while q.len() > RATE as usize / 5 { q.pop_front(); } }
        if over { *g = None }
        fx.retain(|x| (x.1 as usize) < x.0.len());
    }, trouble(sh.clone(), false), None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_device_is_listed_once() {
        let all = ["Discard all samples (playback) or generate zero samples (capture)", "PipeWire Sound Server", "Default ALSA Output (currently PipeWire Media Server)", "Laptop, ", "Laptop HPAI, mic", "Laptop, ", "Laptop HPAI, mic", " "];
        assert_eq!(worth_showing(all.iter().map(|x| x.to_string())), ["PipeWire Sound Server", "Laptop", "Laptop HPAI, mic"]);
    }
    #[test]
    fn a_take_becomes_a_message() {
        let quiet: Vec<f32> = (0..48000).map(|k| (k as f32 * 0.05).sin() * 0.2).collect();
        let v = Voice::from_take(48000, &quiet, &[0.2, 0.8, 0.4]).unwrap();
        assert!((v.secs - 1.0).abs() < 0.01);
        assert_eq!(v.bars.len(), BARS);
        let peak = v.samples().iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(peak > 26000, "quiet voices are brought up: {peak}");
        assert!(Voice::from_take(48000, &quiet[..9000], &[]).is_none(), "a slip of the finger is not a message");
        assert!(Voice::demo(5, 3).samples().iter().any(|s| *s != 0));
    }
}
