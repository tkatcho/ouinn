//! Saving the window's side of things: settings, how I look, open tabs, unsent messages, and servers that live on this
//! computer. Conversations with friends are kept by the core.
use crate::app::*;
use crate::audio::Voice;
use crate::data::*;
use crate::media::{Pic, Src};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

/// Where attachments are kept, once there is a place for them.
static FILES: OnceLock<PathBuf> = OnceLock::new();
pub fn files_in(dir: PathBuf) { let _ = FILES.set(dir); }

#[derive(Serialize, Deserialize)]
enum Where { Path(PathBuf), Kept(String) }
fn away(s: &Src) -> Where {
    match s {
        Src::Path(p) => Where::Path(p.clone()),
        Src::Bytes(b) => {
            let h = blake3::hash(b).to_hex().to_string();
            if let Some(d) = FILES.get() { let to = d.join(&h); if !to.exists() { let _ = std::fs::write(to, b.as_slice()); } }
            Where::Kept(h)
        }
    }
}
fn back(w: Where) -> Src { Src::Path(match w { Where::Path(p) => p, Where::Kept(h) => FILES.get().map(|d| d.join(&h)).unwrap_or_default() }) }

pub mod src {
    use super::*;
    pub fn serialize<S: Serializer>(s: &Src, o: S) -> Result<S::Ok, S::Error> { away(s).serialize(o) }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Src, D::Error> { Where::deserialize(d).map(back) }
}
pub mod pic {
    use super::*;
    pub fn serialize<S: Serializer>(p: &Arc<Pic>, o: S) -> Result<S::Ok, S::Error> { (&p.name, away(&p.src)).serialize(o) }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<Pic>, D::Error> { let (n, w) = <(String, Where)>::deserialize(d)?; Ok(crate::media::open(&n, back(w))) }
}
pub mod maybe_pic {
    use super::*;
    pub fn serialize<S: Serializer>(p: &Option<Arc<Pic>>, o: S) -> Result<S::Ok, S::Error> { p.as_ref().map(|p| (&p.name, away(&p.src))).serialize(o) }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Arc<Pic>>, D::Error> { Ok(<Option<(String, Where)>>::deserialize(d)?.map(|(n, w)| crate::media::open(&n, back(w)))) }
}
pub mod voice {
    use super::*;
    pub fn serialize<S: Serializer>(v: &Arc<Voice>, o: S) -> Result<S::Ok, S::Error> { (v.secs, v.bars.clone(), away(&Src::Bytes(Arc::new(v.packed())))).serialize(o) }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<Voice>, D::Error> {
        let (secs, bars, w) = <(f32, Vec<f32>, Where)>::deserialize(d)?;
        let Src::Path(p) = back(w) else { return Err(D::Error::custom("no file")) };
        Ok(Voice::unpack(secs, bars, std::fs::read(p).unwrap_or_default()))
    }
}

/// Everything that is saved. Anything an older version did not have falls back to its usual value.
#[derive(Serialize, Deserialize, Default)]
#[serde(default, bound(deserialize = "'de: 'static"))]
pub struct Kept {
    pub d: Data, pub prefs: Prefs, /// Which of the people are real, by their key.
    pub keys: Vec<Option<[u8; 32]>>, pub tabs: Vec<View>, pub cur: usize, pub drafts: HashMap<String, String>, pub volumes: HashMap<usize, f32>, pub installed: Vec<(usize, usize)>, pub last_chan: HashMap<usize, usize>, pub quiet: Vec<usize>,
}

impl App {
    /// What a conversation is called here. The number of a server stands in it, so it holds when other servers go.
    pub fn key(&self, v: View) -> String { match v { View::Chan(c, ch) if c < self.d.comms.len() => format!("Chan({}, {ch})", self.d.comms[c].key), v => format!("{v:?}") } }
    /// In what is saved the place in the list stands there instead, as it always did.
    fn rekey(&self, k: &str, load: bool) -> String {
        for (c, cm) in self.d.comms.iter().enumerate() {
            let (place, own) = (format!("Chan({c}, "), format!("Chan({}, ", cm.key));
            let (from, to) = if load { (place, own) } else { (own, place) };
            if let Some(rest) = k.strip_prefix(&from) { return to + rest }
        }
        k.to_owned()
    }
    /// Everything as text, for saving. The parts are only borrowed, so this costs little.
    pub fn as_kept(&self) -> Option<Vec<u8>> {
        #[derive(Serialize)]
        struct Out<'a> { d: &'a Data, prefs: &'a Prefs, keys: &'a Vec<Option<[u8; 32]>>, tabs: &'a Vec<View>, cur: usize, drafts: HashMap<String, &'a String>, volumes: &'a HashMap<usize, f32>, installed: Vec<(usize, usize)>, last_chan: &'a HashMap<usize, usize>, quiet: Vec<usize> }
        let mut installed: Vec<_> = self.installed.iter().copied().collect();
        installed.sort();
        serde_json::to_vec(&Out { d: &self.d, prefs: &self.prefs, keys: &self.live.as_ref()?.keys, tabs: &self.tabs, cur: self.cur, drafts: self.drafts.iter().filter(|d| !d.1.trim().is_empty()).map(|(k, d)| (self.rekey(k, false), d)).collect(), volumes: &self.volumes, installed, last_chan: &self.last_chan, quiet: self.quiet.iter().copied().collect() }).ok()
    }
    pub fn take_kept(&mut self, raw: Vec<u8>) -> bool {
        // Icons and other fixed names are borrowed from the text itself, so it has to stay. It is read once per start.
        let Ok(text) = String::from_utf8(raw) else { return false };
        let k: Kept = match serde_json::from_str(Box::leak(text.into_boxed_str())) { Ok(k) => k, Err(_) => return false };
        if k.d.users.is_empty() { return false }
        self.d = k.d;
        self.prefs = k.prefs;
        self.tabs = k.tabs;
        self.cur = k.cur;
        self.drafts = k.drafts.into_iter().map(|(k, d)| (self.rekey(&k, true), d)).collect();
        self.volumes = k.volumes;
        self.installed = k.installed.into_iter().collect();
        self.last_chan = k.last_chan;
        self.quiet = k.quiet.into_iter().collect();
        if let Some(l) = &mut self.live { l.keys = k.keys }
        // Nobody is in voice when the app has just started.
        for c in self.d.comms.iter_mut().flat_map(|c| &mut c.groups).flat_map(|g| &mut g.chans) { c.voice.clear() }
        true
    }
}
