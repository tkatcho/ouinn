//! Porchlight without a window: who I am, who my friends are, what was said, and the connections between us.
//! Nothing in here draws anything, so a program without a window can be built on the same thing.
pub mod files;
pub mod log;
mod pace;
mod net;
pub mod page;
pub mod show;
pub mod space;
pub mod store;
pub mod voice;

pub use log::{Conv, Entry, FileKind, Key, Part, Ref, Said, What, read, read_as, talk};
pub use net::{Stay, Step};
pub use page::{Reader, Span};
pub use space::Space;
pub use store::{Bond, Friend};
pub use iroh::SecretKey;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use store::{Res, Store};

/// Attachments up to this size are copied to everyone in the conversation.
pub const SMALL: u64 = 25 << 20;

/// What a call says besides the voices.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Call { Ring(u64), Take(u64), End(u64), /// Muted, and deafened.
    Mine(bool, bool), /// Whether I am sharing a screen, and showing my camera.
    Showing(bool, bool), /// Which voice room I am in.
    Here(Option<(Conv, u64)>), /// Which server's jukebox I am listening to.
    Tuned(Option<Conv>) }

/// How much of a hurry there is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hurry { None, /// Someone wrote something.
    Message, /// Someone is calling.
    Ring }

/// Something happened that the window may want to show.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// The list of friends, or how one of them looks, changed.
    Friends, /// Connected or not.
    Online(Key, bool), /// New entries in the conversation with this person.
    Said(Key, Vec<Entry>), /// They have everything of mine up to this number.
    Has(Key, u64), Typing(Key), /// An attachment arrived.
    File([u8; 32]), /// Nobody who is online could give me this attachment.
    NoFile([u8; 32]), /// A big file is complete, and this is where it is.
    Got([u8; 32], PathBuf), Call(Key, Call), /// Something small and passing that only the window knows about, like a line drawn on a screen.
    Extra(Key, Vec<u8>), /// New entries in a server.
    Space(Conv, Vec<Entry>), /// Someone asks me into a server.
    Invited(Key, Conv), TypingIn(Conv, u64, Key), /// Whether friends can reach me at all.
    Reach(bool) }

#[derive(Clone, Default)]
pub struct Opts { /// Stay on this computer and find each other through a folder. For tests.
    pub folder: Option<PathBuf> }

pub struct Core { pub store: Arc<Store>, me: SecretKey, net: Arc<net::Net>, news: Receiver<News>, rt: Option<tokio::runtime::Runtime> }

pub fn now() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64) }

const CODE: &str = "porch-";
const SECRET: &str = "porch-secret-";
fn spell(prefix: &str, k: &[u8; 32]) -> String {
    let mut v = k.to_vec();
    v.extend(&blake3::hash(&[prefix.as_bytes(), k].concat()).as_bytes()[..3]);
    prefix.to_owned() + &data_encoding::BASE32_NOPAD.encode(&v).to_lowercase()
}
fn unspell(prefix: &str, s: &str) -> Option<[u8; 32]> {
    let s: String = s.split_whitespace().collect::<String>().to_lowercase();
    let v = data_encoding::BASE32_NOPAD.decode(s.strip_prefix(prefix)?.to_uppercase().as_bytes()).ok()?;
    let k: [u8; 32] = v.get(..32)?.try_into().ok()?;
    (v.len() == 35 && spell(prefix, &k) == s).then_some(k)
}

/// The text that brings back who I am on another computer. Whoever has it can be me.
pub fn is_recovery(s: &str) -> bool { unspell(SECRET, s).is_some() }

fn load_key(st: &Store) -> Option<SecretKey> { let v = st.raw("key")?; let k = match v.first()? { 0 => v[1..].to_vec(), 1 => lock::open(&v[1..])?, _ => return None }; Some(SecretKey::from_bytes(&k.try_into().ok()?)) }
fn save_key(st: &Store, k: &SecretKey) -> Res<()> {
    let raw = k.to_bytes();
    // Locked to this Windows account where that is possible, so a copy of the file is of no use elsewhere.
    let v = match lock::shut(&raw) { Some(l) => [vec![1], l].concat(), None => [vec![0], raw.to_vec()].concat() };
    st.put_raw("key", &v)
}

/// Whether somebody has already moved in here.
pub fn lived_in(dir: &Path) -> bool { dir.join("porchlight.db").exists() && Store::open(dir).is_ok_and(|s| s.raw("key").is_some()) }

/// Whether another copy of the app has this open right now.
pub fn busy(dir: &Path) -> bool { dir.join("porchlight.db").exists() && matches!(redb::Database::create(dir.join("porchlight.db")), Err(redb::DatabaseError::DatabaseAlreadyOpen)) }

impl Core {
    /// Open what is saved, or start fresh. `secret` is a recovery text for someone coming from another computer.
    /// `wake` is called whenever there is news.
    pub fn open(dir: &Path, secret: Option<&str>, opts: Opts, wake: impl Fn(Hurry) + Send + Sync + 'static) -> Res<Self> {
        let store = Arc::new(Store::open(dir)?);
        let me = match (load_key(&store), secret) {
            (Some(k), _) => k,
            (None, _) if store.raw("key").is_some() => return Err("Your key is locked to another Windows account. Use your recovery text".into()),
            (None, Some(s)) => { let k = SecretKey::from_bytes(&unspell(SECRET, s).ok_or("That isn't a recovery text")?); save_key(&store, &k)?; k }
            (None, None) => { let k = SecretKey::generate(); save_key(&store, &k)?; k }
        };
        // Numbers stay the same, so that answers and reactions still find what they are about.
        for e in store.mend()? { if e.head.by == *me.public().as_bytes() { store.write(&me, e.head.conv, e.head.at, &e.what().unwrap_or(What::Edit { of: Ref { by: e.head.by, n: 0 }, text: String::new() }))?; } }
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("porchlight-net").enable_all().build().map_err(|e| e.to_string())?;
        let (tx, news) = std::sync::mpsc::channel();
        let net = net::Net::start(&rt, store.clone(), me.clone(), opts, tx, Box::new(wake));
        Ok(Self { store, me, net, news, rt: Some(rt) })
    }

    pub fn me(&self) -> Key { *self.me.public().as_bytes() }
    pub fn code(&self) -> String { spell(CODE, &self.me()) }
    pub fn recovery(&self) -> String { spell(SECRET, &self.me.to_bytes()) }
    pub fn news(&self) -> Option<News> { self.news.try_recv().ok() }
    /// How I look to friends. `status` is whatever the app means by it.
    pub fn look(&self, name: &str, profile: Vec<u8>, status: u8, picture: Option<[u8; 32]>) { self.net.look(name, profile, status, picture) }
    /// Fetch a small picture that a friend uses.
    pub fn want_picture(&self, who: &Key, hash: [u8; 32], len: u64) { self.net.want_file(*who, hash, len) }
    pub fn status_of(&self, k: &Key) -> Option<u8> { self.net.status_of(k) }

    pub fn ask(&self, code: &str) -> Res<Key> {
        let k = unspell(CODE, code).ok_or(if is_recovery(code) { "That is a recovery text. Never give it to anyone" } else { "That isn't a friend code" })?;
        self.ask_key(&k)
    }
    pub fn ask_key(&self, k: &Key) -> Res<Key> {
        let k = *k;
        if k == self.me() { return Err("That's your own code".into()) }
        let f = match self.store.friend(&k) {
            Some(f) if f.bond == Bond::Friends => return Err(format!("You and {} are already friends", if f.name.is_empty() { "they" } else { &f.name })),
            // They asked first, so this settles it.
            Some(f) if f.bond == Bond::Wants => { self.accept(&k)?; return Ok(f.key) }
            Some(f) => Friend { bond: Bond::Asked, ..f },
            None => Friend { key: k, bond: Bond::Asked, name: String::new(), profile: vec![], place: vec![] },
        };
        self.store.put_friend(&f)?;
        self.net.changed(k);
        Ok(k)
    }
    pub fn accept(&self, k: &Key) -> Res<()> { let Some(f) = self.store.friend(k) else { return Ok(()) }; self.store.put_friend(&Friend { bond: Bond::Friends, ..f })?; self.net.changed(*k); Ok(()) }
    /// Decline, take back a request, or stop being friends. What was said stays on both computers.
    pub fn part(&self, k: &Key) -> Res<()> { self.store.drop_friend(k)?; self.net.part(*k); Ok(()) }
    pub fn block(&self, k: &Key, on: bool) -> Res<()> {
        if !on { self.store.drop_friend(k)?; return Ok(()) }
        let f = self.store.friend(k).unwrap_or(Friend { key: *k, bond: Bond::Blocked, name: String::new(), profile: vec![], place: vec![] });
        self.store.put_friend(&Friend { bond: Bond::Blocked, ..f })?;
        self.net.part(*k);
        Ok(())
    }

    /// For reading a conversation with a friend, or a room of a server, a piece at a time.
    pub fn reader(&self, k: &Key, room: u64) -> Reader {
        let me = self.me();
        if room == 0 { return Reader { store: self.store.clone(), conv: talk(me, *k), room, pair: Some([me, *k]), keepers: Default::default(), void: Default::default() } }
        let (keepers, void) = self.space(k, |s| (s.members.keys().filter(|m| s.allows(m, space::may::TIDY)).copied().collect(), s.void.iter().copied().collect())).unwrap_or_default();
        Reader { store: self.store.clone(), conv: *k, room, pair: None, keepers, void }
    }
    /// Look for an attachment at whoever wrote it, and then at anyone else who may have it.
    pub fn seek(&self, k: &Key, room: u64, hash: [u8; 32], len: u64) -> bool {
        let mut who: Vec<Key> = if room == 0 { vec![*k] } else { self.around(k) };
        who.retain(|k| self.online(k));
        let from: Vec<Key> = self.store.carriers(&hash).iter().map(|c| c.1.by).collect();
        who.sort_by_key(|k| !from.contains(k));
        if who.is_empty() { return false }
        self.net.seek(who, hash, len);
        true
    }
    /// Clear a private chat on this computer. Gives back attachments that nothing refers to any more.
    pub fn wipe(&self, k: &Key) -> Res<Vec<[u8; 32]>> { self.store.wipe(&talk(self.me(), *k), &self.me(), self.has(k)) }
    /// Take back everything I wrote to a friend, on both computers.
    pub fn take_back(&self, k: &Key) -> Res<usize> {
        let (me, c) = (self.me(), talk(self.me(), *k));
        let gone: std::collections::HashSet<_> = self.store.all(&c).iter().filter_map(|e| match e.inner() { Some((_, What::Remove { of })) => Some(of), _ => None }).collect();
        let list: Vec<What> = self.store.all(&c).iter().filter(|e| e.head.by == me && e.body.is_some() && e.is_talk() && !gone.contains(&e.key())).map(|e| What::Remove { of: e.key() }).collect();
        for l in list.chunks(200) { for e in self.store.write_all(&self.me, c, now(), l)?.chunks(200) { self.net.wrote_all(*k, e.to_vec()) } }
        Ok(list.len())
    }
    pub fn messages(&self, k: &Key) -> Vec<Entry> { let me = self.me(); self.store.all(&talk(me, *k)).into_iter().filter(|e| e.head.by == me || e.head.by == *k).collect() }
    /// Say or change something in the conversation with a friend. It is kept here first, and reaches them when it can.
    pub fn write(&self, k: &Key, what: &What) -> Res<Entry> { let e = self.store.write(&self.me, talk(self.me(), *k), now(), what)?; self.net.wrote(*k, e.clone()); Ok(e) }
    /// How many of my entries they are known to have.
    pub fn has(&self, k: &Key) -> u64 { self.store.get(&net::had(k)).unwrap_or(0) }
    pub fn typing(&self, k: &Key) { self.net.typing(*k) }
    pub fn online(&self, k: &Key) -> bool { self.net.online(k) }
    /// Whether we talk directly, and how long a message takes there and back, in milliseconds.
    pub fn path(&self, k: &Key) -> Option<(bool, u32)> { self.net.path(k) }

    pub fn call(&self, k: &Key, c: Call) { self.net.call(*k, c) }
    /// Open the voice line with these people. With nobody, it closes.
    pub fn line(&self, k: &[Key]) { self.net.line(k) }

    // ---- servers
    pub fn stays(&self) -> Vec<Stay> { net::hold(&self.net.stays).clone() }
    pub fn found(&self, name: &str) -> Res<(Conv, Entry)> { self.net.found(name) }
    pub fn answer(&self, c: &Conv, yes: bool) { self.net.answer(c, yes) }
    pub fn space<T>(&self, c: &Conv, f: impl FnOnce(&Space) -> T) -> Option<T> { self.net.with_space(c, f) }
    pub fn space_copy(&self, c: &Conv) -> Option<Space> { self.net.space(c) }
    pub fn entries(&self, c: &Conv) -> Vec<Entry> { self.store.all(c) }
    pub fn write_in(&self, c: &Conv, w: &What) -> Res<Entry> { self.net.write_in(c, w) }
    pub fn invite(&self, c: &Conv, who: &Key) -> Res<Option<Entry>> { let new = !self.space(c, |s| s.members.contains_key(who)).unwrap_or(false); let e = if new { Some(self.write_in(c, &What::Admit { who: *who })?) } else { None }; self.net.invite(c, *who); Ok(e) }
    pub fn leave(&self, c: &Conv) { let _ = self.write_in(c, &What::Leave); self.net.stay(c, Step::Gone) }
    /// Take a server off this computer's list without a word, for its last member.
    pub fn close(&self, c: &Conv) { self.net.stay(c, Step::Gone) }
    pub fn around(&self, c: &Conv) -> Vec<Key> { self.net.around(c) }
    pub fn typing_in(&self, c: &Conv, room: u64) { self.net.typing_in(c, room) }
    pub fn fill(&self, c: &Conv) { self.net.fill(c) }
    /// Who opened my screen, and whose I opened. Only they get its pictures and sound.
    pub fn viewers(&self, who: std::collections::HashSet<Key>) { *net::hold(&self.net.viewers) = who }
    pub fn watching(&self, who: std::collections::HashSet<Key>) { *net::hold(&self.net.watched) = who }
    /// Start sending pictures of one kind to whoever is on the line.
    pub fn show(&self, kind: u8) -> Arc<show::Show> { self.net.show(kind) }
    pub fn unshow(&self, kind: u8) { self.net.unshow(kind) }
    /// Who gets the pictures that arrive. Called from another thread.
    pub fn on_pictures(&self, f: impl Fn(Key, show::Pack) + Send + Sync + 'static) { self.net.on_pictures(Box::new(f)) }
    /// Tells friends that a picture was shown, which is how they know whether they send too much.
    pub fn eyes(&self) -> show::Eyes { show::Eyes(self.net.clone()) }
    pub fn extra(&self, k: &Key, b: Vec<u8>) { self.net.extra(*k, b) }

    /// Offer a file straight from where it lies. Reads all of it once, so not on the window's own thread.
    pub fn offer(store: &Store, path: &Path) -> Res<([u8; 32], u64)> { files::offer(store, path) }
    /// Whether a big file I offered is still where it was.
    pub fn offered(&self, hash: &[u8; 32]) -> Option<bool> { files::offered(&self.store, hash).map(|o| o.is_some()) }
    /// Fetch a big file from a friend into a folder, or go on with it.
    pub fn fetch(&self, who: &Key, hash: [u8; 32], name: &str, len: u64, dir: &Path) -> Res<()> { self.net.fetch(*who, hash, name, len, dir) }
    pub fn pause(&self, hash: &[u8; 32], on: bool) { self.net.pause(hash, on) }
    pub fn cancel(&self, hash: &[u8; 32]) { self.net.cancel(hash) }
    pub fn fetching(&self, hash: &[u8; 32]) -> Option<files::Progress> { self.net.fetching(hash) }
    pub fn voices(&self) -> Arc<voice::Voices> { self.net.voices.clone() }
}
impl Drop for Core { fn drop(&mut self) { if let Some(rt) = self.rt.take() { let n = self.net.clone(); let _ = rt.block_on(async { tokio::time::timeout(std::time::Duration::from_millis(800), n.close()).await }); rt.shutdown_background() } *net::hold(&self.net.viewer) = None; } }

#[cfg(windows)]
mod lock {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
    fn run(v: &[u8], shut: bool) -> Option<Vec<u8>> {
        let i = CRYPT_INTEGER_BLOB { cbData: v.len() as u32, pbData: v.as_ptr() as *mut u8 };
        let mut o = CRYPT_INTEGER_BLOB::default();
        unsafe {
            if shut { CryptProtectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o) } else { CryptUnprotectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o) }.ok()?;
            let out = std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec();
            LocalFree(Some(HLOCAL(o.pbData as *mut _)));
            Some(out)
        }
    }
    pub fn shut(v: &[u8]) -> Option<Vec<u8>> { run(v, true) }
    pub fn open(v: &[u8]) -> Option<Vec<u8>> { run(v, false) }
}
#[cfg(not(windows))]
mod lock { pub fn shut(_: &[u8]) -> Option<Vec<u8>> { None } pub fn open(_: &[u8]) -> Option<Vec<u8>> { None } }

#[cfg(test)]
mod tests;
#[cfg(test)]
mod page_tests;
