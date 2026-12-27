use super::*;
use std::time::{Duration, Instant};

struct Pal { core: Option<Core>, dir: PathBuf, net: PathBuf, news: Vec<News> }
impl Pal {
    fn new(net: &Path, name: &str) -> Self { let mut p = Self { core: None, dir: net.join(name), net: net.into(), news: vec![] }; p.up(); p.c().look(name, vec![7], 0, None); p }
    fn up(&mut self) { // Whatever was still running may hold the file for a moment longer. A real restart is a new process.
        for k in 0.. { match Core::open(&self.dir, None, Opts { folder: Some(self.net.join("book")) }, |_| {}) { Ok(c) => { self.core = Some(c); return } Err(e) => assert!(k < 100, "{e}") } std::thread::sleep(Duration::from_millis(50)) } }
    fn down(&mut self) { self.core = None }
    fn c(&self) -> &Core { self.core.as_ref().unwrap() }
    fn wait(&mut self, what: &str, f: impl Fn(&Core, &[News]) -> bool) {
        let t = Instant::now();
        loop {
            while let Some(n) = self.core.as_ref().unwrap().news() { self.news.push(n) }
            if f(self.core.as_ref().unwrap(), &self.news) { return }
            assert!(t.elapsed() < Duration::from_secs(25), "waited too long for: {what}\nnews: {:?}", self.news);
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    fn texts(&self, k: &Key) -> Vec<String> { read(&self.c().messages(k)).into_iter().map(|m| m.text).collect() }
}
fn say(s: &str) -> What { What::Say { text: s.into(), reply: None, quotes: vec![], parts: vec![] } }
fn place(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("porchlight-pals-{n}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); d }
fn friends(a: &mut Pal, b: &mut Pal) {
    let (ka, kb) = (a.c().me(), b.c().me());
    a.c().ask(&b.c().code()).unwrap();
    b.wait("a request", |c, _| c.store.friend(&ka).is_some_and(|f| f.bond == Bond::Wants));
    b.c().accept(&ka).unwrap();
    a.wait("friends", |c, _| c.store.friend(&kb).is_some_and(|f| f.bond == Bond::Friends) && c.online(&kb));
}

#[test]
fn codes_are_checked() {
    let k = [42u8; 32];
    let c = spell(CODE, &k);
    assert_eq!(unspell(CODE, &format!("  {} \n", c.to_uppercase())), Some(k));
    let mut bad = c.clone();
    let last = if bad.pop() == Some('a') { 'b' } else { 'a' };
    bad.push(last);
    assert_eq!(unspell(CODE, &bad), None);
    assert_eq!(unspell(CODE, &spell(SECRET, &k)), None, "a secret is never taken for a friend code");
}

#[test]
fn two_friends_talk_and_catch_up_after_being_away() {
    let d = place("talk");
    let (mut a, mut b) = (Pal::new(&d, "Ann"), Pal::new(&d, "Ben"));
    let (ka, kb) = (a.c().me(), b.c().me());
    friends(&mut a, &mut b);
    assert_eq!(b.c().store.friend(&ka).unwrap().name, "Ann");
    let hi = a.c().write(&kb, &say("hi Ben")).unwrap();
    b.wait("hi", |c, _| c.messages(&ka).len() == 1);
    a.wait("knowing it arrived", |c, _| c.has(&kb) == 1);

    // Ben closes the app. Ann writes, then closes hers too, and Ben writes while she is gone.
    b.down();
    a.wait("Ben gone", |c, _| !c.online(&kb));
    for k in 0..30 { a.c().write(&kb, &say(&format!("while away {k}"))).unwrap(); }
    a.c().write(&kb, &What::Edit { of: hi.key(), text: "hello Ben".into() }).unwrap();
    assert_eq!(a.c().has(&kb), 1);
    a.down();
    std::thread::sleep(Duration::from_millis(300));
    b.up();
    b.c().look("Ben", vec![7], 0, None);
    b.c().write(&ka, &say("are you there?")).unwrap();
    a.up();
    a.c().look("Ann", vec![7], 0, None);
    b.wait("everything", |c, _| c.messages(&ka).len() == 33);
    a.wait("the question", |c, _| c.messages(&kb).len() == 33 && c.has(&kb) == 32);
    let list = a.texts(&kb);
    assert_eq!(list, b.texts(&ka), "both see the same, in the same order");
    assert_eq!((list[0].as_str(), list[1].as_str(), list[30].as_str(), list[31].as_str()), ("hello Ben", "while away 0", "while away 29", "are you there?"));

    // Ben loses his computer and comes back with his recovery text.
    let secret = b.c().recovery();
    b.down();
    let _ = std::fs::remove_dir_all(&b.dir);
    b.core = Some(Core::open(&b.dir, Some(&secret), Opts { folder: Some(d.join("book")) }, |_| {}).unwrap());
    assert_eq!(b.c().me(), kb);
    b.c().ask(&a.c().code()).unwrap();
    b.wait("the old conversation", |c, _| c.messages(&ka).len() == 33);
    assert_eq!(b.texts(&ka), list);
    b.c().write(&ka, &say("back again")).unwrap();
    a.wait("him being back", |c, _| c.messages(&kb).len() == 34);
    a.down();
    b.down();
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn strangers_only_get_to_ask() {
    let d = place("door");
    let (mut a, mut b) = (Pal::new(&d, "Ann"), Pal::new(&d, "Bob"));
    let (ka, kb) = (a.c().me(), b.c().me());
    a.c().ask(&b.c().code()).unwrap();
    b.wait("a request", |c, _| c.store.friend(&ka).is_some());
    a.c().write(&kb, &say("buy now")).unwrap();
    a.c().call(&kb, Call::Ring(1));
    std::thread::sleep(Duration::from_millis(500));
    b.wait("nothing", |_, _| true);
    assert!(b.c().messages(&ka).is_empty() && !b.news.iter().any(|n| matches!(n, News::Call(..) | News::Said(..))));
    b.c().part(&ka).unwrap();
    a.wait("being turned down", |c, _| c.store.friend(&kb).is_none());
    b.c().block(&ka, true).unwrap();
    a.c().ask(&b.c().code()).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(b.c().store.friend(&ka).unwrap().bond, Bond::Blocked);
    a.down();
    b.down();
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn files_and_voices_cross() {
    let d = place("call");
    let (mut a, mut b) = (Pal::new(&d, "Ann"), Pal::new(&d, "Ben"));
    let (ka, kb) = (a.c().me(), b.c().me());
    friends(&mut a, &mut b);
    let data: Vec<u8> = (0..3_000_000u32).map(|x| (x * 7 >> 3) as u8).collect();
    let h = a.c().store.keep_file(&data).unwrap();
    a.c().write(&kb, &What::Say { text: String::new(), reply: None, quotes: vec![], parts: vec![Part::File { name: "a.bin".into(), len: data.len() as u64, hash: h, kind: FileKind::File }] }).unwrap();
    b.wait("the message", |_, n| n.iter().any(|n| matches!(n, News::Said(..))));
    // Nothing is fetched until someone looks at it. Then it comes, and what nobody has is said to be missing.
    std::thread::sleep(Duration::from_millis(400));
    assert!(!b.c().store.has_file(&h));
    assert!(b.c().seek(&ka, 0, h, data.len() as u64));
    b.wait("the file", |c, _| c.store.has_file(&h));
    assert!(b.c().seek(&ka, 0, [9; 32], 10));
    b.wait("that it is missing", |_, n| n.contains(&News::NoFile([9; 32])));
    assert_eq!(std::fs::read(b.c().store.file(&h)).unwrap(), data);

    a.c().call(&kb, Call::Ring(5));
    b.wait("ringing", |_, n| n.contains(&News::Call(ka, Call::Ring(5))));
    b.c().line(&[ka]);
    b.c().call(&ka, Call::Take(5));
    a.wait("an answer", |_, n| n.contains(&News::Call(kb, Call::Take(5))));
    a.c().line(&[kb]);
    let (va, vb) = (a.c().voices(), b.c().voices());
    let mut loud = 0;
    for k in 0..100 {
        va.say(&(0..voice::FRAME).map(|j| ((k * voice::FRAME + j) as f32 * 0.05).sin() * 0.3).collect::<Vec<_>>());
        std::thread::sleep(Duration::from_millis(20));
        let mut out = [0.0; voice::FRAME];
        vb.hear(&mut out);
        if out.iter().map(|x| x * x).sum::<f32>() / 960.0 > 0.01 { loud += 1 }
    }
    assert!(loud > 85, "{loud} of 100");
    assert!(b.c().path(&ka).is_some_and(|p| p.0));
    a.c().line(&[]);
    a.down();
    b.down();
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_big_file_streams_from_the_sharer_and_goes_on_after_a_break() {
    use files::State;
    let d = place("big");
    let (mut a, mut b) = (Pal::new(&d, "Ann"), Pal::new(&d, "Ben"));
    let (ka, kb) = (a.c().me(), b.c().me());
    friends(&mut a, &mut b);
    let src = d.join("film.mkv");
    let mut x = 1u64;
    let bytes: Vec<u8> = (0..(150u64 << 20) / 8).flat_map(|_| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x.to_le_bytes() }).collect();
    std::fs::write(&src, &bytes).unwrap();
    let (hash, len) = Core::offer(&a.c().store, &src).unwrap();
    let down = d.join("down");
    // Not said in our conversation, so not handed out.
    b.c().fetch(&ka, hash, "film.mkv", len, &down).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(b.c().fetching(&hash).unwrap().got, 0);
    b.c().cancel(&hash);
    a.c().write(&kb, &What::Say { text: String::new(), reply: None, quotes: vec![], parts: vec![Part::File { name: "film.mkv".into(), len, hash, kind: FileKind::Video }] }).unwrap();
    b.wait("the offer", |c, _| !c.messages(&ka).is_empty());
    assert!(b.c().fetching(&hash).is_none(), "a big one is not fetched by itself");
    b.c().fetch(&ka, hash, "film.mkv", len, &down).unwrap();
    b.wait("some of it", |c, _| c.fetching(&hash).unwrap().got > 8 << 20);
    b.c().pause(&hash, true);
    std::thread::sleep(Duration::from_millis(400));
    let p = b.c().fetching(&hash).unwrap();
    assert_eq!(p.state, State::Paused);
    assert!(p.got < len, "too fast to be a test");
    b.down();
    b.up();
    assert_eq!(b.c().fetching(&hash).unwrap().state, State::Paused, "still paused after a restart");
    assert!(b.c().fetching(&hash).unwrap().got >= p.got);
    a.down();
    b.c().pause(&hash, false);
    b.wait("nobody there", |c, _| c.fetching(&hash).unwrap().state == State::Waiting);
    a.up();
    b.wait("all of it", |_, n| n.iter().any(|n| matches!(n, News::Got(..))));
    let State::Done(to) = b.c().fetching(&hash).unwrap().state else { panic!() };
    assert!(std::fs::read(to).unwrap() == bytes);
    // Moved away, so there is nothing to hand out.
    assert_eq!(a.c().offered(&hash), Some(true));
    std::fs::rename(&src, d.join("elsewhere.mkv")).unwrap();
    assert_eq!(a.c().offered(&hash), Some(false));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn pictures_arrive_in_order_and_say_when_they_were_seen() {
    let d = place("pics");
    let (mut a, mut b) = (Pal::new(&d, "Ann"), Pal::new(&d, "Ben"));
    let (ka, kb) = (a.c().me(), b.c().me());
    friends(&mut a, &mut b);
    let (tx, rx) = std::sync::mpsc::channel();
    let eyes = b.c().eyes();
    b.c().on_pictures(move |who, p| { let _ = tx.send((p.n, p.key, p.first, p.data.len())); if p.n < 40 { eyes.seen(&who, p.kind, p.n) } });
    a.c().line(&[kb]);
    b.c().line(&[ka]);
    let s = a.c().show(show::SCREEN);
    assert!(s.wants_key());
    // Being in the call is not enough. Nothing leaves, neither pictures nor their sound, until someone opens it.
    s.push(true, vec![1; 20_000]);
    for _ in 0..5 { a.c().voices().play(&vec![0.2; voice::FRAME * 2]) }
    assert!(s.lookers() == 0 && rx.recv_timeout(Duration::from_millis(300)).is_err());
    assert!(!b.c().voices().hear_shares(&mut [0.0; voice::FRAME * 2]));
    b.c().watching([ka].into());
    a.c().viewers([kb].into());
    assert_eq!(s.lookers(), 1);
    for k in 0..50u32 { s.push(k == 0, vec![k as u8; 20_000]); std::thread::sleep(Duration::from_millis(5)); }
    let got: Vec<_> = (0..50).map(|_| rx.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
    assert_eq!(got.iter().map(|g| g.0).collect::<Vec<_>>(), (2..=51).collect::<Vec<_>>());
    assert!(got[0].1 && got[0].2 && got[1..].iter().all(|g| !g.1 && !g.2 && g.3 == 20_000));
    std::thread::sleep(Duration::from_millis(300));
    assert!(s.behind() > Duration::from_millis(250), "eleven were never seen");
    b.c().eyes().afresh(&ka, show::SCREEN);
    a.wait("a wish for a whole picture", |_, _| s.wants_key());
    // Sound of the share, in both ears.
    let (va, vb) = (a.c().voices(), b.c().voices());
    let mut side = (0.0f32, 0.0f32);
    for k in 0..60 {
        let pcm: Vec<f32> = (0..voice::FRAME).flat_map(|j| [((k * voice::FRAME + j) as f32 * 0.05).sin() * 0.3, 0.0]).collect();
        va.play(&pcm);
        std::thread::sleep(Duration::from_millis(20));
        let mut out = [0.0; voice::FRAME * 2];
        if vb.hear_shares(&mut out) { for x in out.chunks(2) { side.0 += x[0].abs(); side.1 += x[1].abs() } }
    }
    assert!(side.0 > 1000.0 && side.1 < side.0 * 0.1, "left {} right {}", side.0, side.1);
    a.c().extra(&kb, vec![1, 2, 3]);
    b.wait("something extra", |_, n| n.contains(&News::Extra(ka, vec![1, 2, 3])));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_server_of_three_where_two_are_strangers() {
    use space::{Role, Room, may};
    let d = place("den");
    let (mut a, mut b, mut c) = (Pal::new(&d, "Ann"), Pal::new(&d, "Ben"), Pal::new(&d, "Cal"));
    let (ka, kb, kc) = (a.c().me(), b.c().me(), c.c().me());
    friends(&mut a, &mut b);
    friends(&mut a, &mut c);
    let p = |x: &str| Some(postcard::to_stdvec(x).unwrap());
    let (den, _) = a.c().found("Den").unwrap();
    let room = Room { name: "hall".into(), icon: "#".into(), kind: 0, topic: String::new(), access: vec![], writers: vec![], away: false, group: 1, pos: 0 };
    let mut perms = vec![1u8; 19];
    perms[may::SEND] = 2;
    a.c().write_in(&den, &What::Put(vec![("info/name".into(), p("Den")), ("chan/9".into(), Some(postcard::to_stdvec(&room).unwrap())), ("role/0".into(), Some(postcard::to_stdvec(&Role { name: "Everyone".into(), color: [0; 4], perms, separate: false, self_assign: false, pos: 9 }).unwrap()))])).unwrap();
    let say = |s: &str| What::At { room: 9, what: Box::new(super::tests::say(s)) };
    a.c().write_in(&den, &say("welcome")).unwrap();
    for (x, k) in [(&mut b, kb), (&mut c, kc)] {
        a.c().invite(&den, &k).unwrap();
        x.wait("an invitation", |c, n| n.contains(&News::Invited(ka, den)) && c.stays().iter().any(|s| s.conv == den && s.name == "Den" && s.state == Step::Asked));
        assert!(x.c().entries(&den).is_empty(), "nothing is fetched before saying yes");
        x.c().answer(&den, true);
        x.wait("everything", |c, _| c.space(&den, |s| s.things.contains_key("chan/9") && s.members.contains_key(&k)).unwrap_or(false));
        x.c().write_in(&den, &What::Put(vec![(format!("who/{}", space::hex(&k)), Some(vec![1]))])).unwrap();
    }
    // Ben and Cal were never introduced, and still find each other.
    b.wait("Cal", |c, _| c.online(&kc));
    assert!(b.c().store.friends().iter().all(|f| f.key != kc), "being in one server does not make anyone a friend");
    a.wait("both in", |c, _| c.space(&den, |s| s.here().len() == 2).unwrap());
    // With Ann gone it goes on without her, and she catches up.
    a.down();
    b.c().write_in(&den, &say("is she gone?")).unwrap();
    c.wait("Ben's words", |c, _| c.entries(&den).iter().any(|e| e.head.by == kb && e.is_talk()));
    c.c().write_in(&den, &say("quick, a party")).unwrap();
    b.wait("Cal's words", |c, _| c.entries(&den).iter().any(|e| e.head.by == kc && e.is_talk()));
    // Then Ben leaves the computer too. Ann gets his words from Cal.
    b.down();
    a.up();
    a.wait("all of it", |c, _| c.entries(&den).iter().filter(|e| e.is_talk()).count() == 3);
    let words = |c: &Core| read(&space::rooms(&c.space_copy(&den).unwrap(), &c.entries(&den))[&9]).into_iter().map(|m| m.text).collect::<Vec<_>>();
    assert_eq!(words(a.c()), ["welcome", "is she gone?", "quick, a party"]);
    assert_eq!(words(a.c()), words(c.c()));
    // Cal is shown the door, and what Cal writes afterwards goes nowhere.
    a.c().write_in(&den, &What::Expel { who: kc }).unwrap();
    c.wait("being out", |c, _| c.stays().iter().any(|s| s.conv == den && s.state == Step::Gone));
    // Three in a call hear and see each other.
    b.up();
    a.wait("Ben again", |c, _| c.online(&kb));
    let (tx, rx) = std::sync::mpsc::channel();
    for (x, n) in [(&b, 1), (&c, 2)] { let (tx, eyes) = (tx.clone(), x.c().eyes()); x.c().on_pictures(move |who, p| { let _ = tx.send((n, who)); eyes.seen(&who, p.kind, p.n) }); x.c().line(&[ka]); }
    a.c().line(&[kb, kc]);
    a.c().viewers([kb, kc].into());
    for x in [&b, &c] { x.c().watching([ka].into()) }
    let s = a.c().show(show::SCREEN);
    for _ in 0..40 { let k = s.wants_key(); s.push(k, vec![1; 3000]); std::thread::sleep(Duration::from_millis(20)); }
    std::thread::sleep(Duration::from_millis(300));
    let got: Vec<_> = rx.try_iter().collect();
    assert!((1..=2).all(|n| got.iter().filter(|g| **g == (n, ka)).count() > 25), "{got:?}");
    assert!(s.behind() < Duration::from_millis(300));
    a.c().line(&[kb]);
    let _ = std::fs::remove_dir_all(d);
}

/// The number of a private chat can be worked out by anyone who knows both codes. Inviting someone to it "as a server"
/// must not hand it over, whether it has been used yet or not, and whatever they answer.
#[test]
fn a_private_chat_cannot_pass_for_a_server() {
    let d = place("pry");
    let (mut a, mut b, mut m) = (Pal::new(&d, "Ann"), Pal::new(&d, "Ben"), Pal::new(&d, "Mal"));
    let (ka, kb, km) = (a.c().me(), b.c().me(), m.c().me());
    friends(&mut a, &mut b);
    friends(&mut a, &mut m);
    a.c().write(&kb, &say("a secret")).unwrap();
    b.wait("the secret", |c, _| c.messages(&ka).len() == 1);
    let later = SecretKey::generate();
    let kl = *later.public().as_bytes();
    // One with Ben, and one with somebody Ann does not know yet.
    for (c, k) in [(talk(ka, kb), kb), (talk(ka, kl), kl)] {
        let junk = Entry::new(&SecretKey::generate(), c, 1, 5, 5, &say("junk"));
        for _ in 0..2 {
            m.c().net.pry(ka, c, vec![junk.clone()]);
            std::thread::sleep(Duration::from_millis(400));
            a.c().answer(&c, true);
            std::thread::sleep(Duration::from_millis(400));
        }
        // A friend made afterwards, with the yes still standing.
        if k == kl { a.c().store.put_friend(&Friend { key: kl, bond: Bond::Friends, name: "Lou".into(), profile: vec![], place: vec![] }).unwrap(); }
        a.c().write(&k, &say("another secret")).unwrap();
        m.c().net.pry(ka, c, vec![junk]);
        std::thread::sleep(Duration::from_millis(600));
        assert!(!net::TAP.lock().unwrap().contains(&(km, c)), "nothing of it reaches Mal");
        assert!(a.c().entries(&c).iter().all(|e| e.head.by == ka || e.head.by == k), "and Mal gets nothing in");
        assert!(a.c().messages(&k).iter().all(|e| e.head.by == ka || e.head.by == k));
    }
    assert!(!a.c().stays().iter().any(|s| s.conv == talk(ka, kb)), "Ann is not even asked");
    assert_eq!(a.c().messages(&km).len(), 0);
    b.wait("both", |c, _| c.messages(&ka).len() == 2);
    let _ = std::fs::remove_dir_all(d);
}
