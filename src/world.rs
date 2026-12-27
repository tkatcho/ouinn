//! Servers shared with friends. The window keeps changing its own copy as if it were alone. This part notices what
//! changed, says so to the others, and brings in what they did.
use crate::app::*;
use crate::data::*;
use crate::icons as i;
use crate::live::{To, fixed};
use eframe::egui::{Color32, Context};
use porchlight_core::space::{Role, Room, hex};
use porchlight_core::{Conv, Entry, Key, Part, Space, Step, What};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::{BTreeMap, HashMap};

type Flat = BTreeMap<String, Vec<u8>>;

#[derive(Default)]
pub struct World { /// Each server as it was when both sides last agreed, by its number.
    base: HashMap<Conv, Flat>, last: HashMap<Conv, (Flat, f64)>, next: f64, plans: f64, /// What I last said about events in other places.
    pub told: HashMap<(To, porchlight_core::Ref), Vec<u8>>, /// Pictures of servers, once they are kept as files.
    pics: HashMap<u64, Part>, near: std::collections::HashSet<Key>, pub asked: Vec<Conv> }

#[derive(Serialize, Deserialize)]
struct Card { title: String, tag: u8, who: Vec<Key>, due: String, done: (u32, u32), col: u8, pos: u32 }
#[derive(Serialize, Deserialize)]
pub struct Ev { title: String, day: u8, time: String, slots: Vec<(String, String, u32)>, note: String, banner: u8, reserve: bool, multi: bool, pos: u32 }
impl Ev {
    pub fn of(e: &Event, pos: u32) -> Self { Self { title: e.title.clone(), day: e.day as u8, time: e.time.clone(), slots: e.slots.iter().map(|s| (s.name.clone(), s.icon.to_owned(), s.max)).collect(), note: e.note.clone(), banner: e.banner, reserve: e.reserve, multi: e.multi, pos } }
    /// It comes from someone else, so everything in it is kept within bounds.
    pub fn event(self, id: usize) -> Option<Event> {
        if self.slots.is_empty() || self.slots.len() > 30 { return None }
        Some(Event { id, title: short(&self.title, 100), day: self.day as usize % 7, time: short(&self.time, 20), slots: self.slots.iter().map(|s| Slot { name: short(&s.0, 30), icon: mark(&s.1, i::USER), max: s.2.min(500) }).collect(), signed: vec![], note: short(&self.note, 1000), banner: self.banner % 10, reserve: self.reserve, multi: self.multi, guests: vec![], more: vec![] })
    }
}
#[derive(Serialize, Deserialize)]
struct Leaf { title: String, icon: String, body: String, by: Key, checks: Vec<(String, bool)>, pos: u32 }
#[derive(Serialize, Deserialize)]
struct Song { title: String, by: String, vid: String, len: u32, art: u8, from: Key, at: i64 }
/// What is playing: which song, since when, and where it was stopped.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub struct Now { pub song: u64, pub since: i64, pub held: Option<i64> }

pub fn b<T: Serialize>(t: &T) -> Vec<u8> { postcard::to_stdvec(t).unwrap_or_default() }
pub fn un<T: DeserializeOwned>(v: &[u8]) -> Option<T> { postcard::from_bytes(v).ok() }
fn short(s: &str, n: usize) -> String { s.chars().filter(|c| !c.is_control() || *c == '\n').take(n).collect() }
/// Only marks from the icon font. Anything else would stay in memory for good, and there could be no end to it.
fn mark(s: &str, or: &'static str) -> &'static str { let mut c = s.chars(); match (c.next(), c.next()) { (Some(x), None) if ('\u{e000}'..='\u{f8ff}').contains(&x) => fixed(s), _ => or } }
const KINDS: [ChanKind; 8] = [ChanKind::Text, ChanKind::News, ChanKind::Voice, ChanKind::App(AppKind::Boards), ChanKind::App(AppKind::Muster), ChanKind::App(AppKind::Pages), ChanKind::App(AppKind::Console), ChanKind::App(AppKind::Jukebox)];
fn color(c: [u8; 4]) -> Color32 { Color32::from_rgb(c[0], c[1], c[2]) }

impl App {
    fn world(&mut self) -> &mut World { &mut self.live.as_mut().unwrap().world }
    pub fn comm_by(&self, s: &Conv) -> Option<usize> { self.d.comms.iter().position(|c| c.space.as_ref() == Some(s)) }

    /// The boards, sign-ups, pages and songs that are open belong to one server at a time.
    pub fn load_stuff(&mut self, c: Option<usize>) {
        if !self.real() || self.stuff_of == c { return }
        let swap = |a: &mut App, k: usize| if let Some(cm) = a.d.comms.get_mut(k) { let s = &mut cm.stuff; std::mem::swap(&mut s.cards, &mut a.d.cards); std::mem::swap(&mut s.events, &mut a.d.events); std::mem::swap(&mut s.docs, &mut a.d.docs); std::mem::swap(&mut s.tracks, &mut a.d.tracks); std::mem::swap(&mut s.now, &mut a.d.now) };
        if let Some(k) = self.stuff_of { swap(self, k) }
        if let Some(k) = c { swap(self, k) }
        self.stuff_of = c;
    }

    /// A server as names and values, the way it is told to others.
    fn flat(&mut self, c: usize) -> Flat {
        let pics = [self.d.comms[c].banner_pic.clone(), self.d.comms[c].icon_pic.clone()].map(|p| p.and_then(|p| self.keep_pic(&p)));
        let me = self.live.as_ref().unwrap().core.me();
        let inside: Option<std::collections::HashSet<Key>> = self.d.comms[c].space.and_then(|s| self.live.as_ref().unwrap().core.space(&s, |s| s.members.keys().copied().collect()));
        let next = &mut self.d.next;
        let cm = &mut self.d.comms[c];
        let mut fix = |id: &mut usize| if *id == 0 { *next += 1; *id = *next };
        for g in &mut cm.groups { fix(&mut g.id) }
        for x in &mut cm.stuff.cards { fix(&mut x.id) }
        for x in &mut cm.stuff.docs { fix(&mut x.id) }
        for x in &mut cm.stuff.tracks { fix(&mut x.id) }
        let key = |u: usize| if u == ME { Some(me) } else { self.live.as_ref().unwrap().keys.get(u).copied().flatten() };
        let cm = &self.d.comms[c];
        let mut f = Flat::new();
        f.insert("info/name".into(), b(&cm.name));
        f.insert("info/about".into(), b(&cm.about));
        f.insert("info/look".into(), b(&(cm.icon, cm.color.to_array(), cm.banner)));
        for (n, p) in ["info/pic.banner", "info/pic.icon"].iter().zip(&pics) { if let Some(p) = p { f.insert((*n).into(), b(p)); } }
        for (k, g) in cm.groups.iter().enumerate() {
            f.insert(format!("group/{}", g.id), b(&(&g.name, k as u32)));
            for (j, x) in g.chans.iter().enumerate() {
                let list = |v: &Vec<usize>| v.iter().map(|r| *r as u64).collect();
                f.insert(format!("chan/{}", x.id), b(&Room { name: x.name.clone(), icon: x.icon.into(), kind: KINDS.iter().position(|k| *k == x.kind).unwrap_or(0) as u8, topic: x.topic.clone(), access: list(&x.access), writers: list(&x.writers), away: x.away, group: g.id as u64, pos: j as u32 }));
            }
        }
        for (k, r) in cm.roles.iter().enumerate() {
            f.insert(format!("role/{}", r.id), b(&Role { name: r.name.clone(), color: r.color.to_array(), perms: r.perms.clone(), separate: r.separate, self_assign: r.self_assign, pos: k as u32 + 1 }));
            if r.id != 0 { for u in &r.members { if let Some(k) = key(*u) { f.insert(format!("rm/{}/{}", r.id, hex(&k)), vec![]); } } }
        }
        for (u, why) in &cm.banned { if let Some(k) = key(*u) { f.insert(format!("ban/{}", hex(&k)), b(why)); } }
        let s = &cm.stuff;
        for (k, x) in s.cards.iter().enumerate() { f.insert(format!("card/{}", x.id), b(&Card { title: x.title.clone(), tag: x.tag as u8, who: x.who.iter().filter_map(|u| key(*u)).collect(), due: x.due.clone(), done: x.done, col: x.col as u8, pos: k as u32 })); }
        for (k, e) in s.events.iter().enumerate() {
            f.insert(format!("event/{}", e.id), b(&Ev::of(e, k as u32)));
            for g in &e.guests { f.insert(format!("guest/{}/{}", e.id, hex(&g.key)), b(&(&g.name, &g.picks, g.at))); }
            for u in e.signed.iter().map(|x| x.0).collect::<std::collections::HashSet<_>>() { if let Some(k) = key(u).filter(|k| inside.as_ref().is_none_or(|i| i.contains(k)) || !e.guests.iter().any(|g| g.key == *k)) { f.insert(format!("sign/{}/{}", e.id, hex(&k)), b(&e.signed.iter().filter(|x| x.0 == u).map(|x| x.1 as u8).collect::<Vec<_>>())); } }
        }
        for (k, d) in s.docs.iter().enumerate() { f.insert(format!("doc/{}", d.id), b(&Leaf { title: d.title.clone(), icon: d.icon.into(), body: d.body.clone(), by: key(d.by).unwrap_or(me), checks: d.checks.clone(), pos: k as u32 })); }
        for t in &s.tracks {
            f.insert(format!("track/{}", t.id), b(&Song { title: t.title.clone(), by: t.by.clone(), vid: t.vid.clone(), len: t.len, art: t.art, from: key(t.from).unwrap_or(me), at: t.at }));
            for u in &t.fans { if let Some(k) = key(*u) { f.insert(format!("vote/{}/{}", t.id, hex(&k)), vec![]); } }
        }
        if s.now != Now::default() { f.insert("juke/now".into(), b(&s.now)); }
        f
    }

    /// Pictures of a server travel as files.
    fn keep_pic(&mut self, p: &crate::media::Pic) -> Option<Part> {
        if let Some(x) = self.world().pics.get(&p.id) { return Some(x.clone()) }
        let raw = match &p.src { crate::media::Src::Path(f) => std::fs::read(f).ok(), crate::media::Src::Bytes(b) => Some(b.to_vec()) }.filter(|r| r.len() < 3 << 20).unwrap_or_else(|| crate::media::png(&p.img));
        let l = self.live.as_mut().unwrap();
        let hash = l.core.store.keep_file(&raw).ok()?;
        let part = Part::File { name: "picture".into(), len: raw.len() as u64, hash, kind: porchlight_core::FileKind::Picture };
        l.world.pics.insert(p.id, part.clone());
        Some(part)
    }

    /// Bring the window's copy in line with what everyone agreed on. Unread counts and the like stay as they are.
    pub fn unflat(&mut self, ctx: &Context, conv: &Conv) {
        let Some(c) = self.comm_by(conv) else { return };
        let Some(s) = self.live.as_ref().unwrap().core.space_copy(conv) else { return };
        if s.founder.is_none() { return }
        let mut people = HashMap::<Key, usize>::new();
        let me = self.live.as_ref().unwrap().core.me();
        people.insert(me, ME);
        for k in s.members.keys() { if *k != me { let u = self.user_for(k); people.insert(*k, u); if let Some(v) = s.things.get(&format!("who/{}", hex(k))) && let Some((name, face, _)) = un::<(String, Vec<u8>, Option<([u8; 32], u64)>)>(v) { self.meet_member(u, k, &name, &face) } } }
        let who = |k: &Key, a: &mut App| people.get(k).copied().unwrap_or_else(|| a.user_for(k));
        let last = |k: &str| k.rsplit('/').next().and_then(porchlight_core::space::unhex);
        let id = |k: &str| k.split('/').nth(1).and_then(|x| x.parse::<usize>().ok());
        let under = |p: &'static str| s.things.range(p.to_owned()..).take_while(move |(k, _)| k.starts_with(p));

        let mut groups: Vec<(u32, Group)> = under("group/").filter_map(|(k, v)| { let (name, pos) = un::<(String, u32)>(v)?; let id = id(k)?; let open = self.d.comms[c].groups.iter().find(|g| g.id == id).is_none_or(|g| g.open); Some((pos, Group { id, name: short(&name, 60), open, chans: vec![] })) }).collect();
        groups.sort_by_key(|g| (g.0, g.1.id));
        let mut groups: Vec<Group> = groups.into_iter().map(|g| g.1).collect();
        let mut old: HashMap<usize, Channel> = std::mem::take(&mut self.d.comms[c].groups).into_iter().flat_map(|g| g.chans).map(|x| (x.id, x)).collect();
        let mut rooms: Vec<(usize, Room)> = under("chan/").filter_map(|(k, v)| Some((id(k)?, un::<Room>(v)?))).collect();
        rooms.sort_by_key(|r| (r.1.pos, r.0));
        let mut fresh = vec![];
        for (id, r) in rooms {
            let kind = KINDS.get(r.kind as usize).copied().unwrap_or(ChanKind::Text);
            let mut x = old.remove(&id).unwrap_or_else(|| { fresh.push(id); Channel { id, name: String::new(), icon: i::HASH, kind, topic: String::new(), unread: 0, mentions: 0, access: vec![], writers: vec![], away: false, muted: false, msgs: vec![], voice: vec![] } });
            let list = |v: Vec<u64>| v.into_iter().map(|r| r as usize).collect();
            (x.name, x.icon, x.kind, x.topic, x.access, x.writers, x.away) = (short(&r.name, 60), mark(&r.icon, i::HASH), kind, short(&r.topic, 300), list(r.access), list(r.writers), r.away);
            if groups.is_empty() { groups.push(Group { id: 1, name: "Channels".into(), open: true, chans: vec![] }) }
            let g = groups.iter().position(|g| g.id as u64 == r.group).unwrap_or(0);
            groups[g].chans.push(x);
        }
        let mut roles: Vec<(u32, Rank)> = under("role/").filter_map(|(k, v)| { let r = un::<Role>(v)?; Some((r.pos, Rank { id: id(k)?, name: short(&r.name, 40), color: color(r.color), perms: r.perms, members: vec![], separate: r.separate, self_assign: r.self_assign })) }).collect();
        roles.sort_by_key(|r| (r.1.id == 0, r.0, r.1.id));
        let mut roles: Vec<Rank> = roles.into_iter().map(|r| r.1).collect();
        for (k, _) in under("rm/") { if let (Some(r), Some(w)) = (id(k), last(k)) && let Some(r) = roles.iter_mut().find(|x| x.id == r) && let Some(u) = people.get(&w) { r.members.push(*u) } }
        let banned = under("ban/").filter_map(|(k, v)| Some((last(k)?, un::<String>(v).unwrap_or_default()))).collect::<Vec<_>>().into_iter().map(|(k, w)| (who(&k, self), short(&w, 100))).collect();
        let owner = s.owner.map_or(ME, |o| who(&o, self));

        let mut cards: Vec<(u32, BoardCard)> = under("card/").filter_map(|(k, v)| { let x = un::<Card>(v)?; Some((x.pos, BoardCard { id: id(k)?, title: short(&x.title, 300), tag: x.tag as usize % TAGS.len(), who: x.who.iter().filter_map(|k| people.get(k).copied()).collect(), due: short(&x.due, 40), done: x.done, col: x.col as usize % BOARD_COLS.len() })) }).collect();
        cards.sort_by_key(|x| (x.0, x.1.id));
        let mut events: Vec<(u32, Event)> = under("event/").filter_map(|(k, v)| { let x = un::<Ev>(v)?; Some((x.pos, x.event(id(k)?)?)) }).collect();
        events.sort_by_key(|x| (x.0, x.1.id));
        for (k, v) in under("sign/") { if let (Some(e), Some(w), Some(l)) = (id(k), last(k), un::<Vec<u8>>(v)) && let Some(e) = events.iter_mut().find(|x| x.1.id == e) && let Some(u) = people.get(&w) { for s in l { if (s as usize) < e.1.slots.len() { e.1.signed.push((*u, s as usize)) } } } }
        for (k, v) in under("guest/") {
            let (Some(e), Some(w), Some((name, picks, at))) = (id(k), last(k), un::<(String, Vec<u8>, i64)>(v)) else { continue };
            let Some(n) = events.iter().position(|x| x.1.id == e).filter(|n| events[*n].1.guests.len() < 200) else { continue };
            // Whoever came in since then speaks for themselves.
            if !people.contains_key(&w) {
                let u = who(&w, self);
                if !(self.d.friends.contains(&u) || self.d.incoming.contains(&u) || self.d.outgoing.contains(&u) || self.d.blocked.contains(&u)) && !name.trim().is_empty() { self.d.users[u].name = short(&name, 40) }
                let e = &mut events[n].1;
                for s in &picks { if (*s as usize) < e.slots.len() { e.signed.push((u, *s as usize)) } }
            }
            events[n].1.guests.push(crate::plans::Guest { key: w, name, picks, at });
        }
        let mut docs: Vec<(u32, Key, Doc)> = under("doc/").filter_map(|(k, v)| { let x = un::<Leaf>(v)?; Some((x.pos, x.by, Doc { id: id(k)?, title: short(&x.title, 100), icon: mark(&x.icon, i::NOTE), body: short(&x.body, 40_000), by: ME, checks: x.checks.into_iter().take(200).map(|(s, on)| (short(&s, 300), on)).collect() })) }).collect();
        docs.sort_by_key(|x| (x.0, x.2.id));
        let docs = docs.into_iter().map(|(_, k, d)| Doc { by: who(&k, self), ..d }).collect();
        let mut tracks: Vec<Track> = under("track/").filter_map(|(k, v)| { let x = un::<Song>(v)?; if !crate::juke::is_id(&x.vid) { return None } Some((x.from, Track { id: id(k)?, title: short(&x.title, 200), by: short(&x.by, 100), len: x.len.min(86_400), votes: 0, from: ME, art: x.art % 10, mine: false, vid: x.vid, at: x.at, fans: vec![] })) }).collect::<Vec<_>>().into_iter().map(|(k, t)| Track { from: who(&k, self), ..t }).collect();
        for (k, _) in under("vote/") { if let (Some(t), Some(w)) = (id(k), last(k)) && let Some(t) = tracks.iter_mut().find(|x| x.id == t) && let Some(u) = people.get(&w) { t.fans.push(*u); t.votes += 1; t.mine |= *u == ME } }
        tracks.sort_by_key(|t| (t.at, t.id));

        let part = |n: &str| s.things.get(n).and_then(|v| un::<Part>(v));
        let pics = [part("info/pic.banner"), part("info/pic.icon")].map(|p| p.map(|p| self.open_pic(ctx, conv, p)));
        let here: Vec<usize> = s.here().iter().filter_map(|k| people.get(k).copied()).collect();
        let get = |n: &str| s.things.get(n).and_then(|v| un::<String>(v));
        let cm = &mut self.d.comms[c];
        (cm.groups, cm.roles, cm.banned, cm.owner) = (groups, roles, banned, owner);
        cm.name = short(&get("info/name").unwrap_or_default(), 60);
        if cm.name.trim().is_empty() { cm.name = "A server".into() }
        cm.about = short(&get("info/about").unwrap_or_default(), 1000);
        if let Some((icon, col, banner)) = s.things.get("info/look").and_then(|v| un::<(String, [u8; 4], u8)>(v)) { cm.icon = mark(&icon, i::DOOR_OPEN); cm.color = color(col); cm.banner = banner % 10 }
        // While a picture is still on its way the old one stays.
        for (k, x) in pics.into_iter().enumerate() { let at = if k == 0 { &mut cm.banner_pic } else { &mut cm.icon_pic }; match x { None => *at = None, Some(Some(p)) => *at = Some(p), Some(None) => {} } }
        cm.members = here;
        if !cm.members.contains(&ME) { cm.members.insert(0, ME) }
        cm.total = cm.members.len() as u32;
        cm.stuff.cards = cards.into_iter().map(|x| x.1).collect();
        cm.stuff.events = events.into_iter().map(|x| x.1).collect();
        cm.stuff.docs = docs;
        cm.stuff.tracks = tracks;
        cm.stuff.now = s.things.get("juke/now").and_then(|v| un(v)).unwrap_or_default();
        // Rooms that are gone cannot stay open.
        for id in old.into_keys() { self.close_room(c, id) }
        for id in fresh { self.lay_out(&To(*conv, id as u64)) }
        let f = self.flat(c);
        self.world().base.insert(*conv, f);
    }
    fn open_pic(&mut self, ctx: &Context, conv: &Conv, p: Part) -> Option<std::sync::Arc<crate::media::Pic>> {
        let Part::File { hash, .. } = &p else { return None };
        if let Some(Att::Photo(x)) = self.live.as_ref().unwrap().have(hash) { self.world().pics.insert(x.id, p.clone()); return Some(x) }
        self.open_file(ctx, To(*conv, 0), &p);
        None
    }
    /// Someone from a server who is not a friend, as they describe themselves there.
    fn meet_member(&mut self, u: usize, k: &Key, name: &str, face: &[u8]) {
        if self.d.friends.contains(&u) || self.d.incoming.contains(&u) || self.d.outgoing.contains(&u) || self.d.blocked.contains(&u) { return }
        let on = self.live.as_ref().unwrap().core.online(k);
        let mut new = crate::live::unface(face, k, name);
        if self.d.users.iter().enumerate().any(|(j, y)| j != u && y.handle == new.handle) { new.handle = format!("{}.{:02x}{:02x}", new.handle, k[0], k[1]) }
        new.status = if on { Status::Online } else { Status::Offline };
        self.d.users[u] = new;
    }

    /// A channel is gone. Whoever was in it stays in the server.
    pub fn close_room(&mut self, c: usize, id: usize) {
        let v = View::Chan(c, id);
        self.last_chan.retain(|_, x| *x != id);
        if self.call.as_ref().is_some_and(|k| k.at == v) { self.leave_call() }
        let next = self.d.comms.get(c).and_then(|cm| cm.groups.iter().flat_map(|g| &g.chans).filter(|x| x.id != id && self.sees(c, x.id)).min_by_key(|x| x.kind == ChanKind::Voice).map(|x| x.id));
        let there = next.map(|n| View::Chan(c, n));
        for k in 0..self.tabs.len() { if self.tabs[k] == v { self.tabs[k] = there.unwrap_or(View::Blank) } }
        let cur = self.tabs.get(self.cur).copied();
        let mut seen = vec![];
        self.tabs.retain(|t| !seen.contains(t) && { seen.push(*t); true });
        if let Some(t) = cur && let Some(k) = self.tabs.iter().position(|x| *x == t) { self.cur = k }
        self.cur = self.cur.min(self.tabs.len().saturating_sub(1));
        self.popped.retain(|x| x.1 != v);
        self.back.retain(|s| s.view != v);
        self.fwd.retain(|s| s.view != v);
        self.fresh.remove(&v);
        if let Some(t) = there { self.to_end(t) }
    }
    /// Take a server out of the window.
    pub fn drop_comm(&mut self, c: usize) {
        self.load_stuff(None);
        if self.call.as_ref().is_some_and(|k| Self::comm_of(k.at) == Some(c)) { self.leave_call() }
        self.d.comms.remove(c);
        let fix = |v: &View| match *v { View::Chan(x, _) | View::Mod(x) if x == c => None, View::Chan(x, ch) if x > c => Some(View::Chan(x - 1, ch)), View::Mod(x) if x > c => Some(View::Mod(x - 1)), v => Some(v) };
        self.tabs = self.tabs.iter().filter_map(fix).collect();
        self.popped.retain_mut(|x| if let Some(v) = fix(&x.1) { x.1 = v; true } else { false });
        if self.tabs.is_empty() { self.tabs.push(View::Friends) }
        self.cur = self.cur.min(self.tabs.len() - 1);
        if let Some(k) = &mut self.call && let Some(v) = fix(&k.at) { k.at = v }
        self.back.clear(); self.fwd.clear(); self.last_chan.clear(); self.fresh.clear();
        self.installed = self.installed.iter().filter(|x| x.0 != c).map(|x| (if x.0 > c { x.0 - 1 } else { x.0 }, x.1)).collect();
        for n in &mut self.d.notices { n.go = n.go.and_then(|(x, h)| if x == c { None } else { Some((if x > c { x - 1 } else { x }, h)) }) }
        if matches!(self.page, Page::Community(_)) { self.page = Page::App }
        self.modal = Modal_::None;
    }

    /// Say what I changed. `all` also sends what I may still be typing.
    fn tell_changes(&mut self, ctx: &Context, conv: &Conv, now: f64, all: bool) {
        let Some(c) = self.comm_by(conv) else { return };
        let f = self.flat(c);
        let w = self.world();
        let Some(base) = w.base.get(conv) else { return };
        if *base == f { w.last.remove(conv); return }
        let mut puts: Vec<(String, Option<Vec<u8>>)> = f.iter().filter(|(k, v)| base.get(*k) != Some(v)).map(|(k, v)| (k.clone(), Some(v.clone()))).collect();
        puts.extend(base.keys().filter(|k| !f.contains_key(*k)).map(|k| (k.clone(), None)));
        // A role has to be there before anyone can have it.
        puts.sort_by_key(|(k, v)| (!k.starts_with("role/")) ^ v.is_none());
        // Clicks go out at once. Text waits until the typing stops, or every letter would be kept forever.
        let click = puts.iter().all(|(k, _)| matches!(k.split('/').next(), Some("vote" | "sign" | "guest" | "juke" | "track" | "card" | "rm" | "ban")));
        if !all && !click {
            match w.last.get(conv) { Some((l, t)) if *l == f => if now - t < 0.9 { return }, _ => { w.last.insert(*conv, (f, now)); return } }
        }
        w.last.remove(conv);
        let l = self.live.as_mut().unwrap();
        let me = l.core.me();
        let (yes, no): (Vec<_>, Vec<_>) = puts.into_iter().partition(|(k, v)| l.core.space(conv, |s| s.can_put(&me, k, v.as_deref())).unwrap_or(false));
        // Votes and places of others only go when I am taking a whole song or event away, and those go by themselves.
        let quiet = no.iter().all(|(k, v)| v.is_none() && matches!(k.split('/').next(), Some("vote" | "sign" | "guest" | "rm")));
        let mut list = vec![];
        let mut size = 0;
        for p in yes {
            let n = p.0.len() + p.1.as_ref().map_or(0, |v| v.len()) + 16;
            if size + n > 50 << 10 && !list.is_empty() { let _ = l.core.write_in(conv, &What::Put(std::mem::take(&mut list))); size = 0 }
            size += n;
            list.push(p);
        }
        if !list.is_empty() && let Err(e) = l.core.write_in(conv, &What::Put(list)) { self.say(ctx, e) }
        if !no.is_empty() && !quiet { self.say(ctx, "Your role can't change that here") }
        self.unflat(ctx, conv);
    }

    /// How I look, for people in my servers who are not my friends.
    fn sign_in(&mut self, conv: &Conv) {
        let u = self.user(ME);
        let v = b(&(&u.name, crate::live::face(u), u.pic));
        let l = self.live.as_ref().unwrap();
        let k = format!("who/{}", hex(&l.core.me()));
        if l.core.space(conv, |s| s.members.contains_key(&l.core.me()) && s.things.get(&k) != Some(&v)).unwrap_or(false) { let _ = l.core.write_in(conv, &What::Put(vec![(k, Some(v))])); }
    }

    /// Make a server that lives on everyone's computer out of one that is only in this window.
    fn plant(&mut self, ctx: &Context, c: usize) {
        self.load_stuff(None);
        let name = self.d.comms[c].name.clone();
        let l = self.live.as_mut().unwrap();
        let conv = match l.core.found(&name) { Ok(x) => x.0, Err(e) => return self.say(ctx, e) };
        self.d.comms[c].space = Some(conv);
        self.d.comms[c].owner = ME;
        // What I wrote while it was only mine comes along, as far as it is text.
        let said: Vec<(u64, String)> = self.d.comms[c].groups.iter().flat_map(|g| &g.chans).flat_map(|x| x.msgs.iter().filter(|m| m.by == ME && m.kind == MsgKind::Normal && !m.text.is_empty()).map(|m| (x.id as u64, m.text.clone())).collect::<Vec<_>>()).collect();
        self.world().base.insert(conv, Flat::new());
        self.sign_in(&conv);
        self.tell_changes(ctx, &conv, 0.0, true);
        for (room, text) in said { let _ = self.live.as_ref().unwrap().core.write_in(&conv, &What::At { room, what: Box::new(What::Say { text, reply: None, quotes: vec![], parts: vec![] }) }); }
        self.sort_rooms(&conv);
    }

    /// Everything said in a server, put into its rooms again.
    fn sort_rooms(&mut self, conv: &Conv) {
        let l = self.live.as_mut().unwrap();
        let Some(rooms) = l.core.space(conv, |s| s.things.keys().filter_map(|k| k.strip_prefix("chan/")?.parse().ok()).collect::<Vec<u64>>()) else { return };
        l.wins.retain(|t, _| t.0 != *conv || rooms.contains(&t.1));
        for r in rooms { self.lay_out(&To(*conv, r)) }
    }

    /// Bring the servers in the window and in the core together, when starting and whenever that changes.
    pub fn learn_spaces(&mut self, ctx: &Context) {
        self.load_stuff(None);
        let stays = self.live.as_ref().unwrap().core.stays();
        self.world().asked = stays.iter().filter(|s| s.state == Step::Asked).map(|s| s.conv).collect();
        for s in stays.iter().filter(|s| s.state == Step::Gone) { if let Some(c) = self.comm_by(&s.conv) { let n = self.d.comms[c].name.clone(); self.drop_comm(c); self.say(ctx, format!("You are no longer in {n}")) } }
        for s in stays.iter().filter(|s| s.state == Step::Said(true)) {
            if self.comm_by(&s.conv).is_none() {
                let mut c = starter(&s.name, i::DOOR_OPEN, crate::data::hex(0x34608A), 1, &[], &mut self.d.next);
                c.space = Some(s.conv);
                self.d.comms.push(c);
            }
            if !self.world().base.contains_key(&s.conv) { self.world().base.insert(s.conv, Flat::new()); self.unflat(ctx, &s.conv); self.sign_in(&s.conv); self.sort_rooms(&s.conv); self.live.as_ref().unwrap().core.fill(&s.conv) }
        }
        for c in 0..self.d.comms.len() { if self.d.comms[c].space.is_none() { self.plant(ctx, c) } }
    }

    /// Something happened in a server.
    pub fn heard_space(&mut self, ctx: &Context, conv: Conv, new: Vec<Entry>) {
        self.load_stuff(None);
        if self.comm_by(&conv).is_none() || new.is_empty() { return self.learn_spaces(ctx) }
        // My own changes that nobody knows of yet are compared with how it was before.
        let now = ctx.input(|i| i.time);
        let state = new.iter().any(|e| !matches!(e.what(), Some(What::At { .. }) | None));
        if state {
            // Only what I changed since, put on top of what the others did.
            self.tell_changes(ctx, &conv, now, true);
            self.unflat(ctx, &conv);
            self.sign_in(&conv);
            self.sort_rooms(&conv);
            let gone = self.live.as_ref().unwrap().core.stays().iter().any(|s| s.conv == conv && s.state == Step::Gone);
            if gone { return self.learn_spaces(ctx) }
        }
        let void = self.live.as_ref().unwrap().core.space(&conv, |s| s.void.clone()).unwrap_or_default();
        let mut rooms = BTreeMap::<u64, Vec<Entry>>::new();
        for e in new { if !void.contains(&e.key()) && let Some(What::At { room, .. }) = e.what() { rooms.entry(room).or_default().push(e) } }
        for (r, list) in rooms { self.heard_from(ctx, To(conv, r), list) }
    }

    pub fn mind_spaces(&mut self, ctx: &Context, now: f64) {
        // Who is around, for the lists of people.
        for c in 0..self.d.comms.len() {
            let n = self.d.comms[c].members.iter().filter(|u| self.user(**u).status != Status::Offline).count() as u32;
            self.d.comms[c].online = n.max(1);
        }
        // A server I just joined opens as soon as its rooms are here.
        if let Some(c) = self.going.and_then(|s| self.comm_by(&s)) && self.d.comms[c].groups.iter().any(|g| !g.chans.is_empty()) { self.going = None; self.go_comm(c) }
        if now < self.world().next { return }
        self.world().next = now + 0.2;
        // People I only know from here come and go without being announced. Whoever is new hears where I am.
        let l = self.live.as_mut().unwrap();
        let near: std::collections::HashSet<Key> = self.d.comms.iter().filter_map(|c| c.space).flat_map(|s| l.core.around(&s)).collect();
        if near != l.world.near {
            for k in &near.difference(&l.world.near).copied().collect::<Vec<_>>() { l.greet(k, self.juke.on) }
            for (u, k) in l.keys.iter().enumerate() { if let Some(k) = k && !self.d.friends.contains(&u) && let Some(x) = self.d.users.get_mut(u) { x.status = if near.contains(k) { Status::Online } else { Status::Offline } } }
            l.world.near = near;
        }
        let had = self.stuff_of;
        self.load_stuff(None);
        for c in 0..self.d.comms.len() { if self.d.comms[c].space.is_none() { self.plant(ctx, c) } }
        if now > self.world().plans { self.world().plans = now + 1.5; self.mind_plans(ctx) }
        let all: Vec<Conv> = self.d.comms.iter().filter_map(|c| c.space).collect();
        for s in all { self.tell_changes(ctx, &s, now, false); if self.live.as_ref().unwrap().world.last.is_empty() { self.sign_in(&s) } }
        self.load_stuff(had.filter(|h| *h < self.d.comms.len()));
        if !self.world().last.is_empty() { ctx.request_repaint_after(std::time::Duration::from_millis(250)) }
    }

    pub fn answer_invite(&mut self, ctx: &Context, conv: Conv, yes: bool) {
        self.live.as_ref().unwrap().core.answer(&conv, yes);
        self.learn_spaces(ctx);
        if yes { self.going = Some(conv); self.page = Page::App }
    }
    pub fn space_of(&self, c: usize) -> Option<Conv> { self.real().then(|| self.d.comms.get(c)?.space)? }
    /// Someone was removed by me. The rest follows from that.
    pub fn expel(&mut self, ctx: &Context, c: usize, u: usize, ban: bool) {
        let (Some(s), Some(k)) = (self.space_of(c), self.key_of(u)) else { return };
        let l = self.live.as_ref().unwrap();
        if ban { let _ = l.core.write_in(&s, &What::Put(vec![(format!("ban/{}", hex(&k)), Some(b(&"Banned by a keeper")))])); }
        if let Err(e) = l.core.write_in(&s, &What::Expel { who: k }) { self.say(ctx, e) }
        self.load_stuff(None);
        self.unflat(ctx, &s);
        self.sort_rooms(&s);
    }
    pub fn hand_to(&mut self, ctx: &Context, c: usize, u: usize) {
        let (Some(s), Some(k)) = (self.space_of(c), self.key_of(u)) else { return };
        let _ = self.live.as_ref().unwrap().core.write_in(&s, &What::Put(vec![("owner".into(), Some(k.to_vec()))]));
        self.load_stuff(None);
        self.unflat(ctx, &s);
    }
    pub fn leave_space(&mut self, c: usize) {
        if let Some(s) = self.space_of(c) {
            let l = self.live.as_mut().unwrap();
            let alone = l.core.space(&s, |s| s.members.len() < 2).unwrap_or(true);
            // The last one out turns off the light. An owner hands it over first, so somebody can still look after it.
            if !alone { let me = l.core.me(); let next = l.core.space(&s, |s| if s.owner == Some(me) { s.here().into_iter().find(|k| *k != me).or(s.members.keys().find(|k| **k != me).copied()) } else { None }).flatten(); if let Some(k) = next { let _ = l.core.write_in(&s, &What::Put(vec![("owner".into(), Some(k.to_vec()))])); } }
            if alone { l.core.close(&s) } else { l.core.leave(&s) }
            l.world.base.remove(&s);
            l.wins.retain(|t, _| t.0 != s);
        }
        self.drop_comm(c);
    }
    /// The names of servers I am asked into, and who asked.
    pub fn asked(&self) -> Vec<(Conv, String, String)> {
        let Some(l) = &self.live else { return vec![] };
        if l.world.asked.is_empty() { return vec![] }
        l.core.stays().into_iter().filter(|s| s.state == Step::Asked).map(|s| (s.conv, s.name, s.from.and_then(|k| l.keys.iter().position(|x| *x == Some(k))).map_or("Someone".into(), |u| self.user(u).name.clone()))).collect()
    }
    pub fn rules<T>(&self, c: usize, f: impl FnOnce(&Space) -> T) -> Option<T> { self.live.as_ref()?.core.space(&self.space_of(c)?, f) }
}
