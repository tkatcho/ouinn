//! Events inside messages. In their own server they are the event itself. Elsewhere they are a copy that people can sign
//! up on, and whoever sent it keeps that copy and the server's event in line with each other.
use crate::app::*;
use crate::data::*;
use crate::live::To;
use crate::world::Ev;
use eframe::egui::Context;
use porchlight_core::{Conv, Key, Part, Ref, What};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// An event of a server, as a message carries it. `ev` is the copy, or nothing when the event is gone.
#[derive(Clone)]
pub struct Plan { pub from: Conv, pub id: usize, pub ev: Option<Event> }
/// Someone who signed up from outside of the server: who, their name, which places, and when they last said so.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct Guest { pub key: Key, pub name: String, pub picks: Vec<u8>, pub at: i64 }
/// A message of mine with an event in it, outside of the server it belongs to.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Share { conv: Conv, room: u64, n: u64, from: Conv, id: u64 }
const MOST: usize = 40;

/// An event being written or changed. Saving takes over only what was changed in it, because others go on signing up, and
/// may be changing the same event.
#[derive(Clone)]
pub struct Draft { pub ev: Event, was: Event, /// Where each role stood when the dialog opened, or nothing for a new one.
    from: Vec<Option<usize>> }
impl Draft {
    pub fn new(ev: Event) -> Self { let from = vec![None; ev.slots.len()]; Self { was: ev.clone(), ev, from } }
    pub fn of(was: Event) -> Self {
        let from = was.roles();
        let mut ev = was.clone();
        ev.slots = from.iter().map(|k| was.slots[*k].clone()).collect();
        Self { ev, was, from: from.into_iter().map(Some).collect() }
    }
    /// Start over with other roles. People stay where they are in the list, as far as it goes.
    pub fn set(&mut self, slots: Vec<Slot>) { self.from.resize(slots.len(), None); self.ev.slots = slots }
    pub fn add(&mut self, s: Slot) { self.ev.slots.push(s); self.from.push(None) }
    pub fn remove(&mut self, k: usize) { self.ev.slots.remove(k); self.from.remove(k); }
    /// Nothing may stay without a name or a time.
    pub fn done(mut self) -> Self {
        if self.ev.time.trim().is_empty() { self.ev.time = "7:00 PM".into() }
        for s in &mut self.ev.slots { if s.name.trim().is_empty() { s.name = "Anyone".into() } }
        self
    }
    /// Put the changes into the event as it is by now.
    pub fn onto(&self, cur: &mut Event) {
        let (e, was) = (&self.ev, &self.was);
        if e.title != was.title { cur.title = e.title.clone() }
        if e.day != was.day { cur.day = e.day }
        if e.time != was.time { cur.time = e.time.clone() }
        if e.note != was.note { cur.note = e.note.clone() }
        if e.banner != was.banner { cur.banner = e.banner }
        if e.reserve != was.reserve { cur.reserve = e.reserve }
        if e.multi != was.multi { cur.multi = e.multi }
        let seen = was.roles();
        if self.from.iter().copied().eq(seen.iter().map(|k| Some(*k))) && seen.iter().zip(&e.slots).all(|(k, s)| was.slots[*k] == *s) { return }
        // Where each role from back then stands now. Somebody else may have changed the roles too.
        let same = cur.slots.len() == was.slots.len() && cur.slots.iter().zip(&was.slots).all(|(a, b)| a.name == b.name);
        let mut now: HashMap<usize, usize> = HashMap::new();
        for k in &seen { if let Some(j) = if same { Some(*k) } else { cur.roles().into_iter().find(|j| cur.slots[*j].name == was.slots[*k].name && !now.values().any(|x| x == j)) } { now.insert(*k, j); } }
        let mut want: Vec<(Slot, Option<usize>)> = vec![];
        for (s, k) in e.slots.iter().zip(&self.from) {
            let j = k.and_then(|k| now.get(&k).copied());
            match (k.map(|k| was.slots[k] == *s), j) { (Some(true), Some(j)) => want.push((cur.slots[j].clone(), Some(j))), (Some(true), None) => {} _ => want.push((s.clone(), j)) }
        }
        for j in cur.roles() { if !now.values().any(|x| *x == j) { want.push((cur.slots[j].clone(), Some(j))) } }
        if want.is_empty() { return }
        // My own place moves along with its role. Those of others can't, so then the roles stay where they are in the list.
        let others: HashSet<usize> = cur.signed.iter().filter(|x| x.0 != ME).map(|x| x.1).chain(cur.guests.iter().flat_map(|g| g.picks.iter().map(|p| *p as usize))).filter(|s| *s < cur.slots.len()).collect();
        if !others.iter().all(|s| want.get(*s).is_some_and(|w| w.1 == Some(*s))) {
            let mut list: Vec<(Slot, Option<usize>)> = (0..cur.slots.len()).map(|j| match want.iter().position(|w| w.1 == Some(j)) { Some(k) => want.remove(k), None => (Slot { max: 0, ..cur.slots[j].clone() }, Some(j)) }).collect();
            while list.last().is_some_and(|w| w.0.max == 0 && !others.contains(&w.1.unwrap_or(0))) { list.pop(); }
            list.append(&mut want);
            want = list;
        }
        let gone = |s: usize| want.iter().position(|w| w.1 == Some(s) && w.0.max > 0);
        cur.signed = std::mem::take(&mut cur.signed).into_iter().filter_map(|(u, s)| if u == ME { gone(s).map(|s| (u, s)) } else { Some((u, s)) }).collect();
        cur.slots = want.into_iter().map(|w| w.0).collect();
    }
}

/// The copy that travels: the event, and how many places are taken in it. Names stay in the server.
fn packed(e: &Event, but: &HashSet<usize>) -> Vec<u8> {
    let taken: Vec<u32> = (0..e.slots.len()).map(|k| e.signed.iter().filter(|x| x.1 == k && !but.contains(&x.0)).count() as u32).collect();
    crate::world::b(&(Ev::of(e, 0), taken))
}
fn unpacked(id: usize, body: &[u8]) -> Option<Event> {
    let (e, taken) = crate::world::un::<(Ev, Vec<u32>)>(body)?;
    let mut e = e.event(id)?;
    e.more = (0..e.slots.len()).map(|k| taken.get(k).copied().unwrap_or(0).min(1000)).collect();
    Some(e)
}
/// Take or give up a place. Gives what is left.
pub fn change(ev: &mut Event, slot: usize, join: bool) {
    if join { if !ev.multi { ev.signed.retain(|x| x.0 != ME) } if !ev.signed.contains(&(ME, slot)) { ev.signed.push((ME, slot)) } } else { ev.signed.retain(|x| *x != (ME, slot)) }
}

impl App {
    /// An event by its number alone, as in a link. The server where it was asked for comes first.
    pub fn find_event(&self, id: usize, near: Option<usize>) -> Option<EventAt> {
        near.into_iter().chain(0..self.d.comms.len()).filter_map(|c| self.d.comms.get(c)).find(|c| c.stuff.events.iter().any(|e| e.id == id)).map(|c| EventAt(c.key, id))
    }
    pub fn event_at(&self, at: EventAt) -> Option<&Event> { let at = if at.0 == Srv::ANY { self.find_event(at.1, None)? } else { at }; self.d.comms[self.comm_at(at.0)?].stuff.events.iter().find(|e| e.id == at.1) }
    pub fn event_in(&self, from: &Conv, id: usize) -> Option<&Event> { self.d.comms[self.comm_by(from)?].stuff.events.iter().find(|e| e.id == id) }
    fn event_in_mut(&mut self, from: &Conv, id: usize) -> Option<&mut Event> { let c = self.comm_by(from)?; self.d.comms[c].stuff.events.iter_mut().find(|e| e.id == id) }

    /// What a message says about an event.
    pub fn event_part(&self, at: EventAt) -> Option<Part> { let e = self.event_at(at)?; Some(Part::Event { from: self.d.comms[self.comm_at(at.0)?].space?, id: e.id as u64, body: packed(e, &HashSet::new()) }) }
    /// The other way round, with whoever signed up on the message. `who` knows people by their key.
    pub fn plan_of(from: &Conv, id: u64, body: &[u8], signs: &[(Key, Vec<u8>, i64)], who: &HashMap<Key, usize>) -> Att {
        let mut ev = unpacked(id as usize, body);
        if let Some(e) = &mut ev { for (k, picks, _) in signs { if let Some(u) = who.get(k) { for s in picks { if (*s as usize) < e.slots.len() { e.signed.push((*u, *s as usize)) } } } } }
        Att::Plan(Box::new(Plan { from: *from, id: id as usize, ev }))
    }
    pub fn note_share(&mut self, to: &To, n: u64, parts: &[Part]) {
        for p in parts { if let Part::Event { from, id, .. } = p && *from != to.0 { self.prefs.shares.push(Share { conv: to.0, room: to.1, n, from: *from, id: *id }) } }
        let k = self.prefs.shares.len().saturating_sub(MOST);
        self.prefs.shares.drain(..k);
    }

    /// Click on a place in a card.
    pub fn plan_sign(&mut self, ctx: &Context, v: View, msg: usize, slot: usize, join: bool) {
        let Some(p) = self.msg_of(v, msg).and_then(|m| m.att.iter().find_map(|a| if let Att::Plan(p) = a { Some(p.clone()) } else { None })) else { return };
        if self.comm_by(&p.from).is_some() {
            if !self.comm_by(&p.from).is_some_and(|c| self.can(c, "Use apps")) { return self.say(ctx, "Your role can't sign up here") }
            let Some(e) = self.event_in_mut(&p.from, p.id) else { return };
            change(e, slot, join);
        } else {
            let (Some(mut e), Some(to)) = (p.ev, self.to(v)) else { return };
            change(&mut e, slot, join);
            self.sign_live(ctx, to, msg, e.signed.iter().filter(|x| x.0 == ME).map(|x| x.1 as u8).collect());
        }
        self.say(ctx, if join { "You're signed up" } else { "Your place is open again" });
    }
    /// Open the plans of the server that an event belongs to.
    pub fn plan_open(&mut self, from: &Conv, id: usize) {
        let Some(c) = self.comm_by(from) else { return };
        let Some(x) = self.d.comms[c].rooms_of(AppKind::Muster).find(|x| self.sees(c, x.id)).map(|x| x.id) else { return };
        self.open_item(c, AppKind::Muster, id);
        self.go(View::Chan(c, x));
    }

    /// Now and then: bring sign-ups from my messages to the event, and news about the event to my messages.
    pub fn mind_plans(&mut self, ctx: &Context) {
        if self.prefs.shares.is_empty() { return }
        let me = self.live.as_ref().unwrap().core.me();
        let (mut keep, mut newest) = (vec![], HashMap::<(Conv, u64, Key), Guest>::new());
        let mut told = vec![];
        for s in std::mem::take(&mut self.prefs.shares) {
            let core = &self.live.as_ref().unwrap().core;
            // Removed, or not mine to speak for any more.
            let Some(m) = core.reader(&s.conv, s.room).said(&[Ref { by: me, n: s.n }]).pop() else { continue };
            if self.comm_by(&s.from).is_none() { continue }
            let Some(body) = m.parts.iter().find_map(|p| if let Part::Event { body, .. } = p { Some(body.clone()) } else { None }) else { continue };
            let Some(e) = self.event_in(&s.from, s.id as usize).cloned() else {
                if !body.is_empty() { told.push((To(s.conv, s.room), What::Plan { of: m.id, body: vec![] })) }
                continue;
            };
            let mut from_here = HashSet::new();
            for (k, picks, at) in &m.signs {
                let u = self.user_for(k);
                from_here.insert(u);
                if self.live.as_ref().unwrap().core.space(&s.from, |x| x.members.contains_key(k)).unwrap_or(true) { continue }
                let g = Guest { key: *k, name: self.user(u).name.chars().take(40).collect(), picks: picks.iter().copied().filter(|x| (*x as usize) < e.slots.len()).collect(), at: *at };
                let old = newest.entry((s.from, s.id, *k)).or_insert_with(|| g.clone());
                if old.at < g.at { *old = g }
            }
            let now = packed(&e, &from_here);
            if now != body { told.push((To(s.conv, s.room), What::Plan { of: m.id, body: now })) }
            keep.push(s);
        }
        self.prefs.shares = keep;
        for ((from, id, k), g) in newest {
            let u = self.user_for(&k);
            let Some(e) = self.event_in_mut(&from, id as usize) else { continue };
            // Someone else may have passed on the same or something newer.
            match e.guests.iter_mut().find(|x| x.key == k) { Some(x) if x.at >= g.at => continue, Some(x) => *x = g.clone(), None => e.guests.push(g.clone()) }
            e.signed.retain(|x| x.0 != u);
            e.signed.extend(g.picks.iter().map(|s| (u, *s as usize)));
        }
        for (to, w) in told {
            // Once each. Where I may not write any more, saying it again would not help.
            let What::Plan { of, body } = &w else { continue };
            let last = &mut self.live.as_mut().unwrap().world.told;
            if last.get(&(to, *of)) == Some(body) { continue }
            last.insert((to, *of), body.clone());
            self.tell_plan(ctx, &to, w);
        }
    }
}
