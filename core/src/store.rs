//! Everything that is kept, in one database file and a folder of attachments.
use crate::log::{Conv, Entry, Key, Ref, What};
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const META: TableDefinition<&str, &[u8]> = TableDefinition::new("meta");
const FRIENDS: TableDefinition<&[u8], &[u8]> = TableDefinition::new("friends");
const ENTRIES: TableDefinition<&[u8], &[u8]> = TableDefinition::new("entries");

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Bond { /// I asked, and they have not answered.
    Asked, /// They asked me.
    Wants, Friends, Blocked }

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Friend { pub key: Key, pub bond: Bond, pub name: String, /// How they look, in whatever form the app uses.
    pub profile: Vec<u8>, /// Where they were last, to find them again without help.
    pub place: Vec<u8> }

pub type Res<T> = Result<T, String>;
fn s(e: impl std::fmt::Display) -> String { e.to_string() }

pub struct Store { db: Database, pub dir: PathBuf, /// Held while a number is being handed out.
    writing: Mutex<()> }

const YEAR: i64 = 365 * 86_400_000;
/// The clock, but never before the app was made, in case this computer's has gone back to some old date.
fn about_now() -> i64 { crate::now().max(1_798_000_000_000) }
/// How late anything may claim to be. Counting goes on from what others wrote, so without a limit one entry could use up
/// all the numbers there are, and nobody could write after it. Clocks that are only wrong stay far below this.
fn latest() -> i64 { about_now() + 5 * YEAR }

fn place(c: &Conv, by: &Key, n: u64) -> [u8; 72] { let mut k = [0; 72]; k[..32].copy_from_slice(c); k[32..64].copy_from_slice(by); k[64..].copy_from_slice(&n.to_be_bytes()); k }

impl Store {
    pub fn open(dir: &Path) -> Res<Self> {
        std::fs::create_dir_all(dir.join("files")).map_err(s)?;
        let db = Database::create(dir.join("porchlight.db")).map_err(|e| match e { redb::DatabaseError::DatabaseAlreadyOpen => "Porchlight is already running".into(), e => format!("Couldn't open your saved data: {e}") })?;
        let w = db.begin_write().map_err(s)?;
        { w.open_table(META).map_err(s)?; w.open_table(FRIENDS).map_err(s)?; w.open_table(ENTRIES).map_err(s)?; }
        w.commit().map_err(s)?;
        Ok(Self { db, dir: dir.into(), writing: Mutex::new(()) })
    }

    pub fn raw(&self, k: &str) -> Option<Vec<u8>> { self.db.begin_read().ok()?.open_table(META).ok()?.get(k).ok()?.map(|v| v.value().to_vec()) }
    pub fn put_raw(&self, k: &str, v: &[u8]) -> Res<()> {
        let w = self.db.begin_write().map_err(s)?;
        w.open_table(META).map_err(s)?.insert(k, v).map_err(s)?;
        w.commit().map_err(s)
    }
    pub fn get<T: DeserializeOwned>(&self, k: &str) -> Option<T> { postcard::from_bytes(&self.raw(k)?).ok() }
    pub fn put<T: Serialize>(&self, k: &str, v: &T) -> Res<()> { self.put_raw(k, &postcard::to_stdvec(v).map_err(s)?) }

    pub fn friends(&self) -> Vec<Friend> {
        let Ok(r) = self.db.begin_read() else { return vec![] };
        let Ok(t) = r.open_table(FRIENDS) else { return vec![] };
        t.iter().map(|i| i.flatten().filter_map(|(_, v)| postcard::from_bytes(v.value()).ok()).collect()).unwrap_or_default()
    }
    pub fn friend(&self, k: &Key) -> Option<Friend> { let r = self.db.begin_read().ok()?; let t = r.open_table(FRIENDS).ok()?; postcard::from_bytes(t.get(k.as_slice()).ok()??.value()).ok() }
    pub fn put_friend(&self, f: &Friend) -> Res<()> {
        let w = self.db.begin_write().map_err(s)?;
        w.open_table(FRIENDS).map_err(s)?.insert(f.key.as_slice(), postcard::to_stdvec(f).map_err(s)?.as_slice()).map_err(s)?;
        w.commit().map_err(s)
    }
    pub fn drop_friend(&self, k: &Key) -> Res<()> {
        let w = self.db.begin_write().map_err(s)?;
        w.open_table(FRIENDS).map_err(s)?.remove(k.as_slice()).map_err(s)?;
        w.commit().map_err(s)
    }

    /// Everyone who wrote something here, and their last number.
    pub fn tops(&self, c: &Conv) -> Vec<(Key, u64)> {
        let mut out = vec![];
        let Ok(r) = self.db.begin_read() else { return out };
        let Ok(t) = r.open_table(ENTRIES) else { return out };
        let mut end = place(c, &[255; 32], u64::MAX);
        // From the back: the last entry of someone, then straight to whoever comes before.
        loop {
            let from = place(c, &[0; 32], 0);
            let Some(Ok((k, _))) = t.range(from.as_slice()..end.as_slice()).ok().and_then(|mut x| x.next_back()) else { break };
            let k: [u8; 72] = k.value().try_into().unwrap();
            let by: Key = k[32..64].try_into().unwrap();
            out.push((by, u64::from_be_bytes(k[64..].try_into().unwrap())));
            end = place(c, &by, 0);
        }
        out
    }
    /// The last number we have from someone.
    pub fn last(&self, c: &Conv, by: &Key) -> u64 { self.tail(c, by).map_or(0, |e| e.head.n) }
    fn tail(&self, c: &Conv, by: &Key) -> Option<Entry> {
        let r = self.db.begin_read().ok()?;
        let t = r.open_table(ENTRIES).ok()?;
        let (a, b) = (place(c, by, 0), place(c, by, u64::MAX));
        let x = t.range(a.as_slice()..=b.as_slice()).ok()?.next_back()?.ok()?;
        postcard::from_bytes(x.1.value()).ok()
    }
    pub fn all(&self, c: &Conv) -> Vec<Entry> { self.range(&place(c, &[0; 32], 0), &place(c, &[255; 32], u64::MAX), usize::MAX) }
    /// What someone wrote after number `n`, up to a megabyte at a time.
    pub fn after(&self, c: &Conv, by: &Key, n: u64) -> Vec<Entry> { self.range(&place(c, by, n.saturating_add(1)), &place(c, by, u64::MAX), 1 << 20) }
    fn range(&self, a: &[u8], b: &[u8], most: usize) -> Vec<Entry> {
        let Ok(r) = self.db.begin_read() else { return vec![] };
        let Ok(t) = r.open_table(ENTRIES) else { return vec![] };
        let mut size = 0;
        t.range(a..=b).map(|i| i.flatten().take_while(|(_, v)| { let ok = size < most; size += v.value().len(); ok }).filter_map(|(_, v)| postcard::from_bytes(v.value()).ok()).collect()).unwrap_or_default()
    }

    /// Write something new of my own.
    pub fn write(&self, me: &iroh::SecretKey, c: Conv, now: i64, what: &What) -> Res<Entry> {
        let _one = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let mine = *me.public().as_bytes();
        // Later than anything seen here, whoever wrote it. Nobody can push this further than a year, which leaves the
        // others four more before they would turn it down.
        let seen = self.get::<i64>(&newest(&c)).unwrap_or(0).min(about_now() + YEAR);
        let (n, own) = self.tail(&c, &mine).map_or((0, 0), |t| (t.head.n, t.head.order));
        let order = now.max(seen + 1).max(own.checked_add(1).ok_or("This conversation is full")?);
        let e = Entry::new(me, c, n + 1, order, now, what);
        if e.body.as_ref().is_some_and(|b| b.len() > crate::log::MAX_BODY) { return Err("That message is too long".into()) }
        self.save(std::slice::from_ref(&e))?;
        Ok(e)
    }

    /// Take in what someone sent. Returns what was new, whether something before it is still missing, and whether anything
    /// was turned down. Asking for that again would only bring it again.
    pub fn take(&self, c: &Conv, people: &[Key], list: Vec<Entry>) -> Res<(Vec<Entry>, bool, bool)> {
        let _one = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let mut have = std::collections::HashMap::<Key, (u64, i64)>::new();
        let (mut new, mut gap, mut no, latest) = (vec![], false, std::collections::HashSet::new(), latest());
        for e in list {
            if no.contains(&e.head.by) { continue }
            if e.head.conv != *c || !people.contains(&e.head.by) || !e.genuine() { no.insert(e.head.by); continue }
            let last = have.entry(e.head.by).or_insert_with(|| self.tail(c, &e.head.by).map_or((0, 0), |t| (t.head.n, t.head.order)));
            // The first one of each number stays. Someone who signs two different ones only confuses themselves.
            if e.head.n <= last.0 { continue }
            if e.head.n > last.0 + 1 { gap = true; continue }
            if e.head.order <= last.1 || e.head.order > latest { no.insert(e.head.by); continue }
            *last = (e.head.n, e.head.order);
            new.push(e);
        }
        if !new.is_empty() { self.save(&new)? }
        Ok((new, gap, !no.is_empty()))
    }

    /// Take out what claims to be from the far future, and everything its writer numbered after it, once. Others will not
    /// have it either, so what is mine can be written again. Returns what was taken out.
    pub fn mend(&self) -> Res<Vec<Entry>> {
        if self.raw("mended").is_some() { return Ok(vec![]) }
        let latest = latest();
        let mut out: Vec<Entry> = vec![];
        let mut top = std::collections::HashMap::<Conv, i64>::new();
        let w = self.db.begin_write().map_err(s)?;
        {
            let mut t = w.open_table(ENTRIES).map_err(s)?;
            for (_, v) in t.iter().map_err(s)?.flatten() {
                let Ok(e) = postcard::from_bytes::<Entry>(v.value()) else { continue };
                let after = out.last().is_some_and(|l| l.head.conv == e.head.conv && l.head.by == e.head.by);
                if after || e.head.order > latest { out.push(e) } else { let m = top.entry(e.head.conv).or_default(); *m = (*m).max(e.head.order) }
            }
            let mut m = w.open_table(META).map_err(s)?;
            for e in &out {
                t.remove(place(&e.head.conv, &e.head.by, e.head.n).as_slice()).map_err(s)?;
                m.insert(newest(&e.head.conv).as_str(), postcard::to_stdvec(&top.get(&e.head.conv).copied().unwrap_or(0)).map_err(s)?.as_slice()).map_err(s)?;
            }
            m.insert("mended", [1u8].as_slice()).map_err(s)?;
        }
        w.commit().map_err(s)?;
        Ok(out)
    }

    fn save(&self, list: &[Entry]) -> Res<()> {
        let w = self.db.begin_write().map_err(s)?;
        {
            let mut t = w.open_table(ENTRIES).map_err(s)?;
            let mut m = w.open_table(META).map_err(s)?;
            for e in list {
                t.insert(place(&e.head.conv, &e.head.by, e.head.n).as_slice(), postcard::to_stdvec(e).map_err(s)?.as_slice()).map_err(s)?;
                let k = newest(&e.head.conv);
                let was: i64 = m.get(k.as_str()).map_err(s)?.and_then(|v| postcard::from_bytes(v.value()).ok()).unwrap_or(0);
                m.insert(k.as_str(), postcard::to_stdvec(&was.max(e.head.order)).map_err(s)?.as_slice()).map_err(s)?;
            }
            // Removed means gone from this disk too, not only from sight.
            for e in list {
                if let Some((_, What::Remove { of })) = e.inner() && of.by == e.head.by {
                    let k = place(&e.head.conv, &of.by, of.n);
                    let old: Option<Entry> = t.get(k.as_slice()).map_err(s)?.and_then(|v| postcard::from_bytes(v.value()).ok());
                    if let Some(mut o) = old && o.is_talk() { o.body = None; t.insert(k.as_slice(), postcard::to_stdvec(&o).map_err(s)?.as_slice()).map_err(s)?; }
                }
            }
        }
        w.commit().map_err(s)
    }

    pub fn entry(&self, c: &Conv, r: Ref) -> Option<Entry> { let t = self.db.begin_read().ok()?.open_table(ENTRIES).ok()?; postcard::from_bytes(t.get(place(c, &r.by, r.n).as_slice()).ok()??.value()).ok() }

    pub fn file(&self, hash: &[u8; 32]) -> PathBuf { self.dir.join("files").join(data_encoding::HEXLOWER.encode(hash)) }
    pub fn has_file(&self, hash: &[u8; 32]) -> bool { self.file(hash).exists() }
    /// Keep an attachment, known by its hash, so that nobody can hand over a different one.
    pub fn keep_file(&self, bytes: &[u8]) -> Res<[u8; 32]> {
        let h = *blake3::hash(bytes).as_bytes();
        let to = self.file(&h);
        if !to.exists() { let tmp = to.with_extension("part"); std::fs::write(&tmp, bytes).map_err(s)?; std::fs::rename(&tmp, &to).map_err(s)? }
        Ok(h)
    }
}
fn newest(c: &Conv) -> String { format!("newest {}", data_encoding::HEXLOWER.encode(c)) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::{read, talk};
    fn say(s: &str) -> What { What::Say { text: s.into(), reply: None, quotes: vec![], parts: vec![] } }
    fn tmp(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("porchlight-store-{n}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); d }

    #[test]
    fn it_is_still_there_after_a_restart_and_removed_means_gone() {
        let (d, me) = (tmp("keep"), iroh::SecretKey::generate());
        let c = [9; 32];
        {
            let st = Store::open(&d).unwrap();
            assert!(Store::open(&d).is_err(), "two copies must not write to one file");
            let a = st.write(&me, c, 1000, &say("first secret")).unwrap();
            st.write(&me, c, 10, &say("clock went back")).unwrap();
            st.write(&me, c, 11, &What::Remove { of: a.key() }).unwrap();
            st.put("x", &vec![1u8, 2]).unwrap();
        }
        let st = Store::open(&d).unwrap();
        assert_eq!(st.get::<Vec<u8>>("x"), Some(vec![1, 2]));
        let all = st.all(&c);
        assert_eq!(read(&all).iter().map(|m| m.text.clone()).collect::<Vec<_>>(), ["clock went back"]);
        assert!(all.iter().all(|e| e.genuine()));
        assert!(all[0].body.is_none());
        assert!(all[1].head.order > all[0].head.order);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn gaps_and_strangers_are_noticed() {
        let (d1, d2) = (tmp("g1"), tmp("g2"));
        let (a, b, x) = (iroh::SecretKey::generate(), iroh::SecretKey::generate(), iroh::SecretKey::generate());
        let (ka, kb) = (*a.public().as_bytes(), *b.public().as_bytes());
        let c = talk(ka, kb);
        let (s1, s2) = (Store::open(&d1).unwrap(), Store::open(&d2).unwrap());
        for k in 0..5 { s1.write(&a, c, 100 + k, &say(&k.to_string())).unwrap(); }
        let all = s1.after(&c, &ka, 0);
        let (new, gap, _) = s2.take(&c, &[ka, kb], vec![all[0].clone(), all[3].clone()]).unwrap();
        assert_eq!((new.len(), gap), (1, true));
        let (new, gap, _) = s2.take(&c, &[ka, kb], s1.after(&c, &ka, s2.last(&c, &ka))).unwrap();
        assert_eq!((new.len(), gap), (4, false));
        assert_eq!(s2.take(&c, &[ka, kb], all).unwrap().0.len(), 0, "twice changes nothing");
        assert_eq!(s2.take(&c, &[ka, kb], vec![Entry::new(&x, c, 1, 1, 1, &say("hi"))]).unwrap().0.len(), 0);
        for d in [d1, d2] { let _ = std::fs::remove_dir_all(d); }
    }

    /// One entry that claimed to be the latest there can be used to silence everyone who wrote after it, for good.
    #[test]
    fn nobody_can_use_up_the_numbers() {
        let (a, b) = (iroh::SecretKey::generate(), iroh::SecretKey::generate());
        let (ka, kb) = (*a.public().as_bytes(), *b.public().as_bytes());
        let c = talk(ka, kb);
        let who = [ka, kb];
        let now = crate::now();
        for (k, order) in [i64::MAX, i64::MAX - 1, latest() + 60_000, latest() - 60_000, about_now() + YEAR, about_now() + YEAR + 1].into_iter().enumerate() {
            let (d1, d2) = (tmp(&format!("u{k}")), tmp(&format!("v{k}")));
            let (s1, s2) = (Store::open(&d1).unwrap(), Store::open(&d2).unwrap());
            s1.write(&a, c, now, &say("before")).unwrap();
            let bad = Entry::new(&b, c, 1, order, now, &say("last word"));
            let (new, _, no) = s1.take(&c, &who, vec![bad.clone()]).unwrap();
            assert_eq!((new.is_empty(), no), (order > latest(), order > latest()));
            for n in 0..50 { s1.write(&a, c, now + n, &say(&n.to_string())).unwrap(); }
            let (new, gap, no) = s2.take(&c, &who, s1.after(&c, &ka, 0)).unwrap();
            assert_eq!((new.len(), gap, no), (51, false, false), "everyone gets all of it");
            assert_eq!(read(&s2.all(&c)).last().unwrap().text, "49");
            for d in [d1, d2] { let _ = std::fs::remove_dir_all(d); }
        }
        // A clock that is a year fast, or stuck in the past, does not lock anyone out.
        let d = tmp("w");
        let st = Store::open(&d).unwrap();
        assert_eq!(st.take(&c, &who, vec![Entry::new(&b, c, 1, now + YEAR, now + YEAR, &say("early"))]).unwrap().0.len(), 1);
        assert!(st.write(&a, c, 5, &say("old clock")).unwrap().head.order > now);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_silenced_conversation_is_mended() {
        let (a, b) = (iroh::SecretKey::generate(), iroh::SecretKey::generate());
        let (ka, kb) = (*a.public().as_bytes(), *b.public().as_bytes());
        let c = talk(ka, kb);
        let d = tmp("mend");
        {
            // As an older version left it: their entry, my last good number, and what nobody got after that.
            let st = Store::open(&d).unwrap();
            let now = crate::now();
            let w = |n, order, s: &str| Entry::new(&a, c, n, order, now, &say(s));
            st.save(&[w(1, now, "one"), Entry::new(&b, c, 1, i64::MAX - 1, now, &say("poison")), w(2, i64::MAX, "two"), w(3, now + 5, "three"), Entry::new(&a, c, 4, now + 6, now, &What::React { of: Ref { by: ka, n: 3 }, name: "heart".into(), on: true })]).unwrap();
        }
        let core = |k: &iroh::SecretKey| { let st = Store::open(&d).unwrap(); for e in st.mend().unwrap() { if e.head.by == ka { st.write(k, c, e.head.at, &e.what().unwrap()).unwrap(); } } st };
        let st = core(&a);
        let all = st.all(&c);
        assert!(all.iter().all(|e| e.head.order <= latest() && e.head.by == ka) && all.len() == 4);
        let m = read(&all);
        assert_eq!(m.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["one", "two", "three"]);
        assert_eq!(m[2].react.len(), 1);
        assert!(st.mend().unwrap().is_empty(), "only once");
        drop(st);
        let _ = std::fs::remove_dir_all(d);
    }
}
