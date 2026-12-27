//! New versions. They come from the releases page on GitHub, and only when somebody asks for them.
use crate::app::App;
use crate::media::Back;
use eframe::egui::Context;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Whose releases to look at, by the number GitHub gives a project. Its name can change, this cannot, and nobody else can
/// take it over by picking an old name.
const PROJECT: u64 = 1507981071;
const OWNER: &str = "tkatcho";
const FILE: &str = "porchlight-windows.exe";

#[derive(Clone, PartialEq, Debug)]
pub struct New { pub version: String, pub notes: String, url: String, size: u64, sum: String }
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Update { #[default] Idle, Looking, Newest, Found(New), Getting(New, f32), Ready(String), Failed(String) }
pub enum Heard { Looked(Result<Option<New>, String>), Part(f32), Done(Result<(), String>) }

impl Update {
    pub fn heard(&mut self, h: Heard) {
        *self = match (h, std::mem::take(self)) {
            (Heard::Looked(Ok(Some(n))), _) => Update::Found(n),
            (Heard::Looked(Ok(None)), _) => Update::Newest,
            (Heard::Looked(Err(e)) | Heard::Done(Err(e)), _) => Update::Failed(e),
            (Heard::Part(f), Update::Getting(n, _)) => Update::Getting(n, f),
            (Heard::Done(Ok(())), Update::Getting(n, _)) => Update::Ready(n.version),
            (_, s) => s,
        }
    }
}

fn numbers(v: &str) -> Option<[u32; 3]> { let mut p = v.trim().trim_start_matches('v').split('.').map(|x| x.parse().ok()); let r = [p.next()??, p.next()??, p.next()??]; p.next().is_none().then_some(r) }
pub fn newer(a: &str, b: &str) -> bool { matches!((numbers(a), numbers(b)), (Some(a), Some(b)) if a > b) }

/// Whether a download is on one of our own release pages, whatever the project is called at the moment.
fn ours(url: &str) -> bool { url.strip_prefix(&format!("https://github.com/{OWNER}/")).and_then(|r| r.split_once('/')).is_some_and(|(name, r)| !name.is_empty() && r.starts_with("releases/download/") && !url.contains("..")) }
fn read(raw: &[u8], have: &str) -> Result<Option<New>, String> {
    let v: serde_json::Value = serde_json::from_slice(raw).map_err(|_| "GitHub sent something odd. Try again later")?;
    let version = v["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_owned();
    if !newer(&version, have) { return Ok(None) }
    let a = v["assets"].as_array().into_iter().flatten().find(|a| a["name"] == FILE).ok_or("The new version isn't ready for Windows yet. Try again later")?;
    let url = a["browser_download_url"].as_str().unwrap_or("").to_owned();
    let sum = a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).unwrap_or("").to_lowercase();
    // Only from our own page, and only with a checksum to hold it against.
    if !ours(&url) || sum.len() != 64 { return Err("The new version can't be checked, so it won't be installed".into()) }
    Ok(Some(New { version, notes: v["body"].as_str().unwrap_or("").chars().filter(|c| !c.is_control() || *c == '\n').take(1500).collect(), url, size: a["size"].as_u64().unwrap_or(0).min(400 << 20), sum }))
}

fn get(n: &New, mut part: impl FnMut(f32)) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = exe.with_extension("new");
    let no = |e: &str| format!("The download didn't work: {e}");
    let a: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(1800))).https_only(true).user_agent("Porchlight").build().into();
    let mut r = a.get(&n.url).call().map_err(|_| no("no connection"))?;
    let mut body = r.body_mut().with_config().limit(400 << 20).reader();
    let mut f = std::fs::File::create(&new).map_err(|e| format!("Couldn't save next to the app: {e}"))?;
    let (mut h, mut b, mut have, mut head) = (Sha256::new(), vec![0u8; 128 << 10], 0u64, vec![]);
    loop {
        let k = body.read(&mut b).map_err(|_| no("the connection broke"))?;
        if k == 0 { break }
        if head.len() < 2 { head.extend_from_slice(&b[..k.min(2)]) }
        h.update(&b[..k]);
        f.write_all(&b[..k]).map_err(|e| no(&e.to_string()))?;
        have += k as u64;
        part(have as f32 / n.size.max(1) as f32);
    }
    f.sync_all().ok();
    drop(f);
    let sum: String = h.finalize().iter().map(|x| format!("{x:02x}")).collect();
    if sum != n.sum || !head.starts_with(b"MZ") { let _ = std::fs::remove_file(&new); return Err(no("it arrived damaged, so it was thrown away")) }
    Ok(())
}

/// Put the new one in place of this one. A running program can be renamed on Windows, but not overwritten.
fn swap() -> Result<std::path::PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (new, old) = (exe.with_extension("new"), exe.with_extension("old"));
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| format!("Couldn't replace the app: {e}"))?;
    if let Err(e) = std::fs::rename(&new, &exe) { let _ = std::fs::rename(&old, &exe); return Err(format!("Couldn't replace the app: {e}")) }
    Ok(exe)
}
/// What the last update left behind.
pub fn tidy() { if let Ok(e) = std::env::current_exe() { let _ = std::fs::remove_file(e.with_extension("old")); } }

impl App {
    pub fn look_for_update(&mut self, ctx: &Context) {
        self.update = Update::Looking;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = match crate::juke::fetch(&format!("https://api.github.com/repositories/{PROJECT}/releases/latest"), 1 << 20) { Ok(b) => read(&b, VERSION), Err(e) if e == "status 404" => Err("No versions have been published yet".into()), Err(_) => Err("Couldn't reach GitHub. Check your connection and try again".into()) };
            let _ = tx.send(Back::Update(Heard::Looked(r)));
            ctx.request_repaint();
        });
    }
    pub fn get_update(&mut self, ctx: &Context) {
        let Update::Found(n) = self.update.clone() else { return };
        if !cfg!(windows) { self.update = Update::Failed("Updates by button are only for Windows so far".into()); return }
        self.update = Update::Getting(n.clone(), 0.0);
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let mut last = 0.0;
            let r = get(&n, |f| if f - last > 0.01 { last = f; let _ = tx.send(Back::Update(Heard::Part(f))); ctx.request_repaint() });
            let _ = tx.send(Back::Update(Heard::Done(r)));
            ctx.request_repaint();
        });
    }
    pub fn restart_into_update(&mut self, ctx: &Context) {
        match swap() {
            Ok(exe) => { let _ = std::process::Command::new(exe).arg("--after-update").spawn(); crate::door::QUIT.store(true, std::sync::atomic::Ordering::Relaxed); ctx.request_repaint() }
            Err(e) => self.update = Update::Failed(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_newer_ones_from_the_right_place() {
        assert!(newer("0.10.0", "0.9.9") && newer("v1.0.0", "0.9.9") && !newer("0.2.0", "0.2.0") && !newer("junk", "0.1.0") && !newer("0.3", "0.2.0"));
        let j = |tag: &str, url: &str, sum: &str| format!(r#"{{"tag_name":"{tag}","body":"Things","assets":[{{"name":"{FILE}","size":5,"digest":"{sum}","browser_download_url":"{url}"}}]}}"#);
        let (good, sum) = (format!("https://github.com/{OWNER}/ouinn/releases/download/v9.0.0/{FILE}"), format!("sha256:{}", "a".repeat(64)));
        assert_eq!(read(j("v9.0.0", &good, &sum).as_bytes(), "0.2.0").unwrap().unwrap().version, "9.0.0");
        assert_eq!(read(j("v0.1.0", &good, &sum).as_bytes(), "0.2.0").unwrap(), None);
        assert!(read(j("v9.0.0", "https://evil.example/x.exe", &sum).as_bytes(), "0.2.0").is_err());
        assert!(read(j("v9.0.0", &good, "").as_bytes(), "0.2.0").is_err());
    }
}
