//! Real files: loading, saving to Downloads, and pictures shown in chat.
use eframe::egui::{Color32, ColorImage};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

pub struct Pic { pub id: u64, pub name: String, pub img: Arc<ColorImage>, pub src: Src, /// Moving pictures: each frame and how long it shows, in milliseconds.
    pub frames: Vec<(Arc<ColorImage>, u32)> }
impl PartialEq for Pic { fn eq(&self, o: &Self) -> bool { self.id == o.id } }

#[derive(Clone)]
pub enum Src { Path(PathBuf), Bytes(Arc<Vec<u8>>) }

#[derive(Clone)]
pub struct FileRef { pub name: String, pub src: Src, pub len: u64 }

impl FileRef {
    pub fn text(name: &str, body: &str) -> Self { Self { name: name.into(), len: body.len() as u64, src: Src::Bytes(Arc::new(body.as_bytes().to_vec())) } }
    pub fn size(&self) -> String {
        match self.len { n if n < 1024 => format!("{n} bytes"), n if n < 1 << 20 => format!("{:.0} KB", n as f64 / 1024.0), n if n < 1 << 30 => format!("{:.1} MB", n as f64 / 1048576.0), n => format!("{:.2} GB", n as f64 / 1073741824.0) }
    }
}

/// What the full-size viewer shows.
#[derive(Clone, PartialEq)]
pub enum Med { Scene(u8), /// A clip and how many seconds it runs.
    Video(u8, u32), Loop(usize), Pic(Arc<Pic>) }

pub enum Loaded { Pic(Arc<Pic>), Video(FileRef), File(FileRef) }

/// Results sent back from worker threads.
pub enum Back { Files(String, Vec<Loaded>), Note(String) }

static NEXT: AtomicU64 = AtomicU64::new(1);
/// Longest side kept in memory. The original file is untouched and is what gets downloaded.
const MAX: u32 = 2048;

fn picture(name: String, mut im: image::DynamicImage, src: Src) -> Arc<Pic> {
    if im.width().max(im.height()) > MAX { im = im.thumbnail(MAX, MAX) }
    let im = im.to_rgba8();
    let img = ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], im.as_raw());
    Arc::new(Pic { id: NEXT.fetch_add(1, Ordering::Relaxed), name, img: Arc::new(img), src, frames: vec![] })
}

fn decode(path: &Path) -> Option<image::DynamicImage> {
    use image::ImageDecoder;
    let mut d = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let turn = d.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut im = image::DynamicImage::from_decoder(d).ok()?;
    im.apply_orientation(turn);
    Some(im)
}

/// Frames of a GIF, kept small and few so a long one cannot fill memory.
fn frames(path: &Path) -> Option<Vec<(Arc<ColorImage>, u32)>> {
    use image::AnimationDecoder;
    let d = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?)).ok()?;
    let v: Vec<_> = d.into_frames().take(150).map_while(Result::ok).map(|f| {
        let (a, b) = f.delay().numer_denom_ms();
        let mut im = image::DynamicImage::from(f.into_buffer());
        if im.width().max(im.height()) > 480 { im = im.thumbnail(480, 480) }
        let im = im.to_rgba8();
        (Arc::new(ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], im.as_raw())), (a / b.max(1)).max(20))
    }).collect();
    (v.len() > 1).then_some(v)
}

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
    let f = FileRef { name, len: meta.len(), src: Src::Path(path) };
    Some(if matches!(ext.as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "wmv") { Loaded::Video(f) } else { Loaded::File(f) })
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
