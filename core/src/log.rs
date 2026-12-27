//! What is said, as a list of signed entries for each person. Everyone numbers their own from 1, so a gap shows, and
//! what is missing can be asked for by number.
use iroh::{PublicKey, SecretKey, Signature};
use serde::{Deserialize, Serialize};

pub type Key = [u8; 32];
/// A conversation. Between two people it follows from who they are.
pub type Conv = [u8; 32];

pub fn talk(a: Key, b: Key) -> Conv {
    let (x, y) = if a < b { (a, b) } else { (b, a) };
    let mut h = blake3::Hasher::new_derive_key("porchlight 2026 conversation between two people");
    h.update(&x);
    h.update(&y);
    *h.finalize().as_bytes()
}

/// One entry of someone's.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Ref { pub by: Key, pub n: u64 }

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub enum FileKind { File, Picture, Video, /// Length in seconds, and how tall each bar of its waveform is.
    Voice(f32, Vec<u8>) }

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub enum Part { File { name: String, len: u64, hash: [u8; 32], kind: FileKind }, /// Ones that every copy of the app has, by number.
    Loop(u32), Sticker(u32), /// An event of a server, and how it looks for people who are not in there. What is in that is up to the app.
    Event { from: Conv, id: u64, body: Vec<u8> } }

/// New kinds go at the end. An older copy keeps and passes on what it does not know, and shows nothing for it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub enum What {
    Say { text: String, reply: Option<Ref>, quotes: Vec<(String, Ref)>, parts: Vec<Part> },
    Edit { of: Ref, text: String },
    Remove { of: Ref },
    React { of: Ref, name: String, on: bool },
    Pin { of: Ref, on: bool },
    /// An answer in the thread under a message.
    In { of: Ref, text: String },
    /// `until` is when it closes, in milliseconds, or 0 for never.
    Poll { q: String, opts: Vec<String>, until: i64 },
    /// Everyone has one vote, and can change it or take it back.
    Vote { of: Ref, pick: Option<u8> },
    /// Any of the above in a room of a server.
    At { room: u64, what: Box<What> },
    /// The first entry of a server. Its number follows from this, so nobody else can claim to have started it.
    Found { salt: [u8; 16] },
    /// Things about a server, by name: its rooms, roles, cards and so on. `None` takes one away.
    Put(Vec<(String, Option<Vec<u8>>)>),
    Admit { who: Key }, Expel { who: Key }, Leave,
    /// Which places I take in the event that a message carries. Always all of them, so none means I am out.
    Sign { of: Ref, picks: Vec<u8> },
    /// How that event looks by now. Nothing when it is gone.
    Plan { of: Ref, body: Vec<u8> },
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Head { pub conv: Conv, pub by: Key, pub n: u64,
    /// Milliseconds, but always later than everything the writer had seen. Sorting by this puts answers after what they
    /// answer, even when somebody's clock is wrong.
    pub order: i64,
    /// What the writer's clock said, for showing.
    pub at: i64, pub body: [u8; 32] }

/// The signature covers the hash of the body rather than the body, so that a removed message can really be thrown away
/// and its place in the numbering still be checked.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Entry { pub head: Head, pub sig: Vec<u8>, pub body: Option<Vec<u8>> }

pub const MAX_BODY: usize = 64 * 1024;
const DOMAIN: &[u8] = b"porchlight entry 1";

/// Whether something said in a room is itself something said in a room. Nobody writes that, and thousands of them inside
/// each other would use up the stack while being read. So this looks at the first few bytes only, before anything else does.
fn nested(b: &[u8]) -> bool {
    const AT: u32 = 8;
    let Ok((AT, b)) = postcard::take_from_bytes::<u32>(b) else { return false };
    let Ok((_, b)) = postcard::take_from_bytes::<u64>(b) else { return false };
    matches!(postcard::take_from_bytes::<u32>(b), Ok((AT, _)))
}

fn signed(h: &Head) -> Vec<u8> { let mut v = DOMAIN.to_vec(); v.extend(postcard::to_stdvec(h).unwrap_or_default()); v }

impl Entry {
    pub fn new(me: &SecretKey, conv: Conv, n: u64, order: i64, at: i64, what: &What) -> Self {
        let body = postcard::to_stdvec(what).unwrap_or_default();
        let head = Head { conv, by: *me.public().as_bytes(), n, order, at, body: *blake3::hash(&body).as_bytes() };
        let sig = me.sign(&signed(&head)).to_bytes().to_vec();
        Self { head, sig, body: Some(body) }
    }
    pub fn key(&self) -> Ref { Ref { by: self.head.by, n: self.head.n } }
    pub fn genuine(&self) -> bool {
        let (Ok(k), Ok(s)) = (PublicKey::from_bytes(&self.head.by), <[u8; 64]>::try_from(self.sig.as_slice())) else { return false };
        self.head.n > 0 && self.head.order > 0 && !self.body.as_deref().is_some_and(nested)
            && self.body.as_ref().is_none_or(|b| b.len() <= MAX_BODY && *blake3::hash(b).as_bytes() == self.head.body)
            && k.verify(&signed(&self.head), &Signature::from_bytes(&s)).is_ok()
    }
    /// `None` when it was removed, or comes from a newer version.
    pub fn what(&self) -> Option<What> { self.body.as_deref().filter(|b| !nested(b)).and_then(|b| postcard::from_bytes(b).ok()) }
    /// The room it belongs to, 0 outside of servers, and what happened there.
    pub fn inner(&self) -> Option<(u64, What)> { match self.what()? { What::At { room, what } => Some((room, *what)), w => Some((0, w)) } }
    /// Whether it is something to read, rather than a change to something else.
    pub fn is_talk(&self) -> bool { matches!(self.inner(), Some((_, What::Say { .. } | What::In { .. } | What::Poll { .. }))) }
    pub fn place(&self) -> (i64, Key, u64) { (self.head.order, self.head.by, self.head.n) }
}

/// A message as it stands after everything that happened to it.
#[derive(Clone, PartialEq, Debug)]
pub struct Said { pub id: Ref, pub order: i64, pub at: i64, pub text: String, pub reply: Option<Ref>, pub quotes: Vec<(String, Ref)>, pub parts: Vec<Part>, pub edited: bool, pub pinned: bool, /// Each reaction and who gave it.
    pub react: Vec<(String, Vec<Key>)>, pub thread: Vec<Said>, pub poll: Option<Asked>, /// Who takes which places in the event it carries, and since when.
    pub signs: Vec<(Key, Vec<u8>, i64)> }

/// A poll and who picked what.
#[derive(Clone, PartialEq, Debug)]
pub struct Asked { pub q: String, pub opts: Vec<(String, Vec<Key>)>, pub until: i64 }

/// Turn entries into messages, in order. The same entries give the same list, in whatever order they arrived.
pub fn read(entries: &[Entry]) -> Vec<Said> { read_as(entries, |_| false) }
/// `keeper` says who may remove and pin what others wrote.
pub fn read_as(entries: &[Entry], keeper: impl Fn(&Key) -> bool) -> Vec<Said> {
    let mut v: Vec<&Entry> = entries.iter().collect();
    v.sort_by_key(|e| e.place());
    let mut out: Vec<Said> = vec![];
    let mut at = std::collections::HashMap::<Ref, usize>::new();
    let mut gone = std::collections::HashSet::<Ref>::new();
    for e in v {
        let Some((_, w)) = e.inner() else { continue };
        let new = |text: String| Said { id: e.key(), order: e.head.order, at: e.head.at, text, reply: None, quotes: vec![], parts: vec![], edited: false, pinned: false, react: vec![], thread: vec![], poll: None, signs: vec![] };
        match w {
            What::Say { text, reply, quotes, parts } => { at.insert(e.key(), out.len()); out.push(Said { reply, quotes, parts, ..new(text) }) }
            What::Poll { q, opts, until } if (2..=10).contains(&opts.len()) => { at.insert(e.key(), out.len()); out.push(Said { poll: Some(Asked { q, opts: opts.into_iter().map(|o| (o, vec![])).collect(), until }), ..new(String::new()) }) }
            What::In { of, text } => if let Some(k) = at.get(&of) { out[*k].thread.push(new(text)) },
            What::Vote { of, pick } => if let Some(p) = at.get(&of).and_then(|k| out[*k].poll.as_mut()) && (p.until == 0 || e.head.at <= p.until) {
                for o in &mut p.opts { o.1.retain(|x| *x != e.head.by) }
                if let Some(o) = pick.and_then(|k| p.opts.get_mut(k as usize)) { o.1.push(e.head.by) }
            },
            What::Sign { of, mut picks } => if let Some(m) = at.get(&of).map(|k| &mut out[*k]) && m.parts.iter().any(|p| matches!(p, Part::Event { .. })) {
                picks.sort();
                picks.dedup();
                picks.truncate(30);
                m.signs.retain(|s| s.0 != e.head.by);
                m.signs.push((e.head.by, picks, e.head.order));
            },
            What::Plan { of, body: new } if of.by == e.head.by => if let Some(m) = at.get(&of).map(|k| &mut out[*k]) { for p in &mut m.parts { if let Part::Event { body, .. } = p { *body = new.clone() } } },
            // Only the writer can change or remove a message.
            What::Edit { of, text } if of.by == e.head.by => if let Some(m) = at.get(&of).map(|k| &mut out[*k]) { m.text = text; m.edited = true },
            What::Remove { of } if of.by == e.head.by || keeper(&e.head.by) => { gone.insert(of); }
            What::React { of, name, on } => if let Some(m) = at.get(&of).map(|k| &mut out[*k]) && name.len() <= 40 {
                let k = m.react.iter().position(|r| r.0 == name).unwrap_or_else(|| { m.react.push((name, vec![])); m.react.len() - 1 });
                m.react[k].1.retain(|x| *x != e.head.by);
                if on { m.react[k].1.push(e.head.by) }
                if m.react[k].1.is_empty() { m.react.remove(k); }
            },
            What::Pin { of, on } => if let Some(m) = at.get(&of).map(|k| &mut out[*k]) { m.pinned = on },
            _ => {}
        }
    }
    out.retain(|m| !gone.contains(&m.id));
    for m in &mut out { m.thread.retain(|t| !gone.contains(&t.id)) }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn say(s: &str) -> What { What::Say { text: s.into(), reply: None, quotes: vec![], parts: vec![] } }

    #[test]
    fn the_same_entries_read_the_same_in_any_order() {
        let (a, b) = (SecretKey::generate(), SecretKey::generate());
        let c = talk(*a.public().as_bytes(), *b.public().as_bytes());
        assert_eq!(c, talk(*b.public().as_bytes(), *a.public().as_bytes()));
        let hi = Entry::new(&a, c, 1, 100, 100, &say("hi"));
        // Their clock is an hour behind, but they had read "hi".
        let yo = Entry::new(&b, c, 1, 101, -3_600_000, &say("yo"));
        let all = vec![Entry::new(&a, c, 2, 102, 102, &What::Edit { of: hi.key(), text: "hello".into() }), yo.clone(), hi.clone(), Entry::new(&b, c, 2, 103, 103, &What::React { of: hi.key(), name: "heart".into(), on: true }), Entry::new(&b, c, 3, 104, 104, &What::Remove { of: hi.key() })];
        let list = read(&all);
        let mut back = all.clone();
        back.reverse();
        assert_eq!(list, read(&back));
        assert_eq!(list.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["hello", "yo"], "nobody can remove what someone else wrote");
        assert!(list[0].edited && list[0].react[0].1.len() == 1);
    }

    #[test]
    fn threads_and_polls_come_out_alike_for_both() {
        let (a, b) = (SecretKey::generate(), SecretKey::generate());
        let c = talk(*a.public().as_bytes(), *b.public().as_bytes());
        let hi = Entry::new(&a, c, 1, 100, 100, &say("hi"));
        let poll = Entry::new(&b, c, 1, 101, 101, &What::Poll { q: "Tea?".into(), opts: vec!["yes".into(), "no".into()], until: 500 });
        let vote = |k: &SecretKey, n, at, pick| Entry::new(k, c, n, at, at, &What::Vote { of: poll.key(), pick });
        let mut all = vec![hi.clone(), poll.clone(), vote(&a, 2, 110, Some(1)), vote(&a, 3, 120, Some(0)), vote(&b, 2, 130, Some(9)), vote(&b, 3, 600, Some(1)), Entry::new(&b, c, 4, 140, 140, &What::In { of: hi.key(), text: "below".into() })];
        let x = read(&all);
        all.reverse();
        assert_eq!(x, read(&all));
        let p = x[1].poll.as_ref().unwrap();
        assert_eq!((p.opts[0].1.len(), p.opts[1].1.len()), (1, 0), "one vote each, none for what is not there, none after it closed");
        assert_eq!(x[0].thread[0].text, "below");
    }

    #[test]
    fn tampering_shows() {
        let a = SecretKey::generate();
        let e = Entry::new(&a, [1; 32], 1, 5, 5, &say("pay Sam 5"));
        assert!(e.genuine());
        let mut x = e.clone();
        x.body = Some(postcard::to_stdvec(&say("pay Sam 500")).unwrap());
        assert!(!x.genuine());
        let mut x = e.clone();
        x.head.n = 2;
        assert!(!x.genuine());
        let mut x = e.clone();
        x.head.by = *SecretKey::generate().public().as_bytes();
        assert!(!x.genuine());
        let mut x = e;
        x.body = None;
        assert!(x.genuine() && x.what().is_none(), "a removed body leaves a place that still counts");
    }

    #[test]
    fn a_room_inside_a_room_is_not_read() {
        let a = SecretKey::generate();
        let at = |w: What| What::At { room: 9, what: Box::new(w) };
        let fine = Entry::new(&a, [1; 32], 1, 5, 5, &at(say("hi")));
        assert!(fine.genuine() && matches!(fine.inner(), Some((9, What::Say { .. }))));
        let raw = |body: Vec<u8>| { let head = Head { conv: [1; 32], by: *a.public().as_bytes(), n: 1, order: 5, at: 5, body: *blake3::hash(&body).as_bytes() }; Entry { sig: a.sign(&signed(&head)).to_bytes().to_vec(), head, body: Some(body) } };
        let twice = Entry::new(&a, [1; 32], 1, 5, 5, &at(at(say("hi"))));
        // As many as fit, written the short way and a longer way that means the same.
        for e in [twice, raw(vec![8, 0].repeat(32_000)), raw(vec![0x88, 0, 0].repeat(21_000)), raw(vec![8, 0x80, 0, 0x88, 0].repeat(12_000))] {
            assert!(!e.genuine() && e.what().is_none() && e.inner().is_none() && !e.is_talk());
            assert!(read(std::slice::from_ref(&e)).is_empty());
            crate::space::Space::of(&[1; 32], &[e]);
        }
        // Cut off anywhere, it is still only a message that cannot be read.
        for n in 0..6 { let _ = raw(vec![8, 0x80, 0, 8, 0, 8][..n].to_vec()).what(); }
    }
}
