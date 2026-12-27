//! Moving pictures on their way to a friend. What is in them is up to the app. This part gets them there in order, and
//! says how far behind the other side is, so that less can be sent before anything piles up.
use crate::log::Key;
use crate::net::{Net, hold};
use iroh::endpoint::{RecvStream, SendStream};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

pub const SCREEN: u8 = 0;
pub const CAMERA: u8 = 1;
const BIGGEST: usize = 8 << 20;

/// One picture made small. `key` ones stand on their own, the rest build on the one before. `first` starts a new row.
pub struct Pack { pub kind: u8, pub n: u32, pub key: bool, pub first: bool, pub data: Vec<u8> }
pub(crate) type Viewer = Box<dyn Fn(Key, Pack) + Send + Sync>;

/// To one person: what is on its way, and the queue to them.
struct Way { out: VecDeque<(u32, Instant)>, fresh: bool, tx: mpsc::Sender<(u32, bool, Arc<Vec<u8>>)> }
/// To everybody on the line at once. The pictures are made once, and the slowest says how much there can be.
pub struct Show { kind: u8, n: AtomicU32, key: Arc<AtomicBool>, ways: Mutex<HashMap<Key, Way>>, net: Weak<Net> }

impl Show {
    /// How long the oldest picture that was not seen yet has been on its way.
    pub fn behind(&self) -> Duration {
        let mut most = Duration::ZERO;
        for w in hold(&self.ways).values_mut() {
            let d = w.out.front().map_or(Duration::ZERO, |x| x.1.elapsed());
            // The connection was made anew, or they stopped looking for a moment. Start over, and do not hold up the rest.
            if d > Duration::from_secs(4) { w.out.clear(); w.fresh = true; self.key.store(true, Relaxed) } else { most = most.max(d) }
        }
        most
    }
    /// How many are looking. With nobody, there is no need to make any pictures.
    pub fn lookers(&self) -> usize { self.net.upgrade().map_or(0, |n| n.eager(self.kind).len()) }
    /// Whether the next picture has to stand on its own. Asking takes the wish away.
    pub fn wants_key(&self) -> bool { self.key.swap(false, Relaxed) }
    /// There and back to the one furthest away, in milliseconds.
    pub fn trip(&self) -> u32 { let k: Vec<Key> = hold(&self.ways).keys().copied().collect(); self.net.upgrade().map_or(0, |n| k.iter().filter_map(|k| n.path(k)).map(|p| p.1).max().unwrap_or(0)) }
    pub fn push(&self, key: bool, data: Vec<u8>) {
        let Some(net) = self.net.upgrade() else { return };
        let n = self.n.fetch_add(1, Relaxed) + 1;
        let data = Arc::new(data);
        let who = net.eager(self.kind);
        let mut ways = hold(&self.ways);
        // Whoever closed it gets nothing more, and holds nobody up.
        ways.retain(|k, _| who.contains(k));
        for k in who {
            let w = ways.entry(k).or_insert_with(|| Way { out: VecDeque::new(), fresh: true, tx: net.lane(k, self.kind, self.key.clone()) });
            if w.fresh { if !key { self.key.store(true, Relaxed); continue } w.fresh = false }
            w.out.push_back((n, Instant::now()));
            if w.tx.try_send((n, key, data.clone())).is_err() { w.out.clear(); w.fresh = true; self.key.store(true, Relaxed) }
        }
    }
    pub(crate) fn seen(&self, who: &Key, n: u32) { if let Some(w) = hold(&self.ways).get_mut(who) { while w.out.front().is_some_and(|x| x.0 <= n) { w.out.pop_front(); } } }
    pub(crate) fn afresh(&self) { self.key.store(true, Relaxed) }
    /// Whoever left the call gets nothing more.
    pub(crate) fn only(&self, who: &HashSet<Key>) { hold(&self.ways).retain(|k, _| who.contains(k)) }
}

/// The viewing side of it.
#[derive(Clone)]
pub struct Eyes(pub(crate) Arc<Net>);
impl Eyes {
    pub fn seen(&self, who: &Key, kind: u8, n: u32) { self.0.seen(who, kind, n) }
    pub fn afresh(&self, who: &Key, kind: u8) { self.0.afresh(who, kind) }
    /// There and back, in milliseconds.
    pub fn trip(&self, who: &Key) -> u32 { self.0.path(who).map_or(0, |p| p.1) }
}

impl Net {
    /// Who in the call wants these pictures. A camera is for everyone, a screen only for those who opened it.
    pub(crate) fn eager(&self, kind: u8) -> Vec<Key> { let w = hold(&self.viewers).clone(); hold(&self.line).iter().filter(|k| kind != SCREEN || w.contains(*k)).copied().collect() }
    pub fn on_pictures(&self, f: Viewer) { *hold(&self.viewer) = Some(f) }
    pub fn unshow(&self, kind: u8) { hold(&self.shows).remove(&kind); }
    pub fn show(self: &Arc<Self>, kind: u8) -> Arc<Show> {
        let s = Arc::new(Show { kind, n: AtomicU32::new(0), key: Arc::new(AtomicBool::new(true)), ways: Mutex::default(), net: Arc::downgrade(self) });
        hold(&self.shows).insert(kind, s.clone());
        s
    }
    /// A stream of pictures to one person, so that nobody has to wait for anybody else.
    fn lane(self: &Arc<Self>, who: Key, kind: u8, wish: Arc<AtomicBool>) -> mpsc::Sender<(u32, bool, Arc<Vec<u8>>)> {
        let (tx, mut rx) = mpsc::channel::<(u32, bool, Arc<Vec<u8>>)>(90);
        let n = self.clone();
        self.rt.spawn(async move {
            // The stream, and the connection it belongs to.
            let mut to: Option<(usize, SendStream)> = None;
            while let Some((k, key, data)) = rx.recv().await {
                let conn = if hold(&n.line).contains(&who) { hold(&n.peers).get(&who).map(|p| p.conn.clone()) } else { None };
                let Some(c) = conn else { to = None; wish.store(true, Relaxed); continue };
                if to.as_ref().is_some_and(|t| t.0 != c.stable_id()) { to = None }
                if to.is_none() {
                    if !key { wish.store(true, Relaxed); continue }
                    let Ok(mut t) = c.open_uni().await else { continue };
                    let _ = t.set_priority(1);
                    if t.write_all(&[kind]).await.is_err() { continue }
                    to = Some((c.stable_id(), t));
                }
                let mut head = [0u8; 9];
                head[..4].copy_from_slice(&(data.len() as u32).to_le_bytes());
                head[4..8].copy_from_slice(&k.to_le_bytes());
                head[8] = key as u8;
                let t = &mut to.as_mut().unwrap().1;
                if t.write_all(&head).await.is_err() || t.write_all(&data).await.is_err() { to = None; wish.store(true, Relaxed) }
            }
            if let Some((_, mut t)) = to { let _ = t.finish(); }
        });
        tx
    }

    /// Pictures from a friend, for as long as we are in a call together.
    pub(crate) async fn watch(self: Arc<Self>, who: Key, mut rx: RecvStream) -> Option<()> {
        let mut kind = [0u8];
        rx.read_exact(&mut kind).await.ok()?;
        let mut first = true;
        loop {
            let mut head = [0u8; 9];
            rx.read_exact(&mut head).await.ok()?;
            let len = u32::from_le_bytes(head[..4].try_into().unwrap()) as usize;
            if len > BIGGEST || kind[0] > CAMERA || !hold(&self.line).contains(&who) { return None }
            let mut data = vec![0u8; len];
            rx.read_exact(&mut data).await.ok()?;
            // A screen that nobody here opened is not worth unpacking.
            if kind[0] == SCREEN && !hold(&self.watched).contains(&who) { self.seen(&who, SCREEN, u32::from_le_bytes(head[4..8].try_into().unwrap())); first = false; continue }
            if let Some(v) = &*hold(&self.viewer) { v(who, Pack { kind: kind[0], n: u32::from_le_bytes(head[4..8].try_into().unwrap()), key: head[8] == 1, first, data }) }
            first = false;
        }
    }
}
