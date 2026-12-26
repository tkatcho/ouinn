//! Edge cases of loading a conversation in pieces, and of clearing one.
use crate::log::{Entry, FileKind, Key, Part, What, read, talk};
use crate::page::{Reader, Span};
use crate::store::Store;
use iroh::SecretKey;
use std::sync::Arc;

fn dir(n: &str) -> std::path::PathBuf { let d = std::env::temp_dir().join(format!("porchlight-page-{n}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); d }
fn say(s: &str, parts: Vec<Part>) -> What { What::Say { text: s.into(), reply: None, quotes: vec![], parts } }
struct Two { s: Arc<Store>, a: SecretKey, b: SecretKey, c: [u8; 32] }
impl Two {
    fn new(n: &str) -> Self { let (a, b) = (SecretKey::generate(), SecretKey::generate()); let c = talk(*a.public().as_bytes(), *b.public().as_bytes()); Self { s: Arc::new(Store::open(&dir(n)).unwrap()), a, b, c } }
    fn me(&self) -> Key { *self.a.public().as_bytes() }
    fn reader(&self) -> Reader { Reader { store: self.s.clone(), conv: self.c, room: 0, pair: Some([self.me(), *self.b.public().as_bytes()]), keepers: Default::default(), void: Default::default() } }
    fn write(&self, w: What) -> Entry { self.s.write(&self.a, self.c, crate::now(), &w).unwrap() }
}

#[test]
fn pages_show_the_same_as_everything_at_once() {
    let t = Two::new("same");
    let list: Vec<What> = (0..950).map(|k| say(&format!("m{k}"), vec![])).collect();
    let e = t.s.write_all(&t.a, t.c, crate::now(), &list).unwrap();
    // Things that happen to a message long after it was written.
    t.write(What::Edit { of: e[3].key(), text: "changed".into() });
    t.write(What::In { of: e[3].key(), text: "in the thread".into() });
    t.write(What::Pin { of: e[3].key(), on: true });
    t.write(What::Remove { of: e[5].key() });
    let whole = read(&t.s.all(&t.c));
    let r = t.reader();
    let (mut s, mut turns) = (r.end(100), 0);
    assert_eq!(r.page(&s).len(), 100);
    while s.first.is_some() { s = r.older(&s, 100, 10_000); turns += 1 }
    assert_eq!(r.page(&s), whole);
    assert_eq!(turns, 9);
    assert_eq!((whole.len(), whole[3].text.as_str(), whole[3].thread.len()), (949, "changed", 1));
    assert_eq!(r.pinned().iter().map(|m| m.id).collect::<Vec<_>>(), [e[3].key()]);
    let mut seen = vec![];
    r.walk(|m| { seen.push(m.id); true });
    seen.reverse();
    assert_eq!(seen, whole.iter().map(|m| m.id).collect::<Vec<_>>());
}

#[test]
fn what_is_loaded_stays_small_and_nothing_is_skipped() {
    let t = Two::new("span");
    let e = t.s.write_all(&t.a, t.c, crate::now(), &(0..1000).map(|k| say(&k.to_string(), vec![])).collect::<Vec<_>>()).unwrap();
    let r = t.reader();
    let texts = |s: &Span| r.page(s).into_iter().map(|m| m.text.parse::<usize>().unwrap()).collect::<Vec<_>>();
    let mut s = r.end(100);
    // All the way up and down again.
    for _ in 0..20 { s = r.older(&s, 100, 300); let v = texts(&s); assert!(v.len() <= 300 && v.windows(2).all(|w| w[1] == w[0] + 1)) }
    assert!(s.first.is_none() && texts(&s)[0] == 0);
    for _ in 0..20 { s = r.newer(&s, 100, 300); let v = texts(&s); assert!(v.len() <= 300 && v.windows(2).all(|w| w[1] == w[0] + 1)) }
    assert!(s.last.is_none() && *texts(&s).last().unwrap() == 999);
    let s = r.around(&e[500].key(), 50).unwrap();
    assert_eq!(texts(&s), (450..=550).collect::<Vec<_>>());
    // Removed ones cannot be gone to, and an empty chat is nothing special.
    t.write(What::Remove { of: e[500].key() });
    assert!(r.around(&e[500].key(), 50).is_none());
    let n = Two::new("none").reader();
    assert!(n.page(&n.end(100)).is_empty());
}

#[test]
fn a_cleared_chat_stays_cleared_and_still_delivers() {
    let t = Two::new("wipe");
    let hash = t.s.keep_file(b"a picture").unwrap();
    let pic = |h| Part::File { name: "p.png".into(), len: 9, hash: h, kind: FileKind::Picture };
    let theirs: Vec<Entry> = (1..=3).map(|n| Entry::new(&t.b, t.c, n, 100 + n as i64, 100, &say("theirs", if n == 1 { vec![pic(hash)] } else { vec![] }))).collect();
    t.s.take(&t.c, &[*t.b.public().as_bytes()], theirs.clone()).unwrap();
    for k in 0..5 { t.write(say(&format!("mine {k}"), vec![])); }
    // They have the first three of mine.
    assert_eq!(t.s.wipe(&t.c, &t.me(), 3).unwrap(), [hash]);
    let r = t.reader();
    assert!(r.page(&r.end(100)).is_empty());
    assert_eq!(t.s.after(&t.c, &t.me(), 3).iter().filter(|e| e.body.is_some()).count(), 2);
    // The same things arriving again do not bring them back.
    t.s.take(&t.c, &[*t.b.public().as_bytes()], theirs).unwrap();
    assert!(r.page(&r.end(100)).is_empty());
    t.s.shed(&t.c, &t.me(), 5).unwrap();
    assert!(t.s.all(&t.c).iter().all(|e| e.body.is_none()));
    // And what comes after is there as always.
    let new = t.write(say("again", vec![]));
    assert_eq!(new.head.n, 6);
    assert_eq!(r.page(&r.end(100)).len(), 1);
}

/// A chat a hundred times as long may not take longer to open.
#[test]
fn a_long_chat_opens_as_fast_as_a_short_one() {
    let t = Two::new("long");
    for _ in 0..10 { t.s.write_all(&t.a, t.c, crate::now(), &(0..5000).map(|k| say(&format!("message number {k}"), vec![])).collect::<Vec<_>>()).unwrap(); }
    let r = t.reader();
    let best = |f: &dyn Fn()| (0..5).map(|_| { let t = std::time::Instant::now(); f(); t.elapsed() }).min().unwrap();
    let page = best(&|| assert_eq!(r.page(&r.end(100)).len(), 100));
    let one = best(&|| { t.write(say("one more", vec![])); });
    println!("50,000 messages: a page opens in {page:?}, writing one takes {one:?}");
    assert!(page.as_millis() < 25, "{page:?}");
    assert!(one.as_millis() < 100, "{one:?}");
}

#[test]
fn the_limit_removes_the_oldest_from_others_and_never_mine() {
    let t = Two::new("room");
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(1000);
    let file = |k: u8, age: u64| { let b = vec![k; 1000]; let h = t.s.keep_file(&b).unwrap(); std::fs::File::options().append(true).open(t.s.file(&h)).unwrap().set_modified(old + std::time::Duration::from_secs(age)).unwrap(); (h, Part::File { name: "f".into(), len: 1000, hash: h, kind: FileKind::File }) };
    let (mine, mp) = file(1, 0);
    t.write(say("", vec![mp]));
    let theirs: Vec<_> = (2..=6).map(|k| file(k, 10 * k as u64)).collect();
    let e = theirs.iter().enumerate().map(|(k, f)| Entry::new(&t.b, t.c, k as u64 + 1, 100 + k as i64, 100, &say("", vec![f.1.clone()]))).collect();
    t.s.take(&t.c, &[*t.b.public().as_bytes()], e).unwrap();
    // The second one was looked at again, so it is the newest now.
    t.s.used(&theirs[1].0);
    let u = t.s.make_room(&t.me(), &Default::default(), 3000, &Default::default());
    assert_eq!((u.mine, u.theirs, u.gone), (1000, 3000, vec![theirs[0].0, theirs[2].0]));
    // One conversation can have less than the rest.
    let u = t.s.make_room(&t.me(), &Default::default(), 3000, &[(t.c, 1000)].into());
    assert_eq!((u.theirs, u.gone.len()), (1000, 2));
    assert!(t.s.has_file(&mine) && t.s.has_file(&theirs[1].0));
    // No limit removes nothing, and none at all removes everything that can be fetched again.
    assert!(t.s.make_room(&t.me(), &Default::default(), u64::MAX, &Default::default()).gone.is_empty());
    t.s.make_room(&t.me(), &Default::default(), 0, &Default::default());
    assert!(t.s.has_file(&mine) && !t.s.has_file(&theirs[1].0));
}
