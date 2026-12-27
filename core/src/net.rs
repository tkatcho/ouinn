//! One connection to each friend who is around. Whoever starts later finds the others, and both then swap what the
//! other is missing.
//!
//! No lock is held while waiting for anything, and `peers` is never taken while another lock is held.
use crate::log::{Entry, Key, Part, What, talk};
use crate::store::{Bond, Friend, Store};
use crate::voice::Voices;
use crate::{Call, Hurry, News, Opts, SMALL};
use iroh::endpoint::{Connection, RelayMode, presets};
use iroh::{Endpoint, EndpointAddr, PublicKey, SecretKey};
use serde::{Deserialize, Serialize};
use crate::log::Conv;
use crate::space::Space;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, Semaphore, mpsc};

const ALPN: &[u8] = b"porchlight/1";
const MAX_FRAME: usize = 4 << 20;
/// People asking to be friends who are waiting for an answer.
const MAX_WANTS: usize = 50;

/// What passes between two copies. New ones go at the end, and unknown ones are skipped.
#[derive(Serialize, Deserialize, Clone, Debug)]
enum Frame { Hello { version: u32, name: String, profile: Vec<u8>, status: u8, place: Vec<u8> }, Ask, Yes, No, /// The last number I have from each of us.
    Have(Vec<(Key, u64)>), Entries(Vec<Entry>), Look { name: String, profile: Vec<u8>, status: u8 }, Typing, Call(Call), /// This picture was shown.
    Seen(u8, u32), /// Start over with a whole picture.
    Afresh(u8), Extra(Vec<u8>), /// The last numbers I have in a server.
    SpaceHave(Conv, Vec<(Key, u64)>), SpaceEntries(Conv, Vec<Entry>), /// Come in. `again` when it was asked on purpose, also after a no.
    Invite { conv: Conv, name: String, again: bool }, TypingIn(Conv, u64), /// You were taken out while you were away.
    Out(Conv) }

/// What I have to do with a server.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Stay { pub conv: Conv, pub name: String, pub from: Option<Key>, pub state: Step }
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Step { Asked, Said(bool), /// I left, or was removed.
    Gone }

pub(crate) struct Peer { pub conn: Connection, out: mpsc::Sender<Frame>, dialer: Key, serial: u64, status: u8 }
#[derive(Default)]
struct Dial { busy: bool, fails: u32, after: Option<Instant> }

pub struct Net {
    pub(crate) store: Arc<Store>, secret: SecretKey, me: Key, opts: Opts,
    ep: Mutex<Option<Endpoint>>, pub(crate) peers: Mutex<HashMap<Key, Peer>>, dials: Mutex<HashMap<Key, Dial>>,
    look: Mutex<(String, Vec<u8>, u8, Option<[u8; 32]>)>, news: Mutex<std::sync::mpsc::Sender<News>>, wake: Box<dyn Fn(Hurry) + Send + Sync>,
    pub voices: Arc<Voices>, pub(crate) line: Mutex<HashSet<Key>>, /// Who opened my screen, and whose I opened.
    pub(crate) viewers: Mutex<HashSet<Key>>, pub(crate) watched: Mutex<HashSet<Key>>, pub(crate) stays: Mutex<Vec<Stay>>, spaces: Mutex<HashMap<Conv, Space>>, pub(crate) shows: Mutex<HashMap<u8, Arc<crate::show::Show>>>, pub(crate) viewer: Mutex<Option<crate::show::Viewer>>, pub(crate) gets: Mutex<HashMap<[u8; 32], Arc<crate::files::Get>>>, serial: AtomicU64, poke: Notify, fetching: Semaphore, seeking: Mutex<HashSet<[u8; 32]>>, shut: AtomicBool, pub(crate) rt: tokio::runtime::Handle,
}

pub(crate) fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
pub fn had(k: &Key) -> String { format!("had {}", data_encoding::HEXLOWER.encode(k)) }
fn hex(k: &Key) -> String { data_encoding::HEXLOWER.encode(k) }
/// What came over the line about servers, and to whom, for tests.
#[cfg(test)]
pub(crate) static TAP: Mutex<Vec<(Key, Conv)>> = Mutex::new(vec![]);
fn cut(s: &str, n: usize) -> String { s.chars().filter(|c| !c.is_control()).take(n).collect::<String>().trim().to_owned() }

fn name_in(s: &Space) -> String { s.things.get("info/name").and_then(|v| postcard::from_bytes(v).ok()).unwrap_or_default() }
/// The picture that a name in a server stands for, if it stands for one.
pub fn picture(k: &str, v: &[u8]) -> Option<Part> { if k.starts_with("info/pic") { postcard::from_bytes(v).ok() } else if k.starts_with("who/") { let (_, _, p): (String, Vec<u8>, Option<([u8; 32], u64)>) = postcard::from_bytes(v).ok()?; p.map(|(hash, len)| Part::File { name: "avatar".into(), len, hash, kind: crate::log::FileKind::Picture }) } else { None } }

impl Net {
    pub fn start(rt: &tokio::runtime::Runtime, store: Arc<Store>, secret: SecretKey, opts: Opts, news: std::sync::mpsc::Sender<News>, wake: Box<dyn Fn(Hurry) + Send + Sync>) -> Arc<Self> {
        let stays = store.get::<Vec<Stay>>("stays").unwrap_or_default();
        let n = Arc::new(Self { me: *secret.public().as_bytes(), store, secret, opts, ep: Mutex::default(), peers: Mutex::default(), dials: Mutex::default(), look: Mutex::default(), news: Mutex::new(news), wake, voices: Arc::default(), line: Mutex::default(), viewers: Mutex::default(), watched: Mutex::default(), stays: Mutex::new(stays), spaces: Mutex::default(), shows: Mutex::default(), viewer: Mutex::default(), gets: Mutex::default(), serial: AtomicU64::new(1), poke: Notify::new(), fetching: Semaphore::new(3), seeking: Mutex::default(), shut: AtomicBool::new(false), rt: rt.handle().clone() });
        for s in hold(&n.stays).clone() { if s.state == Step::Said(true) { hold(&n.spaces).insert(s.conv, Space::of(&s.conv, &n.store.all(&s.conv))); } }
        rt.spawn(n.clone().run());
        n.go_on();
        n
    }
    pub(crate) fn tell(&self, n: News) {
        let h = match &n { News::Call(_, Call::Ring(_)) => Hurry::Ring, News::Said(who, l) if l.iter().any(|e| e.head.by == *who && e.is_talk()) => Hurry::Message, News::Space(_, l) if l.iter().any(|e| e.head.by != self.me && e.is_talk()) => Hurry::Message, News::Invited(..) => Hurry::Message, _ => Hurry::None };
        let _ = hold(&self.news).send(n);
        (self.wake)(h)
    }

    async fn bind(&self) -> Result<Endpoint, String> {
        let t = crate::pace::transport();
        let b = if self.opts.folder.is_some() { Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled).clear_ip_transports().bind_addr("127.0.0.1:0").map_err(|e| e.to_string())? } else { Endpoint::builder(presets::N0) };
        b.secret_key(self.secret.clone()).alpns(vec![ALPN.to_vec()]).transport_config(t).bind().await.map_err(|e| e.to_string())
    }

    async fn run(self: Arc<Self>) {
        let ep = loop {
            match self.bind().await { Ok(e) => break e, Err(_) => { self.tell(News::Reach(false)); tokio::time::sleep(Duration::from_secs(5)).await } }
        };
        *hold(&self.ep) = Some(ep.clone());
        if let Some(dir) = &self.opts.folder {
            // Only this computer, so the port is all anybody needs.
            let _ = std::fs::create_dir_all(dir);
            if let Some(a) = ep.bound_sockets().first() { let _ = std::fs::write(dir.join(hex(&self.me)), a.to_string()); }
            self.tell(News::Reach(true));
        } else { let (n, e) = (self.clone(), ep.clone()); tokio::spawn(async move { e.online().await; n.tell(News::Reach(true)); n.poke.notify_one() }); }
        let (n, e) = (self.clone(), ep.clone());
        tokio::spawn(async move {
            // A crowd at the door waits its turn.
            let door = Arc::new(Semaphore::new(64));
            while let Some(i) = e.accept().await {
                let (n, d) = (n.clone(), door.clone());
                tokio::spawn(async move {
                    let Ok(_in) = d.try_acquire() else { return i.refuse() };
                    let Ok(Ok(c)) = tokio::time::timeout(Duration::from_secs(15), async { i.accept()?.await.map_err(|_| iroh::endpoint::ConnectionError::TimedOut) }).await else { return };
                    drop(_in);
                    n.meet(c, false).await
                });
            }
        });
        while !self.shut.load(Relaxed) {
            self.dial(&ep);
            tokio::select! { _ = self.poke.notified() => {} _ = tokio::time::sleep(Duration::from_secs(1)) => {} }
        }
    }

    /// Try everyone who should be there and is not. The longer it fails, the longer until the next try.
    fn dial(self: &Arc<Self>, ep: &Endpoint) {
        let here: Vec<Key> = hold(&self.peers).keys().copied().collect();
        let known = self.store.friends();
        let mut all: Vec<Friend> = known.iter().filter(|f| matches!(f.bond, Bond::Asked | Bond::Friends)).cloned().collect();
        // People I only know from a server count too.
        let mut mates: HashSet<Key> = hold(&self.spaces).values().flat_map(|s| s.members.keys().copied().collect::<Vec<_>>()).collect();
        for s in hold(&self.stays).iter().filter(|s| s.state == Step::Said(true)) { mates.extend(s.from) }
        for k in mates { if k != self.me && !known.iter().any(|f| f.key == k && f.bond != Bond::Wants) { all.push(Friend { key: k, bond: Bond::Wants, name: String::new(), profile: vec![], place: self.store.get(&format!("place {}", hex(&k))).unwrap_or_default() }) } }
        for f in all {
            if here.contains(&f.key) { continue }
            {
                let mut d = hold(&self.dials);
                let d = d.entry(f.key).or_default();
                if d.busy || d.after.is_some_and(|t| t > Instant::now()) { continue }
                d.busy = true;
            }
            let (n, ep) = (self.clone(), ep.clone());
            tokio::spawn(async move {
                let c = match n.place(&f) { Some(a) => tokio::time::timeout(Duration::from_secs(25), ep.connect(a, ALPN)).await.ok().and_then(|r| r.ok()), None => None };
                {
                    let mut d = hold(&n.dials);
                    let d = d.entry(f.key).or_default();
                    d.busy = false;
                    d.fails = if c.is_some() { 0 } else { d.fails + 1 };
                    d.after = Some(Instant::now() + Duration::from_secs(if c.is_some() { 1 } else { (1u64 << d.fails.min(6)).min(45) }));
                }
                if let Some(c) = c { n.meet(c, true).await }
            });
        }
    }
    fn place(&self, f: &Friend) -> Option<EndpointAddr> {
        let id = PublicKey::from_bytes(&f.key).ok()?;
        if let Some(dir) = &self.opts.folder { return Some(EndpointAddr::new(id).with_ip_addr(std::fs::read_to_string(dir.join(hex(&f.key))).ok()?.parse().ok()?)) }
        let known: Option<EndpointAddr> = postcard::from_bytes(&f.place).ok();
        Some(match known { Some(a) if a.id == id => a, _ => EndpointAddr::new(id) })
    }

    /// Look after one connection for as long as it lasts.
    async fn meet(self: Arc<Self>, c: Connection, mine: bool) {
        let who = *c.remote_id().as_bytes();
        let bond = self.store.friend(&who).map(|f| f.bond);
        if who == self.me || bond == Some(Bond::Blocked) || self.shut.load(Relaxed) { return c.close(1u32.into(), b"no") }
        let streams = async { if mine { c.open_bi().await } else { c.accept_bi().await } };
        let Ok(Ok((mut tx, mut rx))) = tokio::time::timeout(Duration::from_secs(10), streams).await else { return c.close(2u32.into(), b"slow") };
        let (out, mut queue) = mpsc::channel::<Frame>(512);
        let (name, profile, status, _) = hold(&self.look).clone();
        let place = hold(&self.ep).as_ref().and_then(|e| postcard::to_stdvec(&e.addr()).ok()).unwrap_or_default();
        let _ = out.try_send(Frame::Hello { version: 1, name, profile, status, place });
        let writer = tokio::spawn(async move {
            while let Some(f) = queue.recv().await {
                let Ok(b) = postcard::to_stdvec(&f) else { continue };
                if b.len() > MAX_FRAME { continue }
                if tx.write_all(&(b.len() as u32).to_le_bytes()).await.is_err() || tx.write_all(&b).await.is_err() { break }
            }
        });
        let serial = self.serial.fetch_add(1, Relaxed);
        let dialer = if mine { self.me } else { who };
        {
            // Both may have dialed at the same moment. The one from the smaller key stays, which both sides work out alike.
            let mut p = hold(&self.peers);
            if let Some(old) = p.get(&who) && old.conn.close_reason().is_none() && old.dialer != dialer && old.dialer < dialer { drop(p); writer.abort(); return c.close(3u32.into(), b"double") }
            if let Some(old) = p.insert(who, Peer { conn: c.clone(), out: out.clone(), dialer, serial, status: 0 }) { old.conn.close(3u32.into(), b"double") }
        }
        let (n, c2) = (self.clone(), c.clone());
        let extra = tokio::spawn(async move {
            loop { tokio::select! {
                d = c2.read_datagram() => { let Ok(d) = d else { break }; if hold(&n.line).contains(&who) { if d.first() != Some(&2) || hold(&n.watched).contains(&who) { n.voices.heard(who, &d) } } }
                s = c2.accept_bi() => { let Ok((tx, rx)) = s else { break }; let n = n.clone(); tokio::spawn(async move { let _ = n.hand_over(who, tx, rx).await; }); }
                s = c2.accept_uni() => { let Ok(rx) = s else { break }; let n = n.clone(); tokio::spawn(async move { n.watch(who, rx).await; }); }
            } }
        });
        let mut met = false;
        loop {
            let mut len = [0u8; 4];
            // A stranger who says nothing does not get to stay.
            let head = rx.read_exact(&mut len);
            let r = if met { head.await.is_ok() } else { matches!(tokio::time::timeout(Duration::from_secs(20), head).await, Ok(Ok(_))) };
            if !r { break }
            let len = u32::from_le_bytes(len) as usize;
            if len > MAX_FRAME { break }
            let mut b = vec![0u8; len];
            if rx.read_exact(&mut b).await.is_err() { break }
            let Ok(f) = postcard::from_bytes::<Frame>(&b) else { continue };
            if !met && !matches!(f, Frame::Hello { .. }) { break }
            met = true;
            if !self.got(who, f, &out) { break }
        }
        extra.abort();
        writer.abort();
        c.close(0u32.into(), b"bye");
        let last = { let mut p = hold(&self.peers); if p.get(&who).is_some_and(|x| x.serial == serial) { p.remove(&who); true } else { false } };
        if last { self.tell(News::Online(who, false)); self.poke.notify_one() }
    }

    fn have(&self, who: &Key) -> Frame { let c = talk(self.me, *who); Frame::Have(vec![(self.me, self.store.last(&c, &self.me)), (*who, self.store.last(&c, who))]) }

    /// Deal with one frame. `false` ends the connection.
    fn got(self: &Arc<Self>, who: Key, f: Frame, out: &mpsc::Sender<Frame>) -> bool {
        #[cfg(test)]
        match &f { Frame::SpaceEntries(c, l) if !l.is_empty() => hold(&TAP).push((self.me, *c)), Frame::SpaceHave(c, l) if !l.is_empty() => hold(&TAP).push((self.me, *c)), _ => {} }
        let friend = self.store.friend(&who);
        let bond = friend.as_ref().map(|f| f.bond);
        let friends = bond == Some(Bond::Friends);
        match f {
            Frame::Hello { name, profile, status, place, .. } => {
                if place.len() <= 2048 && self.shares(&who).next().is_some() { let _ = self.store.put(&format!("place {}", hex(&who)), &place); }
                self.meet_up(who, out);
                if let Some(mut f) = friend {
                    let new = Friend { name: cut(&name, 40), profile: if profile.len() <= 64 << 10 { profile } else { vec![] }, place: if place.len() <= 2048 { place } else { vec![] }, ..f.clone() };
                    if new != f { f = new; let _ = self.store.put_friend(&f); }
                    self.set_status(&who, status);
                    match f.bond {
                        Bond::Asked => { let _ = out.try_send(Frame::Ask); }
                        Bond::Friends => { let _ = out.try_send(Frame::Yes); self.together(who, out) }
                        _ => {}
                    }
                    self.tell(News::Friends);
                } else {
                    // Remember the name for the moment they ask.
                    let _ = self.store.put(&format!("stranger {}", hex(&who)), &(cut(&name, 40), if profile.len() <= 64 << 10 { profile } else { vec![] }));
                }
            }
            Frame::Ask => match bond {
                None => {
                    if self.store.friends().iter().filter(|f| f.bond == Bond::Wants).count() >= MAX_WANTS { return false }
                    let (name, profile) = self.store.get(&format!("stranger {}", hex(&who))).unwrap_or_default();
                    let _ = self.store.put_friend(&Friend { key: who, bond: Bond::Wants, name, profile, place: vec![] });
                    self.tell(News::Friends);
                }
                // We both asked, so we both want it.
                Some(Bond::Asked) => { let _ = self.store.put_friend(&Friend { bond: Bond::Friends, ..friend.unwrap() }); let _ = out.try_send(Frame::Yes); self.together(who, out); self.tell(News::Friends) }
                Some(Bond::Friends) => { let _ = out.try_send(Frame::Yes); }
                _ => {}
            },
            Frame::Yes => if bond == Some(Bond::Asked) { let _ = self.store.put_friend(&Friend { bond: Bond::Friends, ..friend.unwrap() }); self.together(who, out); self.tell(News::Friends) },
            Frame::No => { if matches!(bond, Some(Bond::Asked | Bond::Friends | Bond::Wants)) { let _ = self.store.drop_friend(&who); self.tell(News::Friends) } return false }
            Frame::Have(list) if friends => {
                let c = talk(self.me, who);
                for (k, n) in list {
                    if k == self.me {
                        // Someone who lost their copy gets it all back, so this can go down too.
                        let top = self.store.last(&c, &self.me);
                        if n > top { continue }
                        if self.store.get::<u64>(&had(&who)) != Some(n) { let _ = self.store.put(&had(&who), &n); self.tell(News::Has(who, n)) }
                    } else if k != who { continue }
                    // Their own entries as well: that is how someone gets them back on a new computer.
                    let e = self.store.after(&c, &k, n);
                    if !e.is_empty() { let _ = out.try_send(Frame::Entries(e)); }
                }
            }
            Frame::Entries(list) if friends => {
                let c = talk(self.me, who);
                let Ok((new, _, no)) = self.store.take(&c, &[self.me, who], list) else { return false };
                // Answering says what arrived, and asks for anything still missing.
                if !no || !new.is_empty() { let _ = out.try_send(self.have(&who)); }
                if !new.is_empty() { self.tell(News::Said(who, new)) }
            }
            Frame::Look { name, profile, status } if friend.is_some() => {
                let f = friend.unwrap();
                let new = Friend { name: cut(&name, 40), profile: if profile.len() <= 64 << 10 { profile } else { vec![] }, ..f.clone() };
                if new != f { let _ = self.store.put_friend(&new); }
                self.set_status(&who, status);
                self.tell(News::Friends);
            }
            Frame::Typing if friends => self.tell(News::Typing(who)),
            Frame::Call(c) if friends || !matches!(c, Call::Ring(_)) && self.shares(&who).next().is_some() => self.tell(News::Call(who, c)),
            Frame::Extra(b) if (friends || hold(&self.line).contains(&who)) && b.len() <= 256 << 10 => self.tell(News::Extra(who, b)),
            Frame::Seen(k, n) => if let Some(s) = hold(&self.shows).get(&k) { s.seen(&who, n) },
            Frame::Afresh(k) if hold(&self.line).contains(&who) => if let Some(s) = hold(&self.shows).get(&k) { s.afresh() },
            // The number of a private chat can be worked out from two codes. Joining one as if it were a server would hand it over.
            Frame::Invite { conv, .. } if friends && self.private(&conv) => {}
            Frame::Invite { conv, name, again } if friends => {
                let mut v = hold(&self.stays);
                let many = v.iter().filter(|s| s.state == Step::Asked).count() >= 50;
                let new = match v.iter_mut().find(|s| s.conv == conv) {
                    Some(s) if s.state == Step::Asked || s.state == Step::Said(true) || !again => false,
                    Some(s) => { s.state = Step::Asked; s.from = Some(who); true }
                    None if !many => { v.push(Stay { conv, name: cut(&name, 60), from: Some(who), state: Step::Asked }); true }
                    None => false,
                };
                let _ = self.store.put("stays", &*v);
                drop(v);
                if new { self.tell(News::Invited(who, conv)) }
            }
            Frame::SpaceHave(conv, list) if self.together_in(&who, &conv) => {
                for (k, mine) in self.store.tops(&conv) {
                    let n = list.iter().find(|x| x.0 == k).map_or(0, |x| x.1);
                    if mine > n { let e = self.store.after(&conv, &k, n); if !e.is_empty() { let _ = out.try_send(Frame::SpaceEntries(conv, e)); } }
                }
            }
            Frame::SpaceHave(conv, _) if hold(&self.spaces).get(&conv).is_some_and(|s| s.founder.is_some() && !s.members.contains_key(&who)) => { let _ = out.try_send(Frame::Out(conv)); }
            // Only from someone who could have done it.
            Frame::Out(conv) if hold(&self.spaces).get(&conv).is_some_and(|s| s.allows(&who, crate::space::may::REMOVE)) => { self.stay(&conv, Step::Gone); self.tell(News::Space(conv, vec![])) }
            Frame::SpaceEntries(conv, list) if self.together_in(&who, &conv) || self.waiting_for(&who, &conv) => {
                let to = self.around(&conv);
                let new = self.take_in(conv, list);
                if new.is_empty() { return true }
                let _ = out.try_send(Frame::SpaceHave(conv, self.store.tops(&conv)));
                // Pass it on to others who may not be connected to whoever wrote it.
                for k in to { if k != who { self.send(&k, Frame::SpaceEntries(conv, new.clone())); } }
                self.want(who, &new);
                self.tell(News::Space(conv, new));
            }
            Frame::TypingIn(conv, room) if self.together_in(&who, &conv) => self.tell(News::TypingIn(conv, room, who)),
            _ => {}
        }
        true
    }

    /// We are friends and connected: swap what is missing.
    fn together(self: &Arc<Self>, who: Key, out: &mpsc::Sender<Frame>) {
        let _ = out.try_send(self.have(&who));
        self.tell(News::Online(who, true));
    }
    fn set_status(&self, who: &Key, s: u8) { if let Some(p) = hold(&self.peers).get_mut(who) { p.status = s } }

    pub fn want_file(self: &Arc<Self>, who: Key, hash: [u8; 32], len: u64) { self.want_parts(who, vec![Part::File { name: String::new(), len, hash, kind: crate::log::FileKind::Picture }]) }
    /// Fetch pictures that belong to a server itself, such as its icon. What people post is only fetched when it is looked at.
    fn want(self: &Arc<Self>, who: Key, list: &[Entry]) {
        for e in list { if let Some(What::Put(v)) = e.what() { self.want_parts(who, v.into_iter().filter_map(|(k, v)| picture(&k, &v?)).collect()) } }
    }
    /// Get an attachment from the first of these who has it. It goes to the disk piece by piece, never more than promised.
    pub fn seek(self: &Arc<Self>, who: Vec<Key>, hash: [u8; 32], len: u64) {
        if len > SMALL || self.store.has_file(&hash) || !hold(&self.seeking).insert(hash) { return }
        let n = self.clone();
        self.rt.spawn(async move {
            let _slot = n.fetching.acquire().await;
            let mut got = n.store.has_file(&hash);
            for k in who {
                if got { break }
                let Some(c) = hold(&n.peers).get(&k).map(|p| p.conn.clone()) else { continue };
                got = tokio::time::timeout(Duration::from_secs(300), n.pull_small(&c, hash, len)).await.ok().flatten().is_some();
            }
            hold(&n.seeking).remove(&hash);
            n.tell(if got { News::File(hash) } else { News::NoFile(hash) });
        });
    }
    async fn pull_small(&self, c: &iroh::endpoint::Connection, hash: [u8; 32], len: u64) -> Option<()> {
        use tokio::io::AsyncWriteExt;
        let (mut tx, mut rx) = c.open_bi().await.ok()?;
        tx.write_all(&hash).await.ok()?;
        tx.finish().ok()?;
        let tmp = self.store.file(&hash).with_extension(format!("part{}", self.serial.fetch_add(1, Relaxed)));
        let run = async {
            let mut f = tokio::fs::File::create(&tmp).await.ok()?;
            let (mut h, mut have) = (blake3::Hasher::new(), 0u64);
            while let Some(b) = tokio::time::timeout(Duration::from_secs(30), rx.read_chunk(64 << 10)).await.ok()?.ok()? {
                have += b.len() as u64;
                if have > len { return None }
                h.update(&b);
                f.write_all(&b).await.ok()?;
            }
            f.flush().await.ok()?;
            drop(f);
            (have == len && *h.finalize().as_bytes() == hash).then_some(())
        };
        let ok = run.await.is_some() && (tokio::fs::rename(&tmp, self.store.file(&hash)).await.is_ok() || self.store.has_file(&hash));
        if !ok { let _ = tokio::fs::remove_file(&tmp).await; }
        ok.then_some(())
    }
    fn want_parts(self: &Arc<Self>, who: Key, parts: Vec<Part>) {
        for p in parts {
            let Part::File { hash, len, .. } = p else { continue };
            if len > SMALL || self.store.has_file(&hash) { continue }
            let n = self.clone();
            self.rt.spawn(async move {
                let Ok(_slot) = n.fetching.acquire().await else { return };
                if n.store.has_file(&hash) { return }
                let Some(c) = hold(&n.peers).get(&who).map(|p| p.conn.clone()) else { return };
                let get = async {
                    let (mut tx, mut rx) = c.open_bi().await.ok()?;
                    tx.write_all(&hash).await.ok()?;
                    tx.finish().ok()?;
                    rx.read_to_end(SMALL as usize).await.ok()
                };
                let Ok(Some(b)) = tokio::time::timeout(Duration::from_secs(600), get).await else { return };
                // It has to be the very file that was promised.
                if *blake3::hash(&b).as_bytes() == hash && n.store.keep_file(&b).is_ok() { n.tell(News::File(hash)) }
            });
        }
    }
    /// Give a friend an attachment, if it belongs to our conversation.
    async fn hand_over(&self, who: Key, mut tx: iroh::endpoint::SendStream, mut rx: iroh::endpoint::RecvStream) -> Option<()> {
        let mut h = [0u8; 32];
        rx.read_exact(&mut h).await.ok()?;
        let friend = self.store.friend(&who).is_some_and(|f| f.bond == Bond::Friends);
        let ours = friend && hold(&self.look).3 == Some(h) || { let (c, s) = (talk(self.me, who), self.shares(&who).collect::<Vec<_>>()); self.store.carriers(&h).iter().any(|(x, _)| friend && *x == c || s.contains(x)) };
        if !ours { return None }
        // A place to go on from comes along when it is a big one.
        if let Ok(from) = <[u8; 8]>::try_from(rx.read_to_end(8).await.ok()?.as_slice()) { return self.pour(who, tx, h, u64::from_le_bytes(from)).await }
        let mut f = tokio::fs::File::open(self.store.file(&h)).await.ok()?;
        let mut b = vec![0u8; 64 << 10];
        loop { let n = tokio::io::AsyncReadExt::read(&mut f, &mut b).await.ok()?; if n == 0 { break } tx.write_all(&b[..n]).await.ok()?; }
        tx.finish().ok()?;
        let _ = tx.stopped().await;
        Some(())
    }

    // ---------------------------------------------------------------- servers
    fn shares<'a>(&'a self, who: &'a Key) -> impl Iterator<Item = Conv> + 'a { let v: Vec<Conv> = hold(&self.stays).iter().filter(|s| s.state == Step::Said(true)).map(|s| s.conv).collect(); v.into_iter().filter(move |c| self.together_in(who, c)) }
    /// Whether both of us belong there. Only then is anything given out.
    fn together_in(&self, who: &Key, c: &Conv) -> bool {
        hold(&self.stays).iter().any(|s| s.conv == *c && s.state == Step::Said(true)) && hold(&self.spaces).get(c).is_some_and(|s| s.founder.is_some() && s.members.contains_key(who))
    }
    /// I said yes to their invitation, and nothing has come yet. They may send, but get nothing from me.
    fn waiting_for(&self, who: &Key, c: &Conv) -> bool {
        hold(&self.stays).iter().any(|s| s.conv == *c && s.state == Step::Said(true) && s.from == Some(*who)) && hold(&self.spaces).get(c).is_some_and(|s| s.founder.is_none())
    }
    /// Whether this is the number of a chat between two people, or of anything else here that is no server.
    fn private(&self, c: &Conv) -> bool {
        self.store.friends().iter().any(|f| talk(self.me, f.key) == *c) || !self.store.tops(c).is_empty() && hold(&self.spaces).get(c).is_none_or(|s| s.founder.is_none()) && Space::of(c, &self.store.all(c)).founder.is_none()
    }
    /// Members who are connected.
    pub fn around(&self, c: &Conv) -> Vec<Key> { let m: Vec<Key> = hold(&self.spaces).get(c).map(|s| s.members.keys().copied().collect()).unwrap_or_default(); let p = hold(&self.peers); m.into_iter().filter(|k| p.contains_key(k)).collect() }
    /// Newly connected: swap what is missing in every server we share, and pass on invitations they may not have had.
    fn meet_up(&self, who: Key, out: &mpsc::Sender<Frame>) {
        for c in self.shares(&who) { let _ = out.try_send(Frame::SpaceHave(c, self.store.tops(&c))); }
        let wait: Vec<Conv> = hold(&self.stays).iter().filter(|s| s.state == Step::Said(true) && s.from == Some(who)).map(|s| s.conv).collect();
        for c in wait { if self.waiting_for(&who, &c) { let _ = out.try_send(Frame::SpaceHave(c, vec![])); } }
        let mut ask = vec![];
        for (c, s) in hold(&self.spaces).iter() { if s.members.get(&who) == Some(&self.me) && !s.things.contains_key(&format!("who/{}", hex(&who))) { ask.push((*c, name_in(s))) } }
        for (conv, name) in ask { let _ = out.try_send(Frame::Invite { conv, name, again: false }); }
    }
    fn take_in(&self, c: Conv, list: Vec<Entry>) -> Vec<Entry> {
        // It starts with its founder, and only they can have made its number. Until that has come, it could be anything.
        let known = hold(&self.spaces).get(&c).is_some_and(|s| s.founder.is_some());
        if !known && !list.iter().any(|e| matches!(e.what(), Some(What::Found { salt }) if e.head.conv == c && crate::space::number(&e.head.by, &salt) == c && e.genuine())) { return vec![] }
        // Anyone who was ever let in may have written something, also those who are gone by now.
        let mut people: HashSet<Key> = self.store.tops(&c).into_iter().map(|t| t.0).collect();
        if let Some(s) = hold(&self.spaces).get(&c) { people.extend(s.members.keys()) }
        for e in &list { match e.what() { Some(What::Admit { who }) => { people.insert(who); } Some(What::Found { salt }) if crate::space::number(&e.head.by, &salt) == c => { people.insert(e.head.by); } _ => {} } }
        let people: Vec<Key> = people.into_iter().collect();
        let Ok((new, ..)) = self.store.take(&c, &people, list) else { return vec![] };
        if !new.is_empty() { self.grow(&c, &new) }
        new
    }
    fn grow(&self, c: &Conv, new: &[Entry]) {
        let fits = hold(&self.spaces).get_mut(c).is_some_and(|s| s.add(c, new));
        if !fits { let s = Space::of(c, &self.store.all(c)); hold(&self.spaces).insert(*c, s); }
        let who: Vec<Key> = new.iter().filter_map(|e| if let Some(What::Admit { who }) = e.what() { Some(who) } else { None }).collect();
        for k in who { hold(&self.dials).remove(&k); }
        // Somebody took me out.
        let out = hold(&self.spaces).get(c).is_some_and(|s| s.founder.is_some() && !s.members.contains_key(&self.me));
        if out && new.iter().any(|e| matches!(e.what(), Some(What::Expel { who }) if who == self.me)) { self.stay(c, Step::Gone) }
    }
    pub fn stay(&self, c: &Conv, st: Step) { let mut v = hold(&self.stays); if let Some(s) = v.iter_mut().find(|s| s.conv == *c) { s.state = st } let _ = self.store.put("stays", &*v); }
    pub fn space(&self, c: &Conv) -> Option<Space> { hold(&self.spaces).get(c).cloned() }
    pub fn with_space<T>(&self, c: &Conv, f: impl FnOnce(&Space) -> T) -> Option<T> { hold(&self.spaces).get(c).map(f) }
    pub fn found(&self, name: &str) -> Result<(Conv, Entry), String> {
        let mut salt = [0u8; 16];
        salt.copy_from_slice(&SecretKey::generate().to_bytes()[..16]);
        let c = crate::space::number(&self.me, &salt);
        { let mut v = hold(&self.stays); v.push(Stay { conv: c, name: name.into(), from: None, state: Step::Said(true) }); self.store.put("stays", &*v)?; }
        hold(&self.spaces).insert(c, Space::default());
        Ok((c, self.write_in(&c, &What::Found { salt })?))
    }
    pub fn write_in(&self, c: &Conv, w: &What) -> Result<Entry, String> {
        let e = self.store.write(&self.secret, *c, crate::now(), w)?;
        // Whoever this takes out has to hear of it as well.
        let to = self.around(c);
        self.grow(c, std::slice::from_ref(&e));
        for k in to.into_iter().chain(self.around(c)).collect::<HashSet<_>>() { self.send(&k, Frame::SpaceEntries(*c, vec![e.clone()])); }
        Ok(e)
    }
    pub fn answer(self: &Arc<Self>, c: &Conv, yes: bool) {
        let yes = yes && !self.private(c);
        self.stay(c, Step::Said(yes));
        if !yes { return }
        let s = Space::of(c, &self.store.all(c));
        hold(&self.spaces).insert(*c, s);
        let from = hold(&self.stays).iter().find(|s| s.conv == *c).and_then(|s| s.from);
        let here: Vec<Key> = hold(&self.peers).keys().copied().collect();
        for k in here { if self.together_in(&k, c) { self.send(&k, Frame::SpaceHave(*c, self.store.tops(c))); } else if Some(k) == from && self.waiting_for(&k, c) { self.send(&k, Frame::SpaceHave(*c, vec![])); } }
        self.poke.notify_one();
    }
    pub fn invite(&self, c: &Conv, who: Key) { let name = hold(&self.spaces).get(c).map(name_in).unwrap_or_default(); self.send(&who, Frame::Invite { conv: *c, name, again: true }); hold(&self.dials).remove(&who); }
    /// What somebody with a changed copy of the app could send.
    #[cfg(test)]
    pub(crate) fn pry(&self, who: Key, c: Conv, list: Vec<Entry>) { self.send(&who, Frame::Invite { conv: c, name: "Movie night".into(), again: true }); self.send(&who, Frame::SpaceHave(c, vec![])); self.send(&who, Frame::SpaceEntries(c, list)); }
    pub fn typing_in(&self, c: &Conv, room: u64) { for k in self.around(c) { self.send(&k, Frame::TypingIn(*c, room)); } }
    /// Look for attachments in a server that are still missing.
    pub fn fill(self: &Arc<Self>, c: &Conv) { let all: Vec<Part> = hold(&self.spaces).get(c).map(|s| s.things.iter().filter_map(|(k, v)| picture(k, v)).collect()).unwrap_or_default(); for k in self.around(c) { self.want_parts(k, all.clone()) } }

    pub(crate) fn seen(&self, who: &Key, kind: u8, n: u32) { self.send(who, Frame::Seen(kind, n)); }
    pub(crate) fn afresh(&self, who: &Key, kind: u8) { self.send(who, Frame::Afresh(kind)); }
    pub fn extra(&self, who: Key, b: Vec<u8>) { self.send(&who, Frame::Extra(b)); }
    fn send(&self, who: &Key, f: Frame) -> bool { hold(&self.peers).get(who).is_some_and(|p| p.out.try_send(f).is_ok()) }
    /// A bond changed on this side.
    pub fn changed(self: &Arc<Self>, who: Key) {
        hold(&self.dials).remove(&who);
        let out = hold(&self.peers).get(&who).map(|p| p.out.clone());
        match (out, self.store.friend(&who).map(|f| f.bond)) {
            (Some(o), Some(Bond::Asked)) => { let _ = o.try_send(Frame::Ask); }
            (Some(o), Some(Bond::Friends)) => { let _ = o.try_send(Frame::Yes); self.together(who, &o) }
            _ => self.poke.notify_one(),
        }
    }
    pub fn part(self: &Arc<Self>, who: Key) {
        let Some(p) = hold(&self.peers).remove(&who) else { return };
        let _ = p.out.try_send(Frame::No);
        self.rt.spawn(async move { tokio::time::sleep(Duration::from_millis(400)).await; p.conn.close(0u32.into(), b"bye") });
    }
    pub fn wrote_all(&self, who: Key, e: Vec<Entry>) { self.send(&who, Frame::Entries(e)); }
    pub fn wrote(&self, who: Key, e: Entry) { self.send(&who, Frame::Entries(vec![e])); }
    pub fn typing(&self, who: Key) { self.send(&who, Frame::Typing); }
    pub fn call(&self, who: Key, c: Call) { self.send(&who, Frame::Call(c)); }
    pub fn look(&self, name: &str, profile: Vec<u8>, status: u8, picture: Option<[u8; 32]>) {
        { let mut l = hold(&self.look); let new = (name.to_owned(), profile.clone(), status, picture); if *l == new { return } *l = new; }
        let all: Vec<Key> = hold(&self.peers).keys().copied().collect();
        for k in all { self.send(&k, Frame::Look { name: name.into(), profile: profile.clone(), status }); }
    }
    pub fn online(&self, k: &Key) -> bool { hold(&self.peers).contains_key(k) }
    pub fn status_of(&self, k: &Key) -> Option<u8> { hold(&self.peers).get(k).map(|p| p.status) }
    pub fn path(&self, k: &Key) -> Option<(bool, u32)> {
        let c = hold(&self.peers).get(k)?.conn.clone();
        let paths = c.paths();
        let p = paths.iter().find(|p| p.is_selected())?;
        Some((p.is_ip(), p.rtt().as_millis() as u32))
    }

    /// Open the voice line with these people, and close it with everyone else.
    pub fn line(self: &Arc<Self>, who: &[Key]) {
        let new: HashSet<Key> = who.iter().copied().collect();
        let was = std::mem::replace(&mut *hold(&self.line), new.clone());
        for k in was.difference(&new) { self.voices.forget(k); hold(&self.viewers).remove(k); hold(&self.watched).remove(k); }
        for s in hold(&self.shows).values() { s.only(&new) }
        if new.is_empty() { return self.voices.stop() }
        if !was.is_empty() { return }
        let (tx, mut rx) = mpsc::channel::<Vec<u8>>(64);
        self.voices.start(tx);
        let n = self.clone();
        self.rt.spawn(async move {
            // Looked up each time, so a call survives a connection being made anew.
            while let Some(p) = rx.recv().await {
                let to: Vec<Connection> = { let l: Vec<Key> = if p.first() == Some(&2) { n.eager(crate::show::SCREEN) } else { hold(&n.line).iter().copied().collect() }; let p = hold(&n.peers); l.iter().filter_map(|k| p.get(k).map(|p| p.conn.clone())).collect() };
                let p: bytes::Bytes = p.into();
                for c in to { let _ = c.send_datagram(p.clone()); }
            }
        });
    }

    pub async fn close(&self) {
        self.shut.store(true, Relaxed);
        self.poke.notify_one();
        self.voices.stop();
        let ep = hold(&self.ep).take();
        if let Some(e) = ep { e.close().await }
    }
}
