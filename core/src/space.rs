//! Servers: a conversation of many, whose rooms, roles and rules are part of what was said. Everyone holds all of it and
//! works out the same picture from it, so nobody has to be trusted with being in charge of it.
use crate::log::{Conv, Entry, Key, Ref, What};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// The number of a server, which only its founder can have made.
pub fn number(founder: &Key, salt: &[u8; 16]) -> Conv {
    let mut h = blake3::Hasher::new_derive_key("porchlight 2026 server");
    h.update(founder);
    h.update(salt);
    *h.finalize().as_bytes()
}

/// What a role allows, by the place in the app's list. The numbers are part of what is sent and must not change.
pub mod may { pub const COMMUNITY: usize = 0; pub const ROLES: usize = 1; pub const ROOMS: usize = 2; pub const INVITE: usize = 4; pub const REMOVE: usize = 5; pub const BAN: usize = 6; pub const SEND: usize = 7; pub const TIDY: usize = 10; pub const USE_APPS: usize = 17; pub const MANAGE_APPS: usize = 18; }

/// The part of a role that decides things. `perms` holds 0 for no, 1 for no opinion, and 2 for yes. The role for
/// everyone has number 0. A lower `pos` stands higher.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Role { pub name: String, pub color: [u8; 4], pub perms: Vec<u8>, pub separate: bool, pub self_assign: bool, pub pos: u32 }
/// A room. `access` and `writers` are roles, and empty means everyone.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Room { pub name: String, pub icon: String, pub kind: u8, pub topic: String, pub access: Vec<u64>, pub writers: Vec<u64>, pub away: bool, pub group: u64, pub pos: u32 }

pub fn hex(k: &Key) -> String { data_encoding::HEXLOWER.encode(k) }
pub fn unhex(s: &str) -> Option<Key> { data_encoding::HEXLOWER.decode(s.as_bytes()).ok()?.try_into().ok() }
fn read<T: serde::de::DeserializeOwned>(b: &[u8]) -> Option<T> { postcard::from_bytes(b).ok() }

/// A server as it stands.
#[derive(Clone, Default)]
pub struct Space {
    pub founder: Option<Key>, pub owner: Option<Key>, /// Let in, and by whom.
    pub members: BTreeMap<Key, Key>, pub things: BTreeMap<String, Vec<u8>>,
    /// Entries that did not count, because whoever wrote them was not allowed to.
    pub void: std::collections::HashSet<Ref>,
    roles: BTreeMap<u64, Role>, last: (i64, Key, u64),
}

impl Space {
    pub fn of(conv: &Conv, entries: &[Entry]) -> Self {
        let mut v: Vec<&Entry> = entries.iter().collect();
        v.sort_by_key(|e| e.place());
        let mut s = Self::default();
        for e in v { s.step(conv, e) }
        s
    }
    /// Take in new entries. `false` if one belongs before something already counted, and all of it has to be done again.
    pub fn add(&mut self, conv: &Conv, new: &[Entry]) -> bool {
        let mut v: Vec<&Entry> = new.iter().collect();
        v.sort_by_key(|e| e.place());
        if v.first().is_some_and(|e| e.place() < self.last) { return false }
        for e in v { self.step(conv, e) }
        true
    }
    fn step(&mut self, conv: &Conv, e: &Entry) {
        self.last = e.place();
        let by = e.head.by;
        let Some(w) = e.what() else { return };
        if let What::Found { salt } = &w { if self.founder.is_none() && number(&by, salt) == *conv { self.founder = Some(by); self.owner = Some(by); self.members.insert(by, by); } else { self.void.insert(e.key()); } return }
        if !self.members.contains_key(&by) { self.void.insert(e.key()); return }
        let ok = match &w {
            What::Admit { who } => { let ok = self.allows(&by, may::INVITE) && !self.things.contains_key(&format!("ban/{}", hex(who))); if ok { self.members.entry(*who).or_insert(by); } ok }
            What::Expel { who } => { let ok = *who != by && self.over(&by, who) && self.allows(&by, may::REMOVE); if ok { self.gone(who) } ok }
            What::Leave => { let ok = self.owner != Some(by); if ok { self.gone(&by) } ok }
            What::Put(list) => { let mut all = true; for (k, v) in list { if self.can_put(&by, k, v.as_deref()) { self.put(k, v.clone()) } else { all = false } } all }
            What::At { room, what } => match &**what {
                What::Say { .. } | What::In { .. } | What::Poll { .. } => self.can_write(&by, *room),
                // Whether somebody may remove or pin what others wrote depends on what it is, so that is checked when reading.
                _ => self.room(*room).is_some_and(|r| self.sees(&by, &r)),
            },
            _ => false,
        };
        if !ok { self.void.insert(e.key()); }
    }
    fn gone(&mut self, who: &Key) {
        self.members.remove(who);
        let h = hex(who);
        self.things.retain(|k, _| !(k.starts_with("rm/") && k.ends_with(&h)) && *k != format!("who/{h}"));
    }
    fn put(&mut self, k: &str, v: Option<Vec<u8>>) {
        if k == "owner" { self.owner = v.as_deref().and_then(|v| <Key>::try_from(v).ok()).filter(|o| self.members.contains_key(o)).or(self.owner); return }
        if let Some(id) = k.strip_prefix("role/").and_then(|x| x.parse().ok()) { match v.as_deref().and_then(read::<Role>) { Some(r) => { self.roles.insert(id, r); } None => { self.roles.remove(&id); } } }
        match v { Some(v) => { self.things.insert(k.into(), v); } None => { self.things.remove(k); } }
    }

    fn has(&self, who: &Key, role: u64) -> bool { role == 0 || self.things.contains_key(&format!("rm/{role}/{}", hex(who))) }
    fn ranks<'a>(&'a self, who: &'a Key) -> Vec<(&'a u64, &'a Role)> { let mut v: Vec<_> = self.roles.iter().filter(|(id, _)| self.has(who, **id)).collect(); v.sort_by_key(|(id, r)| (**id == 0, r.pos)); v }
    /// The highest role with an opinion decides. The owner can do everything.
    pub fn allows(&self, who: &Key, p: usize) -> bool { self.owner == Some(*who) || self.members.contains_key(who) && self.ranks(who).iter().map(|(_, r)| r.perms.get(p).copied().unwrap_or(1)).find(|v| *v != 1) == Some(2) }
    fn height(&self, who: &Key) -> u32 { if self.owner == Some(*who) { 0 } else { self.ranks(who).iter().find(|(id, _)| **id != 0).map_or(u32::MAX, |(_, r)| r.pos.saturating_add(1)) } }
    fn over(&self, a: &Key, b: &Key) -> bool { self.owner != Some(*b) && self.height(a) < self.height(b) }
    pub fn room(&self, id: u64) -> Option<Room> { read(self.things.get(&format!("chan/{id}"))?) }
    pub fn sees(&self, who: &Key, r: &Room) -> bool { r.access.is_empty() || self.allows(who, may::ROOMS) || r.access.iter().any(|x| *x != 0 && self.has(who, *x)) }
    pub fn can_write(&self, who: &Key, room: u64) -> bool { self.room(room).is_some_and(|r| self.sees(who, &r) && self.allows(who, may::SEND) && (r.writers.is_empty() || self.allows(who, may::ROOMS) || r.writers.iter().any(|x| self.has(who, *x)))) }

    /// Who may change what. Names that are not known here are turned down, so an old copy never lets something slip.
    pub fn can_put(&self, by: &Key, k: &str, v: Option<&[u8]>) -> bool {
        if v.is_some_and(|v| v.len() > 48 << 10) || k.len() > 200 { return false }
        let mut p = k.split('/');
        let (kind, a, b) = (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().unwrap_or(""));
        let me = hex(by);
        let high = self.height(by);
        match kind {
            "info" => self.allows(by, may::COMMUNITY),
            "owner" => self.owner == Some(*by),
            "chan" | "group" => self.allows(by, may::ROOMS),
            "role" => {
                let Ok(id) = a.parse::<u64>() else { return false };
                if id == 0 && v.is_none() { return false }
                // Only roles below one's own, and none that would end up above it. Nobody hands out more than they have.
                let was = self.roles.get(&id);
                let new = v.and_then(read::<Role>);
                if v.is_some() && new.is_none() { return false }
                self.owner == Some(*by) || self.allows(by, may::ROLES) && (id == 0 || was.is_none_or(|r| r.pos >= high) && new.as_ref().is_none_or(|r| r.pos >= high))
                    && new.as_ref().is_none_or(|n| n.perms.iter().enumerate().all(|(k, x)| *x != 2 || was.is_some_and(|w| w.perms.get(k) == Some(&2)) || self.allows(by, k)))
            }
            "rm" => { let Some(r) = a.parse::<u64>().ok().and_then(|id| self.roles.get(&id)) else { return v.is_none() || self.owner == Some(*by) }; unhex(b).is_some_and(|w| self.members.contains_key(&w)) && (self.owner == Some(*by) || self.allows(by, may::ROLES) && r.pos >= high || r.self_assign && b == me) }
            "ban" => unhex(a).is_some_and(|w| self.allows(by, may::BAN) && self.owner != Some(w)),
            // How I look is mine to say.
            "who" => a == me,
            "vote" | "sign" => b == me && self.allows(by, may::USE_APPS) || v.is_none() && self.allows(by, may::MANAGE_APPS),
            "card" | "event" | "guest" | "doc" | "track" | "juke" => self.allows(by, may::USE_APPS),
            _ => false,
        }
    }
    /// Those who have come in, as opposed to only having been asked.
    pub fn here(&self) -> Vec<Key> { self.members.keys().filter(|k| self.things.contains_key(&format!("who/{}", hex(k)))).copied().collect() }
}

/// Sort what was said in a server into its rooms, leaving out what did not count.
pub fn rooms(s: &Space, entries: &[Entry]) -> HashMap<u64, Vec<Entry>> {
    let mut out = HashMap::<u64, Vec<Entry>>::new();
    for e in entries { if !s.void.contains(&e.key()) && let Some(What::At { room, .. }) = e.what() { out.entry(room).or_default().push(e.clone()) } }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::SecretKey;
    fn b<T: Serialize>(t: &T) -> Option<Vec<u8>> { Some(postcard::to_stdvec(t).unwrap()) }
    fn role(perms: &[usize], pos: u32) -> Role { let mut p = vec![1; 19]; for k in perms { p[*k] = 2 } Role { name: "r".into(), color: [0; 4], perms: p, separate: false, self_assign: false, pos } }

    #[test]
    fn rules_hold_and_order_of_arrival_does_not_matter() {
        let k: Vec<SecretKey> = (0..4).map(|_| SecretKey::generate()).collect();
        let id = |n: usize| *k[n].public().as_bytes();
        let conv = number(&id(0), &[7; 16]);
        let (mut t, mut n) = (100, [0u64; 4]);
        let mut e = |who: usize, w: What| { t += 1; n[who] += 1; Entry::new(&k[who], conv, n[who], t, t, &w) };
        let room = Room { name: "hall".into(), icon: "#".into(), kind: 0, topic: String::new(), access: vec![], writers: vec![], away: false, group: 1, pos: 0 };
        let say = |s: &str| What::At { room: 9, what: Box::new(What::Say { text: s.into(), reply: None, quotes: vec![], parts: vec![] }) };
        let mut all = vec![
            e(0, What::Found { salt: [7; 16] }),
            e(0, What::Put(vec![("role/1".into(), b(&role(&[1, 4, 5, 7, 10], 1))), ("role/0".into(), b(&role(&[7, 17], 9))), ("chan/9".into(), b(&room)), ("info/name".into(), b(&"Den"))])),
            e(1, say("not in yet")),
            e(0, What::Admit { who: id(1) }), e(0, What::Admit { who: id(2) }),
            e(0, What::Put(vec![(format!("rm/1/{}", hex(&id(1))), b(&()))])),
            e(1, say("hello")), e(2, say("me too")),
            // Two has no business doing any of this.
            e(2, What::Put(vec![("info/name".into(), b(&"Mine now"))])), e(2, What::Expel { who: id(1) }), e(2, What::Admit { who: id(3) }), e(2, What::Put(vec![("owner".into(), Some(id(2).to_vec()))])),
            e(2, What::Put(vec![(format!("who/{}", hex(&id(1))), b(&"fake"))])), e(2, What::Put(vec![(format!("vote/5/{}", hex(&id(1))), b(&1))])),
            // One is a keeper, but may not make itself more than that, or touch the owner.
            e(1, What::Put(vec![("role/2".into(), b(&role(&[6], 5)))])), e(1, What::Put(vec![("role/1".into(), b(&role(&[0, 1, 2, 3, 4, 5, 6], 1)))])), e(1, What::Expel { who: id(0) }),
            e(1, What::Expel { who: id(2) }), e(2, say("still here?")),
            e(3, What::Found { salt: [7; 16] }),
        ];
        let s = Space::of(&conv, &all);
        assert_eq!(s.owner, Some(id(0)));
        assert_eq!(s.members.keys().copied().collect::<std::collections::BTreeSet<_>>(), [id(0), id(1)].into());
        assert_eq!(s.things["info/name"], b(&"Den").unwrap());
        assert_eq!(s.void.len(), 12, "{:?}", all.iter().filter(|e| s.void.contains(&e.key())).map(|e| e.what()).collect::<Vec<_>>());
        let r = rooms(&s, &all);
        assert_eq!(crate::log::read(&r[&9]).iter().map(|m| m.text.clone()).collect::<Vec<_>>(), ["hello", "me too"]);
        let mut bit = Space::default();
        for x in &all { assert!(bit.add(&conv, std::slice::from_ref(x))) }
        assert_eq!((&bit.things, &bit.void), (&s.things, &s.void));
        assert!(!bit.add(&conv, &all[..1]));
        all.reverse();
        let back = Space::of(&conv, &all);
        assert_eq!((back.things, back.void, back.members), (s.things, s.void, s.members));
    }
}
