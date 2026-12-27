//! New versions. They come from the releases page on GitHub, and only when somebody asks for them.
//! Every release has a list of its files and their checksums, `SHA256SUMS`, signed with a key that only the release
//! workflow has. The signature is ML-DSA-87 (FIPS 204), which quantum computers can't forge either. Whoever takes over
//! the page can take a file away, but not put another one in its place.
use crate::app::App;
use crate::media::Back;
use eframe::egui::Context;
use ml_dsa::{MlDsa87, Signature, Verifier, VerifyingKey, pkcs8::DecodePublicKey};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Whose releases to look at, by the number GitHub gives a project. Its name can change, this cannot, and nobody else can
/// take it over by picking an old name.
const PROJECT: u64 = 1507981071;
/// The file for this kind of computer. Nothing is made for the others.
const FILE: &str = if cfg!(windows) { "porchlight-windows.exe" } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) { "porchlight-arch-x86_64" } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) { "porchlight-arch-aarch64" } else { "" };
const LIST: &str = "SHA256SUMS";
const SEAL: &str = "SHA256SUMS.sig";
/// The public half of the key that signs releases. A copy of the app only ever trusts the one it was built with.
const KEY: &[u8] = include_bytes!("../assets/release-key.der");

#[derive(Clone, PartialEq, Debug)]
pub struct New { pub version: String, pub notes: String, url: String, size: u64, sum: String }
/// A newer version on the page, before its signature has been looked at.
#[derive(Clone, PartialEq, Debug)]
struct Page { version: String, notes: String, url: String, size: u64, list: String, seal: String }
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

fn read(raw: &[u8], have: &str) -> Result<Option<Page>, String> {
    let v: serde_json::Value = serde_json::from_slice(raw).map_err(|_| "GitHub sent something odd. Try again later")?;
    let version = v["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_owned();
    if !newer(&version, have) { return Ok(None) }
    let find = |name: &str| v["assets"].as_array().into_iter().flatten().find(|a| a["name"] == name);
    let link = |a: &serde_json::Value| a["browser_download_url"].as_str().filter(|u| u.starts_with("https://github.com/")).map(str::to_owned);
    let a = find(FILE).ok_or("The new version isn't ready for this kind of computer yet. Try again later")?;
    let (Some(url), Some(list), Some(seal)) = (link(a), find(LIST).and_then(link), find(SEAL).and_then(link)) else { return Err(UNSURE.into()) };
    Ok(Some(Page { version, notes: v["body"].as_str().unwrap_or("").chars().filter(|c| !c.is_control() || *c == '\n').take(1500).collect(), url, size: a["size"].as_u64().unwrap_or(0).min(400 << 20), list, seal }))
}

const UNSURE: &str = "The new version can't be checked, so it won't be installed";
/// The checksum of our file, once the list is known to be ours and for this version. The version is part of what is
/// signed, so that an old release can't be passed off as a new one.
fn vouched(key: &[u8], list: &[u8], seal: &[u8], version: &str, file: &str) -> Result<String, String> {
    if !sealed(key, list, seal) { return Err("The new version isn't signed by the people who make Porchlight, so it won't be installed".into()) }
    let list = std::str::from_utf8(list).map_err(|_| UNSURE)?;
    if list.lines().next() != Some(&format!("# Porchlight {version}")) { return Err(UNSURE.into()) }
    let sum = list.lines().find_map(|l| l.split_once("  ").filter(|(_, f)| *f == file)).map(|(s, _)| s).ok_or(UNSURE)?;
    if sum.len() != 64 { return Err(UNSURE.into()) }
    Ok(sum.to_owned())
}
fn sealed(key: &[u8], what: &[u8], seal: &[u8]) -> bool {
    let (Ok(k), Ok(s)) = (VerifyingKey::<MlDsa87>::from_public_key_der(key), Signature::<MlDsa87>::try_from(seal)) else { return false };
    k.verify(what, &s).is_ok()
}

/// Look at the page, and at the signature of what is there.
fn look() -> Result<Option<New>, String> {
    let get = |url: &str, most| crate::juke::fetch(url, most).map_err(|e| if e == "status 404" { "No versions have been published yet".to_owned() } else { "Couldn't reach GitHub. Check your connection and try again".into() });
    let Some(p) = read(&get(&format!("https://api.github.com/repositories/{PROJECT}/releases/latest"), 1 << 20)?, VERSION)? else { return Ok(None) };
    let sum = vouched(KEY, &get(&p.list, 64 << 10)?, &get(&p.seal, 64 << 10)?, &p.version, FILE)?;
    Ok(Some(New { version: p.version, notes: p.notes, url: p.url, size: p.size, sum }))
}

fn get(n: &New, part: impl FnMut(f32)) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let a: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(1800))).https_only(true).user_agent("Porchlight").build().into();
    let mut r = a.get(&n.url).call().map_err(|_| broke("no connection"))?;
    save(r.body_mut().with_config().limit(400 << 20).reader(), n, &exe, part)
}
fn broke(e: &str) -> String { format!("The download didn't work: {e}") }
/// Put it next to the app, and keep it only if it is what was signed.
fn save(mut body: impl Read, n: &New, exe: &Path, mut part: impl FnMut(f32)) -> Result<(), String> {
    let new = exe.with_extension("new");
    let mut f = std::fs::File::create(&new).map_err(|e| format!("Couldn't save next to the app: {e}"))?;
    let (mut h, mut b, mut have) = (Sha256::new(), vec![0u8; 128 << 10], 0u64);
    loop {
        let k = body.read(&mut b).map_err(|_| broke("the connection broke"))?;
        if k == 0 { break }
        h.update(&b[..k]);
        f.write_all(&b[..k]).map_err(|e| broke(&e.to_string()))?;
        have += k as u64;
        part(have as f32 / n.size.max(1) as f32);
    }
    f.sync_all().ok();
    drop(f);
    let sum: String = h.finalize().iter().map(|x| format!("{x:02x}")).collect();
    if sum != n.sum { let _ = std::fs::remove_file(&new); return Err(broke("it isn't what was signed, so it was thrown away")) }
    // It has to be allowed to start, as this one is.
    #[cfg(unix)]
    std::fs::metadata(exe).and_then(|m| std::fs::set_permissions(&new, m.permissions())).map_err(|e| broke(&e.to_string()))?;
    Ok(())
}

/// Put the new one in place of this one. A running program can be renamed on Windows, but not overwritten.
fn swap(exe: &Path) -> Result<(), String> {
    let (new, old) = (exe.with_extension("new"), exe.with_extension("old"));
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| format!("Couldn't replace the app: {e}"))?;
    if let Err(e) = std::fs::rename(&new, exe) { let _ = std::fs::rename(&old, exe); return Err(format!("Couldn't replace the app: {e}")) }
    Ok(())
}
/// What the last update left behind.
pub fn tidy() { if let Ok(e) = std::env::current_exe() { let _ = std::fs::remove_file(e.with_extension("old")); } }

impl App {
    pub fn look_for_update(&mut self, ctx: &Context) {
        self.update = Update::Looking;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Back::Update(Heard::Looked(look())));
            ctx.request_repaint();
        });
    }
    pub fn get_update(&mut self, ctx: &Context) {
        let Update::Found(n) = self.update.clone() else { return };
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
        // Asked for before the swap: on Linux the answer follows the file to its new name.
        let exe: Result<PathBuf, _> = std::env::current_exe().map_err(|e| e.to_string());
        match exe.and_then(|e| swap(&e).map(|_| e)) {
            Ok(exe) => { let _ = std::process::Command::new(exe).arg("--after-update").spawn(); crate::door::QUIT.store(true, std::sync::atomic::Ordering::Relaxed); ctx.request_repaint() }
            Err(e) => self.update = Update::Failed(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ml_dsa::{SigningKey, pkcs8::EncodePublicKey};

    fn sum(b: &[u8]) -> String { Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect() }
    /// A key of our own for trying things: the public half, and what signs with it.
    fn key(n: u8) -> (Vec<u8>, impl Fn(&str) -> Vec<u8>) {
        let k = SigningKey::<MlDsa87>::from_seed(&[n; 32].into());
        (k.expanded_key().verifying_key().to_public_key_der().unwrap().as_bytes().to_vec(), move |m: &str| k.expanded_key().sign_deterministic(m.as_bytes(), b"").unwrap().encode().to_vec())
    }

    #[test]
    fn only_newer_ones_from_the_right_place() {
        assert!(newer("0.10.0", "0.9.9") && newer("v1.0.0", "0.9.9") && !newer("0.2.0", "0.2.0") && !newer("junk", "0.1.0") && !newer("0.3", "0.2.0"));
        let j = |tag: &str, base: &str, names: &[&str]| {
            let assets: Vec<_> = names.iter().map(|n| serde_json::json!({ "name": n, "size": 5, "browser_download_url": format!("{base}/{n}") })).collect();
            serde_json::json!({ "tag_name": tag, "body": "Things", "assets": assets }).to_string().into_bytes()
        };
        // The project may move or be renamed. GitHub then gives links to the new place.
        let good = "https://github.com/somebody/renamed/releases/download/v9.0.0";
        let p = read(&j("v9.0.0", good, &["else", FILE, LIST, SEAL]), "0.2.0").unwrap().unwrap();
        assert_eq!((p.version.as_str(), p.url, p.list, p.seal), ("9.0.0", format!("{good}/{FILE}"), format!("{good}/{LIST}"), format!("{good}/{SEAL}")));
        assert_eq!(read(&j("v0.1.0", good, &[FILE, LIST, SEAL]), "0.2.0").unwrap(), None);
        assert!(read(&j("v9.0.0", "https://evil.example", &[FILE, LIST, SEAL]), "0.2.0").is_err());
        for missing in [[LIST, SEAL], [FILE, SEAL], [FILE, LIST]] { assert!(read(&j("v9.0.0", good, &missing), "0.2.0").is_err()) }
    }

    /// The workflow signs with OpenSSL and the app checks with something else, so they have to agree. The key's signature
    /// of itself was made by OpenSSL.
    #[test]
    fn the_real_key_works() {
        let seal = include_bytes!("../assets/release-key.sig");
        assert!(sealed(KEY, KEY, seal));
        assert!(!sealed(KEY, &KEY[1..], seal) && !sealed(KEY, KEY, &seal[1..]) && !sealed(KEY, KEY, b""));
    }

    #[test]
    fn only_what_was_signed() {
        let ((k, sign), (_, stranger)) = (key(1), key(2));
        let list = format!("# Porchlight 9.0.0\n{}  porchlight-other\n{}  {FILE}\n", "b".repeat(64), "a".repeat(64));
        let ask = |list: &str, seal: &[u8], v: &str, f: &str| vouched(&k, list.as_bytes(), seal, v, f);
        assert_eq!(ask(&list, &sign(&list), "9.0.0", FILE).unwrap(), "a".repeat(64));
        // Signed by somebody else, or changed afterwards.
        assert!(ask(&list, &stranger(&list), "9.0.0", FILE).is_err());
        assert!(ask(&list.replace('a', "c"), &sign(&list), "9.0.0", FILE).is_err());
        // Really ours, but for another version, or without this file.
        assert!(ask(&list, &sign(&list), "9.0.1", FILE).is_err());
        assert!(ask(&list, &sign(&list), "9.0.0", "porchlight-none").is_err());
    }

    #[test]
    fn put_in_place_only_when_it_is_right() {
        let dir = std::env::temp_dir().join(format!("porchlight-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("porchlight-app");
        std::fs::write(&exe, "old").unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&exe, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let n = New { version: "9.0.0".into(), notes: String::new(), url: String::new(), size: 3, sum: sum(b"new") };
        assert!(save(&b"bad"[..], &n, &exe, |_| ()).is_err());
        assert!(!exe.with_extension("new").exists());
        assert!(swap(&exe).is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), b"old");
        let mut seen = 0.0;
        save(&b"new"[..], &n, &exe, |f| seen = f).unwrap();
        swap(&exe).unwrap();
        assert_eq!((std::fs::read(&exe).unwrap(), std::fs::read(exe.with_extension("old")).unwrap(), seen), (b"new".to_vec(), b"old".to_vec(), 1.0));
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&exe).unwrap().permissions()) & 0o777, 0o755);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
