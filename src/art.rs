//! All artwork is generated here: scenes, avatars, frames and the emoji atlas.
//! Scenes and avatars are small CPU "shaders" sampled once into textures.
use crate::emoji_table::{COLS, EMOJI, ROWS};
use crate::theme::{alpha, mix, pal};
use eframe::egui::{self, Color32, ColorImage, CornerRadius, Painter, Pos2, Rect, Stroke, TextureHandle, TextureId, TextureOptions, Vec2, epaint::RectShape, pos2, vec2};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::f32::consts::TAU;

type C3 = [f32; 3];

fn rgb(h: u32) -> C3 {
    [((h >> 16) & 255) as f32 / 255.0, ((h >> 8) & 255) as f32 / 255.0, (h & 255) as f32 / 255.0]
}
fn lerp3(a: C3, b: C3, t: f32) -> C3 {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn step(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393).wrapping_add((y as u32).wrapping_mul(668_265_263));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}
fn noise(x: f32, y: f32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (step(0.0, 1.0, x - xi), step(0.0, 1.0, y - yi));
    let (xi, yi) = (xi as i32, yi as i32);
    let a = hash(xi, yi) + (hash(xi + 1, yi) - hash(xi, yi)) * fx;
    let b = hash(xi, yi + 1) + (hash(xi + 1, yi + 1) - hash(xi, yi + 1)) * fx;
    a + (b - a) * fy
}
fn fbm(x: f32, y: f32) -> f32 {
    noise(x, y) * 0.55 + noise(x * 2.1 + 9.0, y * 2.1) * 0.28 + noise(x * 4.3, y * 4.3 + 4.0) * 0.17
}

/// Small round stars, at most one per cell.
fn star(x: f32, y: f32) -> bool {
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let (cx, cy) = (0.2 + 0.6 * hash(i, j + 71), 0.2 + 0.6 * hash(i + 37, j));
    hash(i, j) > 0.86 && (x.fract() - cx).powi(2) + (y.fract() - cy).powi(2) < 0.006 + 0.01 * hash(i + 5, j + 9)
}

pub const SCENES: [&str; 10] = [
    "Porch at dusk", "Lighthouse", "Rooftops", "Red mesa", "Northern pines", "Quilt", "Rain on glass", "Island map", "Citrus", "Deep current",
];

/// Color of scene `k` at (u, v), both 0..1. `asp` is width / height.
fn scene(k: u8, u: f32, v: f32, asp: f32) -> C3 {
    let x = u * asp;
    match k {
        0 => {
            let mut col = lerp3(rgb(0x2b1f45), rgb(0xe9856b), step(0.0, 0.72, v));
            col = lerp3(col, rgb(0xffd08a), step(0.45, 0.8, v) * 0.7);
            let d = ((x - asp * 0.72).powi(2) + (v - 0.56).powi(2)).sqrt();
            col = lerp3(col, rgb(0xfff0c4), 1.0 - step(0.10, 0.112, d));
            col = lerp3(col, rgb(0xffd58a), (1.0 - step(0.0, 0.5, d)) * 0.35);
            for (i, (b, a, f, c)) in [(0.62, 0.07, 2.1, 0x8a4a6b), (0.72, 0.06, 3.0, 0x5a2f5c), (0.84, 0.05, 2.4, 0x321d3f)].iter().enumerate() {
                let h = b + a * (x * f + i as f32 * 1.7).sin() + a * 0.4 * (x * f * 2.3 + 1.0).sin();
                col = lerp3(col, rgb(*c), step(h - 0.004, h + 0.004, v));
            }
            // house with one lit window
            let (hx, hy) = (x - asp * 0.24, v - 0.76);
            let body = hx.abs() < 0.10 && hy > -0.06 && hy < 0.14;
            let roof = hy > -0.17 + hx.abs() * 0.9 && hy <= -0.055 && hx.abs() < 0.13;
            if body || roof {
                col = rgb(0x1d1128);
            }
            if hx.abs() < 0.028 && hy > -0.02 && hy < 0.05 {
                col = rgb(0xffc857);
            }
            let g = (hx * hx + (hy - 0.015).powi(2)).sqrt();
            lerp3(col, rgb(0xffc857), (1.0 - step(0.02, 0.24, g)) * 0.32)
        }
        1 => {
            let mut col = lerp3(rgb(0x0f1d3a), rgb(0x34608a), step(0.0, 0.62, v));
            if v < 0.55 && star(x * 26.0, v * 26.0) {
                col = lerp3(col, rgb(0xffffff), 0.75);
            }
            let lx = asp * 0.74;
            let ang = (v - 0.32).atan2(x - lx);
            let beam = (1.0 - step(0.02, 0.13, (ang.abs() - std::f32::consts::PI + 0.12).abs())) * step(0.0, 0.1, lx - x);
            col = lerp3(col, rgb(0xffe6a0), beam * 0.55);
            if v > 0.66 {
                let w = ((v - 0.66) * 60.0 + (x * 9.0 + v * 40.0).sin() * 0.8).sin();
                col = lerp3(rgb(0x173a5c), rgb(0x2f6f96), w * 0.25 + 0.4 - (v - 0.66) * 0.7);
            }
            let rock = 0.74 - 0.12 * (1.0 - ((x - lx) / 0.34).powi(2)).max(0.0) - 0.02 * noise(x * 14.0, 3.0);
            if (x - lx).abs() < 0.36 && v > rock {
                col = lerp3(rgb(0x1a1c2c), rgb(0x2c3148), noise(x * 20.0, v * 20.0));
            }
            let w = 0.028 + (v - 0.34) * 0.05;
            if (x - lx).abs() < w && v > 0.36 && v < 0.65 {
                col = if ((v - 0.36) * 14.0) as i32 % 2 == 0 { rgb(0xf4ede4) } else { rgb(0xd9576a) };
            }
            if (x - lx).abs() < 0.022 && v > 0.29 && v <= 0.36 {
                col = rgb(0xffe9a8);
            }
            col
        }
        2 => {
            let mut col = lerp3(rgb(0x231a3b), rgb(0xb4597f), step(0.0, 0.9, v));
            let d = ((x - asp * 0.2).powi(2) + (v - 0.24).powi(2)).sqrt();
            col = lerp3(col, rgb(0xffeecb), 1.0 - step(0.075, 0.083, d));
            for (layer, (base, shade)) in [(0.42, 0x6b3d6a), (0.56, 0x432a52), (0.7, 0x241833)].iter().enumerate() {
                let w = 0.16 - layer as f32 * 0.015;
                let i = (x / w + layer as f32 * 3.7).floor();
                let h = base + hash(i as i32, layer as i32 * 7 + 1) * 0.16;
                if v > h {
                    col = rgb(*shade);
                    let (fx, fy) = ((x / w + layer as f32 * 3.7).fract(), (v - h) * 16.0);
                    let (cx, cy) = ((fx * 4.0).floor(), fy.floor());
                    if (fx * 4.0).fract() > 0.35 && fy.fract() > 0.4 && cx > 0.0 && hash(i as i32 * 31 + cx as i32, cy as i32 + layer as i32 * 99) > 0.62 {
                        col = rgb(0xffc65c);
                    }
                }
            }
            col
        }
        3 => {
            let mut col = lerp3(rgb(0x4a86a8), rgb(0xf7d9a8), step(0.0, 0.66, v));
            for (i, (b, c)) in [(0.40, 0xd08a62), (0.52, 0xb45d45), (0.68, 0x7c3a38)].iter().enumerate() {
                let n = noise(x * (1.6 + i as f32 * 0.7) + i as f32 * 11.0, 0.5);
                let h = b + 0.16 - 0.22 * step(0.42, 0.55, n);
                if v > h {
                    let band = ((v - h) * 42.0 + noise(x * 5.0, v * 9.0)).sin() * 0.5 + 0.5;
                    col = lerp3(rgb(*c), rgb(0x5e2b30), band * 0.28);
                }
            }
            col
        }
        4 => {
            let mut col = lerp3(rgb(0x0c1330), rgb(0x1f3d55), v);
            let wave = 0.28 + 0.1 * (x * 2.2).sin() + 0.05 * (x * 5.1 + 1.0).sin();
            let a = (1.0 - step(0.0, 0.26, (v - wave).max(0.0) * 1.0)) * step(-0.05, 0.0, v - wave);
            let ray = 0.55 + 0.45 * noise(x * 16.0, 1.0);
            col = lerp3(col, lerp3(rgb(0x6fe3b4), rgb(0xa889f0), step(0.0, 0.22, v - wave)), a * ray * 0.85);
            if v < 0.6 && star(x * 28.0, v * 28.0) {
                col = lerp3(col, rgb(0xffffff), 0.7);
            }
            for (l, (b, c)) in [(0.66, 0x17324a), (0.8, 0x0a1a2b)].iter().enumerate() {
                let w = 0.09 + l as f32 * 0.05;
                let i = (x / w).floor();
                let f = (x / w).fract() - 0.5;
                let top = b - 0.10 - hash(i as i32, l as i32 + 40) * 0.12;
                let sway = ((v - top) * 9.0).fract() * 0.10;
                if v > *b + 0.10 || (v > top && f.abs() < (v - top) * 1.6 - sway) {
                    col = rgb(*c);
                }
            }
            col
        }
        5 => {
            let s = 5.0;
            let (gx, gy) = (x * s, v * s);
            let (i, j) = (gx.floor() as i32, gy.floor() as i32);
            let (fx, fy) = (gx.fract() - 0.5, gy.fract() - 0.5);
            let cols = [0xffc145, 0xef7f8e, 0x5b3f6e, 0x83b8eb, 0xf3e4d3, 0x3a2a48];
            let pick = |n: i32| rgb(cols[(hash(i * 3 + n, j * 5 - n) * 5.99) as usize]);
            match (hash(i, j) * 4.0) as i32 {
                0 => if fx + fy > 0.0 { pick(1) } else { pick(2) },
                1 => if (fx * fx + fy * fy).sqrt() < 0.36 { pick(3) } else { pick(4) },
                2 => if ((fx + 0.5).powi(2) + (fy + 0.5).powi(2)).sqrt() < 0.95 { pick(5) } else { pick(6) },
                _ => if fx.abs() + fy.abs() < 0.42 { pick(7) } else { pick(8) },
            }
        }
        6 => {
            let mut col = lerp3(rgb(0x1a2238), rgb(0x3a2b4d), v);
            for i in 0..16 {
                let (cx, cy) = (hash(i, 3) * asp, hash(i, 8));
                let r = 0.05 + hash(i, 12) * 0.13;
                let d = ((x - cx).powi(2) + (v - cy).powi(2)).sqrt();
                let c = [0xffc145, 0xef7f8e, 0x83b8eb, 0xffe2a6][(hash(i, 5) * 3.99) as usize];
                col = lerp3(col, rgb(c), (1.0 - step(r * 0.86, r, d)) * 0.38);
            }
            let lane = (x * 26.0).floor();
            let y0 = hash(lane as i32, 2);
            if (x * 26.0).fract() < 0.22 && (v - y0).rem_euclid(1.0) < 0.20 {
                col = lerp3(col, rgb(0xe8f1ff), 0.35 * (v - y0).rem_euclid(1.0) * 5.0);
            }
            col
        }
        7 => {
            let d = ((x - asp * 0.5).powi(2) * 0.62 + (v - 0.5).powi(2) * 1.5).sqrt();
            let h = fbm(x * 4.0 + 3.0, v * 4.0) * 0.95 - d * 1.05 + 0.22;
            let mut col = if h < 0.14 { lerp3(rgb(0x24527a), rgb(0x3a7ba3), (h + 0.3) * 2.0) }
                else if h < 0.19 { rgb(0xecd59c) }
                else if h < 0.36 { lerp3(rgb(0x94b866), rgb(0x6d9c55), (h - 0.19) * 6.0) }
                else if h < 0.48 { lerp3(rgb(0x4f7d4b), rgb(0x3c6444), (h - 0.36) * 8.0) }
                else { lerp3(rgb(0x8d8078), rgb(0xe9e4df), (h - 0.48) * 6.0) };
            if h > 0.19 {
                let c = (h * 25.0).fract();
                if c < 0.09 { col = lerp3(col, [0.0; 3], 0.16); }
                let p = v - 0.5 - 0.12 * (x * 4.0).sin();
                if p.abs() < 0.008 { col = rgb(0xf2dfb4); }
            }
            col
        }
        8 => {
            let (cx, cy) = (asp * 0.5, 1.12);
            let (dx, dy) = (x - cx, v - cy);
            let r = (dx * dx + dy * dy).sqrt();
            let a = dy.atan2(dx);
            let mut col = lerp3(rgb(0xffe3a3), rgb(0xffb35c), v);
            if r < 0.92 { col = rgb(0xf47b4f); }
            if r < 0.84 { col = rgb(0xfff1d8); }
            if r < 0.79 {
                let seg = (a / TAU * 14.0).fract();
                col = if !(0.06..=0.94).contains(&seg) || r < 0.09 { rgb(0xfff1d8) } else { lerp3(rgb(0xff8f4c), rgb(0xffa963), noise(x * 30.0, v * 30.0)) };
            }
            col
        }
        _ => {
            let n = fbm(x * 2.0 + 2.0, v * 2.4);
            let s = ((n * 9.0 + v * 2.0) * TAU * 0.5).sin() * 0.5 + 0.5;
            lerp3(lerp3(rgb(0x132a4a), rgb(0x2c6e8f), s), rgb(0x9ad8cf), step(0.86, 1.0, s) * 0.7)
        }
    }
}

/// Two-tone color pairs used by avatars: (background, body, accent).
const DUO: [(u32, u32, u32); 10] = [
    (0xffc145, 0x4a2c5e, 0xef7f8e), (0xef7f8e, 0xfff0dd, 0x5b2a44), (0x83b8eb, 0x22344f, 0xffd98a), (0x92ce92, 0xfdf6e3, 0x2f5a3e), (0xbaa0f2, 0x2e2148, 0xffc145),
    (0x3b5c8a, 0xffd9a0, 0xd9576a), (0xd9576a, 0xffe7d1, 0x3a1f35), (0xf3e4d3, 0xd97757, 0x40263a), (0x2f6f6a, 0xf6e6b8, 0xef8a5a), (0x5a4470, 0xa8d8c0, 0xffd36e),
];

/// Little porch critters. `blink` closes the eyes.
fn critter(seed: u32, x: f32, y: f32, blink: bool) -> C3 {
    let h = |n: i32| hash((seed as i32).wrapping_mul(7).wrapping_add(n), (seed as i32).wrapping_add(n * 13));
    let (bg, body, acc) = DUO[(seed as usize % 1000 * 3 + 1) % DUO.len()];
    let (bg, body, acc) = (rgb(bg), rgb(body), rgb(acc));
    let mut col = bg;
    let pat = seed % 4;
    if pat == 1 && ((x + y) * 5.0).rem_euclid(1.0) < 0.35 { col = lerp3(bg, [1.0; 3], 0.16); }
    if pat == 2 && (x * x + (y - 0.2).powi(2)).sqrt() < 0.78 { col = lerp3(bg, [1.0; 3], 0.18); }
    if pat == 3 && ((x * 4.0).fract().abs() - 0.5).powi(2) + ((y * 4.0).fract().abs() - 0.5).powi(2) < 0.02 { col = lerp3(bg, [1.0; 3], 0.3); }
    let head_r = 0.50 + h(1) * 0.08;
    let (hx, hy) = (x, y - 0.16);
    let sq = 2.0 + h(2) * 1.6;
    let head = (hx.abs() / (head_r * 1.06)).powf(sq) + (hy.abs() / head_r).powf(sq);
    let ax = x.abs();
    // ears, antennae, leaf or hat
    match seed % 6 {
        0 => if y < -0.05 && ax > 0.16 && ax < 0.52 && y > -0.62 + (ax - 0.36).abs() * 2.0 { col = if (ax - 0.36).abs() < 0.07 && y > -0.42 { acc } else { body } },
        1 => { let d = ((ax - 0.38).powi(2) + (y + 0.26).powi(2)).sqrt(); if d < 0.2 { col = if d < 0.11 { acc } else { body } } }
        2 => { let l = (ax - (0.12 + (-0.2 - y) * 0.45)).abs(); if y < -0.2 && y > -0.6 && l < 0.028 { col = body } if ((ax - 0.30).powi(2) + (y + 0.62).powi(2)).sqrt() < 0.085 { col = acc } }
        3 => { let e = ((ax - 0.27) / 0.13).powi(2) + ((y + 0.42) / 0.34).powi(2); if e < 1.0 { col = if e < 0.35 { acc } else { body } } }
        4 => { if x.abs() < 0.024 && y < -0.2 && y > -0.6 { col = body } let e = ((x - 0.17) / 0.18).powi(2) + ((y + 0.58 + x * 0.3) / 0.09).powi(2); if e < 1.0 { col = acc } }
        _ => {}
    }
    if head < 1.0 {
        col = body;
        if hy > 0.10 && seed % 3 == 0 && (hx / 0.32).powi(2) + ((hy - 0.32) / 0.28).powi(2) < 1.0 { col = lerp3(body, [1.0; 3], 0.22); }
    }
    if seed % 6 == 5 {
        if y < -0.18 && y > -0.52 && ax < 0.34 + (y + 0.18) * 0.12 { col = acc }
        if (y + 0.19).abs() < 0.045 && ax < 0.52 { col = lerp3(acc, [0.0; 3], 0.18) }
    }
    // face
    let ink = if body[0] + body[1] + body[2] < 1.5 { rgb(0xfff4dc) } else { rgb(0x2a1a2e) };
    let ex = 0.17 + h(4) * 0.06;
    let ey = 0.10 + h(5) * 0.05;
    let er = 0.055 + h(6) * 0.03;
    if blink || seed % 7 == 3 {
        let d = (((ax - ex).powi(2) + (y - ey + 0.02).powi(2)).sqrt() - 0.07).abs();
        if d < 0.018 && y > ey - 0.01 { col = ink }
    } else if ((ax - ex).powi(2) + (y - ey).powi(2)).sqrt() < er {
        col = if ((ax - ex - 0.018).powi(2) + (y - ey + 0.02).powi(2)).sqrt() < er * 0.32 { [1.0 - ink[0] * 0.2, 1.0 - ink[1] * 0.2, 1.0 - ink[2] * 0.2] } else { ink };
    }
    if ((ax - ex - 0.10).powi(2) + (y - ey - 0.13).powi(2)).sqrt() < 0.05 && seed % 2 == 0 { col = lerp3(col, rgb(0xef7f8e), 0.6) }
    let my = ey + 0.13;
    match seed % 5 {
        0 | 3 => { let d = ((x * x + (y - my).powi(2)).sqrt() - 0.075).abs(); if d < 0.018 && y > my { col = ink } }
        1 => if (x / 0.05).powi(2) + ((y - my - 0.03) / 0.045).powi(2) < 1.0 { col = ink },
        2 => if ax < 0.07 && (y - my - 0.02).abs() < 0.016 { col = ink },
        _ => { let d = (((ax - 0.045).powi(2) + (y - my).powi(2)).sqrt() - 0.045).abs(); if d < 0.016 && y > my { col = ink } }
    }
    col
}

#[derive(Hash, PartialEq, Eq, Clone, Copy)]
enum Key {
    Scene(u8, u8, bool),
    Critter(u32, bool),
    Emoji,
}

thread_local! {
    static CACHE: RefCell<HashMap<Key, (TextureHandle, bool)>> = RefCell::new(HashMap::new());
}

fn render(w: usize, h: usize, ss: usize, f: impl Fn(f32, f32) -> [f32; 4]) -> ColorImage {
    let mut px = Vec::with_capacity(w * h);
    let n = (ss * ss) as f32;
    for y in 0..h {
        for x in 0..w {
            let mut a = [0.0f32; 4];
            for s in 0..ss * ss {
                let (sx, sy) = ((s % ss) as f32 + 0.5, (s / ss) as f32 + 0.5);
                let c = f((x as f32 + sx / ss as f32) / w as f32, (y as f32 + sy / ss as f32) / h as f32);
                for i in 0..3 { a[i] += c[i] * c[3]; }
                a[3] += c[3];
            }
            let q = |v: f32| (v / n * 255.0).round().clamp(0.0, 255.0) as u8;
            px.push(Color32::from_rgba_premultiplied(q(a[0]), q(a[1]), q(a[2]), q(a[3])));
        }
    }
    ColorImage::new([w, h], px)
}

/// Draw one piece. `quick` is a rough one that takes no time and stands in until the real one is there.
fn draw(key: Key, quick: bool) -> ColorImage {
    match key {
        Key::Scene(k, a, small) => {
            let asp = [1.0, 16.0 / 9.0, 2.8, 6.0][a as usize];
            let h = if quick { 14 } else if small { 128 } else { [260, 400, 400, 300][a as usize] };
            render((h as f32 * asp) as usize, h, if quick { 1 } else { 2 }, |u, v| { let c = scene(k, u, v, asp); [c[0], c[1], c[2], 1.0] })
        }
        Key::Critter(s, b) => render(if quick { 18 } else { 112 }, if quick { 18 } else { 112 }, if quick { 2 } else { 3 }, |u, v| {
            let (x, y) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
            let c = critter(s, x, y, b);
            [c[0], c[1], c[2], if x * x + y * y < 0.985 { 1.0 } else { 0.0 }]
        }),
        Key::Emoji => {
            let im = image::load_from_memory(include_bytes!("../assets/emoji.png")).expect("emoji atlas").to_rgba8();
            ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], im.as_raw())
        }
    }
}

/// Art is drawn on other threads, so that a page opens at once however much there is on it.
#[derive(Default)]
struct Studio { jobs: Mutex<VecDeque<(Key, Option<egui::Context>)>>, bell: Condvar, done: Mutex<HashMap<Key, ColorImage>>, open: AtomicUsize }
fn studio() -> &'static Studio {
    static S: OnceLock<&'static Studio> = OnceLock::new();
    S.get_or_init(|| {
        let s: &'static Studio = Box::leak(Default::default());
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get()).saturating_sub(1).clamp(1, 4) {
            std::thread::spawn(move || loop {
                let (key, ctx) = { let mut j = s.jobs.lock().unwrap(); loop { if let Some(x) = j.pop_front() { break x } j = s.bell.wait(j).unwrap() } };
                let img = draw(key, false);
                s.done.lock().unwrap().insert(key, img);
                if let Some(c) = ctx { s.open.fetch_sub(1, Ordering::Relaxed); c.request_repaint() }
            });
        }
        s
    })
}
/// Draw the small versions before anybody asks, while there is nothing else to do.
pub fn warm() {
    let s = studio();
    let mut j = s.jobs.lock().unwrap();
    for a in [1, 2, 0] { for k in 0..SCENES.len() as u8 { j.push_back((Key::Scene(k, a, true), None)) } }
    s.bell.notify_all();
}
/// Some art on screen is still a stand-in.
pub fn drawing() -> bool { studio().open.load(Ordering::Relaxed) > 0 }

fn tex(ctx: &egui::Context, key: Key) -> TextureId {
    let load = |img| ctx.load_texture("art", img, TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR });
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((t, true)) = c.get(&key) { return t.id() }
        if key == Key::Emoji { return c.entry(key).or_insert_with(|| (load(draw(key, false)), true)).0.id() }
        let s = studio();
        if let Some(img) = s.done.lock().unwrap().remove(&key) {
            let t = load(img);
            let id = t.id();
            c.insert(key, (t, true));
            return id;
        }
        c.entry(key).or_insert_with(|| {
            // What is being looked at now goes before everything else.
            let mut j = s.jobs.lock().unwrap();
            j.retain(|x| x.0 != key);
            s.open.fetch_add(1, Ordering::Relaxed);
            j.push_front((key, Some(ctx.clone())));
            s.bell.notify_one();
            drop(j);
            (load(draw(key, true)), false)
        }).0.id()
    })
}

struct Shown { tex: TextureHandle, n: usize, seen: f64 }
const FINE: TextureOptions = TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR };
thread_local! { /// Pictures on the graphics card, one for each, also for those that move.
    static PICS: RefCell<HashMap<u64, Shown>> = RefCell::new(HashMap::new()); }

/// Which frame is due, and how long until the next one.
pub fn frame_at(frames: &[(std::sync::Arc<ColorImage>, u32)], ms: u64) -> (usize, u64) {
    let mut t = ms % frames.iter().map(|f| f.1 as u64).sum::<u64>().max(1);
    for (n, f) in frames.iter().enumerate() { if t < f.1 as u64 { return (n, f.1 as u64 - t) } t -= f.1 as u64 }
    (0, 100)
}
fn pic_tex(ctx: &egui::Context, pic: &crate::media::Pic) -> TextureId {
    let now = ctx.input(|i| i.time);
    PICS.with(|c| {
        let mut c = c.borrow_mut();
        let old = c.get(&pic.id).map(|s| s.n);
        let mut n = old.unwrap_or(0);
        if !pic.frames.is_empty() && pal().motion && awake(ctx) {
            let (k, left) = frame_at(&pic.frames, (now * 1000.0) as u64);
            n = k;
            ctx.request_repaint_after(std::time::Duration::from_millis(left.max(15)));
        }
        let img = || pic.frames.get(n).map_or_else(|| pic.img.clone(), |f| f.0.clone());
        let s = c.entry(pic.id).or_insert_with(|| Shown { tex: ctx.load_texture("pic", img(), FINE), n, seen: now });
        if s.n != n { s.tex.set(img(), FINE); s.n = n }
        s.seen = now;
        s.tex.id()
    })
}
/// Let go of pictures that have not been on screen for a while. They are put back when they are needed.
pub fn let_go(now: f64) { PICS.with(|c| c.borrow_mut().retain(|_, s| now - s.seen < 8.0)) }
pub fn on_screen(id: u64) -> bool { PICS.with(|c| c.borrow().contains_key(&id)) }
/// Paint a picture cropped to cover `rect`. `zoom` and `pan` are for the viewer.
pub fn paint_pic(p: &Painter, rect: Rect, pic: &crate::media::Pic, cr: impl Into<CornerRadius>, zoom: f32, pan: Vec2) {
    if !p.clip_rect().intersects(rect) { return }
    let (iw, ih) = (pic.img.width() as f32, pic.img.height() as f32);
    let k = (rect.width() / iw).max(rect.height() / ih) * zoom;
    let half = vec2(rect.width() / (iw * k), rect.height() / (ih * k)) * 0.5;
    let c = pos2((0.5 + pan.x).clamp(half.x.min(0.5), 1.0 - half.x.min(0.5)), (0.5 + pan.y).clamp(half.y.min(0.5), 1.0 - half.y.min(0.5)));
    paint_part(p, rect, pic, cr, Rect::from_min_max(c - half, c + half), Color32::WHITE);
}
/// Paint just this part of a picture, where 0 and 1 are its edges.
pub fn paint_part(p: &Painter, rect: Rect, pic: &crate::media::Pic, cr: impl Into<CornerRadius>, uv: Rect, tint: Color32) { p.add(RectShape::filled(rect, cr, tint).with_texture(pic_tex(p.ctx(), pic), uv)); }

/// A scene as a full-size picture, for copying and downloading.
pub fn scene_image(k: u8) -> ColorImage {
    render(1600, 900, 2, |u, v| { let c = scene(k, u, v, 16.0 / 9.0); [c[0], c[1], c[2], 1.0] })
}

/// Paint a scene cropped to cover `rect`.
pub fn paint_scene(p: &Painter, rect: Rect, k: u8, cr: impl Into<CornerRadius>) {
    let asp = rect.width() / rect.height().max(1.0);
    let (a, ta) = if asp < 1.35 { (0, 1.0) } else if asp < 2.3 { (1, 16.0 / 9.0) } else if asp < 4.4 { (2, 2.8) } else { (3, 6.0) };
    let uv = if asp > ta {
        let h = ta / asp;
        Rect::from_min_max(pos2(0.0, (1.0 - h) * 0.62), pos2(1.0, (1.0 - h) * 0.62 + h))
    } else {
        let w = asp / ta;
        Rect::from_min_max(pos2((1.0 - w) * 0.5, 0.0), pos2((1.0 + w) * 0.5, 1.0))
    };
    let small = rect.height() * p.ctx().pixels_per_point() / uv.height().max(0.01) <= 150.0;
    let id = tex(p.ctx(), Key::Scene(k % SCENES.len() as u8, a, small));
    p.add(RectShape::filled(rect, cr, Color32::WHITE).with_texture(id, uv));
}

/// A scene with a slow camera move, for clips that are playing.
pub fn paint_moving(p: &Painter, rect: Rect, k: u8, cr: impl Into<CornerRadius>, t: f32) {
    let id = tex(p.ctx(), Key::Scene(k % SCENES.len() as u8, 1, false));
    let z = 0.80 + 0.06 * (t * 0.31).cos();
    let c = vec2(0.5 + (0.5 - z * 0.5) * (t * 0.22).sin(), 0.5 + (0.5 - z * 0.5) * (t * 0.17 + 1.0).sin());
    p.add(RectShape::filled(rect, cr, Color32::WHITE).with_texture(id, Rect::from_center_size(c.to_pos2(), Vec2::splat(z))));
}

pub fn paint_emoji(p: &Painter, rect: Rect, name: &str) {
    let Some(i) = EMOJI.iter().position(|e| e.0 == name) else { return };
    let (x, y) = ((i % COLS) as f32, (i / COLS) as f32);
    let (cw, ch) = (1.0 / COLS as f32, 1.0 / ROWS as f32);
    let uv = Rect::from_min_size(pos2(x * cw, y * ch), vec2(cw, ch));
    p.image(tex(p.ctx(), Key::Emoji), rect, uv, Color32::WHITE);
}

pub const FRAMES: [&str; 7] = ["None", "String lights", "Orbit", "Ivy", "Sparks", "Tide ring", "Moon phases"];

pub fn now(ctx: &egui::Context) -> f32 {
    ctx.input(|i| i.time) as f32
}

/// Nothing moves for its own sake while nobody is looking at the window.
pub fn awake(ctx: &egui::Context) -> bool { ctx.input(|i| i.focused && i.viewport().minimized != Some(true)) }
/// People move when they are large, as on a profile or in a call, or when the pointer is on them. In lists and next to
/// messages they keep still, so that the window can rest.
fn lively(p: &Painter, c: Pos2, r: f32) -> bool {
    pal().motion && p.clip_rect().intersects(Rect::from_center_size(c, Vec2::splat(r * 2.0))) && awake(p.ctx()) && (r >= 26.0 || p.ctx().input(|i| i.pointer.hover_pos()).is_some_and(|q| q.distance(c) <= r + 2.0))
}

/// Ask for smooth repaints while something animated is visible.
pub fn animate(ctx: &egui::Context) {
    if pal().motion && awake(ctx) {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
}

struct Face { still: TextureHandle, /// The frame it is at while it moves.
    moving: Option<(TextureHandle, usize)>, frames: Vec<(std::sync::Arc<ColorImage>, u32)> }
thread_local! { /// Pictures that people use as their face, by the number they go by.
    static FACES: std::cell::RefCell<std::collections::HashMap<u32, Face>> = Default::default(); }
pub fn has_face(seed: u32) -> bool { FACES.with(|f| f.borrow().contains_key(&seed)) }
pub fn set_face(ctx: &eframe::egui::Context, seed: u32, p: &crate::media::Pic) {
    let still = ctx.load_texture("face", p.frames.first().map_or(&p.img, |f| &f.0).clone(), FINE);
    FACES.with(|f| f.borrow_mut().insert(seed, Face { still, moving: None, frames: p.frames.clone() }));
}
fn paint_face(p: &Painter, c: Pos2, r: f32, seed: u32) -> bool {
    FACES.with(|f| {
        let mut f = f.borrow_mut();
        let Some(v) = f.get_mut(&seed) else { return false };
        if v.frames.len() > 1 && lively(p, c, r) {
            let (k, left) = frame_at(&v.frames, p.ctx().input(|i| (i.time * 1000.0) as u64));
            p.ctx().request_repaint_after(std::time::Duration::from_millis(left.max(20)));
            let m = v.moving.get_or_insert_with(|| (p.ctx().load_texture("face", v.frames[k].0.clone(), FINE), k));
            if m.1 != k { m.0.set(v.frames[k].0.clone(), FINE); m.1 = k }
        }
        let t = if v.frames.len() > 1 && lively(p, c, r) { v.moving.as_ref().map_or(&v.still, |m| &m.0) } else { &v.still };
        // The middle of the picture, in a circle.
        let s = t.resolution_vec2();
        let uv = Rect::from_center_size(pos2(0.5, 0.5), Vec2::splat(s.min_elem()) / s);
        p.add(eframe::egui::epaint::RectShape::filled(Rect::from_center_size(c, Vec2::splat(r * 2.0)), CornerRadius::same(r.min(255.0) as u8), Color32::WHITE).with_texture(t.id(), uv));
        true
    })
}

pub fn paint_avatar(p: &Painter, c: Pos2, r: f32, seed: u32, frame: u8, animated: bool) {
    let motion = lively(p, c, r);
    if paint_face(p, c, r, seed) { if frame > 0 { paint_frame(p, c, r, frame, if motion { animate(p.ctx()); now(p.ctx()) } else { 0.6 }) } return }
    let tm = if motion { now(p.ctx()) } else { 0.6 };
    let mut off = Vec2::ZERO;
    let mut blink = false;
    if animated && motion {
        blink = (tm + seed as f32).rem_euclid(3.4) < 0.14;
        off.y = (tm * 1.8 + seed as f32).sin() * r * 0.03;
        animate(p.ctx());
    }
    let id = tex(p.ctx(), Key::Critter(seed, blink));
    p.image(id, Rect::from_center_size(c + off, Vec2::splat(r * 2.0)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    if frame > 0 {
        paint_frame(p, c, r, frame, tm);
        if motion { animate(p.ctx()) }
    }
}

fn paint_frame(p: &Painter, c: Pos2, r: f32, frame: u8, tm: f32) {
    let pl = pal();
    let at = |a: f32, d: f32| c + vec2(a.cos(), a.sin()) * d;
    match frame {
        1 => {
            p.circle_stroke(c, r * 1.08, Stroke::new((r * 0.05).max(1.0), Color32::from_rgb(74, 52, 84)));
            let n = 10;
            for i in 0..n {
                let a = i as f32 / n as f32 * TAU;
                let on = ((tm * 2.0 + i as f32 * 1.9).sin() * 0.5 + 0.5) * 0.7 + 0.3;
                let col = [pl.accent, pl.rose, pl.sky][i % 3];
                p.circle_filled(at(a, r * 1.09), r * 0.20, alpha(col, 0.22 * on));
                p.circle_filled(at(a, r * 1.09), r * 0.085, mix(Color32::from_rgb(70, 50, 60), col, on));
            }
        }
        2 => {
            p.circle_stroke(c, r * 1.12, Stroke::new(1.0, alpha(pl.violet, 0.55)));
            for (i, col) in [pl.violet, pl.sky, pl.accent].into_iter().enumerate() {
                let a = tm * (0.9 - i as f32 * 0.22) + i as f32 * 2.1;
                p.circle_filled(at(a, r * 1.12), r * (0.12 - i as f32 * 0.02), col);
            }
        }
        3 => {
            let leaf = Color32::from_rgb(110, 176, 112);
            p.circle_stroke(c, r * 1.06, Stroke::new((r * 0.05).max(1.0), Color32::from_rgb(74, 112, 74)));
            for i in 0..13 {
                let a = i as f32 / 13.0 * TAU + (tm * 0.9 + i as f32).sin() * 0.03;
                let q = at(a, r * if i % 2 == 0 { 1.13 } else { 1.0 });
                p.circle_filled(q, r * 0.115, if i % 3 == 0 { mix(leaf, Color32::WHITE, 0.25) } else { leaf });
            }
            p.circle_filled(at(0.7, r * 1.12), r * 0.10, pl.rose);
        }
        4 => {
            p.circle_stroke(c, r * 1.05, Stroke::new((r * 0.06).max(1.0), pl.accent));
            for i in 0..9 {
                let ph = (tm * 0.7 + i as f32 * 0.37).fract();
                let a = i as f32 * 2.4;
                p.circle_filled(at(a, r * (1.05 + ph * 0.32)), r * 0.075 * (1.0 - ph), alpha(if i % 2 == 0 { pl.accent } else { pl.rose }, 1.0 - ph));
            }
        }
        5 => {
            for i in 0..36 {
                let a = i as f32 / 36.0 * TAU + tm * 0.5;
                let k = (i as f32 / 36.0 * TAU * 3.0).sin() * 0.5 + 0.5;
                p.circle_filled(at(a, r * (1.07 + 0.035 * k)), r * (0.035 + 0.035 * k), mix(pl.sky, pl.violet, k));
            }
        }
        _ => {
            for i in 0..8 {
                let a = i as f32 / 8.0 * TAU + tm * 0.12;
                let q = at(a, r * 1.11);
                p.circle_filled(q, r * 0.13, Color32::from_rgb(243, 232, 205));
                p.circle_filled(q + vec2(r * 0.26 * (i as f32 / 8.0 - 0.5), 0.0), r * 0.125, Color32::from_rgb(66, 54, 84));
            }
        }
    }
}

pub const LOOPS: [&str; 8] = ["confetti", "lamp swing", "rainy day", "bouncing dots", "sunrise", "heartbeat", "static", "campfire"];

/// Original looping stickers for the loop picker.
pub fn paint_loop(p: &Painter, rect: Rect, k: usize) {
    if !p.clip_rect().intersects(rect) { return }
    animate(p.ctx());
    let tm = if pal().motion { now(p.ctx()) } else { 1.3 };
    let p = p.with_clip_rect(rect.intersect(p.clip_rect()));
    let (w, h, c) = (rect.width(), rect.height(), rect.center());
    let bg = |a: u32| Color32::from_rgb((a >> 16) as u8, (a >> 8) as u8, a as u8);
    let fill = |x: u32| p.rect_filled(rect, 10.0, bg(x));
    let pl = [bg(0xffc145), bg(0xef7f8e), bg(0x83b8eb), bg(0x92ce92), bg(0xbaa0f2)];
    match k {
        0 => {
            fill(0x33264a);
            for i in 0..46 {
                let y = (hash(i, 1) + tm * (0.25 + hash(i, 2) * 0.35)).fract();
                let x = hash(i, 3) + (tm * 2.0 + i as f32).sin() * 0.03;
                let q = rect.min + vec2(x * w, y * h);
                p.rect_filled(Rect::from_center_size(q, vec2(6.0, 9.0 * (tm * 5.0 + i as f32).cos().abs() + 2.0)), 1.0, pl[i as usize % 5]);
            }
        }
        1 => {
            fill(0x2a1f38);
            let a = (tm * 2.2).sin() * 0.5;
            let top = pos2(c.x, rect.top());
            let q = top + vec2(a.sin(), a.cos()) * h * 0.55;
            for i in 0..5 { p.circle_filled(q, h * (0.12 + 0.09 * i as f32), alpha(pl[0], 0.09)); }
            p.line_segment([top, q], Stroke::new(2.5, bg(0x8d7a97)));
            p.circle_filled(q, h * 0.1, pl[0]);
        }
        2 => {
            fill(0x31465f);
            for i in 0..40 {
                let y = (hash(i, 4) + tm * 1.3).fract();
                let q = rect.min + vec2(hash(i, 6) * w, y * h);
                p.line_segment([q, q + vec2(-2.0, 11.0)], Stroke::new(1.5, alpha(pl[2], 0.8)));
            }
            p.circle_filled(c + vec2(-16.0, -h * 0.25), 17.0, bg(0xdfe6f0));
            p.circle_filled(c + vec2(8.0, -h * 0.3), 22.0, bg(0xdfe6f0));
            p.circle_filled(c + vec2(28.0, -h * 0.24), 15.0, bg(0xdfe6f0));
        }
        3 => {
            fill(0xffe3b8);
            for i in 0..4 {
                let y = (tm * 4.0 + i as f32 * 0.7).sin().abs();
                p.circle_filled(pos2(rect.left() + w * (0.2 + 0.2 * i as f32), rect.bottom() - 18.0 - y * h * 0.5), 11.0, pl[(i + 1) % 5]);
            }
        }
        4 => {
            let k = (tm * 0.8).sin() * 0.5 + 0.5;
            p.rect_filled(rect, 10.0, mix(bg(0x3a2a55), bg(0xf7a77c), k));
            p.circle_filled(pos2(c.x, rect.bottom() - h * (0.05 + 0.45 * k)), h * 0.2, bg(0xfff0c0));
            p.rect_filled(Rect::from_min_max(pos2(rect.left(), rect.bottom() - h * 0.24), rect.max), CornerRadius { sw: 10, se: 10, ..CornerRadius::ZERO }, bg(0x4a2d55));
        }
        5 => {
            fill(0xf6d9dd);
            let s = 1.0 + 0.16 * (tm * 6.0).sin().max(0.0);
            paint_emoji(&p, Rect::from_center_size(c, Vec2::splat(h * 0.5 * s)), "heart");
        }
        6 => {
            fill(0x221a2c);
            for y in 0..12 { for x in 0..18 {
                let g = hash(x + (tm * 14.0) as i32 * 7, y * 3 + (tm * 14.0) as i32);
                p.rect_filled(Rect::from_min_size(rect.min + vec2(x as f32 * w / 18.0, y as f32 * h / 12.0), vec2(w / 18.0, h / 12.0)), 0.0, Color32::from_gray((g * 190.0) as u8).gamma_multiply(0.6));
            } }
        }
        _ => {
            fill(0x201729);
            for i in 0..26 {
                let ph = (tm * 0.9 + hash(i, 9)).fract();
                let x = (hash(i, 7) - 0.5) * 44.0 * (1.0 - ph);
                p.circle_filled(pos2(c.x + x, rect.bottom() - 22.0 - ph * h * 0.55), 9.0 * (1.0 - ph), alpha(mix(pl[0], bg(0xe85d3c), ph), 0.8));
            }
            p.line_segment([pos2(c.x - 26.0, rect.bottom() - 12.0), pos2(c.x + 26.0, rect.bottom() - 20.0)], Stroke::new(7.0, bg(0x7a4b35)));
            p.line_segment([pos2(c.x - 26.0, rect.bottom() - 20.0), pos2(c.x + 26.0, rect.bottom() - 12.0)], Stroke::new(7.0, bg(0x5d3728)));
        }
    }
}

pub const STICKERS: [(&str, u32, &str); 12] = [("Hello", 5, "wave"), ("Love it", 12, "heart"), ("Party", 21, "tada"), ("Need coffee", 32, "coffee"), ("Nice", 60, "thumbsup"), ("Hm?", 71, "question"), ("On fire", 83, "fire"), ("Won it", 104, "trophy"), ("Good night", 97, "moon"), ("Snack time", 131, "cookie"), ("Making things", 142, "hammer"), ("Idea", 157, "bulb")];

/// A porch critter with a prop, cut out with a white edge.
pub fn paint_sticker(p: &Painter, rect: Rect, k: usize) {
    if !p.clip_rect().intersects(rect) { return }
    let (_, seed, prop) = STICKERS[k % STICKERS.len()];
    let t = if pal().motion { animate(p.ctx()); now(p.ctx()) + k as f32 } else { 0.0 };
    let s = rect.width().min(rect.height());
    let c = rect.center() + vec2(-s * 0.06, -s * 0.05 + (t * 2.4).sin() * s * 0.018);
    let q = c + vec2(s * 0.30, s * 0.30);
    let e = s * 0.40 * (1.0 + 0.05 * (t * 3.1).sin());
    for (a, rad) in [(c, s * 0.40), (q, e * 0.62)] { p.circle_filled(a + vec2(0.0, s * 0.015), rad, Color32::from_black_alpha(45)); }
    for (a, rad) in [(c, s * 0.40), (q, e * 0.62)] { p.circle_filled(a, rad, Color32::WHITE); }
    paint_avatar(p, c, s * 0.365, seed, 0, true);
    p.circle_filled(q, e * 0.62, Color32::WHITE);
    paint_emoji(p, Rect::from_center_size(q, Vec2::splat(e)), prop);
}

/// Corner radii of the lit-doorway shape used for communities.
pub fn arch(w: f32) -> CornerRadius {
    let top = (w * 0.5).min(255.0) as u8;
    let low = (w * 0.2).min(255.0) as u8;
    CornerRadius { nw: top, ne: top, sw: low, se: low }
}

/// The app mark: a lamp shining inside a doorway.
pub fn paint_mark(p: &Painter, rect: Rect, lit: bool) {
    let pl = pal();
    let w = rect.width();
    p.rect_filled(rect, arch(w), if lit { pl.accent } else { pl.raised });
    let ink = if lit { pl.accent_ink } else { pl.accent };
    let c = pos2(rect.center().x, rect.top() + rect.height() * 0.50);
    p.line_segment([pos2(c.x, rect.top() + rect.height() * 0.14), c], Stroke::new(w * 0.05, ink));
    p.add(egui::Shape::convex_polygon(vec![c + vec2(-w * 0.09, -w * 0.04), c + vec2(w * 0.09, -w * 0.04), c + vec2(w * 0.23, w * 0.15), c + vec2(-w * 0.23, w * 0.15)], ink, Stroke::NONE));
    p.circle_filled(c + vec2(0.0, w * 0.19), w * 0.075, ink);
}

pub fn app_icon() -> egui::IconData {
    let img = render(128, 128, 3, |u, v| {
        let (x, y) = (u - 0.5, v);
        let door = if y < 0.44 { (x * x + (y - 0.44).powi(2)).sqrt() < 0.40 } else { x.abs() < 0.40 && y < 0.96 };
        if !door { return [0.0; 4]; }
        let shade = y > 0.42 && y < 0.64 && x.abs() < 0.08 + (y - 0.42) * 0.62;
        let ink = (x.abs() < 0.018 && y < 0.45) || shade || (x * x + (y - 0.68).powi(2)).sqrt() < 0.065;
        let c = if ink { rgb(0x2b1c06) } else { rgb(0xffc145) };
        [c[0], c[1], c[2], 1.0]
    });
    egui::IconData { rgba: img.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect(), width: 128, height: 128 }
}

