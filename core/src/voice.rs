//! Voices on their way: made small with Opus, numbered, and put back in order at the other end.
//!
//! Opus runs in its low delay mode, which is as good for voices at this rate and is the simpler half of the codec.
use crate::log::Key;
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use unsafe_libopus as opus;

/// 20 ms at 48 kHz.
pub const FRAME: usize = 960;
const RATE: i32 = 96_000;

pub struct Encoder(*mut opus::OpusEncoder, usize);
unsafe impl Send for Encoder {}
impl Default for Encoder { fn default() -> Self { Self::new(RATE) } }
impl Encoder {
    pub fn new(rate: i32) -> Self { Self::with(rate, 1) }
    /// With two channels, the samples take turns: left, right.
    pub fn with(rate: i32, ch: usize) -> Self {
        let mut e = 0;
        let p = unsafe { opus::opus_encoder_create(48000, ch as i32, opus::OPUS_APPLICATION_RESTRICTED_LOWDELAY, &mut e) };
        if !p.is_null() { unsafe { opus::opus_encoder_ctl!(p, opus::OPUS_SET_BITRATE_REQUEST, rate); } }
        Self(p, ch)
    }
    pub fn run(&mut self, pcm: &[f32]) -> Option<Vec<u8>> {
        if self.0.is_null() || pcm.len() != FRAME * self.1 { return None }
        let mut out = vec![0u8; 1275];
        let n = unsafe { opus::opus_encode_float(self.0, pcm.as_ptr(), FRAME as i32, out.as_mut_ptr(), out.len() as i32) };
        (n > 0).then(|| { out.truncate(n as usize); out })
    }
}
impl Drop for Encoder { fn drop(&mut self) { if !self.0.is_null() { unsafe { opus::opus_encoder_destroy(self.0) } } } }

pub struct Decoder(*mut opus::OpusDecoder, usize);
unsafe impl Send for Decoder {}
impl Default for Decoder { fn default() -> Self { Self::with(1) } }
impl Decoder {
    pub fn with(ch: usize) -> Self { let mut e = 0; Self(unsafe { opus::opus_decoder_create(48000, ch as i32, &mut e) }, ch) }
    /// Without a packet it makes up something that sounds like what came before.
    pub fn run(&mut self, packet: Option<&[u8]>) -> Vec<f32> {
        let mut out = vec![0.0f32; FRAME * self.1];
        if self.0.is_null() { return out }
        let (p, n) = packet.map_or((std::ptr::null(), 0), |p| (p.as_ptr(), p.len() as i32));
        let got = unsafe { opus::opus_decode_float(&mut *self.0, p, n, out.as_mut_ptr(), FRAME as i32, 0) };
        if got != FRAME as i32 { out.fill(0.0) }
        // Whatever goes wrong in there, it must not hurt anyone's ears.
        for x in &mut out { *x = if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 } }
        out
    }
}
impl Drop for Decoder { fn drop(&mut self) { if !self.0.is_null() { unsafe { opus::opus_decoder_destroy(self.0) } } } }

/// Puts packets in order and evens out how they arrive. How many are kept in hand follows from how late they have been.
#[derive(Default)]
struct Line { ready: BTreeMap<u32, Vec<u8>>, next: Option<u32>, keep: f32, dry: u32, dec: Decoder, level: f32, quiet: u32 }
const LEAST: f32 = 2.0;
const MOST: f32 = 12.0;

impl Line {
    fn put(&mut self, n: u32, p: &[u8]) {
        self.keep = self.keep.max(LEAST);
        if let Some(next) = self.next {
            // They hung up and called again, or were gone for long.
            if n.abs_diff(next) > 250 { self.ready.clear(); self.next = None }
            else if n < next { if next - n < 6 { self.keep = (self.keep + 0.5).min(MOST) } return }
        }
        self.ready.insert(n, p.to_vec());
        while self.ready.len() > 60 { self.ready.pop_first(); }
    }
    /// The next 20 ms, or nothing while they are silent.
    fn get(&mut self) -> Option<Vec<f32>> {
        let have = self.ready.len() as f32;
        let next = match self.next {
            Some(n) => n,
            None => { if have < self.keep.max(LEAST) { return None } *self.ready.keys().next()? }
        };
        // Too much in hand means they are heard late. Drop one while nobody speaks, or at once if it got bad.
        let extra = have - self.keep - 2.0;
        if extra > 0.0 && (self.level < 0.01 || extra > 6.0) && let Some((k, p)) = self.ready.pop_first() { let _ = self.dec.run(Some(&p)); self.next = Some(k + 1); return self.get() }
        self.keep = (self.keep - 0.002).max(LEAST);
        let out = if let Some(p) = self.ready.remove(&next) { self.dry = 0; self.next = Some(next.wrapping_add(1)); self.dec.run(Some(&p)) }
        else if !self.ready.is_empty() { self.next = Some(next.wrapping_add(1)); self.dec.run(None) }
        else {
            // Nothing at all: fill in for a moment, then wait for more to gather.
            self.dry += 1;
            if self.dry > 5 { self.dry = 0; self.next = None; self.level = 0.0; self.keep = (self.keep + 1.0).min(MOST); return None }
            let mut o = self.dec.run(None);
            let fade = 1.0 - self.dry as f32 * 0.18;
            for x in &mut o { *x *= fade }
            self.next = Some(next.wrapping_add(1));
            o
        };
        let rms = (out.iter().map(|x| x * x).sum::<f32>() / out.len() as f32).sqrt();
        self.level = if rms > self.level { rms } else { self.level * 0.8 + rms * 0.2 };
        self.quiet = if rms > 0.012 { 0 } else { self.quiet.saturating_add(1) };
        Some(out)
    }
}

#[derive(Default)]
struct Mouth { enc: Encoder, n: u32, last: Vec<u8>, pcm: Vec<f32> }

/// Both directions of a call. The sound devices use one side of this and the connections the other.
#[derive(Default)]
pub struct Voices { on: AtomicBool, mouth: Mutex<Mouth>, ears: Mutex<HashMap<Key, (Line, f32)>>, /// The sound of a share, mine and theirs.
    tune: Mutex<Option<Mouth>>, tunes: Mutex<HashMap<Key, Line>>, out: Mutex<Option<tokio::sync::mpsc::Sender<Vec<u8>>>> }

fn hold<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

impl Voices {
    pub fn active(&self) -> bool { self.on.load(Relaxed) }
    pub(crate) fn start(&self, out: tokio::sync::mpsc::Sender<Vec<u8>>) { *hold(&self.mouth) = Mouth::default(); hold(&self.ears).clear(); *hold(&self.tune) = None; hold(&self.tunes).clear(); *hold(&self.out) = Some(out); self.on.store(true, Relaxed) }
    pub(crate) fn stop(&self) { self.on.store(false, Relaxed); *hold(&self.out) = None; hold(&self.ears).clear(); hold(&self.tunes).clear() }

    /// Cleaned microphone sound, in any helping, at 48 kHz.
    pub fn say(&self, pcm: &[f32]) {
        if !self.active() { return }
        self.speak(&mut hold(&self.mouth), 1, FRAME, pcm)
    }
    /// The sound of what I share, at 48 kHz, left and right taking turns.
    pub fn play(&self, pcm: &[f32]) {
        if !self.active() { return }
        let mut m = hold(&self.tune);
        self.speak(m.get_or_insert_with(|| Mouth { enc: Encoder::with(144_000, 2), ..Default::default() }), 2, FRAME * 2, pcm)
    }
    fn speak(&self, m: &mut Mouth, kind: u8, size: usize, pcm: &[f32]) {
        m.pcm.extend_from_slice(pcm);
        while m.pcm.len() >= size {
            let f: Vec<f32> = m.pcm.drain(..size).collect();
            let Some(p) = m.enc.run(&f) else { continue };
            m.n = m.n.wrapping_add(1);
            // Each packet brings the one before along, so losing one now and then cannot be heard.
            let mut d = Vec::with_capacity(8 + p.len() + m.last.len());
            d.push(kind);
            d.extend(m.n.to_le_bytes());
            d.extend((p.len() as u16).to_le_bytes());
            d.extend(&p);
            d.extend(&m.last);
            m.last = p;
            if let Some(o) = &*hold(&self.out) { let _ = o.try_send(d); }
        }
    }
    /// A packet from someone.
    pub(crate) fn heard(&self, who: Key, d: &[u8]) {
        if !self.active() || d.len() < 8 || !matches!(d[0], 1 | 2) { return }
        let n = u32::from_le_bytes([d[1], d[2], d[3], d[4]]);
        let len = u16::from_le_bytes([d[5], d[6]]) as usize;
        let Some((now, before)) = d[7..].split_at_checked(len) else { return };
        let (mut e, mut t);
        let l = if d[0] == 2 { t = hold(&self.tunes); t.entry(who).or_insert_with(|| Line { dec: Decoder::with(2), ..Default::default() }) } else { e = hold(&self.ears); &mut e.entry(who).or_insert_with(|| (Line::default(), 1.0)).0 };
        if !before.is_empty() && n > 1 && l.next.is_some_and(|x| x < n) && !l.ready.contains_key(&(n - 1)) { l.put(n - 1, before) }
        l.put(n, now);
    }
    pub(crate) fn forget(&self, k: &Key) { hold(&self.ears).remove(k); hold(&self.tunes).remove(k); }
    /// Everyone together, 20 ms at a time.
    pub fn hear(&self, out: &mut [f32; FRAME]) {
        out.fill(0.0);
        for (l, gain) in hold(&self.ears).values_mut() { if let Some(b) = l.get() { for (o, x) in out.iter_mut().zip(b) { *o += x * *gain } } }
        for o in out.iter_mut() { let a = o.abs(); if a > 0.8 { *o = o.signum() * (0.8 + 0.19 * ((a - 0.8) / 0.19).tanh()) } }
    }
    /// The sound of what friends share, 20 ms at a time, left and right taking turns. `false` while there is none.
    pub fn hear_shares(&self, out: &mut [f32; FRAME * 2]) -> bool {
        out.fill(0.0);
        let mut any = false;
        // Always one lock after the other, never both, or two threads could wait for each other forever.
        let loud: HashMap<Key, f32> = hold(&self.ears).iter().map(|(k, e)| (*k, e.1)).collect();
        for (who, l) in hold(&self.tunes).iter_mut() { if let Some(b) = l.get() { any = true; let g = loud.get(who).copied().unwrap_or(1.0); for (o, x) in out.iter_mut().zip(b) { *o += x * g } } }
        any
    }
    pub fn volume(&self, who: &Key, g: f32) { if let Some(e) = hold(&self.ears).get_mut(who) { e.1 = g } }
    /// Loudness from 0 to 1, and whether they are speaking.
    pub fn level(&self, who: &Key) -> (f32, bool) { hold(&self.ears).get(who).map_or((0.0, false), |(l, _)| ((l.level * 6.0).min(1.0), l.next.is_some() && l.quiet < 15 && l.level > 0.004)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tone(k: usize) -> Vec<f32> { (0..FRAME).map(|j| ((k * FRAME + j) as f32 * 0.05).sin() * 0.3).collect() }
    fn rms(b: &[f32]) -> f32 { (b.iter().map(|x| x * x).sum::<f32>() / b.len() as f32).sqrt() }

    #[test]
    fn a_bad_line_still_carries_a_voice() {
        let (a, b) = (Voices::default(), Voices::default());
        let (tx, mut rx) = tokio::sync::mpsc::channel(1000);
        let (tx2, _keep) = tokio::sync::mpsc::channel(10);
        a.start(tx);
        b.start(tx2);
        let (mut late, mut loud, mut peak, mut held) = (vec![], 0, 0.0f32, 0usize);
        let mut x = 7u32;
        for k in 0..600 {
            a.say(&tone(k));
            while let Ok(p) = rx.try_recv() {
                x ^= x << 13; x ^= x >> 17; x ^= x << 5;
                // One in twelve is lost and one in five takes a detour.
                if x % 12 == 0 { continue }
                if x % 5 == 0 { late.push((k + 1 + (x >> 8) as usize % 3, p)) } else { b.heard([1; 32], &p) }
            }
            late.retain(|(t, p)| if *t <= k { b.heard([1; 32], p); false } else { true });
            let mut out = [0.0; FRAME];
            b.hear(&mut out);
            if k > 50 { let r = rms(&out); if r > 0.12 { loud += 1 } peak = peak.max(out.iter().fold(0.0, |a, b| a.max(b.abs()))) }
            held = held.max(hold(&b.ears).get(&[1; 32]).map_or(0, |l| l.0.ready.len()));
        }
        assert!(loud > 530, "only {loud} of 549 moments came through");
        assert!(peak < 0.7, "a gap was filled with a blast: {peak}");
        assert!(held < 12, "{held} packets in hand is too late to talk");
        assert!(b.level(&[1; 32]).1);
        // They stop. It has to go quiet, not hum on.
        let mut out = [1.0; FRAME];
        for _ in 0..12 { b.hear(&mut out) }
        assert!(rms(&out) < 0.001);
    }
}
