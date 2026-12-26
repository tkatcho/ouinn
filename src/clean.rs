//! Making a microphone pleasant to listen to. First the echo of the speakers goes, then the voice is brought to an
//! even level, then a network that has learned what voices sound like takes out everything else.
//! Everything works on 10 ms blocks at 48 kHz.
use nnnoiseless::DenoiseState;
use sonora::config::{EchoCanceller, HighPassFilter};
use sonora::{AudioProcessing, Config, StreamConfig};

pub const BLOCK: usize = 480;
/// How loud speech should be, as an average. Quiet voices are lifted to this before noise is judged,
/// or a soft voice would be taken for noise itself.
const LEVEL: f32 = 0.1;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Noise { Off, Light, Strong }
#[derive(Clone, Copy, PartialEq)]
pub struct Wish { pub echo: bool, pub noise: Noise, pub even: bool }

#[cfg(feature = "strong")]
mod strong {
    use super::BLOCK;
    use df::tract::{DfParams, DfTract, RuntimeParams};
    use ndarray::{ArrayView2, ArrayViewMut2};
    pub struct Strong(DfTract);
    impl Strong {
        pub fn new() -> Option<Self> {
            // Never skip ahead on a guess that a moment is only noise or only voice. That clips the ends of words.
            let how = RuntimeParams::default_with_ch(1).with_thresholds(-15.0, 35.0, 35.0);
            DfTract::new(DfParams::default(), &how).ok().map(Self)
        }
        pub fn run(&mut self, b: &mut [f32]) -> bool {
            let mut out = [0.0f32; BLOCK];
            let (Ok(i), Ok(o)) = (ArrayView2::from_shape((1, BLOCK), &*b), ArrayViewMut2::from_shape((1, BLOCK), &mut out[..])) else { return false };
            if self.0.process(i, o).is_err() { return false }
            b.copy_from_slice(&out);
            true
        }
    }
}
/// Built without the network: the light way takes over.
#[cfg(not(feature = "strong"))]
mod strong {
    pub struct Strong;
    impl Strong { pub fn new() -> Option<Self> { None } pub fn run(&mut self, _: &mut [f32]) -> bool { false } }
}

fn echo() -> AudioProcessing {
    let one = StreamConfig::new(48000, 1);
    let mut c = Config { high_pass_filter: Some(HighPassFilter::default()), echo_canceller: Some(EchoCanceller::default()), ..Default::default() };
    c.pipeline.maximum_internal_processing_rate = sonora::config::MaxProcessingRate::Rate48kHz;
    AudioProcessing::builder().config(c).capture_config(one).render_config(one).build()
}

pub struct Cleaner { echo: AudioProcessing, light: Box<DenoiseState<'static>>, strong: Option<strong::Strong>, tried: bool, gain: f32, voice: f32, /// How much of the last block the network let through. Tells a hiss from a voice better than the light way can.
    kept: f32 }

impl Cleaner {
    pub fn new() -> Self { Self { echo: echo(), light: DenoiseState::new(), strong: None, tried: false, gain: 1.0, voice: 0.0, kept: 1.0 } }

    /// A new microphone or a new room: forget the old one, but keep the network, which takes a moment to load.
    pub fn fresh(&mut self) { self.echo = echo(); self.light = DenoiseState::new(); self.gain = 1.0; self.voice = 0.0; self.kept = 1.0 }

    /// Tell it what the speakers are about to play. This has to come in before the microphone picks it up.
    pub fn heard(&mut self, b: &[f32]) { let mut skip = [0.0f32; BLOCK]; let _ = self.echo.process_render_f32(&[b], &mut [&mut skip]); }

    /// Clean one block in place. Returns how sure it is that somebody is speaking, from 0 to 1.
    pub fn run(&mut self, wish: Wish, mic: &mut [f32]) -> f32 {
        if wish.echo {
            let mut out = [0.0f32; BLOCK];
            if self.echo.process_capture_f32(&[&*mic], &mut [&mut out]).is_ok() { mic.copy_from_slice(&out) }
        }
        // The light noise remover also tells speech from other sounds, so it always listens.
        let input: Vec<f32> = mic.iter().map(|x| x * 32767.0).collect();
        let mut soft = [0.0f32; BLOCK];
        let sure = self.light.process_frame(&mut soft, &input) * if wish.noise == Noise::Strong && self.kept < 0.25 { 0.0 } else { 1.0 };
        self.voice = if sure > self.voice { sure } else { self.voice * 0.9 + sure * 0.1 };

        let was = self.gain;
        let rms = (mic.iter().map(|x| x * x).sum::<f32>() / BLOCK as f32).sqrt();
        // Only speech moves the level. Pauses are left alone, so noise is not pumped up.
        if sure > 0.6 && rms > 3e-4 { let want = (LEVEL / rms).clamp(0.3, 12.0); self.gain += (want - self.gain) * if want < self.gain { 0.06 } else { 0.015 } }
        if wish.noise == Noise::Strong && !self.tried { self.tried = true; self.strong = strong::Strong::new() }
        let strong = if wish.noise == Noise::Strong { self.strong.as_mut() } else { None };
        let mut done = false;
        if let Some(s) = strong {
            let mut b: Vec<f32> = mic.iter().enumerate().map(|(k, x)| x * (was + (self.gain - was) * k as f32 / BLOCK as f32)).collect();
            let had = b.iter().map(|x| x * x).sum::<f32>();
            if s.run(&mut b) {
                self.kept += ((b.iter().map(|x| x * x).sum::<f32>() / had.max(1e-9)).sqrt().min(1.0) - self.kept) * 0.4;
                for (m, b) in mic.iter_mut().zip(b) { *m = b / if wish.even { 1.0 } else { self.gain } }
                done = true;
            }
        }
        if !done {
            if wish.noise != Noise::Off { for (m, o) in mic.iter_mut().zip(soft) { *m = o / 32767.0 } }
            if wish.even { for (k, m) in mic.iter_mut().enumerate() { *m *= was + (self.gain - was) * k as f32 / BLOCK as f32 } }
        }
        // Loud moments bend instead of breaking.
        for m in mic.iter_mut() { let a = m.abs(); if a > 0.7 { *m = m.signum() * (0.7 + 0.28 * ((a - 0.7) / 0.28).tanh()) } }
        self.voice
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Rng(u32);
    impl Rng { fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5; self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0 } }
    fn power(b: &[f32]) -> f32 { b.iter().map(|x| x * x).sum::<f32>() }

    #[test]
    fn an_echo_fades() {
        let mut r = Rng(7);
        let n = BLOCK * 900;
        // Music-like noise that comes and goes, heard back 45 ms later through a small room.
        let mut low = 0.0;
        let heard: Vec<f32> = (0..n).map(|k| { low += (r.next() - low) * 0.4; low * (0.4 + 0.3 * (k as f32 / 9000.0).sin()) }).collect();
        let room = [(2160, 0.5), (2300, 0.25), (2900, -0.15), (4100, 0.1)];
        let mut c = Cleaner::new();
        let (mut before, mut after) = (0.0, 0.0);
        for b in 0..900 {
            let at = b * BLOCK..(b + 1) * BLOCK;
            // Speakers ask for sound in uneven helpings: nothing, then two blocks at once.
            if b % 2 == 1 { c.heard(&heard[at.start - BLOCK..at.start]); c.heard(&heard[at.clone()]) }
            let mut mic: Vec<f32> = at.map(|k| room.iter().map(|(d, g)| if k >= *d { heard[k - d] * g } else { 0.0 }).sum()).collect();
            if b >= 500 { before += power(&mic) }
            c.run(Wish { echo: true, noise: Noise::Off, even: false }, &mut mic);
            if b >= 500 { after += power(&mic) }
        }
        let db = 10.0 * (before / after.max(1e-9)).log10();
        assert!(db > 30.0, "echo only dropped {db:.1} dB");
    }

    #[cfg(feature = "strong")]
    #[test]
    fn noise_goes() {
        let mut r = Rng(3);
        let mut c = Cleaner::new();
        let (mut before, mut after) = (0.0, 0.0);
        for b in 0..300 {
            let mut mic: Vec<f32> = (0..BLOCK).map(|_| r.next() * 0.03).collect();
            if b >= 200 { before += power(&mic) }
            c.run(Wish { echo: true, noise: Noise::Strong, even: true }, &mut mic);
            if b >= 200 { after += power(&mic) }
        }
        let db = 10.0 * (before / after.max(1e-12)).log10();
        assert!(db > 30.0, "noise only dropped {db:.1} dB");
    }
}
