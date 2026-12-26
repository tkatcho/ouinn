//! Making a microphone pleasant to listen to: echo removal, noise removal and an even level.
//! Everything works on 10 ms blocks at 48 kHz.
use nnnoiseless::DenoiseState;
use realfft::num_complex::Complex32;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::sync::Arc;

pub const BLOCK: usize = 480;
const SPAN: usize = BLOCK * 2;
/// How far back an echo is looked for: 30 blocks are 300 ms.
const PARTS: usize = 30;

/// Learns how the speakers sound in the microphone and takes that away.
struct Echo {
    fwd: Arc<dyn RealToComplex<f32>>,
    inv: Arc<dyn ComplexToReal<f32>>,
    last: Vec<f32>,
    past: Vec<Vec<Complex32>>,
    at: usize,
    w: Vec<Vec<Complex32>>,
    power: Vec<f32>,
    turn: usize,
    quiet: usize,
}

impl Echo {
    fn new() -> Self {
        let mut p = RealFftPlanner::new();
        let bins = SPAN / 2 + 1;
        Self { fwd: p.plan_fft_forward(SPAN), inv: p.plan_fft_inverse(SPAN), last: vec![0.0; BLOCK], past: vec![vec![Complex32::default(); bins]; PARTS], at: 0, w: vec![vec![Complex32::default(); bins]; PARTS], power: vec![0.0; bins], turn: 0, quiet: usize::MAX / 2 }
    }

    /// `heard` is what the speakers played, `mic` what the microphone picked up.
    fn run(&mut self, heard: &[f32], mic: &mut [f32]) {
        let loud = heard.iter().map(|x| x * x).sum::<f32>() / BLOCK as f32;
        self.quiet = if loud > 1e-7 { 0 } else { self.quiet.saturating_add(1) };
        let mut buf = [&self.last[..], heard].concat();
        self.last.copy_from_slice(heard);
        self.at = (self.at + PARTS - 1) % PARTS;
        let _ = self.fwd.process(&mut buf, &mut self.past[self.at]);
        // Nothing has been playing long enough for its echo to be gone.
        if self.quiet > PARTS { return }
        let bins = self.power.len();
        let mut sum = vec![Complex32::default(); bins];
        for k in 0..PARTS { let x = &self.past[(self.at + k) % PARTS]; for b in 0..bins { sum[b] += self.w[k][b] * x[b] } }
        sum[0].im = 0.0;
        sum[bins - 1].im = 0.0;
        let mut y = vec![0.0f32; SPAN];
        let _ = self.inv.process(&mut sum, &mut y);
        let scale = 1.0 / SPAN as f32;
        let mut err = vec![0.0f32; SPAN];
        let (mut e2, mut y2, mut d2) = (1e-9f32, 1e-9f32, 1e-9f32);
        for k in 0..BLOCK {
            let echo = y[BLOCK + k] * scale;
            let e = mic[k] - echo;
            err[BLOCK + k] = e;
            e2 += e * e; y2 += echo * echo; d2 += mic[k] * mic[k];
        }
        // Lost the plot? Start over rather than make things worse.
        if e2 > d2 * 4.0 { for w in &mut self.w { w.fill(Complex32::default()) } return }
        // Learn slowly while someone is talking over it.
        let step = 0.5 * (0.15 + (y2 / e2).min(1.0) * 0.85);
        let clean: Vec<f32> = err[BLOCK..].to_vec();
        let mut ef = vec![Complex32::default(); bins];
        let _ = self.fwd.process(&mut err, &mut ef);
        for b in 0..bins { let now: f32 = self.past.iter().map(|x| x[b].norm_sqr()).sum(); self.power[b] = self.power[b].max(now * 0.5) * 0.7 + now * 0.3 }
        for k in 0..PARTS { let x = &self.past[(self.at + k) % PARTS]; for b in 0..bins { self.w[k][b] += x[b].conj() * ef[b] * (step / (self.power[b] + 1e-2)) } }
        // Keep one part of the filter honest each block, so it never wraps around.
        let w = &mut self.w[self.turn];
        w[0].im = 0.0;
        w[bins - 1].im = 0.0;
        let mut t = vec![0.0f32; SPAN];
        let mut f = w.clone();
        let _ = self.inv.process(&mut f, &mut t);
        for x in &mut t[..BLOCK] { *x *= scale }
        t[BLOCK..].fill(0.0);
        let _ = self.fwd.process(&mut t, w);
        self.turn = (self.turn + 1) % PARTS;
        // What little is left is turned down, unless a voice stands out above it.
        let left = (e2 / (e2 + y2 * 0.06)).clamp(0.05, 1.0);
        for (m, c) in mic.iter_mut().zip(clean) { *m = c * left }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Wish { pub echo: bool, pub noise: bool, pub even: bool }

pub struct Cleaner { echo: Echo, noise: Box<DenoiseState<'static>>, gain: f32, voice: f32 }

impl Cleaner {
    pub fn new() -> Self { Self { echo: Echo::new(), noise: DenoiseState::new(), gain: 1.0, voice: 0.0 } }

    /// Clean one block in place. Returns how sure it is that somebody is speaking, from 0 to 1.
    pub fn run(&mut self, wish: Wish, heard: &[f32], mic: &mut [f32]) -> f32 {
        if wish.echo { self.echo.run(heard, mic) }
        // The noise remover also tells speech from other sounds, so it always listens.
        let input: Vec<f32> = mic.iter().map(|x| x * 32767.0).collect();
        let mut out = [0.0f32; BLOCK];
        let sure = self.noise.process_frame(&mut out, &input);
        if wish.noise { for (m, o) in mic.iter_mut().zip(out) { *m = o / 32767.0 } }
        self.voice = if sure > self.voice { sure } else { self.voice * 0.9 + sure * 0.1 };
        if wish.even {
            let rms = (mic.iter().map(|x| x * x).sum::<f32>() / BLOCK as f32).sqrt();
            // Only speech moves the level. Pauses are left alone, so noise is not pumped up.
            if sure > 0.6 && rms > 1e-4 { let want = (0.12 / rms).clamp(0.3, 8.0); self.gain += (want - self.gain) * if want < self.gain { 0.08 } else { 0.02 } }
            for m in mic.iter_mut() { *m = (*m * self.gain).clamp(-0.98, 0.98) }
        }
        self.voice
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Rng(u32);
    impl Rng { fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5; self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0 } }

    #[test]
    fn an_echo_fades_and_a_voice_stays() {
        let mut r = Rng(7);
        let n = BLOCK * 600;
        // Music-like noise that comes and goes, heard back 45 ms later through a small room.
        let mut low = 0.0;
        let heard: Vec<f32> = (0..n).map(|k| { low += (r.next() - low) * 0.4; low * (0.4 + 0.3 * (k as f32 / 9000.0).sin()) }).collect();
        let room: Vec<(usize, f32)> = vec![(2160, 0.5), (2300, 0.25), (2900, -0.15), (4100, 0.1)];
        let echo = |k: usize| room.iter().map(|(d, g)| if k >= *d { heard[k - d] * g } else { 0.0 }).sum::<f32>();
        let voice = |k: usize| if k > BLOCK * 500 { (k as f32 * 0.03).sin() * 0.3 } else { 0.0 };
        let mut e = Echo::new();
        let (mut before, mut after, mut kept, mut said) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for b in 0..600 {
            let mut mic: Vec<f32> = (b * BLOCK..(b + 1) * BLOCK).map(|k| echo(k) + voice(k)).collect();
            if (400..500).contains(&b) { before += mic.iter().map(|x| x * x).sum::<f32>() }
            e.run(&heard[b * BLOCK..(b + 1) * BLOCK], &mut mic);
            if (400..500).contains(&b) { after += mic.iter().map(|x| x * x).sum::<f32>() }
            if b >= 510 { for (j, m) in mic.iter().enumerate() { let v = voice(b * BLOCK + j); kept += m * v; said += v * v } }
        }
        let db = 10.0 * (before / after.max(1e-9)).log10();
        assert!(db > 20.0, "echo only dropped {db:.1} dB");
        assert!(kept / said > 0.8, "voice kept {:.2}", kept / said);
    }
}
