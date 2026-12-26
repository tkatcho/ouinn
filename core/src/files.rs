//! Files too big to copy to everyone. They stay on the computer of whoever shares them, and friends fetch them straight
//! from there. A download that was cut off goes on where it stopped, also after a restart.
use crate::News;
use crate::log::Key;
use crate::net::{Net, hold};
use crate::store::{Res, Store};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::Notify;

const CHUNK: usize = 256 << 10;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Offer { pub path: PathBuf, pub len: u64, /// When it was last changed. A changed file is not the one that was promised.
    changed: u64 }

fn name_of(h: &[u8; 32]) -> String { format!("offer {}", data_encoding::HEXLOWER.encode(h)) }
fn stat(p: &Path) -> Option<(u64, u64)> { let m = std::fs::metadata(p).ok()?; m.is_file().then(|| (m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64))) }
fn hash(p: &Path) -> Res<[u8; 32]> { let mut h = blake3::Hasher::new(); h.update_mmap_rayon(p).map_err(|e| e.to_string())?; Ok(*h.finalize().as_bytes()) }

pub fn offer(store: &Store, path: &Path) -> Res<([u8; 32], u64)> {
    let gone = || format!("Couldn't read {}", path.file_name().unwrap_or_default().to_string_lossy());
    let (len, changed) = stat(path).ok_or_else(gone)?;
    let h = hash(path).map_err(|_| gone())?;
    if stat(path) != Some((len, changed)) { return Err("That file is still being written. Try again when it is done".into()) }
    store.put(&name_of(&h), &Offer { path: path.into(), len, changed })?;
    Ok((h, len))
}
/// `Some(None)` when it was offered but has moved or changed since.
pub fn offered(store: &Store, h: &[u8; 32]) -> Option<Option<PathBuf>> { let o: Offer = store.get(&name_of(h))?; Some((stat(&o.path) == Some((o.len, o.changed))).then_some(o.path)) }

#[derive(Clone, PartialEq, Debug)]
pub enum State { /// They are not online.
    Waiting, Going, Paused, Checking, Done(PathBuf), Failed(String) }
#[derive(Clone, PartialEq, Debug)]
pub struct Progress { pub got: u64, pub len: u64, /// Bytes a second.
    pub speed: u64, pub state: State }

#[derive(Serialize, Deserialize, Clone)]
struct Note { hash: [u8; 32], who: Key, len: u64, to: PathBuf, paused: bool, done: bool }
pub struct Get { note: Mutex<Note>, got: AtomicU64, speed: AtomicU64, state: Mutex<State>, stop: AtomicBool, poke: Notify }

fn part(to: &Path) -> PathBuf { let mut s = to.as_os_str().to_owned(); s.push(".part"); s.into() }
/// A name that any system takes, whatever a friend's computer called it.
pub fn tidy(name: &str) -> String {
    let s: String = name.rsplit(['/', '\\']).next().unwrap_or("").chars().filter(|c| !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).map(|c| if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') { '_' } else { c }).take(120).collect();
    let s = s.trim().trim_end_matches(['.', ' ']).to_owned();
    let stem = s.split('.').next().unwrap_or("").to_uppercase();
    if s.is_empty() { "file".into() } else if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT"))) { format!("_{s}") } else { s }
}
fn free(dir: &Path, name: &str) -> PathBuf {
    let (a, b) = match name.rsplit_once('.') { Some((a, b)) if !a.is_empty() => (a, format!(".{b}")), _ => (name, String::new()) };
    (0..).map(|n| dir.join(if n == 0 { name.to_owned() } else { format!("{a} ({n}){b}") })).find(|p| !p.exists() && !part(p).exists()).unwrap()
}

impl Net {
    fn jot(&self) { let v: Vec<Note> = hold(&self.gets).values().map(|g| hold(&g.note).clone()).collect(); let _ = self.store.put("gets", &v); }
    /// Pick up what was under way when the app was closed.
    pub(crate) fn go_on(self: &Arc<Self>) {
        for n in self.store.get::<Vec<Note>>("gets").unwrap_or_default() {
            let st = if n.done { if n.to.exists() { State::Done(n.to.clone()) } else { continue } } else if n.paused { State::Paused } else { State::Waiting };
            let got = if n.done { n.len } else { std::fs::metadata(part(&n.to)).map_or(0, |m| m.len()) };
            let (h, go) = (n.hash, !n.done);
            let g = Arc::new(Get { note: Mutex::new(n), got: AtomicU64::new(got), speed: AtomicU64::new(0), state: Mutex::new(st), stop: AtomicBool::new(false), poke: Notify::new() });
            hold(&self.gets).insert(h, g.clone());
            if go { self.rt.spawn(self.clone().get(g)); }
        }
    }
    pub fn fetch(self: &Arc<Self>, who: Key, hash: [u8; 32], name: &str, len: u64, dir: &Path) -> Res<()> {
        if let Some(g) = hold(&self.gets).get(&hash) && !matches!(&*hold(&g.state), State::Failed(_)) && !matches!(&*hold(&g.state), State::Done(p) if !p.exists()) { return Ok(()) }
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let old = hold(&self.gets).get(&hash).map(|g| hold(&g.note).to.clone()).filter(|t| part(t).exists());
        let to = old.unwrap_or_else(|| free(dir, &tidy(name)));
        let got = std::fs::metadata(part(&to)).map_or(0, |m| m.len());
        let g = Arc::new(Get { note: Mutex::new(Note { hash, who, len, to, paused: false, done: false }), got: AtomicU64::new(got), speed: AtomicU64::new(0), state: Mutex::new(State::Waiting), stop: AtomicBool::new(false), poke: Notify::new() });
        hold(&self.gets).insert(hash, g.clone());
        self.jot();
        self.rt.spawn(self.clone().get(g));
        Ok(())
    }
    pub fn pause(&self, h: &[u8; 32], on: bool) { let Some(g) = hold(&self.gets).get(h).cloned() else { return }; hold(&g.note).paused = on; *hold(&g.state) = if on { State::Paused } else { State::Waiting }; g.poke.notify_waiters(); self.jot() }
    pub fn cancel(&self, h: &[u8; 32]) {
        let Some(g) = hold(&self.gets).remove(h) else { return };
        g.stop.store(true, Relaxed);
        g.poke.notify_waiters();
        self.jot();
        let p = part(&hold(&g.note).to);
        // Only what was there already: a new try may soon use the same name. The writer has to let go of it first.
        if p.exists() { self.rt.spawn(async move { for _ in 0..40 { if Arc::strong_count(&g) == 1 { break } tokio::time::sleep(Duration::from_millis(100)).await } let _ = tokio::fs::remove_file(&p).await; }); }
    }
    pub fn fetching(&self, h: &[u8; 32]) -> Option<Progress> { let g = hold(&self.gets).get(h).cloned()?; let state = hold(&g.state).clone(); Some(Progress { got: g.got.load(Relaxed), len: hold(&g.note).len, speed: if state == State::Going { g.speed.load(Relaxed) } else { 0 }, state }) }

    async fn get(self: Arc<Self>, g: Arc<Get>) {
        let n = hold(&g.note).clone();
        let tmp = part(&n.to);
        let set = |s: State| *hold(&g.state) = s;
        let mut fails = 0;
        loop {
            if g.stop.load(Relaxed) { return }
            let nap = |s: u64| { let g = &g; async move { tokio::select! { _ = g.poke.notified() => {} _ = tokio::time::sleep(Duration::from_secs(s)) => {} } } };
            if hold(&g.note).paused { nap(1).await; continue }
            let have = tokio::fs::metadata(&tmp).await.map_or(0, |m| m.len());
            if have > n.len { let _ = tokio::fs::remove_file(&tmp).await; continue }
            g.got.store(have, Relaxed);
            if have < n.len || n.len == 0 {
                let conn = hold(&self.peers).get(&n.who).map(|p| p.conn.clone());
                let Some(c) = conn else { set(State::Waiting); nap(1).await; continue };
                match self.pull(&c, &g, &n, &tmp, have).await {
                    Ok(true) => {}
                    // Paused or stopped.
                    Ok(false) => continue,
                    Err(Some(why)) => { set(State::Failed(why)); return self.tell(News::File(n.hash)) }
                    Err(None) => { fails += 1; if !hold(&g.note).paused { set(State::Waiting) } nap((1 << fails.min(4)) as u64).await; continue }
                }
            }
            set(State::Checking);
            self.tell(News::File(n.hash));
            let t = tmp.clone();
            let ok = tokio::task::spawn_blocking(move || hash(&t)).await.ok().and_then(|r| r.ok()) == Some(n.hash);
            if g.stop.load(Relaxed) { return }
            if !ok { let _ = tokio::fs::remove_file(&tmp).await; g.got.store(0, Relaxed); set(State::Failed("It didn't arrive in one piece. Try again".into())); return self.tell(News::File(n.hash)) }
            let to = if n.to.exists() { free(n.to.parent().unwrap_or(Path::new(".")), &n.to.file_name().unwrap_or_default().to_string_lossy()) } else { n.to.clone() };
            if let Err(e) = tokio::fs::rename(&tmp, &to).await { set(State::Failed(format!("Couldn't save it: {e}"))); return self.tell(News::File(n.hash)) }
            { let mut x = hold(&g.note); x.done = true; x.to = to.clone(); }
            set(State::Done(to.clone()));
            self.jot();
            return self.tell(News::Got(n.hash, to));
        }
    }
    /// `Err(None)` is a connection that broke, which is worth another try.
    async fn pull(&self, c: &iroh::endpoint::Connection, g: &Get, n: &Note, tmp: &Path, from: u64) -> Result<bool, Option<String>> {
        let (mut tx, mut rx) = c.open_bi().await.map_err(|_| None)?;
        tx.write_all(&n.hash).await.map_err(|_| None)?;
        tx.write_all(&from.to_le_bytes()).await.map_err(|_| None)?;
        tx.finish().map_err(|_| None)?;
        let mut st = [0u8];
        rx.read_exact(&mut st).await.map_err(|_| None)?;
        if st[0] != 0 { return Err(Some("They moved, changed or deleted this file".into())) }
        let disk = |e: std::io::Error| Some(if e.kind() == std::io::ErrorKind::StorageFull { "Your disk is full".to_owned() } else { format!("Couldn't save it: {e}") });
        if g.stop.load(Relaxed) { return Ok(false) }
        let mut f = tokio::fs::OpenOptions::new().create(true).append(true).open(tmp).await.map_err(disk)?;
        if !hold(&g.note).paused { *hold(&g.state) = State::Going }
        self.tell(News::File(n.hash));
        let (mut have, mut mark, mut at) = (from, from, Instant::now());
        while have < n.len {
            if g.stop.load(Relaxed) || hold(&g.note).paused { let _ = f.flush().await; return Ok(false) }
            let got = tokio::select! { x = rx.read_chunk(CHUNK) => x, _ = g.poke.notified() => { let _ = f.flush().await; return Ok(false) } };
            let Some(b) = got.map_err(|_| None)? else { break };
            have += b.len() as u64;
            if have > n.len { return Err(Some("It isn't the file that was promised".into())) }
            f.write_all(&b).await.map_err(disk)?;
            g.got.store(have, Relaxed);
            let t = at.elapsed();
            if t > Duration::from_millis(700) {
                let now = ((have - mark) as f64 / t.as_secs_f64()) as u64;
                let old = g.speed.load(Relaxed);
                g.speed.store(if old == 0 { now } else { (old * 2 + now) / 3 }, Relaxed);
                (mark, at) = (have, Instant::now());
            }
        }
        f.flush().await.map_err(disk)?;
        if have == n.len { Ok(true) } else { Err(None) }
    }

    /// Give a friend the rest of a big file. That it belongs to our conversation has been checked.
    pub(crate) async fn pour(&self, who: Key, mut tx: iroh::endpoint::SendStream, h: [u8; 32], from: u64) -> Option<()> {
        let path = offered(&self.store, &h).flatten().or_else(|| self.store.has_file(&h).then(|| self.store.file(&h)));
        let Some(path) = path else { tx.write_all(&[1]).await.ok()?; tx.finish().ok()?; let _ = tx.stopped().await; return None };
        let mut f = tokio::fs::File::open(&path).await.ok()?;
        f.seek(std::io::SeekFrom::Start(from)).await.ok()?;
        // Messages, voices and pictures go first.
        let _ = tx.set_priority(-1);
        tx.write_all(&[0]).await.ok()?;
        let mut b = vec![0u8; CHUNK];
        let mut best = u32::MAX;
        loop {
            let n = f.read(&mut b).await.ok()?;
            if n == 0 { break }
            // A full line makes voices late, so hold back a little while somebody talks.
            if !hold(&self.line).is_empty() {
                for _ in 0..10 { let trip = self.path(&who).map_or(0, |p| p.1); best = best.min(trip); if trip <= best + 40 || hold(&self.line).is_empty() { break } tokio::time::sleep(Duration::from_millis(15)).await }
            }
            tx.write_all(&b[..n]).await.ok()?;
        }
        tx.finish().ok()?;
        let _ = tx.stopped().await;
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_from_others_are_harmless() {
        for (a, b) in [("../../evil.exe", "evil.exe"), ("C:\\Windows\\x.dll", "x.dll"), ("a<b>:c?.txt", "a_b__c_.txt"), ("con.txt", "_con.txt"), ("..", "file"), ("", "file"), ("movie.mkv", "movie.mkv")] { assert_eq!(tidy(a), b) }
    }
}
