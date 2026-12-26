//! Real sound for voice messages. Devices are opened on their own thread, so the window never waits for one.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

/// A voice message.
pub struct Voice { pub rate: u32, pub secs: f32, /// How tall each bar of the waveform is, from 0 to 1.
    pub bars: Vec<f32>, pcm: OnceLock<Vec<i16>>, seed: u32 }

const BARS: usize = 42;
pub const RAIN: u32 = 0;
/// Samples a second in short sounds.
const FX: f32 = 48000.0;
/// Longest recording, in seconds.
pub const LIMIT: f32 = 300.0;

impl Voice {
    /// Stands in for a recording in the demo messages: a quiet plucked tune.
    pub fn demo(secs: u32, seed: u32) -> Arc<Self> {
        let bars = (0..BARS).map(|k| { let k = k as f32; ((k * 0.9 + seed as f32).sin() * (k * 0.37 + 1.0).cos()).abs() }).collect();
        Arc::new(Self { rate: 24000, secs: secs as f32, bars, pcm: OnceLock::new(), seed })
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
        Some(Arc::new(Self { rate, secs, bars, pcm: OnceLock::from(v), seed: 0 }))
    }
}

#[derive(Default)]
struct Take { on: bool, rate: u32, pcm: Vec<f32>, levels: Vec<f32>, sum: f32, n: u32 }

struct Playing { id: usize, voice: Arc<Voice>, at: f64, paused: bool, gain: f32 }

#[derive(Default)]
struct Shared { /// Short sounds on their way out, and how far along each one is.
    fx: Mutex<Vec<(Vec<f32>, f64)>>, /// Keep the speakers open, so sounds during a call start at once.
    keep: AtomicBool, take: Mutex<Take>, play: Mutex<Option<Playing>>, err: Mutex<Option<String>> }

fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

enum Cmd { Record, Stop, Play }

#[derive(Default)]
pub struct Audio { sh: Arc<Shared>, tx: OnceLock<Sender<Cmd>> }

impl Audio {
    fn send(&self, c: Cmd) {
        let tx = self.tx.get_or_init(|| {
            let (tx, rx) = channel();
            let sh = self.sh.clone();
            std::thread::spawn(move || {
                let (mut mic, mut out) = (None, None);
                loop {
                    match rx.recv_timeout(Duration::from_millis(250)) {
                        Ok(Cmd::Record) => { drop(mic.take()); match open_mic(&sh) { Ok(s) => mic = Some(s), Err(e) => fail(&sh, &e, true) } }
                        Ok(Cmd::Stop) => drop(mic.take()),
                        Ok(Cmd::Play) => if out.is_none() { match open_speaker(&sh) { Ok(s) => out = Some(s), Err(e) => fail(&sh, &e, false) } },
                        Err(RecvTimeoutError::Timeout) => {
                            // Give the devices back as soon as they are not needed.
                            if out.is_some() && !sh.keep.load(Ordering::Relaxed) && hold(&sh.play).as_ref().is_none_or(|p| p.paused) && hold(&sh.fx).is_empty() { drop(out.take()) }
                            if mic.is_some() && !hold(&sh.take).on { drop(mic.take()) }
                        }
                        Err(RecvTimeoutError::Disconnected) => return,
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
        *hold(&self.sh.take) = Take { on: true, ..Default::default() };
        self.send(Cmd::Record);
    }
    /// Stop listening but keep what was said so far.
    pub fn stop(&self) { let mut t = hold(&self.sh.take); if t.on { t.on = false; drop(t); self.send(Cmd::Stop) } }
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
    /// What is sounding right now.
    pub fn current(&self) -> Option<usize> { hold(&self.sh.play).as_ref().filter(|p| !p.paused).map(|p| p.id) }

    pub fn in_call(&self, on: bool) { if self.sh.keep.swap(on, Ordering::Relaxed) != on && on { self.send(Cmd::Play) } }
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
    if mic { hold(&sh.take).on = false } else { *hold(&sh.play) = None }
}

/// Short hiccups are not worth stopping for.
fn trouble(sh: Arc<Shared>, mic: bool) -> impl FnMut(cpal::Error) + Send + 'static {
    move |e| if !matches!(e.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged) { fail(&sh, &e, mic) }
}

fn open_mic(sh: &Arc<Shared>) -> Result<cpal::Stream, cpal::Error> {
    let dev = cpal::default_host().default_input_device().ok_or(ErrorKind::DeviceNotAvailable)?;
    let c = dev.default_input_config()?;
    hold(&sh.take).rate = c.sample_rate();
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

fn listen<T: SizedSample>(dev: &cpal::Device, cfg: StreamConfig, sh: &Arc<Shared>) -> Result<cpal::Stream, cpal::Error> where f32: FromSample<T> {
    let (ch, me) = (cfg.channels.max(1) as usize, sh.clone());
    dev.build_input_stream(cfg, move |data: &[T], _: &_| {
        let mut t = hold(&me.take);
        if !t.on { return }
        for f in data.chunks_exact(ch) {
            let s = f.iter().map(|x| f32::from_sample_(*x)).sum::<f32>() / ch as f32;
            t.pcm.push(s);
            t.sum += s * s;
            t.n += 1;
            if t.n >= t.rate / 20 {
                // Loudness the way ears hear it, so ordinary speech fills the bars.
                let db = 10.0 * (t.sum / t.n as f32).max(1e-9).log10();
                t.levels.push(((db + 55.0) / 45.0).clamp(0.0, 1.0));
                t.sum = 0.0;
                t.n = 0;
            }
        }
        if t.pcm.len() as f32 > LIMIT * t.rate as f32 { t.on = false }
    }, trouble(sh.clone(), true), None)
}

fn open_speaker(sh: &Arc<Shared>) -> Result<cpal::Stream, cpal::Error> {
    // Build the sound before the device starts asking for it.
    let v = hold(&sh.play).as_ref().map(|p| p.voice.clone());
    if let Some(v) = v { v.samples(); }
    let dev = cpal::default_host().default_output_device().ok_or(ErrorKind::DeviceNotAvailable)?;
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
    dev.build_output_stream(cfg, move |out: &mut [T], _: &_| {
        let mut g = hold(&me.play);
        let mut fx = hold(&me.fx);
        let mut over = false;
        for f in out.chunks_mut(ch) {
            let mut s = 0.0;
            if let Some(p) = g.as_mut().filter(|p| !p.paused) {
                let pcm = p.voice.samples();
                let k = p.at as usize;
                if k + 1 < pcm.len() {
                    let u = p.at.fract() as f32;
                    s = (pcm[k] as f32 * (1.0 - u) + pcm[k + 1] as f32 * u) / 32768.0 * p.gain;
                    p.at += p.voice.rate as f64 / rate;
                } else { over = true }
            }
            for (b, at) in fx.iter_mut() { s += b.get(*at as usize).copied().unwrap_or(0.0); *at += FX as f64 / rate }
            f.fill(T::from_sample_(s.clamp(-1.0, 1.0)));
        }
        if over { *g = None }
        fx.retain(|x| (x.1 as usize) < x.0.len());
    }, trouble(sh.clone(), false), None)
}

#[cfg(test)]
mod tests {
    use super::*;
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
