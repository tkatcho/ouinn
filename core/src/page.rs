//! Reading a conversation a piece at a time, so that its length does not matter.
use crate::log::{Conv, Entry, Key, Ref, Said, What, read_as};
use crate::store::{Place, Store};
use std::collections::HashSet;
use std::sync::Arc;

/// Reads one conversation, or one room of a server. Can be handed to another thread.
#[derive(Clone)]
pub struct Reader { pub store: Arc<Store>, pub conv: Conv, pub room: u64, /// The two people of a private chat. Nobody else has a say in it.
    pub pair: Option<[Key; 2]>, pub keepers: HashSet<Key>, pub void: HashSet<Ref> }

/// The part of a conversation that is loaded. Nothing at an end means it goes all the way there.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Span { pub first: Option<Place>, pub last: Option<Place> }

impl Reader {
    fn sound(&self, e: &Entry) -> bool { self.pair.is_none_or(|p| p.contains(&e.head.by)) && !self.void.contains(&e.key()) && e.inner().is_some_and(|i| i.0 == self.room) }
    fn read(&self, mut v: Vec<Entry>) -> Vec<Said> { v.retain(|e| self.sound(e)); read_as(&v, |k| self.keepers.contains(k)) }
    pub fn page(&self, s: &Span) -> Vec<Said> { self.read(self.store.between(&self.conv, self.room, s.first, s.last)) }
    pub fn said(&self, list: &[Ref]) -> Vec<Said> { self.read(self.store.with(&self.conv, list)) }
    /// The newest `n`.
    pub fn end(&self, n: usize) -> Span { Span { first: self.back(None, n), last: None } }
    fn back(&self, from: Option<Place>, n: usize) -> Option<Place> { self.store.step(&self.conv, self.room, from, n, false).and_then(|(p, more)| more.then_some(p)) }
    fn forth(&self, from: Option<Place>, n: usize) -> Option<Place> { self.store.step(&self.conv, self.room, from, n, true).and_then(|(p, more)| more.then_some(p)) }
    /// `n` more before it. Past `most`, as many go at the other end.
    pub fn older(&self, s: &Span, n: usize, most: usize) -> Span {
        let Some(f) = s.first else { return *s };
        let first = self.back(Some(f), n);
        let cut = match first { Some(p) => self.store.step(&self.conv, self.room, Some(p), most - 1, true), None => self.store.step(&self.conv, self.room, None, most, true) };
        let last = match (cut, s.last) { (Some((p, true)), Some(l)) if p < l => Some(p), (Some((p, true)), None) => Some(p), _ => s.last };
        Span { first, last }
    }
    pub fn newer(&self, s: &Span, n: usize, most: usize) -> Span {
        let Some(l) = s.last else { return *s };
        let last = self.forth(Some(l), n);
        let cut = match last { Some(p) => self.store.step(&self.conv, self.room, Some(p), most - 1, false), None => self.store.step(&self.conv, self.room, None, most, false) };
        let first = match (cut, s.first) { (Some((p, true)), Some(f)) if p > f => Some(p), (Some((p, true)), None) => Some(p), _ => s.first };
        Span { first, last }
    }
    /// The part around one message, if it is still there.
    pub fn around(&self, r: &Ref, n: usize) -> Option<Span> {
        let e = self.store.entry(&self.conv, *r)?;
        if e.body.is_none() || !matches!(e.inner(), Some((x, What::Say { .. } | What::Poll { .. })) if x == self.room) { return None }
        let at = Some(e.place());
        Some(Span { first: self.back(at, n), last: self.forth(at, n) })
    }
    pub fn pinned(&self) -> Vec<Said> { let mut v = self.said(&self.store.pinned(&self.conv, self.room)); v.retain(|m| m.pinned); v }
    /// From the newest to the oldest, until `f` has had enough.
    pub fn walk(&self, mut f: impl FnMut(Said) -> bool) {
        let mut to = None;
        loop {
            let Some((p, more)) = self.store.step(&self.conv, self.room, to, 200, false) else { return };
            let mut v = self.read(self.store.between(&self.conv, self.room, Some(p), to));
            if to.is_some() { v.retain(|m| Some((m.order, m.id.by, m.id.n)) != to) }
            while let Some(m) = v.pop() { if !f(m) { return } }
            if !more { return }
            to = Some(p);
        }
    }
}
