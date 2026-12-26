//! Real people: ties the core, which knows keys and signed entries, to the people and messages in the window.
use crate::app::*;
use crate::audio::Voice;
use crate::data::*;
use crate::media::{Back, FileRef, Src};
use eframe::egui::Context;
use porchlight_core as core;
use porchlight_core::{Bond, Call as Sig, Core, Entry, FileKind, Key, News, Part, Ref, SMALL, What};
use porchlight_core::show::{CAMERA, SCREEN};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where something is said: to a friend, or in a room of a server.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct To(pub Key, pub u64);

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Line { #[default] Free, /// I am calling, since when.
    Out(Key, u64, f64), /// They are calling.
    In(Key, u64, f64), Talking(Key, u64) }

pub struct Live {
    pub core: Core, /// For each person in `Data::users`, their key.
    pub keys: Vec<Option<Key>>,
    pub log: HashMap<To, Vec<Entry>>, ids: HashMap<(To, Ref), usize>, pub world: crate::world::World, /// Who is in which voice room, and which one I said I am in.
    here: HashMap<Key, (Key, u64)>, room: Option<(Key, u64)>, mates: Vec<Key>, told: HashMap<Key, [bool; 4]>, refs: HashMap<usize, Ref>, bonds: HashMap<Key, Bond>,
    pub typing: HashMap<(To, Key), f64>, typed: f64, pub line: Line, /// When a friend in a call dropped off.
    lost: Option<f64>, tune: f64,
    /// Pictures from friends in a call, and whether they are sharing or have their camera on.
    theirs: crate::video::Theirs, tex: HashMap<(Key, u8), eframe::egui::TextureHandle>, shown: HashMap<Key, (bool, bool)>, inked: Vec<u8>, ink_at: f64,
    /// Big files of mine, and whether they are still where they were.
    offers: HashMap<PathBuf, ([u8; 32], u64)>, still: HashMap<[u8; 32], (bool, f64)>, tidy_at: f64,
    asked: HashSet<[u8; 32]>, files: HashMap<[u8; 32], Att>, loading: HashSet<[u8; 32]>, saved: [u8; 32], save_at: f64, pub reach: Option<bool>,
}

/// Where everything is kept.
pub fn home() -> PathBuf { std::env::var_os("PORCHLIGHT_HOME").map(PathBuf::from).unwrap_or_else(|| dirs::data_local_dir().or_else(dirs::home_dir).unwrap_or_default().join("Porchlight")) }

/// When something was written, for showing. The date is whatever the writer's computer said, so it is brought back to one
/// that can be: not before 2000, and not in the future.
fn stamp(ms: i64) -> (String, &'static str) {
    use chrono::{Datelike, Local, TimeZone};
    let ms = ms.clamp(946_771_200_000, core::now().max(946_771_200_000));
    let Some(t) = Local.timestamp_millis_opt(ms).earliest() else { return ("?".into(), "Some day") };
    let days = Local::now().date_naive().signed_duration_since(t.date_naive()).num_days();
    let day = match days { ..=0 => "Today".to_owned(), 1 => "Yesterday".into(), 2..=6 => t.format("%A").to_string(), _ if t.year() == Local::now().year() => t.format("%A, %B %-d").to_string(), _ => t.format("%B %-d, %Y").to_string() };
    (t.format("%-I:%M %p").to_string(), fixed(&day))
}
/// The same text for good, kept once.
pub fn fixed(s: &str) -> &'static str {
    static ALL: std::sync::Mutex<Option<HashSet<&'static str>>> = std::sync::Mutex::new(None);
    let mut a = ALL.lock().unwrap_or_else(|e| e.into_inner());
    let a = a.get_or_insert_with(HashSet::new);
    if let Some(x) = a.get(s) { return x }
    let x: &'static str = Box::leak(s.to_owned().into_boxed_str());
    a.insert(x);
    x
}
fn emoji(n: &str) -> Option<&'static str> { crate::emoji_table::EMOJI.iter().find(|e| e.0 == n).map(|e| e.0) }

/// How I look, for friends. Their app draws it, so nothing in it may be out of range.
pub fn face(u: &User) -> Vec<u8> { serde_json::to_vec(u).unwrap_or_default() }
pub fn unface(b: &[u8], key: &Key, name: &str) -> User {
    let cut = |s: &str, n: usize| s.chars().filter(|c| !c.is_control()).take(n).collect::<String>();
    let short: String = key[..3].iter().map(|x| format!("{x:02x}")).collect();
    let seed = u32::from_le_bytes([key[0], key[1], key[2], 0]);
    let mut u: User = serde_json::from_slice(b).unwrap_or(User { name: String::new(), handle: String::new(), pronouns: String::new(), bio: String::new(), seed, status: Status::Offline, activity: String::new(), look: Cosmetics { banner: key[3] % 10, frame: 0, font: 0, effect: 0, c1: hex(0xFFC145), c2: hex(0xEF7F8E), animated: false }, pic: None });
    u.name = cut(name, 40);
    if u.name.trim().is_empty() { u.name = format!("Someone new ({short})") }
    u.handle = { let h: String = cut(&u.handle, 24).to_lowercase().chars().filter(|c| c.is_alphanumeric() || matches!(c, '.' | '_')).collect(); if h.is_empty() { short } else { h } };
    (u.pronouns, u.bio, u.activity) = (cut(&u.pronouns, 30), cut(&u.bio, 300), cut(&u.activity, 60));
    if u.pronouns == "bot" { u.pronouns.clear() }
    // Nobody can tell apart two people with the same face, so each picture has a number of its own.
    if let Some((h, _)) = &u.pic { u.seed = pic_seed(h) }
    u.look.banner %= 10;
    u.look.frame %= crate::art::FRAMES.len() as u8;
    u.look.font %= 6;
    u.look.effect %= crate::kit::EFFECTS.len() as u8;
    u
}

pub fn pic_seed(h: &[u8; 32]) -> u32 { u32::from_le_bytes([h[0], h[1], h[2], h[3]]) | 0x8000_0000 }

impl Live {
    /// Tell someone who just connected which voice room and jukebox I am at.
    pub fn greet(&mut self, k: &Key, juke: Option<Key>) { self.told.remove(k); self.core.call(k, Sig::Here(self.room)); self.core.call(k, Sig::Tuned(juke)) }
    pub fn have(&self, h: &[u8; 32]) -> Option<Att> { self.files.get(h).cloned() } }

impl App {
    /// Move in, or come back. `secret` is a recovery text from another computer.
    pub fn move_in(&mut self, ctx: &Context, name: &str, secret: Option<&str>) -> Result<(), String> {
        let dir = home();
        let c2 = ctx.clone();
        let opts = core::Opts { folder: std::env::var_os("PORCHLIGHT_FOLDER").map(PathBuf::from) };
        let core = Core::open(&dir, secret, opts, move |h| { match h { core::Hurry::Ring => crate::door::show(), core::Hurry::Message => crate::door::nudge(), _ => {} } c2.request_repaint() })?;
        crate::keep::files_in(dir.join("files"));
        let raw = core.store.raw("window");
        let theirs = crate::video::Theirs::default();
        core.on_pictures(theirs.viewer(ctx, core.eyes()));
        self.live = Some(Live { theirs, tex: HashMap::new(), shown: HashMap::new(), world: Default::default(), here: HashMap::new(), room: None, mates: vec![], told: HashMap::new(), inked: vec![], ink_at: 0.0, offers: HashMap::new(), still: HashMap::new(), tidy_at: 0.0, core, keys: vec![], log: HashMap::new(), ids: HashMap::new(), refs: HashMap::new(), bonds: HashMap::new(), typing: HashMap::new(), typed: 0.0, line: Line::Free, lost: None, tune: 0.0, asked: HashSet::new(), files: HashMap::new(), loading: HashSet::new(), saved: [0; 32], save_at: 0.0, reach: None });
        self.call = None;
        // The made-up people move out.
        for s in [&mut self.hush, &mut self.deafs, &mut self.shut, &mut self.silenced, &mut self.quiet] { s.clear() }
        (self.held, self.console, self.away, self.back, self.fwd, self.popped) = (vec![], vec![], vec![], vec![], vec![], vec![]);
        self.fresh.clear();
        self.playing.0 = false;
        if !raw.is_some_and(|r| self.take_kept(r)) {
            self.d = Data::fresh(if name.trim().is_empty() { "Me" } else { name.trim() });
            (self.tabs, self.cur) = (vec![View::Friends], 0);
            self.installed.clear();
            self.last_chan.clear();
            self.drafts.clear();
            *self.i("friends") = 2;
        } else { *self.i("friends") = 1 }
        // Tabs may lead to things that were removed.
        let ok: Vec<View> = self.tabs.iter().copied().filter(|v| match *v { View::Dm(k) => k < self.d.dms.len(), View::Chan(c, ch) => self.d.comms.get(c).is_some_and(|c| c.chan(ch).is_some()), View::Mod(c) => c < self.d.comms.len(), View::Person(_) => false, _ => true }).collect();
        self.tabs = if ok.is_empty() { vec![View::Friends] } else { ok };
        self.cur = self.cur.min(self.tabs.len() - 1);
        let live = self.live.as_mut().unwrap();
        live.keys.resize(self.d.users.len(), None);
        live.keys[ME] = None;
        self.page = Page::App;
        // Numbers made on different computers must not meet. Large ones mark sounds, so they stay below those.
        self.d.next = self.d.next.max((core::now() as usize ^ (std::process::id() as usize) << 20).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 26);
        self.show_me();
        self.learn_friends();
        self.stuff_of = None;
        if let Some(c) = self.d.comms.iter_mut().find(|c| c.space.is_none()) { (c.stuff.cards, c.stuff.events, c.stuff.docs) = (std::mem::take(&mut self.d.cards), std::mem::take(&mut self.d.events), std::mem::take(&mut self.d.docs)) }
        self.d.tracks.clear();
        self.learn_spaces(ctx);
        let v = self.view();
        self.to_end(v);
        self.side = Side::Members;
        Ok(())
    }

    pub fn key_of(&self, u: usize) -> Option<Key> { self.live.as_ref()?.keys.get(u).copied().flatten() }
    pub fn real(&self) -> bool { self.live.is_some() }
    /// The friend on the other side of a conversation, if they are real.
    pub fn peer(&self, v: View) -> Option<Key> { let View::Dm(k) = v else { return None }; let w = &self.d.dms.get(k)?.with; if w.len() == 1 { self.key_of(w[0]) } else { None } }
    /// Where a message written here goes, if it goes anywhere.
    pub fn to(&self, v: View) -> Option<To> { match v { View::Dm(_) => self.peer(v).map(|k| To(k, 0)), View::Chan(c, ch) => self.space_of(c).map(|s| To(s, ch as u64)), _ => None } }
    /// The place in the window that belongs to it.
    fn view_to(&self, t: &To) -> Option<View> { if t.1 == 0 { let u = self.live.as_ref()?.keys.iter().position(|k| *k == Some(t.0))?; Some(View::Dm(self.d.dms.iter().position(|d| d.with == [u])?)) } else { Some(View::Chan(self.comm_by(&t.0)?, t.1 as usize)) } }
    pub fn user_for(&mut self, key: &Key) -> usize {
        let l = self.live.as_mut().unwrap();
        if let Some(u) = l.keys.iter().position(|k| k.as_ref() == Some(key)) { return u }
        l.keys.push(Some(*key));
        self.d.users.push(unface(&[], key, ""));
        self.d.users.len() - 1
    }
    fn dm_for(&mut self, u: usize) -> usize { self.d.dms.iter().position(|d| d.with == [u]).unwrap_or_else(|| { self.d.dms.push(Dm { with: vec![u], title: None, msgs: vec![], unread: 0 }); self.d.dms.len() - 1 }) }

    fn show_me(&mut self) {
        let me = &self.d.users[ME];
        let mut m = me.clone();
        if !self.prefs.activity { m.activity.clear() }
        m.status = Status::Online;
        if let Some(l) = &self.live { l.core.look(&me.name, face(&m), STATUSES.iter().position(|s| s.0 == me.status).unwrap_or(0) as u8, me.pic.map(|p| p.0)) }
    }

    /// Bring the lists of friends and requests in line with the core.
    fn learn_friends(&mut self) {
        let list = self.live.as_ref().unwrap().core.store.friends();
        let (mut f, mut i, mut o, mut b) = (vec![], vec![], vec![], vec![]);
        let mut bonds = HashMap::new();
        for x in &list {
            let u = self.user_for(&x.key);
            let l = self.live.as_ref().unwrap();
            let status = match l.core.status_of(&x.key) { Some(s) if x.bond == Bond::Friends => STATUSES.get(s as usize).map_or(Status::Online, |s| s.0), _ => Status::Offline };
            let mut new = unface(&x.profile, &x.key, &x.name);
            // Two friends may have picked the same short name.
            if self.d.users.iter().enumerate().any(|(k, y)| k != u && y.handle == new.handle) { new.handle = format!("{}.{:02x}{:02x}", new.handle, x.key[0], x.key[1]) }
            new.status = status;
            self.d.users[u] = new;
            match x.bond { Bond::Friends => f.push(u), Bond::Wants => i.push(u), Bond::Asked => o.push(u), Bond::Blocked => b.push(u) }
            bonds.insert(x.key, x.bond);
            let t = To(x.key, 0);
            if x.bond == Bond::Friends && !self.live.as_ref().unwrap().log.contains_key(&t) {
                let e = self.live.as_ref().unwrap().core.messages(&x.key);
                let had = self.d.dms.iter().any(|d| d.with == [u]);
                if had || !e.is_empty() { self.dm_for(u); }
                self.live.as_mut().unwrap().log.insert(t, e);
                self.lay_out(&t);
            }
        }
        // Members of servers who are not friends.
        for u in 1..self.d.users.len() { if let Some(k) = self.live.as_ref().unwrap().keys.get(u).copied().flatten() && !list.iter().any(|f| f.key == k) { self.d.users[u].status = if self.live.as_ref().unwrap().core.online(&k) { Status::Online } else { Status::Offline } } }
        let new = i.iter().any(|u| !self.d.incoming.contains(u));
        (self.d.friends, self.d.incoming, self.d.outgoing, self.d.blocked) = (f, i, o, b);
        self.live.as_mut().unwrap().bonds = bonds;
        if new && self.started { self.knock() }
    }
    fn knock(&self) { if self.prefs.sounds { self.audio.chime(&[(523.3, 0.0), (659.3, 0.12)], self.prefs.output * 1.2) } }

    /// Accepting, removing and blocking happen in many places of the window. Whatever was changed there is done here.
    fn follow_lists(&mut self, ctx: &Context) {
        let l = self.live.as_ref().unwrap();
        let mut trouble = None;
        for (u, k) in l.keys.iter().enumerate() {
            let Some(k) = k else { continue };
            let had = l.bonds.get(k).copied();
            let now = if self.d.friends.contains(&u) { Some(Bond::Friends) } else if self.d.incoming.contains(&u) { Some(Bond::Wants) } else if self.d.outgoing.contains(&u) { Some(Bond::Asked) } else if self.d.blocked.contains(&u) { Some(Bond::Blocked) } else { None };
            if had == now { continue }
            let r = match (had, now) { (_, Some(Bond::Friends)) => l.core.accept(k), (_, Some(Bond::Blocked)) => l.core.block(k, true), (Some(Bond::Blocked), None) => l.core.block(k, false), (_, None) => l.core.part(k), (_, Some(Bond::Asked)) => l.core.ask_key(k).map(|_| ()), _ => Ok(()) };
            trouble = Some(r);
        }
        if let Some(r) = trouble { if let Err(e) = r { self.say(ctx, e) } self.learn_friends() }
    }

    /// Turn what was said into the messages on screen. Ones already known keep their number.
    pub fn lay_out(&mut self, to: &To) {
        let u = if to.1 == 0 { self.user_for(&to.0) } else { ME };
        let l = self.live.as_mut().unwrap();
        let Some(log) = l.log.get(to) else { return };
        let said = if to.1 == 0 { core::read(log) } else { let keepers: HashSet<Key> = l.core.space(&to.0, |s| s.members.keys().filter(|k| s.allows(k, core::space::may::TIDY)).copied().collect()).unwrap_or_default(); core::read_as(log, |k| keepers.contains(k)) };
        for m in said.iter().flat_map(|m| std::iter::once(m).chain(&m.thread)) { if !l.ids.contains_key(&(*to, m.id)) { self.d.next += 1; l.ids.insert((*to, m.id), self.d.next); l.refs.insert(self.d.next, m.id); } }
        if to.1 == 0 { if said.is_empty() && !self.d.dms.iter().any(|d| d.with == [u]) { return } self.dm_for(u); }
        let writers: HashSet<Key> = said.iter().flat_map(|m| std::iter::once(m.id.by).chain(m.thread.iter().map(|t| t.id.by))).collect();
        let me = self.live.as_ref().unwrap().core.me();
        let by: HashMap<Key, usize> = writers.into_iter().map(|k| (k, if k == me { ME } else { self.user_for(&k) })).collect();
        let now = core::now();
        fn one(a: &App, to: &To, me: &Key, by: &HashMap<Key, usize>, now: i64, m: core::Said) -> Msg {
            let l = a.live.as_ref().unwrap();
            let id = |r: &Ref| l.ids.get(&(*to, *r)).copied();
            let (at, day) = stamp(m.at);
            Msg { id: id(&m.id).unwrap_or(0), by: by[&m.id.by], text: m.text, at, day, reply: m.reply.as_ref().and_then(id), react: m.react.iter().filter_map(|(n, who)| Some(Reaction { name: emoji(n)?, n: who.len() as u32, mine: who.contains(me) })).collect(),
                att: m.parts.iter().map(|p| a.att_of(p)).chain(m.poll.map(|p| Att::Poll(Poll { q: p.q, mine: p.opts.iter().position(|o| o.1.contains(me)), opts: p.opts.into_iter().map(|(o, w)| (o, w.len() as u32)).collect(), until: closes(p.until, now) }))).collect(), edited: m.edited, pinned: m.pinned, kind: MsgKind::Normal, thread: m.thread.into_iter().map(|t| one(a, to, me, by, now, t)).collect(), quotes: m.quotes.iter().filter_map(|(s, r)| Some((s.clone(), id(r)?))).collect() }
        }
        let msgs: Vec<Msg> = said.into_iter().map(|m| one(self, to, &me, &by, now, m)).collect();
        match self.view_to(to) { Some(View::Dm(k)) => self.d.dms[k].msgs = msgs, Some(View::Chan(c, ch)) => if let Some(x) = self.d.comms[c].chan_mut(ch) { x.msgs = msgs }, _ => {} }
    }

    fn att_of(&self, p: &Part) -> Att {
        let l = self.live.as_ref().unwrap();
        match p {
            Part::Loop(k) => Att::Loop(*k as usize % crate::art::LOOPS.len()),
            Part::Sticker(k) => Att::Sticker(*k as usize % crate::art::STICKERS.len()),
            Part::File { name, len, hash, kind } => l.files.get(hash).cloned().unwrap_or_else(|| {
                let f = FileRef { name: std::path::Path::new(name).file_name().map_or("file".into(), |n| n.to_string_lossy().chars().take(120).collect()), len: *len, src: Src::Path(l.core.store.file(hash)), big: (*len > SMALL).then_some(*hash) };
                if *kind == FileKind::Video && f.big.is_none() && crate::media::is_video(&f.name) { Att::Clip(f) } else { Att::File(f) }
            }),
        }
    }
    /// Open pictures and voice messages that have arrived, away from the window's own thread.
    fn open_files(&mut self, ctx: &Context, to: &To) {
        let all: Vec<Part> = self.live.as_ref().unwrap().log.get(to).into_iter().flatten().filter_map(|e| if let Some((_, What::Say { parts, .. })) = e.inner() { Some(parts) } else { None }).flatten().collect();
        for p in all { self.open_file(ctx, *to, &p) }
    }
    pub fn open_file(&mut self, ctx: &Context, to: To, p: &Part) {
        let l = self.live.as_mut().unwrap();
        let Part::File { name, hash, kind, .. } = p.clone() else { return };
        if !matches!(kind, FileKind::Picture | FileKind::Voice(..)) || l.files.contains_key(&hash) || !l.core.store.has_file(&hash) || !l.loading.insert(hash) { return }
        let (tx, ctx, path) = (self.tx.clone(), ctx.clone(), l.core.store.file(&hash));
        std::thread::spawn(move || {
            let a = match kind { FileKind::Voice(secs, bars) => Some(Att::Voice(Voice::unpack(secs.clamp(0.0, 600.0), bars.iter().map(|b| *b as f32 / 255.0).collect(), std::fs::read(&path).unwrap_or_default()))), _ => crate::media::try_open(&name, Src::Path(path)).map(Att::Photo) };
            if let Some(a) = a { let _ = tx.send(Back::Opened(to, hash, a)); ctx.request_repaint() }
        });
    }
    pub fn opened(&mut self, ctx: &Context, to: To, hash: [u8; 32], a: Att) {
        let Some(l) = &mut self.live else { return };
        l.files.insert(hash, a);
        // Room 0 of a server stands for the server itself: its banner and icon.
        if to.1 == 0 && self.comm_by(&to.0).is_some() { let had = self.stuff_of; self.load_stuff(None); self.unflat(ctx, &to.0); self.load_stuff(had) } else { self.lay_out(&to) }
    }

    fn wrote(&mut self, ctx: &Context, key: &To, w: What) -> bool {
        let l = self.live.as_mut().unwrap();
        let r = if key.1 == 0 { l.core.write(&key.0, &w) } else {
            if matches!(w, What::Say { .. } | What::In { .. } | What::Poll { .. }) && !l.core.space(&key.0, |s| s.can_write(&l.core.me(), key.1)).unwrap_or(false) { self.say(ctx, "Your role can't post here"); return false }
            l.core.write_in(&key.0, &What::At { room: key.1, what: Box::new(w) })
        };
        match r {
            Ok(e) => { l.log.entry(*key).or_default().push(e); self.lay_out(key); self.open_files(ctx, key); true }
            Err(e) => { self.say(ctx, e); false }
        }
    }
    fn at_ref(&self, id: usize) -> Option<Ref> { self.live.as_ref()?.refs.get(&id).copied() }

    /// Send something to a friend. Gives back what could not be sent.
    pub fn post_live(&mut self, ctx: &Context, key: To, text: String, att: Vec<Att>, reply: Option<usize>, quotes: Vec<(String, usize)>) {
        // Big files stay where they are, but have to be read through once, which can take a while.
        let far = |a: &Att| -> Option<PathBuf> { let s = match a { Att::Photo(p) => &p.src, Att::File(f) | Att::Clip(f) => &f.src, _ => return None }; if let Src::Path(p) = s && std::fs::metadata(p).is_ok_and(|m| m.len() > SMALL) { Some(p.clone()) } else { None } };
        let wait: Vec<PathBuf> = att.iter().filter_map(far).filter(|p| !self.live.as_ref().unwrap().offers.contains_key(p)).collect();
        if !wait.is_empty() {
            self.say(ctx, if wait.len() == 1 { format!("Getting {} ready", wait[0].file_name().unwrap_or_default().to_string_lossy()) } else { format!("Getting {} big files ready", wait.len()) });
            let (tx, ctx, store) = (self.tx.clone(), ctx.clone(), self.live.as_ref().unwrap().core.store.clone());
            std::thread::spawn(move || { let done = wait.into_iter().map(|p| { let r = Core::offer(&store, &p); (p, r) }).collect(); let _ = tx.send(Back::Offered(Box::new(crate::media::Held { to: key, text, att, reply, quotes, done }))); ctx.request_repaint() });
            return;
        }
        let (mut parts, mut no) = (vec![], None);
        for a in &att {
            let l = self.live.as_mut().unwrap();
            if let Some(p) = far(a) {
                let name = match a { Att::Photo(p) => p.name.clone(), Att::File(f) | Att::Clip(f) => f.name.clone(), _ => String::new() };
                if let Some((hash, len)) = l.offers.remove(&p) { parts.push(Part::File { kind: if crate::media::is_video(&name) { FileKind::Video } else { FileKind::File }, name, len, hash }) }
                continue;
            }
            let mut file = |name: &str, bytes: std::io::Result<Vec<u8>>, kind: FileKind| match bytes {
                Ok(b) => match l.core.store.keep_file(&b) { Ok(hash) => { if matches!(kind, FileKind::Picture | FileKind::Voice(..)) { l.files.insert(hash, a.clone()); } parts.push(Part::File { name: name.into(), len: b.len() as u64, hash, kind }) } Err(e) => no = Some(e) },
                Err(_) => no = Some(format!("Couldn't read {name}")),
            };
            let read = |s: &Src| match s { Src::Path(p) => std::fs::read(p), Src::Bytes(b) => Ok(b.to_vec()) };
            match a {
                Att::Photo(p) => file(&p.name, read(&p.src), FileKind::Picture),
                Att::File(f) | Att::Clip(f) if f.len <= SMALL => file(&f.name, read(&f.src), if matches!(a, Att::Clip(_)) { FileKind::Video } else { FileKind::File }),
                Att::File(f) | Att::Clip(f) => no = Some(format!("Couldn't read {}", f.name)),
                Att::Poll(q) => {
                    let ms = [("closes in 1 hour", 3_600_000i64), ("closes in 1 day", 86_400_000), ("closes in 1 week", 604_800_000)].iter().find(|x| x.0 == q.until).map_or(0, |x| core::now() + x.1);
                    let w = What::Poll { q: q.q.trim().into(), opts: q.opts.iter().map(|o| o.0.trim().to_owned()).collect(), until: ms };
                    self.wrote(ctx, &key, w);
                }
                Att::Voice(v) => file("voice message", Ok(v.packed().to_vec()), FileKind::Voice(v.secs, v.bars.iter().map(|b| (b.clamp(0.0, 1.0) * 255.0) as u8).collect())),
                Att::Loop(k) => parts.push(Part::Loop(*k as u32)),
                Att::Sticker(k) => parts.push(Part::Sticker(*k as u32)),
                _ => no = Some("That can't be sent to friends yet".into()),
            }
        }
        if let Some(n) = no { self.say(ctx, n) }
        if text.is_empty() && parts.is_empty() { return }
        let w = What::Say { text, reply: reply.and_then(|r| self.at_ref(r)), quotes: quotes.into_iter().filter_map(|(s, id)| Some((s, self.at_ref(id)?))).collect(), parts };
        self.wrote(ctx, &key, w);
    }
    pub fn offered(&mut self, ctx: &Context, h: crate::media::Held) {
        if self.live.is_none() { return }
        let mut bad = vec![];
        for (p, r) in h.done { match r { Ok(x) => { self.live.as_mut().unwrap().offers.insert(p, x); } Err(e) => { self.say(ctx, e); bad.push(p) } } }
        let src = |a: &Att| match a { Att::Photo(p) => Some(p.src.clone()), Att::File(f) | Att::Clip(f) => Some(f.src.clone()), _ => None };
        let att = h.att.into_iter().filter(|a| !matches!(src(a), Some(Src::Path(p)) if bad.contains(&p))).collect();
        self.post_live(ctx, h.to, h.text, att, h.reply, h.quotes);
        if let Some(v) = self.view_to(&h.to) { self.to_end(v) }
    }
    pub fn answer_in(&mut self, ctx: &Context, key: To, id: usize, text: String) { if let Some(of) = self.at_ref(id) { self.wrote(ctx, &key, What::In { of, text }); } }
    pub fn vote_live(&mut self, ctx: &Context, key: To, id: usize, pick: Option<usize>) { if let Some(of) = self.at_ref(id) { self.wrote(ctx, &key, What::Vote { of, pick: pick.map(|p| p as u8) }); } }
    pub fn fetch_big(&mut self, ctx: &Context, who: Key, f: &FileRef) {
        let (Some(l), Some(h)) = (&self.live, f.big) else { return };
        let dir = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(std::env::temp_dir);
        if let Err(e) = l.core.fetch(&who, h, &f.name, f.len, &dir) { self.say(ctx, e) }
    }
    /// How far a big file is, or for one of mine, whether friends can still get it.
    pub fn big_state(&mut self, h: &[u8; 32], mine: bool, now: f64) -> (Option<core::files::Progress>, bool) {
        let Some(l) = &mut self.live else { return (None, true) };
        if !mine { return (l.core.fetching(h), true) }
        let s = l.still.entry(*h).or_insert((true, -9.0));
        if now - s.1 > 5.0 { *s = (l.core.offered(h).unwrap_or(false), now) }
        (None, s.0)
    }
    pub fn big_do(&self, h: &[u8; 32], pause: Option<bool>) { if let Some(l) = &self.live { match pause { Some(on) => l.core.pause(h, on), None => l.core.cancel(h) } } }
    pub fn edit_live(&mut self, ctx: &Context, key: To, id: usize, text: String) { if let Some(of) = self.at_ref(id) { self.wrote(ctx, &key, What::Edit { of, text }); } }
    pub fn remove_live(&mut self, ctx: &Context, key: To, id: usize) { if let Some(of) = self.at_ref(id) { self.wrote(ctx, &key, What::Remove { of }); } }
    pub fn pin_live(&mut self, ctx: &Context, key: To, id: usize, on: bool) { if let Some(of) = self.at_ref(id) { self.wrote(ctx, &key, What::Pin { of, on }); } }
    pub fn react_live(&mut self, ctx: &Context, key: To, id: usize, name: &str, on: bool) { if let Some(of) = self.at_ref(id) { self.wrote(ctx, &key, What::React { of, name: name.into(), on }); } }
    /// The message box of a conversation changed.
    pub fn typed(&mut self, v: View, now: f64) { if self.prefs.typing && let Some(t) = self.to(v) && let Some(l) = &mut self.live && now - l.typed > 2.0 { l.typed = now; if t.1 == 0 { l.core.typing(&t.0) } else { l.core.typing_in(&t.0, t.1) } } }

    /// What to say under the message box: who is typing, or what is still waiting to be delivered.
    pub fn under_box(&self, v: View, now: f64) -> Option<(bool, String)> {
        let l = self.live.as_ref()?;
        if let Some(t) = self.to(v).filter(|t| t.1 != 0) {
            let who: Vec<String> = l.typing.iter().filter(|((x, _), at)| *x == t && now - **at < 4.0).filter_map(|((_, k), _)| Some(self.user(l.keys.iter().position(|x| x.as_ref() == Some(k))?).name.split(' ').next()?.to_owned())).collect();
            match who.len() { 0 => {} 1 => return Some((true, format!("{} is typing", who[0]))), 2 => return Some((true, format!("{} and {} are typing", who[0], who[1]))), n => return Some((true, format!("{n} people are typing"))) }
            let me = l.core.me();
            let (many, last) = (l.core.space(&t.0, |s| s.members.len()).unwrap_or(1), l.log.get(&t).and_then(|v| v.iter().rev().find(|e| e.is_talk())).is_some_and(|e| e.head.by == me));
            return (many > 1 && last && l.core.around(&t.0).is_empty()).then(|| (false, "Nobody else is online. They get it as soon as one of them is, together with you".into()));
        }
        let k = self.peer(v)?;
        let View::Dm(d) = v else { return None };
        let name = self.user(self.d.dms[d].with[0]).name.split(' ').next()?.to_owned();
        if l.typing.get(&(To(k, 0), k)).is_some_and(|t| now - t < 4.0) { return Some((true, format!("{name} is typing"))) }
        let me = l.core.me();
        let had = l.core.has(&k);
        let n = l.log.get(&To(k, 0))?.iter().filter(|e| e.head.by == me && e.head.n > had && matches!(e.what(), Some(What::Say { .. } | What::In { .. } | What::Poll { .. }))).count();
        if n == 0 { return None }
        if l.core.online(&k) { return Some((false, "Sending".into())) }
        Some((false, if n == 1 { format!("Saved here. {name} gets it when you are both online") } else { format!("{n} messages are saved here. {name} gets them when you are both online") }))
    }

    pub fn live_frame(&mut self, ctx: &Context) {
        if self.live.is_none() { return }
        let now = ctx.input(|i| i.time);
        self.follow_lists(ctx);
        self.show_me();
        // Codes cover themselves up again after leaving their page.
        if self.page != Page::Settings || *self.i("set") != 0 { *self.i("code") = 0; *self.i("secret") = 0 }
        // Looking at a conversation is reading it. The line above the new part stays.
        if self.page == Page::App && ctx.input(|i| i.focused) && true { match self.view() { View::Dm(d) => if let Some(d) = self.d.dms.get_mut(d) { d.unread = 0 }, View::Chan(c, ch) => if let Some(x) = self.d.comms.get_mut(c).and_then(|c| c.chan_mut(ch)) { (x.unread, x.mentions) = (0, 0) }, _ => {} } }
        let mut friends = false;
        while let Some(n) = self.live.as_ref().and_then(|l| l.core.news()) {
            match n {
                News::Friends => friends = true,
                News::Online(k, on) => {
                    friends = true;
                    let l = self.live.as_mut().unwrap();
                    l.told.remove(&k);
                    l.inked.clear();
                    if on { l.core.call(&k, Sig::Here(l.room)); l.core.call(&k, Sig::Tuned(self.juke.on)) } else { self.juke.tuned.remove(&k); l.typing.retain(|t, _| t.1 != k); l.here.remove(&k); }
                    match l.line {
                        Line::Talking(p, _) if p == k => l.lost = if on { None } else { Some(now) },
                        // A call that was never answered does not outlive the connection.
                        Line::In(p, ..) if p == k && !on => l.line = Line::Free,
                        _ => {}
                    }
                }
                News::Said(k, list) => self.heard_from(ctx, To(k, 0), list, false),
                News::Space(s, list) => self.heard_space(ctx, s, list),
                News::Invited(_, s) => { self.learn_spaces(ctx); self.knock(); if self.modal == Modal_::None { self.modal = Modal_::Invited(s) } }
                News::TypingIn(s, r, k) => { self.live.as_mut().unwrap().typing.insert((To(s, r), k), now); ctx.request_repaint_after(std::time::Duration::from_secs(4)) }
                News::Has(..) => {}
                News::Got(_, p) => self.say(ctx, format!("{} is in your Downloads", p.file_name().unwrap_or_default().to_string_lossy())),
                News::Extra(k, b) => self.passing(ctx, k, &b),
                News::Typing(k) => { self.live.as_mut().unwrap().typing.insert((To(k, 0), k), now); ctx.request_repaint_after(std::time::Duration::from_secs(4)) }
                News::File(_) => { let all: Vec<To> = self.live.as_ref().unwrap().log.keys().copied().collect(); for k in all { self.open_files(ctx, &k) } let had = self.stuff_of; self.load_stuff(None); for s in self.d.comms.iter().filter_map(|c| c.space).collect::<Vec<_>>() { self.unflat(ctx, &s) } self.load_stuff(had) }
                News::Call(k, c) => self.signal(ctx, k, c, now),
                News::Reach(on) => self.live.as_mut().unwrap().reach = Some(on),
            }
        }
        if friends { self.learn_friends() }
        // Pictures of whichever conversation is open.
        if let Some(k) = self.to(self.view()) {
            self.open_files(ctx, &k);
            // Polls say how long they stay open.
            if now - self.live.as_ref().unwrap().tidy_at > 30.0 { self.live.as_mut().unwrap().tidy_at = now; self.lay_out(&k) }
        }
        self.look_at_friends(ctx);
        self.mind_spaces(ctx, now);
        self.mind_faces(ctx);
        self.mind_juke(ctx, now);
        let c = Self::comm_of(self.view());
        self.load_stuff(c);
        self.mind_call(ctx, now);
        if now >= self.live.as_ref().unwrap().save_at { self.save_now(); self.live.as_mut().unwrap().save_at = now + 2.0 }
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
    }
    pub fn save_now(&mut self) {
        let had = self.stuff_of;
        self.load_stuff(None);
        let raw = self.as_kept();
        self.load_stuff(had);
        let Some(raw) = raw else { return };
        let h = *blake3::hash(&raw).as_bytes();
        let l = self.live.as_mut().unwrap();
        if h != l.saved && l.core.store.put_raw("window", &raw).is_ok() { l.saved = h }
    }

    /// `kept` when the entries have found their place already.
    pub fn heard_from(&mut self, ctx: &Context, t: To, list: Vec<Entry>, kept: bool) {
        let l = self.live.as_mut().unwrap();
        let me = l.core.me();
        for e in &list { l.typing.remove(&(t, e.head.by)); }
        let new: Vec<&Entry> = list.iter().filter(|e| e.head.by != me && e.is_talk()).collect();
        let top: Vec<Ref> = new.iter().filter(|e| !matches!(e.inner(), Some((_, What::In { .. })))).map(|e| e.key()).collect();
        let n = new.len();
        let tag = format!("@{}", self.user(ME).handle).to_lowercase();
        let called = new.iter().filter(|e| matches!(e.inner(), Some((_, What::Say { text, .. })) if text.to_lowercase().contains(&tag))).count();
        if !kept { self.live.as_mut().unwrap().log.entry(t).or_default().extend(list) }
        if t.1 == 0 { let u = self.user_for(&t.0); if n > 0 { self.dm_for(u); } }
        self.lay_out(&t);
        self.open_files(ctx, &t);
        if n == 0 { return }
        let Some(v) = self.view_to(&t) else { return };
        let seen = self.page == Page::App && self.view() == v && ctx.input(|i| i.focused);
        if self.view() == v { self.to_end(v) }
        if seen { return }
        let mut loud = true;
        match v {
            View::Dm(d) => self.d.dms[d].unread += n as u32,
            View::Chan(c, ch) => {
                if !self.sees(c, ch) { return }
                let quiet = self.d.comms[c].muted;
                if let Some(x) = self.d.comms[c].chan_mut(ch) { x.unread += n as u32; x.mentions += called as u32; loud = called > 0 || !quiet && !x.muted && self.prefs.notify == 0 }
            }
            _ => {}
        }
        if let Some(first) = top.first().and_then(|r| self.live.as_ref().unwrap().ids.get(&(t, *r)).copied()) { self.fresh.entry(v).or_insert((first, 0)).1 += top.len() }
        if loud && self.user(ME).status != Status::Busy { self.knock(); ctx.send_viewport_cmd(eframe::egui::ViewportCommand::RequestUserAttention(eframe::egui::UserAttentionType::Informational)) }
    }

    /// My picture and those of others: fetched, opened, and handed to whatever draws faces.
    fn mind_faces(&mut self, ctx: &Context) {
        let want: Vec<(usize, [u8; 32], u64)> = self.d.users.iter().enumerate().filter_map(|(u, x)| x.pic.map(|p| (u, p.0, p.1))).collect();
        for (u, h, len) in want {
            let seed = pic_seed(&h);
            if crate::art::has_face(seed) { continue }
            let key = self.key_of(u);
            let l = self.live.as_mut().unwrap();
            if let Some(Att::Photo(p)) = l.files.get(&h) { crate::art::set_face(ctx, seed, p); continue }
            if len > crate::media::FACE as u64 { continue }
            if !l.core.store.has_file(&h) { if let Some(k) = key && l.core.online(&k) && l.asked.insert(h) { l.core.want_picture(&k, h, len) } continue }
            if !l.loading.insert(h) { continue }
            let (tx, ctx, path) = (self.tx.clone(), ctx.clone(), l.core.store.file(&h));
            std::thread::spawn(move || if let Some(p) = crate::media::open_face(&path) { let _ = tx.send(Back::Face(h, p)); ctx.request_repaint() });
        }
    }
    pub fn face_opened(&mut self, h: [u8; 32], p: Arc<crate::media::Pic>) { if let Some(l) = &mut self.live { l.files.insert(h, Att::Photo(p)); } }

    // ---------------------------------------------------------------- calls
    /// Start calling a friend. The call opens at once, and they join when they answer.
    pub fn ring(&mut self, ctx: &Context, v: View) -> bool {
        let Some(k) = self.peer(v) else { return true };
        let l = self.live.as_mut().unwrap();
        // They are calling at this moment, so this is an answer.
        if let Line::In(p, id, _) = l.line && p == k { l.core.call(&k, Sig::Take(id)); l.line = Line::Talking(k, id); return true }
        if matches!(l.line, Line::Talking(p, _) | Line::Out(p, ..) if p == k) { return true }
        if !l.core.online(&k) { let n = self.d.dms.get(match v { View::Dm(k) => k, _ => 0 }).map(|d| self.user(d.with[0]).name.clone()).unwrap_or_default(); self.say(ctx, format!("{n} isn't online right now")); return false }
        let id = core::now() as u64;
        l.core.call(&k, Sig::Ring(id));
        l.line = Line::Out(k, id, ctx.input(|i| i.time));
        l.tune = 0.0;
        true
    }
    /// I left the call, or never answered.
    pub fn hang_up(&mut self) {
        let Some(l) = &mut self.live else { return };
        if let Line::Out(k, id, _) | Line::Talking(k, id) = l.line { l.core.call(&k, Sig::End(id)); l.line = Line::Free; l.lost = None; }
    }
    pub fn decline(&mut self) { if let Some(l) = &mut self.live && let Line::In(k, id, _) = l.line { l.core.call(&k, Sig::End(id)); l.line = Line::Free } }
    pub fn answer(&mut self, ctx: &Context) {
        let Some(Line::In(k, ..)) = self.live.as_ref().map(|l| l.line) else { return };
        let u = self.user_for(&k);
        let v = View::Dm(self.dm_for(u));
        self.go(v);
        self.join(ctx, v);
    }
    /// Whether this friend is in the call with me, rather than still being called.
    pub fn joined(&self, u: usize) -> bool { let Some(k) = self.key_of(u) else { return false }; self.live.as_ref().is_some_and(|l| l.mates.contains(&k) || matches!(l.line, Line::Talking(p, _) if p == k)) }
    /// Everyone I am in a call with right now.
    pub fn mates(&self) -> Vec<Key> { self.live.as_ref().map(|l| l.mates.clone()).unwrap_or_default() }
    pub fn call_words(&self) -> Option<&'static str> { let l = self.live.as_ref()?; Some(match l.line { Line::Out(..) => "Calling", Line::Talking(..) if l.lost.is_some() => "Reconnecting", _ => return None }) }
    pub fn voice_of(&self, u: usize) -> Option<(f32, bool)> { let k = self.key_of(u)?; Some(self.live.as_ref()?.core.voices().level(&k)) }

    fn signal(&mut self, ctx: &Context, k: Key, c: Sig, now: f64) {
        let u = self.user_for(&k);
        let name = self.user(u).name.split(' ').next().unwrap_or("").to_owned();
        let l = self.live.as_mut().unwrap();
        match (c, l.line) {
            // We called each other at the same moment. The earlier call counts, for both.
            (Sig::Ring(id), Line::Out(p, mine, _)) if p == k => { let id = id.min(mine); l.line = Line::Talking(k, id) }
            // They lost the connection and are back.
            (Sig::Ring(id), Line::Talking(p, _)) if p == k => { l.core.call(&k, Sig::Take(id)); l.line = Line::Talking(k, id); l.lost = None }
            (Sig::Ring(id), Line::Free) => { l.line = Line::In(k, id, now); l.tune = 0.0 }
            (Sig::Ring(id), _) => { l.core.call(&k, Sig::End(id)); self.say(ctx, format!("{name} tried to call you")) }
            (Sig::Take(id), Line::Out(p, mine, _)) if p == k && id == mine => { l.line = Line::Talking(k, id); if let Some(c) = &mut self.call { c.since = now } }
            (Sig::End(_), Line::In(p, ..)) if p == k => { l.line = Line::Free; self.say(ctx, format!("{name} called. You can call back")) }
            (Sig::End(id), Line::Out(p, mine, _)) if p == k && id == mine => { l.line = Line::Free; self.leave_call(); self.say(ctx, format!("{name} can't talk right now")) }
            (Sig::End(_), Line::Talking(p, _)) if p == k => { l.line = Line::Free; self.leave_call(); self.say(ctx, format!("{name} left the call")) }
            (Sig::Tuned(s), _) => { match s { Some(s) => { self.juke.tuned.insert(k, s); } None => { self.juke.tuned.remove(&k); } } }
            (Sig::Here(at), _) => { match at { Some(at) if l.core.space(&at.0, |s| s.members.contains_key(&k)).unwrap_or(false) => { l.here.insert(k, at); } _ => { l.here.remove(&k); } } }
            (Sig::Showing(s, c), _) if l.mates.contains(&k) => {
                let was = l.shown.insert(k, (s, c)).unwrap_or_default();
                if !s { l.tex.remove(&(k, SCREEN)); }
                if !c { l.tex.remove(&(k, CAMERA)); }
                if s && !was.0 { self.say(ctx, format!("{name} is sharing their screen")); if self.prefs.sounds { self.audio.chime(&[(659.3, 0.0), (784.0, 0.1)], self.prefs.output * 0.9) } }
            }
            (Sig::Showing(..), _) => {}
            (Sig::Mine(m, d), _) => { for (s, on) in [(&mut self.hush, m), (&mut self.deafs, d)] { if on { s.insert(u); } else { s.remove(&u); } } }
            _ => {}
        }
    }

    /// New pictures from the friend in the call go to the screen.
    fn look_at_friends(&mut self, ctx: &Context) {
        let l = self.live.as_mut().unwrap();
        if l.mates.is_empty() { let _ = l.theirs.take(); l.tex.clear(); l.shown.clear(); l.inked.clear(); return }
        l.tex.retain(|k, _| l.mates.contains(&k.0));
        l.shown.retain(|k, _| l.mates.contains(k));
        for (k, img) in l.theirs.take() {
            if !l.shown.get(&k.0).is_some_and(|s| if k.1 == SCREEN { s.0 } else { s.1 }) { continue }
            let o = eframe::egui::TextureOptions::LINEAR;
            match l.tex.get_mut(&k) { Some(t) => t.set(img, o), None => { l.tex.insert(k, ctx.load_texture("friend", img, o)); } }
        }
    }
    /// Whether a friend in the call shares a screen, and has a camera on.
    pub fn shows(&self, u: usize) -> (bool, bool) { self.key_of(u).and_then(|k| self.live.as_ref()?.shown.get(&k).copied()).unwrap_or_default() }
    pub fn picture_of(&self, u: usize, kind: u8) -> Option<&eframe::egui::TextureHandle> { let k = self.key_of(u)?; self.live.as_ref()?.tex.get(&(k, kind)) }

    /// Drawings, pings and reactions, there and gone.
    fn passing(&mut self, ctx: &Context, k: Key, b: &[u8]) {
        let (u, now) = (self.user_for(&k), crate::art::now(ctx));
        if !self.joined(u) { return }
        let (me, keys) = self.live.as_ref().map(|l| (Some(l.core.me()), l.keys.clone())).unwrap_or_default();
        if let Ok(Passing::Come(s, room)) = postcard::from_bytes(b) {
            // Only from someone whose role lets them move people.
            if self.live.as_ref().unwrap().core.space(&s, |x| x.allows(&k, 16)).unwrap_or(false) && let Some(c) = self.comm_by(&s) && self.call.as_ref().is_some_and(|k| Self::comm_of(k.at) == Some(c)) && self.d.comms[c].chan(room as usize).is_some_and(|x| x.kind == ChanKind::Voice) { let n = self.user(u).name.clone(); self.join(ctx, View::Chan(c, room as usize)); self.say(ctx, format!("{n} moved you")) }
            return;
        }
        let Some(c) = &mut self.call else { return };
        let whose = |o: Option<Key>| match o { None => u, Some(x) if Some(x) == me => ME, Some(x) => keys.iter().position(|k| *k == Some(x)).unwrap_or(usize::MAX) };
        match postcard::from_bytes::<Passing>(b) {
            Ok(Passing::Ink(v)) => {
                c.strokes.retain(|s| s.who != u);
                for s in v.into_iter().take(400) {
                    if s.pts.is_empty() || s.pts.len() > 4000 { continue }
                    let [r, g, b, a] = s.color;
                    c.strokes.push(Stroke_ { color: eframe::egui::Color32::from_rgba_premultiplied(r, g, b, a), w: s.w.clamp(1.0, 60.0), pts: s.pts.iter().map(|p| eframe::egui::pos2(p.0 as f32 / 65535.0, p.1 as f32 / 65535.0)).collect(), who: u, on: whose(s.on), hard: s.hard });
                }
            }
            Ok(Passing::Ping(mine, x, y)) => c.pings.push(Ping { at: eframe::egui::pos2(x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)), born: now, who: u, on: whose(mine) }),
            Ok(Passing::Wipe) => c.strokes.clear(),
            Ok(Passing::React(n)) => if let Some(name) = emoji(&n) && c.floaters.len() < 60 { let k = c.floaters.len() as f32; c.floaters.push(Floater { name, x: 0.62 + 0.3 * (k * 1.7 + now).sin().abs(), born: now }) },
            _ => {}
        }
        ctx.request_repaint();
    }
    pub fn pass(&self, p: Passing) { if let Some(l) = &self.live && let Ok(b) = postcard::to_stdvec(&p) { for k in &l.mates { l.core.extra(k, b.clone()) } } }
    /// Send my drawing along whenever it changed, a few times a second at most.
    fn send_ink(&mut self, now: f64) {
        let Some(c) = &self.call else { return };
        let whose = |u: usize| if u == ME { None } else { self.key_of(u) };
        let v: Vec<Ink> = c.strokes.iter().filter(|s| s.who == ME).map(|s| Ink { color: s.color.to_array(), w: s.w, pts: s.pts.iter().map(|p| ((p.x * 65535.0) as u16, (p.y * 65535.0) as u16)).collect(), on: whose(s.on), hard: s.hard }).collect();
        let l = self.live.as_mut().unwrap();
        if now - l.ink_at < 0.12 || v.is_empty() && l.inked.is_empty() { return }
        l.ink_at = now;
        let empty = v.is_empty();
        let Ok(b) = postcard::to_stdvec(&Passing::Ink(v)) else { return };
        if b == l.inked { return }
        l.inked = if empty { vec![] } else { b.clone() };
        for k in &l.mates { l.core.extra(k, b.clone()) }
    }

    fn mind_call(&mut self, ctx: &Context, now: f64) {
        // Everyone in the same voice room counts, and so does the friend who picked up.
        let at = self.call.as_ref().map(|c| c.at);
        let mine = at.and_then(|v| if let View::Chan(..) = v { self.to(v) } else { None }).map(|t| (t.0, t.1));
        let l = self.live.as_mut().unwrap();
        if l.room != mine { l.room = mine; let all: Vec<Key> = l.keys.iter().flatten().copied().collect(); for k in all { if l.core.online(&k) { l.core.call(&k, Sig::Here(mine)) } } }
        let mut mates: Vec<Key> = match (mine, l.line) { (Some(r), _) => l.here.iter().filter(|x| *x.1 == r).map(|x| *x.0).collect(), (None, Line::Talking(k, _)) => vec![k], _ => vec![] };
        mates.sort();
        if mates != l.mates { l.core.line(&mates); l.told.retain(|k, _| mates.contains(k)); l.inked.clear(); l.mates = mates }
        // Who sits where, for the lists of channels.
        let seats: Vec<(usize, Key, u64)> = l.here.iter().filter_map(|(k, r)| Some((l.keys.iter().position(|x| x.as_ref() == Some(k))?, r.0, r.1))).collect();
        for c in &mut self.d.comms { let Some(s) = c.space else { continue }; for x in c.groups.iter_mut().flat_map(|g| &mut g.chans) { let mut v: Vec<usize> = seats.iter().filter(|p| p.1 == s && p.2 == x.id as u64).map(|p| p.0).collect(); v.sort(); if x.voice != v { x.voice = v } } }
        self.send_ink(now);
        let l = self.live.as_mut().unwrap();
        for k in &l.mates { if let Some(u) = l.keys.iter().position(|x| x.as_ref() == Some(k)) { l.core.voices().volume(k, if self.quiet.contains(&u) { 0.0 } else { self.volumes.get(&u).copied().unwrap_or(1.0) }) } }
        let deaf = self.call.as_ref().is_none_or(|c| c.deaf);
        self.audio.line((!l.mates.is_empty()).then(|| l.core.voices()), if deaf { 0.0 } else { self.prefs.output * 1.4 });
        if let Some(c) = &self.call {
            let s = [c.muted, c.deaf, c.sharing.is_some(), c.cam];
            for k in l.mates.clone() { if l.told.get(&k) != Some(&s) { l.told.insert(k, s); l.core.call(&k, Sig::Mine(s[0], s[1])); l.core.call(&k, Sig::Showing(s[2], s[3])) } }
            if !l.mates.is_empty() { ctx.request_repaint_after(std::time::Duration::from_millis(60)) }
        }
        let tune = |l: &mut Live, every: f64| if now - l.tune > every { l.tune = now; true } else { false };
        match l.line {
            Line::Out(k, id, t) => {
                if now - t > 45.0 || !l.core.online(&k) { l.core.call(&k, Sig::End(id)); l.line = Line::Free; self.leave_call(); self.say(ctx, "No answer"); return }
                if tune(l, 3.0) && !deaf { self.audio.chime(&[(392.0, 0.0), (392.0, 0.4)], self.prefs.output * 0.5) }
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
            Line::In(_, _, t) => {
                if now - t > 50.0 { l.line = Line::Free; return }
                if tune(l, 2.4) && self.prefs.sounds { self.audio.chime(&[(523.3, 0.0), (659.3, 0.18), (784.0, 0.36), (659.3, 0.54)], self.prefs.output * 1.6) }
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            Line::Talking(k, _) => {
                if l.lost.is_some_and(|t| now - t > 30.0) { l.line = Line::Free; l.lost = None; self.leave_call(); return self.say(ctx, "The connection was lost") }
                let _ = k;
                ctx.request_repaint_after(std::time::Duration::from_millis(60));
            }
            Line::Free => {}
        }
        // Whatever closed the call in the window ends it for them as well.
        if self.call.as_ref().is_none_or(|c| self.peer(c.at) != match self.live.as_ref().unwrap().line { Line::Out(k, ..) | Line::Talking(k, _) => Some(k), _ => None }) && !matches!(self.live.as_ref().unwrap().line, Line::In(..) | Line::Free) { self.hang_up() }
    }
}

/// Small things that pass between two people in a call. New ones go at the end.
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Passing { /// Everything I have drawn.
    Ink(Vec<Ink>), /// On whose screen, or nobody for my own, and where.
    Ping(Option<Key>, f32, f32), Wipe, React(String), /// Go to another voice room.
    Come(Key, u64) }
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Ink { color: [u8; 4], w: f32, pts: Vec<(u16, u16)>, on: Option<Key>, hard: bool }

fn closes(until: i64, now: i64) -> String {
    if until == 0 { return String::new() }
    let m = until.saturating_sub(now).saturating_add(30_000) / 60_000;
    if until <= now { return "closed".into() }
    let (n, s) = if m >= 2160 { ((m + 720) / 1440, "days") } else if m >= 1410 { (1, "day") } else if m >= 120 { ((m + 30) / 60, "hours") } else if m >= 60 { (1, "hour") } else if m >= 2 { (m, "minutes") } else { return "closes in a minute".into() };
    format!("closes in {n} {s}")
}

pub fn lived_in() -> bool { core::lived_in(Path::new(&home())) }
#[allow(dead_code)]
fn _is_send(a: Arc<Voice>) -> impl Send { a }

#[cfg(test)]
mod tests {
    use super::*;
    /// A date comes from someone else's computer and can be anything. Two of these used to end the app at every start.
    #[test]
    fn any_date_can_be_shown() {
        for ms in [i64::MIN, -8_334_601_228_800_000, -1, 0, 1, 951_826_800_000, core::now(), core::now() + 86_400_000 * 400, 8_210_266_876_799_999, i64::MAX] {
            let (at, day) = stamp(ms);
            assert!(at.ends_with("AM") || at.ends_with("PM"), "{ms}: {at}");
            assert!(day == "Today" || day.ends_with("2000") || day.contains(','), "{ms}: {day}");
            let _ = closes(ms, core::now());
        }
        assert_eq!(stamp(i64::MAX).1, "Today");
    }
}
