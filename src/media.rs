//! Real files: loading, saving to Downloads, and pictures shown in chat.
use eframe::egui::{Color32, ColorImage};
use crate::views::crop::{Cut, For};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

pub struct Pic { pub id: u64, pub name: String, pub img: Arc<ColorImage>, pub src: Src, /// Moving pictures: each frame and how long it shows, in milliseconds.
    pub frames: Vec<(Arc<ColorImage>, u32)> }
impl PartialEq for Pic { fn eq(&self, o: &Self) -> bool { self.id == o.id } }

#[derive(Clone)]
pub enum Src { Path(PathBuf), Bytes(Arc<Vec<u8>>) }

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct FileRef { pub name: String, #[serde(with = "crate::keep::src")] pub src: Src, pub len: u64, /// Too big to copy to everyone: it stays with whoever shared it, and this is how it is known.
    #[serde(default)] pub big: Option<[u8; 32]>, /// An attachment that may not be on this computer at the moment.
    #[serde(skip)] pub far: Option<Arc<Far>> }

/// What is known about an attachment before it is here.
pub struct Far { pub to: crate::live::To, pub by: usize, pub hash: [u8; 32], pub kind: porchlight_core::FileKind }

/// Only these are ever opened in another program. The name comes from a friend, so it could say anything.
pub fn is_video(name: &str) -> bool { matches!(Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default().as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "wmv") }

impl FileRef {
    pub fn text(name: &str, body: &str) -> Self { Self { name: name.into(), len: body.len() as u64, src: Src::Bytes(Arc::new(body.as_bytes().to_vec())), big: None, far: None } }
    pub fn size(&self) -> String { size(self.len) }
}
pub fn size(n: u64) -> String {
    match n { n if n < 1024 => format!("{n} bytes"), n if n < 1 << 20 => format!("{:.0} KB", n as f64 / 1024.0), n if n < 1 << 30 => format!("{:.1} MB", n as f64 / 1048576.0), n => format!("{:.2} GB", n as f64 / 1073741824.0) }
}

/// What the full-size viewer shows.
#[derive(Clone, PartialEq)]
pub enum Med { Scene(u8), /// A clip and how many seconds it runs.
    Video(u8, u32), Loop(usize), Pic(Arc<Pic>) }

pub enum Loaded { Pic(Arc<Pic>), Video(FileRef), File(FileRef) }

/// Results sent back from worker threads.
pub enum Back { Files(String, Vec<Loaded>), Note(String), /// An attachment from a friend is ready to show.
    Opened(crate::live::To, [u8; 32], Option<crate::data::Att>), Face([u8; 32], Arc<Pic>), /// A picture for my profile is ready, as a file and to look at.
    MyFace(Result<(Vec<u8>, Arc<Pic>), String>), /// Somebody chose a picture, and it can be put in its frame.
    Chosen(For, Result<Raw, String>), /// One for a server is cut out.
    Look(For, Result<Arc<Pic>, String>), Song(Result<(String, String, String), String>), Update(crate::update::Heard), /// Big files have been read through, so the message can go.
    Offered(Box<Held>), /// A picture in full size, for the viewer.
    Large(u64, Arc<Pic>), /// What attachments take up, and what was removed to stay below the limit.
    Room(porchlight_core::store::Usage), /// What a search has found so far, and whether it is done.
    Hits(u64, Vec<crate::views::find::Found>, bool) }

/// A message that waited for its big files.
pub struct Held { pub to: crate::live::To, pub text: String, pub att: Vec<crate::data::Att>, pub reply: Option<usize>, pub quotes: Vec<(String, usize)>, pub done: Vec<(PathBuf, Result<([u8; 32], u64), String>)> }

static NEXT: AtomicU64 = AtomicU64::new(1);
/// Longest side in a chat. The original file is untouched: it is what gets downloaded, and what the viewer opens.
pub const MAX: u32 = 1024;
/// Longest side in the viewer.
const LARGE: u32 = 3072;
/// What all frames of one moving picture may take up in memory.
const MOVING: usize = 40 << 20;

fn picture(name: String, im: image::DynamicImage, src: Src) -> Arc<Pic> { sized(name, im, src, MAX) }
fn sized(name: String, mut im: image::DynamicImage, src: Src, most: u32) -> Arc<Pic> {
    if im.width().max(im.height()) > most { im = im.thumbnail(most, most) }
    let im = im.to_rgba8();
    let img = ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], im.as_raw());
    Arc::new(Pic { id: NEXT.fetch_add(1, Ordering::Relaxed), name, img: Arc::new(img), src, frames: vec![] })
}

fn decode(path: &Path) -> Option<image::DynamicImage> {
    use image::ImageDecoder;
    let mut r = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    r.limits(limits(16_384));
    let mut d = r.into_decoder().ok()?;
    let turn = d.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut im = image::DynamicImage::from_decoder(d).ok()?;
    im.apply_orientation(turn);
    Some(im)
}

/// Frames of a GIF. A long one gets smaller first and then has fewer of them, rather than being cut short, so that none
/// can fill the memory.
fn frames(path: &Path) -> Option<Vec<(Arc<ColorImage>, u32)>> { some_frames(path, 8192, 3000, |im| im) }
/// At most `count` of them, each cut to size by `part` while it is still as large as in the file.
fn some_frames(path: &Path, widest: u32, count: usize, part: impl Fn(image::DynamicImage) -> image::DynamicImage) -> Option<Vec<(Arc<ColorImage>, u32)>> {
    use image::AnimationDecoder;
    let mut d = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?)).ok()?;
    image::ImageDecoder::set_limits(&mut d, limits(widest)).ok()?;
    let start = std::time::Instant::now();
    let mut v: Vec<(Arc<ColorImage>, u32)> = vec![];
    let (mut every, mut size, mut side, mut turn) = (1usize, 0usize, 480u32, 0);
    let fit = |im: image::DynamicImage, side: u32| { let im = if im.width().max(im.height()) > side { im.thumbnail(side, side) } else { im }.to_rgba8(); Arc::new(ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], im.as_raw())) };
    for (k, f) in d.into_frames().map_while(Result::ok).enumerate() {
        if k >= count || start.elapsed().as_secs() >= 8 { break }
        let (a, b) = f.delay().numer_denom_ms();
        let ms = (a / b.max(1)).max(20);
        if k % every != 0 && let Some(l) = v.last_mut() { l.1 += ms; continue }
        let im = fit(part(f.into_buffer().into()), side);
        size += im.pixels().len() * 4;
        v.push((im, ms));
        if size > MOVING {
            if turn == 0 || turn == 2 {
                side = if turn == 0 { 340 } else { 240 };
                for f in &mut v { if let Some(im) = rgba(&f.0) { f.0 = fit(im.into(), side) } }
            } else {
                // Every other one goes, and the ones before them stay that much longer.
                let mut out: Vec<(Arc<ColorImage>, u32)> = vec![];
                for (n, f) in v.into_iter().enumerate() { if n % 2 == 0 { out.push(f) } else if let Some(l) = out.last_mut() { l.1 += f.1 } }
                v = out;
                every *= 2;
            }
            turn += 1;
            size = v.iter().map(|f| f.0.pixels().len() * 4).sum();
        }
    }
    (v.len() > 1).then_some(v)
}
/// The picture as large as it is of use, when it is larger than what a chat shows.
pub fn open_large(p: &Pic) -> Option<Arc<Pic>> {
    if !p.frames.is_empty() || p.img.width().max(p.img.height()) < MAX as usize { return None }
    let im = match &p.src { Src::Path(path) => decode(path)?, Src::Bytes(b) => { let mut r = image::ImageReader::new(std::io::Cursor::new(b.as_slice())).with_guessed_format().ok()?; r.limits(limits(16_384)); r.decode().ok()? } };
    Some(sized(p.name.clone(), im, p.src.clone(), LARGE))
}
impl Pic {
    /// What it takes up in memory, in bytes.
    pub fn weight(&self) -> usize { (self.img.pixels().len() + self.frames.iter().map(|f| f.0.pixels().len()).sum::<usize>()) * 4 }
}

/// The most a profile picture may weigh, and how large it is.
pub const FACE: usize = 2 << 20;
const SIDE: u32 = 256;
/// Nothing in a picture is ever run, but a small file can still claim to be huge. These are the limits.
fn limits(side: u32) -> image::Limits { let mut l = image::Limits::default(); (l.max_image_width, l.max_image_height, l.max_alloc) = (Some(side), Some(side), Some(192 << 20)); l }
fn square(im: image::DynamicImage, cut: Cut, side: u32) -> image::RgbaImage {
    let im = cut.of(&im, 1.0);
    if im.width() > side { im.resize_exact(side, side, image::imageops::FilterType::CatmullRom).to_rgba8() } else { im.to_rgba8() }
}
fn gif(raw: &[u8], cut: Cut, side: u32) -> Option<Vec<(image::RgbaImage, u32)>> {
    use image::{AnimationDecoder, ImageDecoder};
    let mut d = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(raw)).ok()?;
    d.set_limits(limits(4096)).ok()?;
    let v: Vec<_> = d.into_frames().take(120).map_while(Result::ok).map(|f| { let (a, b) = f.delay().numer_denom_ms(); (square(f.into_buffer().into(), cut, side), (a / b.max(1)).clamp(20, 10_000)) }).collect();
    (v.len() > 1).then_some(v)
}
fn no() -> String { "That isn't a picture this app can open".into() }
/// The file somebody chose for their profile, as long as it is one that can be read in a moment.
fn read_face(path: &Path) -> Result<Vec<u8>, String> {
    if std::fs::metadata(path).map_err(|_| no())?.len() > 40 << 20 { return Err("That picture is too big. Try one under 40 MB".into()) }
    std::fs::read(path).map_err(|_| no())
}
fn whole_face(raw: &[u8]) -> Result<image::DynamicImage, String> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(raw)).with_guessed_format().map_err(|_| no())?;
    r.limits(limits(12_000));
    r.decode().map_err(|_| no())
}

/// A picture somebody chose, before it is cut: where it is, how large it is, and a smaller copy to look at.
pub struct Raw { pub path: PathBuf, pub size: [u32; 2], pub pic: Arc<Pic> }
/// Open one to see which part of it should stay. It has to look like what is cut from it later, so both open it alike.
pub fn look_over(path: PathBuf, face: bool) -> Result<Raw, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (im, frames) = if face {
        let raw = read_face(&path)?;
        (whole_face(&raw)?, raw.starts_with(b"GIF8").then(|| some_frames(&path, 4096, 120, |im| im)).flatten())
    } else { (decode(&path).ok_or_else(no)?, moves(&name).then(|| frames(&path)).flatten()) };
    let size = [im.width(), im.height()];
    let mut pic = sized(name, im, Src::Path(path.clone()), 2048);
    if let Some(p) = Arc::get_mut(&mut pic) { p.frames = frames.unwrap_or_default() }
    Ok(Raw { path, size, pic })
}
fn moves(name: &str) -> bool { name.to_lowercase().ends_with(".gif") }
fn as_gif(v: impl Iterator<Item = (image::RgbaImage, u32)>) -> Option<Vec<u8>> {
    let mut out = vec![];
    let mut e = image::codecs::gif::GifEncoder::new_with_speed(&mut out, 12);
    let _ = e.set_repeat(image::codecs::gif::Repeat::Infinite);
    for (im, ms) in v { e.encode_frame(image::Frame::from_parts(im, 0, 0, image::Delay::from_numer_denom_ms(ms, 1))).ok()?; }
    drop(e);
    Some(out)
}
/// The chosen part of a picture, for a server's icon or banner. One that nobody moved stays the file it is.
pub fn make_look(path: &Path, cut: Cut, aspect: f32) -> Result<Arc<Pic>, String> {
    if cut == Cut::START { return match load(path.to_owned()) { Some(Loaded::Pic(p)) => Ok(p), _ => Err(no()) } }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut im = cut.of(&decode(path).ok_or_else(no)?, aspect);
    if im.width().max(im.height()) > MAX { im = im.thumbnail(MAX, MAX) }
    let mut raw = vec![];
    if im.color().has_alpha() { im.write_to(&mut std::io::Cursor::new(&mut raw), image::ImageFormat::Png).map_err(|_| no())? }
    else { im.to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut raw, 92)).map_err(|_| no())? }
    let frames = if moves(&name) { some_frames(path, 8192, 3000, |im| cut.of(&im, aspect)).unwrap_or_default() } else { vec![] };
    // Kept as something that moves, unless that is more than a server passes on. Then it is still after the next start.
    if !frames.is_empty() && let Some(g) = as_gif(frames.iter().filter_map(|f| Some((rgba(&f.0)?, f.1)))).filter(|g| g.len() < 3 << 20) { raw = g }
    let mut p = picture(name, im, Src::Bytes(Arc::new(raw)));
    if let Some(p) = Arc::get_mut(&mut p) { p.frames = frames }
    Ok(p)
}
fn rgba(im: &ColorImage) -> Option<image::RgbaImage> { image::RgbaImage::from_raw(im.width() as u32, im.height() as u32, im.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect()) }

/// Turn any picture into one for a profile. It is taken apart and written anew, so nothing of the old file but its
/// colours gets through to anyone.
pub fn make_face(path: &Path, cut: Cut) -> Result<(Vec<u8>, Arc<Pic>), String> {
    let raw = read_face(path)?;
    if raw.starts_with(b"GIF8") {
        for (side, skip) in [(SIDE, 1), (192, 1), (160, 2), (128, 2), (96, 3)] {
            let Some(v) = gif(&raw, cut, side) else { break };
            let out = as_gif(v.chunks(skip).map(|c| (c[0].0.clone(), c.iter().map(|x| x.1).sum()))).ok_or_else(no)?;
            if out.len() <= FACE { let p = face_of(&out).ok_or_else(no)?; return Ok((out, p)) }
        }
    }
    let im = square(whole_face(&raw)?, cut, SIDE);
    let mut out = std::io::Cursor::new(vec![]);
    im.write_to(&mut out, image::ImageFormat::Png).map_err(|_| no())?;
    let out = out.into_inner();
    let p = face_of(&out).ok_or_else(no)?;
    Ok((out, p))
}
fn face_of(raw: &[u8]) -> Option<Arc<Pic>> {
    let img = |i: &image::RgbaImage| Arc::new(ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw()));
    let (first, frames) = if raw.starts_with(b"GIF8") { let v = gif(raw, Cut::START, SIDE)?; (img(&v[0].0), v.iter().map(|f| (img(&f.0), f.1)).collect()) } else {
        // Only these two are ever made, so only these two are opened.
        if !raw.starts_with(b"\x89PNG") { return None }
        let mut r = image::ImageReader::with_format(std::io::Cursor::new(raw), image::ImageFormat::Png);
        r.limits(limits(1024));
        (img(&square(r.decode().ok()?, Cut::START, SIDE)), vec![])
    };
    Some(Arc::new(Pic { id: NEXT.fetch_add(1, Ordering::Relaxed), name: "avatar".into(), img: first, src: Src::Bytes(Arc::new(vec![])), frames }))
}
/// A friend's profile picture.
pub fn open_face(path: &Path) -> Option<Arc<Pic>> { if std::fs::metadata(path).ok()?.len() > FACE as u64 { return None } face_of(&std::fs::read(path).ok()?) }

/// Open a picture that was kept under a name that says nothing about it.
pub fn try_open(name: &str, src: Src) -> Option<Arc<Pic>> {
    let Src::Path(path) = &src else { return None };
    let im = decode(path)?;
    let fr = if name.to_lowercase().ends_with(".gif") { frames(path).unwrap_or_default() } else { vec![] };
    let mut p = picture(name.into(), im, src);
    if let Some(p) = Arc::get_mut(&mut p) { p.frames = fr }
    Some(p)
}
/// The same, with something to stand in for one that is gone.
pub fn open(name: &str, src: Src) -> Arc<Pic> { try_open(name, src.clone()).unwrap_or_else(|| picture(name.into(), image::RgbaImage::from_pixel(16, 9, image::Rgba([70, 60, 80, 255])).into(), src)) }

pub fn load(path: PathBuf) -> Option<Loaded> {
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() { return None }
    let name = path.file_name()?.to_string_lossy().into_owned();
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp") && let Some(im) = decode(&path) { 
        let fr = if ext == "gif" { frames(&path).unwrap_or_default() } else { vec![] };
        let mut p = picture(name, im, Src::Path(path));
        if let Some(p) = Arc::get_mut(&mut p) { p.frames = fr }
        return Some(Loaded::Pic(p));
    }
    let f = FileRef { name, len: meta.len(), src: Src::Path(path), big: None, far: None };
    Some(if is_video(&f.name) { Loaded::Video(f) } else { Loaded::File(f) })
}

pub fn png(img: &ColorImage) -> Vec<u8> {
    let raw: Vec<u8> = img.pixels().iter().flat_map(|p: &Color32| p.to_srgba_unmultiplied()).collect();
    let mut out = std::io::Cursor::new(vec![]);
    let _ = image::write_buffer_with_format(&mut out, &raw, img.width() as u32, img.height() as u32, image::ColorType::Rgba8, image::ImageFormat::Png);
    out.into_inner()
}

pub fn pasted(img: &ColorImage) -> Option<Arc<Pic>> {
    let raw: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
    let im = image::RgbaImage::from_raw(img.width() as u32, img.height() as u32, raw)?;
    Some(picture("pasted-picture.png".into(), im.into(), Src::Bytes(Arc::new(png(img)))))
}

/// Save into Downloads without replacing anything already there.
pub fn save(name: &str, src: &Src) -> std::io::Result<PathBuf> {
    let dir = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&dir)?;
    let name = Path::new(name).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or("file".into());
    let (stem, ext) = match name.rsplit_once('.') { Some((a, b)) if !a.is_empty() => (a.to_owned(), format!(".{b}")), _ => (name.clone(), String::new()) };
    let mut to = dir.join(&name);
    let mut n = 1;
    while to.exists() { to = dir.join(format!("{stem} ({n}){ext}")); n += 1 }
    match src { Src::Path(p) => { std::fs::copy(p, &to)?; } Src::Bytes(b) => std::fs::write(&to, b.as_slice())? }
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;
    #[test]
    fn a_face_is_made_anew_and_bombs_do_not_go_off() {
        let dir = std::env::temp_dir().join(format!("porchlight-face-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let put = |n: &str, b: &[u8]| { let p = dir.join(n); std::fs::write(&p, b).unwrap(); p };
        // Something hidden behind the picture does not survive, and neither does the text in it.
        let mut raw = png(&ColorImage::filled([900, 500], Color32::RED));
        raw.extend(b"<script>alert(1)</script>");
        let (out, p) = make_face(&put("a.png", &raw), Cut::START).unwrap();
        assert_eq!((p.img.width(), p.img.height()), (256, 256));
        assert!(!out.windows(8).any(|w| w == b"<script>"));
        let mut g = vec![];
        { let mut e = image::codecs::gif::GifEncoder::new(&mut g); for k in 0..6u8 { e.encode_frame(image::Frame::from_parts(image::RgbaImage::from_pixel(400, 300, image::Rgba([k * 40, 90, 200, 255])), 0, 0, image::Delay::from_numer_denom_ms(80, 1))).unwrap(); } }
        let (out, p) = make_face(&put("b.gif", &g), Cut::START).unwrap();
        assert_eq!(p.frames.len(), 6);
        assert!(open_face(&put("c", &out)).is_some());
        // A tiny file that says it is 60000 by 60000.
        let mut bomb = png(&ColorImage::filled([2, 2], Color32::RED));
        bomb[16..24].copy_from_slice(&[0, 0, 0xEA, 0x60, 0, 0, 0xEA, 0x60]);
        let crc = { let mut c = !0u32; for b in &bomb[12..29] { c ^= *b as u32; for _ in 0..8 { c = if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 } } } !c };
        bomb[29..33].copy_from_slice(&crc.to_be_bytes());
        let b = put("d.png", &bomb);
        assert!(make_face(&b, Cut::START).is_err() && open_face(&b).is_none() && try_open("d.png", Src::Path(b)).is_none());
        for (n, b) in [("e.svg", &b"<svg onload='x()'/>"[..]), ("f.html", b"<script>"), ("g.gif", b"GIF89a junk")] { let p = put(n, b); assert!(make_face(&p, Cut::START).is_err() && open_face(&p).is_none()) }
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn the_chosen_part_stays() {
        let dir = std::env::temp_dir().join(format!("porchlight-cut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let put = |n: &str, b: &[u8]| { let p = dir.join(n); std::fs::write(&p, b).unwrap(); p };
        // Red on the left, blue on the right, and a green stripe between them that only the middle has.
        let paint = |x: u32, first: [u8; 3]| { let [r, g, b] = if x < 1100 { first } else if x < 1300 { [0, 255, 0] } else { [0, 0, 255] }; image::Rgba([r, g, b, 255]) };
        let all = |c: &ColorImage, want: [u8; 3]| c.pixels().iter().all(|p| p.to_array()[..3].iter().zip(want).all(|(a, b)| a.abs_diff(b) < 12));
        let still = put("a.png", &{ let mut o = std::io::Cursor::new(vec![]); image::RgbaImage::from_fn(2400, 1000, |x, _| paint(x, [255, 0, 0])).write_to(&mut o, image::ImageFormat::Png).unwrap(); o.into_inner() });
        let raw = look_over(still.clone(), true).unwrap();
        assert_eq!((raw.size, raw.pic.img.width()), ([2400, 1000], 2048));
        let (left, right) = (Cut { zoom: 1.0, at: vec2(0.0, 0.5) }, Cut { zoom: 3.0, at: vec2(1.0, 0.2) });
        for (cut, want) in [(left, [255, 0, 0]), (right, [0, 0, 255])] {
            let (out, p) = make_face(&still, cut).unwrap();
            assert!(p.img.resolution() == [256, 256] && all(&p.img, want) && out.len() <= FACE);
            // The banner has the part and its shape, small enough for a chat, and others can open what they get.
            let aspect = For::Banner(0).aspect();
            let b = make_look(&still, cut, aspect).unwrap();
            assert!(b.img.width() <= MAX as usize && (b.img.width() as f32 / b.img.height() as f32 / aspect - 1.0).abs() < 0.02);
            if cut == right { assert!(all(&b.img, want)) }
            let Src::Bytes(sent) = &b.src else { panic!("kept the whole file") };
            assert_eq!(try_open("picture", Src::Path(put("b", sent))).unwrap().img.resolution(), b.img.resolution());
        }
        // Nobody moved it: the same as ever, down to the file.
        assert!(matches!(&make_look(&still, Cut::START, 1.0).unwrap().src, Src::Path(p) if *p == still));
        let mut g = vec![];
        { let mut e = image::codecs::gif::GifEncoder::new_with_speed(&mut g, 10); for k in 0..5u8 { e.encode_frame(image::Frame::from_parts(image::RgbaImage::from_fn(2400, 1000, |x, _| paint(x, [50 * k, 0, 200])), 0, 0, image::Delay::from_numer_denom_ms(80, 1))).unwrap(); } }
        let moving = put("c.gif", &g);
        assert_eq!(look_over(moving.clone(), true).unwrap().pic.frames.len(), 5);
        let (out, p) = make_face(&moving, left).unwrap();
        let b = make_look(&moving, left, 1.0).unwrap();
        assert!(out.starts_with(b"GIF8") && out.len() <= FACE && p.frames.len() == 5 && b.frames.len() == 5);
        for v in [&p.frames, &b.frames] { for (k, f) in v.iter().enumerate() { assert!(f.1 == 80 && all(&f.0, [50 * k as u8, 0, 200]), "frame {k}") } }
        // It still moves after a restart.
        let Src::Bytes(kept) = &b.src else { panic!("kept the whole file") };
        assert_eq!(try_open("c.gif", Src::Path(put("d", kept))).unwrap().frames.len(), 5);
        // Broken, and far too large.
        let big = dir.join("big.png");
        std::fs::File::create(&big).unwrap().set_len(41 << 20).unwrap();
        for (p, face) in [(put("e.png", b"no picture"), true), (put("f.png", b"no picture"), false), (dir.join("gone.png"), true)] { assert_eq!(look_over(p, face).err(), Some(no())) }
        assert!(look_over(big, true).err().unwrap().contains("too big"));
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn loads_and_saves_without_overwriting() {
        let dir = std::env::temp_dir().join("porchlight-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b, c) = (dir.join("a.png"), dir.join("b.txt"), dir.join("c.mp4"));
        std::fs::write(&a, png(&ColorImage::filled([30, 20], Color32::RED))).unwrap();
        std::fs::write(&b, "hello").unwrap();
        std::fs::write(&c, "x").unwrap();
        let Some(Loaded::Pic(p)) = load(a) else { panic!("picture") };
        assert_eq!((p.img.width(), p.img.height()), (30, 20));
        assert!(matches!(load(c), Some(Loaded::Video(_))));
        let Some(Loaded::File(f)) = load(b) else { panic!("file") };
        let (x, y) = (save(&f.name, &f.src).unwrap(), save(&f.name, &f.src).unwrap());
        assert_ne!(x, y);
        assert_eq!(std::fs::read_to_string(&y).unwrap(), "hello");
        for f in [x, y] { std::fs::remove_file(f).unwrap() }
    }
}
