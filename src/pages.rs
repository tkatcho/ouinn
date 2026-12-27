//! The part of each conversation that is loaded, and the attachments that go with it. Nothing here grows with how much
//! was ever said: a conversation has its last few messages until it is opened, and then a few hundred at most.
use crate::app::*;
use crate::audio::Voice;
use crate::data::*;
use crate::live::{Live, To};
use crate::media::{Back, Far, FileRef, Pic, Src};
use eframe::egui::Context;
use porchlight_core as core;
use porchlight_core::{FileKind, Key, Part, Ref, SMALL, Said, Span};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// How many messages come at a time, how many are kept at most, and how many of a conversation that is closed.
pub const STEP: usize = 100;
pub const MOST: usize = 500;
const SHUT: usize = 6;
/// What opened pictures and voice messages may take up in memory.
const HELD: usize = 64 << 20;

pub struct Win { pub span: Span, /// Goes up when the loaded part moves, so that whoever shows it can stay where they were.
    pub turn: u64, pub wide: bool, /// When it was last on screen, and whether its end was.
    pub seen: f64, pub low: bool, /// Messages that are answered here, but are not in the loaded part.
    pub far: Vec<Msg>, /// The newest message, when that is not in the loaded part.
    pub tail: Option<Msg> }
impl Win { fn new(span: Span) -> Self { Self { span, turn: 0, wide: false, seen: 0.0, low: true, far: vec![], tail: None } } }

/// Where an attachment stands that is not here.
#[derive(Clone, Copy, PartialEq)]
pub enum Hunt { /// Being fetched.
    On, /// Nobody who is online has it, as of then.
    Off(f64) }
/// What someone was waiting for a file to do.
pub enum Then { Save(FileRef), Play(FileRef), Hear(FileRef, usize, f32) }

/// Everything about attachments that are shown.
#[derive(Default)]
pub struct Shelf { pub open: HashMap<[u8; 32], Att>, busy: HashSet<[u8; 32]>, bad: HashSet<[u8; 32]>, pub hunt: HashMap<[u8; 32], Hunt>, sizes: HashMap<[u8; 32], (f32, f32)>, /// When something was opened. It gets a moment to be shown.
    since: HashMap<[u8; 32], std::time::Instant>, then: Vec<([u8; 32], Then)>, pub usage: core::store::Usage, tidying: bool, tidy_at: f64, /// Changes with everything that is laid out.
    pub ver: u64, pins: Option<(To, u64, Vec<Msg>)>, waits: HashMap<Key, (u64, u64, usize)> }

impl Shelf {
    #[cfg(test)]
    pub fn opening(&self) -> bool { !self.busy.is_empty() }
    /// It arrived, and is no picture this app knows.
    pub fn unreadable(&self, h: &[u8; 32]) -> bool { self.bad.contains(h) } }

/// One thread opens all pictures, so that ten of them cannot take ten times the memory while they are being opened.
type Job = Box<dyn FnOnce() + Send>;
pub fn open_soon(f: impl FnOnce() + Send + 'static) {
    static LINE: std::sync::OnceLock<std::sync::Mutex<std::sync::mpsc::Sender<Job>>> = std::sync::OnceLock::new();
    let l = LINE.get_or_init(|| { let (tx, rx) = std::sync::mpsc::channel::<Job>(); std::thread::spawn(move || for f in rx { let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)); }); std::sync::Mutex::new(tx) });
    let _ = l.lock().unwrap_or_else(|e| e.into_inner()).send(Box::new(f));
}

impl Live {
    fn number(&mut self, to: &To, r: Ref, next: &mut usize) -> usize {
        *self.ids.entry((*to, r)).or_insert_with(|| { *next += 1; self.refs.insert(*next, r); *next })
    }
    pub fn have(&self, h: &[u8; 32]) -> Option<Att> { self.shelf.open.get(h).cloned() }
}

impl App {
    pub fn win(&self, v: View) -> Option<&Win> { let t = self.to(v)?; self.live.as_ref()?.wins.get(&t) }
    pub fn win_mut(&mut self, v: View) -> Option<&mut Win> { let t = self.to(v)?; self.live.as_mut()?.wins.get_mut(&t) }

    /// Turn the loaded part of what was said into the messages on screen. Ones already known keep their number.
    pub fn lay_out(&mut self, to: &To) {
        if self.live.is_none() { return }
        let u = if to.1 == 0 { self.user_for(&to.0) } else { ME };
        let l = self.live.as_mut().unwrap();
        let rd = l.core.reader(&to.0, to.1);
        let w = l.wins.entry(*to).or_insert_with(|| Win::new(rd.end(SHUT)));
        let span = w.span;
        let said = rd.page(&span);
        l.shelf.ver += 1;
        let here: HashSet<Ref> = said.iter().map(|m| m.id).collect();
        let away: Vec<Ref> = said.iter().filter_map(|m| m.reply).filter(|r| !here.contains(r)).collect::<HashSet<_>>().into_iter().collect();
        let far = if away.is_empty() { vec![] } else { rd.said(&away) };
        let tail = if span.last.is_some() { rd.page(&rd.end(SHUT)).pop() } else { None };
        if to.1 == 0 { if said.is_empty() && !self.d.dms.iter().any(|d| d.with == [u]) { return } self.dm_for(u); }
        let msgs = self.shape(to, said);
        let (far, tail) = (self.shape(to, far), self.shape(to, tail.into_iter().collect()).pop());
        if let Some(w) = self.live.as_mut().unwrap().wins.get_mut(to) { (w.far, w.tail) = (far, tail) }
        match self.view_to(to) { Some(View::Dm(k)) => self.d.dms[k].msgs = msgs, Some(View::Chan(c, ch)) => if let Some(x) = self.d.comms[c].chan_mut(ch) { x.msgs = msgs }, _ => {} }
    }
    /// Messages from the core as the window shows them.
    fn shape(&mut self, to: &To, said: Vec<Said>) -> Vec<Msg> {
        let l = self.live.as_mut().unwrap();
        for m in &said { for r in std::iter::once(m.id).chain(m.reply).chain(m.thread.iter().map(|t| t.id)).chain(m.quotes.iter().map(|q| q.1)) { l.number(to, r, &mut self.d.next); } }
        let writers: HashSet<Key> = said.iter().flat_map(|m| std::iter::once(m.id.by).chain(m.thread.iter().map(|t| t.id.by)).chain(m.signs.iter().map(|s| s.0))).collect();
        let me = l.core.me();
        let by: HashMap<Key, usize> = writers.into_iter().map(|k| (k, if k == me { ME } else { self.user_for(&k) })).collect();
        let now = core::now();
        fn one(a: &App, to: &To, me: &Key, by: &HashMap<Key, usize>, now: i64, m: Said) -> Msg {
            let l = a.live.as_ref().unwrap();
            let id = |r: &Ref| l.ids.get(&(*to, *r)).copied();
            let (at, day) = crate::live::stamp(m.at);
            let who = by[&m.id.by];
            Msg { id: id(&m.id).unwrap_or(0), by: who, text: m.text, at, day, reply: m.reply.as_ref().and_then(id), react: m.react.iter().filter_map(|(n, who)| Some(Reaction { name: crate::live::emoji(n)?, n: who.len() as u32, mine: who.contains(me) })).collect(),
                att: m.parts.iter().map(|p| if let Part::Event { from, id, body } = p { App::plan_of(from, *id, body, &m.signs, by) } else { a.att_of(to, who, p) }).chain(m.poll.map(|p| Att::Poll(Poll { q: p.q, mine: p.opts.iter().position(|o| o.1.contains(me)), opts: p.opts.into_iter().map(|(o, w)| (o, w.len() as u32)).collect(), until: crate::live::closes(p.until, now) }))).collect(),
                edited: m.edited, pinned: m.pinned, kind: MsgKind::Normal, thread: m.thread.into_iter().map(|t| one(a, to, me, by, now, t)).collect(), quotes: m.quotes.into_iter().filter_map(|(s, r)| Some((s, id(&r)?))).collect() }
        }
        said.into_iter().map(|m| one(self, to, &me, &by, now, m)).collect()
    }
    fn att_of(&self, to: &To, by: usize, p: &Part) -> Att {
        let l = self.live.as_ref().unwrap();
        match p {
            Part::Loop(k) => Att::Loop(*k as usize % crate::art::LOOPS.len()),
            Part::Event { .. } => Att::Sticker(0),
            Part::Sticker(k) => Att::Sticker(*k as usize % crate::art::STICKERS.len()),
            Part::File { name, len, hash, kind } => l.shelf.open.get(hash).cloned().unwrap_or_else(|| {
                let big = *len > SMALL;
                let f = FileRef { name: std::path::Path::new(name).file_name().map_or("file".into(), |n| n.to_string_lossy().chars().take(120).collect()), len: *len, src: Src::Path(l.core.store.file(hash)), big: big.then_some(*hash), far: (!big).then(|| Arc::new(Far { to: *to, by, hash: *hash, kind: kind.clone() })) };
                if *kind == FileKind::Video && !big && crate::media::is_video(&f.name) { Att::Clip(f) } else { Att::File(f) }
            }),
        }
    }

    // ------------------------------------------------------------ moving through a conversation
    /// Load enough of a conversation to look at it.
    pub fn widen(&mut self, v: View, n: usize) {
        let Some(t) = self.to(v) else { return };
        let Some(l) = &mut self.live else { return };
        let rd = l.core.reader(&t.0, t.1);
        let w = l.wins.entry(t).or_insert_with(|| Win::new(rd.end(SHUT)));
        if w.wide && n <= STEP { return }
        (w.wide, w.low) = (true, true);
        if w.span.last.is_none() { w.span = rd.end(n.clamp(STEP, MOST)); w.turn += 1 }
        self.lay_out(&t);
    }
    /// Load what comes before or after.
    pub fn turn_page(&mut self, v: View, up: bool) -> bool {
        let Some(t) = self.to(v) else { return false };
        let Some(l) = &mut self.live else { return false };
        let rd = l.core.reader(&t.0, t.1);
        let Some(w) = l.wins.get_mut(&t) else { return false };
        let new = if up { rd.older(&w.span, STEP, MOST) } else { rd.newer(&w.span, STEP, MOST) };
        if new == w.span { return false }
        w.span = new;
        w.turn += 1;
        self.lay_out(&t);
        true
    }
    /// Back to the newest messages.
    pub fn back_to_end(&mut self, v: View) {
        let Some(t) = self.to(v) else { return };
        let Some(l) = &mut self.live else { return };
        let rd = l.core.reader(&t.0, t.1);
        if let Some(w) = l.wins.get_mut(&t) && w.span.last.is_some() { w.span = rd.end(STEP); w.turn += 1; self.lay_out(&t) }
    }
    /// Make sure a message is loaded. False when it is gone.
    pub fn reach(&mut self, v: View, id: usize) -> bool {
        self.widen(v, 0);
        if self.msgs(v).iter().any(|m| m.id == id) { return true }
        let (Some(t), Some(r)) = (self.to(v), self.at_ref(id)) else { return false };
        let l = self.live.as_mut().unwrap();
        let Some(s) = l.core.reader(&t.0, t.1).around(&r, STEP / 2) else { return false };
        if let Some(w) = l.wins.get_mut(&t) { (w.span, w.low) = (s, false); w.turn += 1 }
        self.lay_out(&t);
        self.msgs(v).iter().any(|m| m.id == id)
    }
    /// A message, also when it is only answered here and not loaded itself.
    pub fn msg_of(&self, v: View, id: usize) -> Option<&Msg> { self.msgs(v).iter().find(|m| m.id == id).or_else(|| self.win(v)?.far.iter().find(|m| m.id == id)) }
    /// The newest message of a private chat.
    pub fn last_in(&self, k: usize) -> Option<&Msg> { self.win(View::Dm(k)).and_then(|w| w.tail.as_ref()).or_else(|| self.d.dms[k].msgs.last()) }
    pub fn pinned_in(&mut self, v: View) -> Vec<Msg> {
        let Some(t) = self.to(v) else { return self.msgs(v).iter().filter(|m| m.pinned).cloned().collect() };
        let l = self.live.as_ref().unwrap();
        if let Some((k, n, m)) = &l.shelf.pins && *k == t && *n == l.shelf.ver { return m.clone() }
        let said = l.core.reader(&t.0, t.1).pinned();
        let m = self.shape(&t, said);
        let s = &mut self.live.as_mut().unwrap().shelf;
        s.pins = Some((t, s.ver, m.clone()));
        m
    }
    /// Which number a message goes by, also when it was never on screen.
    pub fn number_of(&mut self, to: &To, r: Ref) -> usize { self.live.as_mut().unwrap().number(to, r, &mut self.d.next) }
    /// How much of what I wrote a friend has not had yet.
    pub fn waiting_for(&mut self, k: &Key) {
        let Some(l) = &mut self.live else { return };
        let had = l.core.has(k);
        if l.shelf.waits.get(k).is_some_and(|w| (w.0, w.1) == (had, l.shelf.ver)) { return }
        let n = l.core.store.waiting(&core::talk(l.core.me(), *k), &l.core.me(), had);
        l.shelf.waits.insert(*k, (had, l.shelf.ver, n));
    }
    pub fn waits(&self, k: &Key) -> usize { self.live.as_ref().and_then(|l| l.shelf.waits.get(k)).map_or(0, |w| w.2) }

    /// Conversations nobody has looked at for a while go back to their last few messages.
    pub fn mind_pages(&mut self, now: f64) {
        // Left open for days, with much being said.
        let long: Vec<To> = self.live.as_ref().unwrap().wins.iter().filter(|(t, w)| w.wide && w.low && w.span.last.is_none() && self.view_to(t).is_some_and(|v| self.msgs(v).len() > MOST + 200)).map(|(t, _)| *t).collect();
        let l = self.live.as_mut().unwrap();
        for t in &long { if let Some(w) = l.wins.get_mut(t) { w.span = l.core.reader(&t.0, t.1).end(STEP); w.turn += 1 } }
        let mut again = long;
        for (t, w) in &mut l.wins {
            if w.wide && now - w.seen > 60.0 { *w = Win { turn: w.turn + 1, seen: w.seen, ..Win::new(l.core.reader(&t.0, t.1).end(SHUT)) }; again.push(*t) }
        }
        for t in again { self.lay_out(&t) }
    }

    // ------------------------------------------------------------ attachments
    /// An attachment is in view but not open. Open it, or fetch it from someone first.
    pub fn look(&mut self, ctx: &Context, f: &FileRef, now: f64) {
        let Some(x) = &f.far else { return };
        let l = self.live.as_mut().unwrap();
        // Opened for another conversation already.
        if l.shelf.open.contains_key(&x.hash) { return self.lay_out(&x.to.clone()) }
        if l.shelf.busy.contains(&x.hash) || l.shelf.bad.contains(&x.hash) { return }
        if l.core.store.has_file(&x.hash) { return self.open_file(ctx, x.to, &Part::File { name: f.name.clone(), len: f.len, hash: x.hash, kind: x.kind.clone() }) }
        match l.shelf.hunt.get(&x.hash) { Some(Hunt::On) => return, Some(Hunt::Off(t)) if now - t < 20.0 => return, _ => {} }
        let on = l.core.seek(&x.to.0, x.to.1, x.hash, f.len);
        l.shelf.hunt.insert(x.hash, if on { Hunt::On } else { Hunt::Off(now) });
    }
    /// Someone wants to do something with a file. That happens at once, or when it has arrived.
    pub fn with_file(&mut self, ctx: &Context, f: &FileRef, then: Then) {
        let now = ctx.input(|i| i.time);
        if let Some(x) = f.far.clone() && self.live.is_some() {
            let l = self.live.as_mut().unwrap();
            let hear = matches!(then, Then::Hear(..));
            if hear || !l.core.store.has_file(&x.hash) {
                l.shelf.then.retain(|t| t.0 != x.hash);
                l.shelf.then.push((x.hash, then));
                if let Some(Hunt::Off(_)) = l.shelf.hunt.get(&x.hash) { l.shelf.hunt.remove(&x.hash); }
                self.look(ctx, f, now);
                if let Some(Hunt::Off(_)) = self.live.as_ref().unwrap().shelf.hunt.get(&x.hash) { self.missing(ctx, &x.hash) }
                return;
            }
            l.core.store.used(&x.hash);
        }
        match then { Then::Save(f) => self.save_file(ctx, f), Then::Play(f) => self.play_file(ctx, &f), Then::Hear(..) => {} }
    }
    fn missing(&mut self, ctx: &Context, h: &[u8; 32]) {
        let l = self.live.as_mut().unwrap();
        let had = l.shelf.then.len();
        l.shelf.then.retain(|t| t.0 != *h);
        if l.shelf.then.len() < had { self.say(ctx, "Nobody who has that is online right now. Try again when they are") }
    }
    pub fn hunt_over(&mut self, ctx: &Context, h: [u8; 32], found: bool) {
        let now = ctx.input(|i| i.time);
        let l = self.live.as_mut().unwrap();
        if !found { l.shelf.hunt.insert(h, Hunt::Off(now)); return self.missing(ctx, &h) }
        l.shelf.hunt.remove(&h);
        l.shelf.tidy_at = l.shelf.tidy_at.min(now + 5.0);
        let (go, keep) = std::mem::take(&mut l.shelf.then).into_iter().partition(|t| t.0 == h && !matches!(t.1, Then::Hear(..)));
        l.shelf.then = keep;
        // A voice message has to be unpacked before it can be heard.
        let hear: Vec<FileRef> = l.shelf.then.iter().filter_map(|t| if let (x, Then::Hear(f, ..)) = t && *x == h { Some(f.clone()) } else { None }).collect();
        for f in hear { self.look(ctx, &f, now) }
        for (_, t) in go { match t { Then::Save(f) => self.save_file(ctx, f), Then::Play(f) => self.play_file(ctx, &f), _ => {} } }
        ctx.request_repaint();
    }
    pub fn size_of(&self, f: &FileRef) -> Option<(f32, f32)> { self.live.as_ref()?.shelf.sizes.get(&f.far.as_ref()?.hash).copied() }

    pub fn open_file(&mut self, ctx: &Context, to: To, p: &Part) {
        let l = self.live.as_mut().unwrap();
        let Part::File { name, hash, kind, .. } = p.clone() else { return };
        if !matches!(kind, FileKind::Picture | FileKind::Voice(..)) || l.shelf.open.contains_key(&hash) || !l.core.store.has_file(&hash) || l.shelf.bad.contains(&hash) || !l.shelf.busy.insert(hash) { return }
        let (tx, ctx, store) = (self.tx.clone(), ctx.clone(), l.core.store.clone());
        open_soon(move || {
            let path = store.file(&hash);
            store.used(&hash);
            let a = match kind { FileKind::Voice(secs, bars) => Some(Att::Voice(Voice::unpack(secs.clamp(0.0, 600.0), bars.iter().map(|b| *b as f32 / 255.0).collect(), std::fs::read(&path).unwrap_or_default()))), _ => crate::media::try_open(&name, Src::Path(path)).map(Att::Photo) };
            let _ = tx.send(Back::Opened(to, hash, a));
            ctx.request_repaint();
        });
    }
    pub fn opened(&mut self, ctx: &Context, to: To, hash: [u8; 32], a: Option<Att>) {
        let Some(l) = &mut self.live else { return };
        l.shelf.busy.remove(&hash);
        let Some(a) = a else { l.shelf.bad.insert(hash); return };
        if let Att::Photo(p) = &a { l.shelf.sizes.insert(hash, (p.img.width() as f32, p.img.height() as f32)); }
        l.shelf.open.insert(hash, a.clone());
        l.shelf.since.insert(hash, std::time::Instant::now());
        // Room 0 of a server stands for the server itself: its banner and icon.
        if to.1 == 0 && self.comm_by(&to.0).is_some() { let had = self.stuff_of; self.load_stuff(None); self.unflat(ctx, &to.0); self.load_stuff(had) } else { self.lay_out(&to) }
        let l = self.live.as_mut().unwrap();
        if let Att::Voice(v) = &a && let Some(k) = l.shelf.then.iter().position(|t| t.0 == hash) && let (_, Then::Hear(_, id, from)) = l.shelf.then.remove(k) { self.no_sound = false; let g = self.media_gain(); self.audio.play(id, v, from, g) }
    }
    /// Let go of what is open but has not been on screen, and keep the attachments on the disk below their limit.
    pub fn mind_shelf(&mut self, ctx: &Context, now: f64) {
        crate::art::let_go(now);
        let faces: HashSet<[u8; 32]> = self.d.users.iter().filter_map(|u| u.pic.map(|p| p.0)).collect();
        let playing = self.audio.current().or(self.audio.paused());
        let icons: HashSet<u64> = self.d.comms.iter().flat_map(|c| [&c.icon_pic, &c.banner_pic]).flatten().map(|p| p.id).collect();
        let l = self.live.as_mut().unwrap();
        let weight = |a: &Att| match a { Att::Photo(p) => p.weight(), Att::Voice(v) => v.weight(), _ => 0 };
        let mut total: usize = l.shelf.open.values().map(weight).sum();
        if total > HELD {
            let mut gone = HashSet::new();
            let mut list: Vec<([u8; 32], usize)> = l.shelf.open.iter().filter(|(h, a)| !faces.contains(*h) && l.shelf.since.get(*h).is_none_or(|t| t.elapsed().as_secs() >= 2) && match a { Att::Photo(p) => !crate::art::on_screen(p.id) && !icons.contains(&p.id), _ => playing.is_none() }).map(|(h, a)| (*h, weight(a))).collect();
            list.sort_by_key(|x| std::cmp::Reverse(x.1));
            for (h, w) in list { if total <= HELD / 2 { break } l.shelf.open.remove(&h); total -= w; gone.insert(h); }
            // They are referred to from the messages as well.
            if !gone.is_empty() { for t in l.wins.keys().copied().collect::<Vec<_>>() { self.lay_out(&t) } }
        }
        let l = self.live.as_mut().unwrap();
        if now < l.shelf.tidy_at || l.shelf.tidying { return }
        (l.shelf.tidying, l.shelf.tidy_at) = (true, now + 600.0);
        let mb = |n: u32| if n == 0 { u64::MAX } else { (n as u64) << 20 };
        let per: HashMap<[u8; 32], u64> = self.prefs.room_in.iter().filter_map(|(k, n)| Some((core::space::unhex(k)?, mb(*n)))).collect();
        let (all, me, store, tx, ctx) = (mb(self.prefs.room), l.core.me(), l.core.store.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || { let u = store.make_room(&me, &faces, all, &per); let _ = tx.send(Back::Room(u)); ctx.request_repaint() });
    }
    pub fn roomed(&mut self, u: core::store::Usage) { if let Some(l) = &mut self.live { l.shelf.tidying = false; l.shelf.usage = u } }
    /// The limit was changed, or something was removed.
    pub fn tidy_soon(&mut self) { if let Some(l) = &mut self.live { l.shelf.tidy_at = 0.0 } }

    /// Remove everything from others that can be fetched again.
    pub fn empty_shelf(&mut self, ctx: &Context) {
        let Some(l) = &mut self.live else { return };
        l.shelf.tidying = true;
        let faces: HashSet<[u8; 32]> = self.d.users.iter().filter_map(|u| u.pic.map(|p| p.0)).collect();
        let (me, store, tx, ctx) = (l.core.me(), l.core.store.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || { let u = store.make_room(&me, &faces, 0, &Default::default()); let _ = tx.send(Back::Room(u)); ctx.request_repaint() });
    }

    /// Forget a private chat on this computer, and if wanted, take back what I wrote on the other one as well.
    pub fn clear_chat(&mut self, ctx: &Context, k: usize, both: bool) {
        let Some(key) = self.peer(View::Dm(k)) else { self.d.dms[k].msgs.clear(); return };
        let l = self.live.as_mut().unwrap();
        let r = if both { l.core.take_back(&key).map(|_| ()) } else { Ok(()) }.and_then(|_| l.core.wipe(&key));
        match r {
            Ok(loose) => { for h in loose { l.shelf.open.remove(&h); let _ = std::fs::remove_file(l.core.store.file(&h)); } self.say(ctx, "Chat cleared") }
            Err(e) => self.say(ctx, format!("Couldn't clear it: {e}")),
        }
        let t = To(key, 0);
        self.live.as_mut().unwrap().wins.remove(&t);
        self.fresh.remove(&View::Dm(k));
        self.reply.remove(&format!("{:?}", View::Dm(k)));
        if matches!(self.side, Side::Thread(_)) { self.side = Side::None }
        self.lay_out(&t);
        self.tidy_soon();
    }
    /// Someone's picture in full size, for the viewer.
    pub fn large(&mut self, ctx: &Context, p: &Arc<Pic>) -> Arc<Pic> {
        match &self.large { Some((id, x)) if *id == p.id => return x.clone().unwrap_or(p.clone()), _ => {} }
        self.large = Some((p.id, None));
        let (tx, ctx, p2) = (self.tx.clone(), ctx.clone(), p.clone());
        open_soon(move || if let Some(x) = crate::media::open_large(&p2) { let _ = tx.send(Back::Large(p2.id, x)); ctx.request_repaint() });
        p.clone()
    }
}
