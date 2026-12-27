//! Runs with every build: the real window code on real data, without a window. Each of these was once broken or slow.
//! Lines that start with "proof" say how fast and how large things are, for comparing versions.
use crate::app::*;
use crate::data::{Att, ChanKind, Channel, Group, Msg, hex, starter};
use crate::live::{TYPING, To};
use crate::pages::MOST;
use eframe::egui::{self, *};
use eframe::egui::Event;
use porchlight_core::{Bond, Core, Entry, FileKind, Friend, Key, Opts, Part, SecretKey, What, now, talk};
use std::path::PathBuf;
use std::time::{Duration, Instant};

struct Rig { a: App, ctx: Context, t: f64, dir: PathBuf, friend: Key, #[allow(dead_code)] key: SecretKey, /// How long until the window would draw again by itself.
    rest: Duration, tex: std::collections::HashMap<TextureId, usize> }

fn dir(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("porchlight-check-{n}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); d }
fn opts(d: &std::path::Path) -> Opts { Opts { folder: Some(d.join("book")) } }
fn say(s: String, parts: Vec<Part>) -> What { What::Say { text: s, reply: None, quotes: vec![], parts } }

impl Rig {
    /// Someone with one friend, who has written all of this.
    fn new(n: &str, said: impl Iterator<Item = What>) -> Self {
        let (d, key) = (dir(n), SecretKey::generate());
        let friend = *key.public().as_bytes();
        std::fs::create_dir_all(d.join("book")).unwrap();
        {
            let c = Core::open(&d, None, opts(&d), |_| {}).unwrap();
            let conv = talk(c.me(), friend);
            c.store.put_friend(&Friend { key: friend, bond: Bond::Friends, name: "Friend".into(), profile: vec![], place: vec![] }).unwrap();
            let at = now() - 86_400_000 * 40;
            let list: Vec<Entry> = said.enumerate().map(|(i, w)| Entry::new(&key, conv, i as u64 + 1, at + i as i64 * 1000, at + i as i64 * 1000, &w)).collect();
            for l in list.chunks(2000) { c.store.take(&conv, &[c.me(), friend], l.to_vec()).unwrap(); }
        }
        Self::open(d, key)
    }
    fn open(dir: PathBuf, key: SecretKey) -> Self {
        // The one before may need a moment to let go of its folder.
        for _ in 0..200 { if !porchlight_core::busy(&dir) { break } std::thread::sleep(Duration::from_millis(50)) }
        let ctx = Context::default();
        let mut a = App::bare(&ctx);
        a.shots = None;
        a.move_into(&ctx, "Me", None, dir.clone(), opts(&dir)).unwrap();
        a.prefs.sounds = false;
        let mut r = Self { a, ctx, t: 1.0, dir, friend: *key.public().as_bytes(), key, rest: Duration::ZERO, tex: Default::default() };
        r.a.go(View::Dm(0));
        r.settle();
        r
    }
    fn frame(&mut self, events: Vec<Event>) {
        self.t += 1.0 / 60.0;
        let mut i = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 860.0))), time: Some(self.t), focused: true, max_texture_side: Some(8192), events, ..Default::default() };
        if let Some(v) = i.viewports.get_mut(&ViewportId::ROOT) { v.focused = Some(true); v.inner_rect = i.screen_rect }
        let a = &mut self.a;
        let o = self.ctx.run_ui(i, |ui| a.frame(ui));
        self.rest = o.viewport_output.get(&ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay);
        // What the graphics card would hold. Mipmaps are left out.
        for (id, d) in o.textures_delta.set.iter().flat_map(|(id, l)| l.iter().map(move |d| (id, d))) { if d.pos.is_none() { self.tex.insert(*id, d.image.width() * d.image.height() * 4); } }
        for id in &o.textures_delta.free { self.tex.remove(id); }
        let _ = self.ctx.tessellate(o.shapes, o.pixels_per_point);
    }
    fn settle(&mut self) { for _ in 0..30 { self.frame(vec![]) } }
    fn wait(&mut self, what: &str, f: impl Fn(&App) -> bool) { let t = Instant::now(); while !f(&self.a) { assert!(t.elapsed().as_secs() < 30, "waited too long for {what}"); self.frame(vec![]); std::thread::sleep(Duration::from_millis(5)) } }
    /// Each step of the mouse wheel over the chat, with time for the glide that follows.
    fn wheel(&mut self, up: f32) { self.frame(vec![Event::PointerMoved(pos2(700.0, 400.0)), Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(0.0, up), modifiers: Modifiers::NONE, phase: TouchPhase::Move, source: MouseWheelSource::Unknown }]); for _ in 0..8 { self.frame(vec![]) } }
    fn msgs(&self) -> &Vec<Msg> { self.a.msgs(View::Dm(0)) }
    fn drawn(&self) -> usize { self.a.rows.values().map(|r| r.drawn).max().unwrap_or(0) }
    /// The first message in view, by the number written in it.
    fn top(&self) -> usize { let id = self.a.rows.values().find_map(|r| r.first()).unwrap(); number(self.msgs().iter().find(|m| m.id == id).unwrap()) }
}
impl Drop for Rig { fn drop(&mut self) { self.a.live = None; let _ = std::fs::remove_dir_all(&self.dir); } }
fn number(m: &Msg) -> usize { m.text.split(' ').nth(1).unwrap().parse().unwrap() }
fn many(n: usize) -> impl Iterator<Item = What> { (0..n).map(|k| say(format!("Message {k} of a chat that goes on for a long time"), vec![])) }
fn middle(mut v: Vec<Duration>) -> f64 { v.sort(); v[v.len() / 2].as_secs_f64() * 1000.0 }

/// P1, P2 and P4: neither drawing, nor memory, nor saving may grow with how much was ever said.
#[test]
fn a_long_chat_costs_no_more_than_a_short_one() {
    let mut out = vec![];
    for n in [200, 20_000] {
        let mut r = Rig::new(&format!("long{n}"), many(n));
        assert_eq!(number(r.msgs().last().unwrap()), n - 1);
        let mut v = vec![];
        for k in 0..60 { let t = Instant::now(); r.frame(vec![Event::PointerMoved(pos2(600.0 + k as f32, 400.0))]); v.push(t.elapsed()) }
        let kept = r.a.as_kept().unwrap().len();
        println!("proof: {n} messages: {:.1} ms a frame, {} loaded, {} drawn, {} KB to save", middle(v.clone()), r.msgs().len(), r.drawn(), kept / 1024);
        assert!(r.msgs().len() <= 100 && r.drawn() < 60, "{} loaded, {} drawn", r.msgs().len(), r.drawn());
        assert!(kept < 100_000, "{kept} bytes to save");
        out.push(middle(v));
    }
    assert!(out[1] < out[0] * 3.0 + 5.0, "a long chat draws in {:.1} ms, a short one in {:.1} ms", out[1], out[0]);
}

/// Loading more must not move what someone is reading, or skip anything.
#[test]
fn scrolling_far_up_and_down_keeps_its_place() {
    let mut r = Rig::new("scroll", many(3000));
    let (mut was, mut most) = (r.top(), 0);
    for _ in 0..400 {
        r.wheel(240.0);
        let t = r.top();
        assert!(t <= was && was - t < 30, "from {was} to {t}");
        assert!(r.msgs().windows(2).all(|w| number(&w[1]) == number(&w[0]) + 1));
        most = most.max(r.msgs().len());
        was = t;
        if t == 0 { break }
    }
    assert_eq!(was, 0, "never got to the beginning");
    assert!(most <= MOST, "{most} loaded at once");
    for _ in 0..400 { r.wheel(-240.0); let t = r.top(); assert!(t >= was && t - was < 30, "from {was} to {t}"); was = t; if number(r.msgs().last().unwrap()) == 2999 && r.a.win(View::Dm(0)).unwrap().low { break } }
    assert!(r.a.win(View::Dm(0)).unwrap().low, "never got back to the end");
}

/// Searching looks at everything, going there loads only that part, and the end is one step away.
#[test]
fn finding_an_old_message_goes_right_to_it() {
    let mut r = Rig::new("find", many(5000));
    let ctx = r.ctx.clone();
    let t = Instant::now();
    r.a.look_for(&ctx, "message 1234", 0);
    r.wait("the search", |a| a.search.done);
    let hits = r.a.look_for(&ctx, "message 1234", 0).0;
    println!("proof: searching 5000 messages takes {} ms, and the window goes on meanwhile", t.elapsed().as_millis());
    assert_eq!(hits.len(), 1);
    r.a.jump(&ctx, View::Dm(0), hits[0].id, None);
    r.settle();
    let t = r.top();
    assert!((1200..=1234).contains(&t), "{t} is at the top");
    r.a.to_end(View::Dm(0));
    r.settle();
    assert_eq!(number(r.msgs().last().unwrap()), 4999);
    assert!(r.a.win(View::Dm(0)).unwrap().low);
}

/// P3: with nothing going on, the window may only draw now and then, whatever people have picked for their looks.
#[test]
fn a_quiet_window_rests() {
    let mut r = Rig::new("quiet", many(50));
    for u in &mut r.a.d.users { u.look.animated = true; u.look.frame = 1; u.look.effect = 3 }
    r.a.side = Side::None;
    r.t += 5.0;
    r.settle();
    // The network waking up may ask for a picture or two in between, and pictures may still be on their way from the disk,
    // so a single one says little.
    let t = Instant::now();
    let mut rest = 0.0;
    while rest < 500.0 && t.elapsed().as_secs() < 10 { rest = middle((0..30).map(|_| { r.frame(vec![]); r.rest }).collect()); std::thread::sleep(Duration::from_millis(50)) }
    println!("proof: a quiet window draws again after {rest:.0} ms");
    assert!(rest >= 500.0, "{rest} ms");
}

/// P6: a long GIF used to take 460 MB.
#[test]
fn a_long_gif_stays_small_and_plays_to_its_end() {
    let d = dir("gif");
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("long.gif");
    {
        let mut e = image::codecs::gif::GifEncoder::new_with_speed(std::fs::File::create(&f).unwrap(), 30);
        for k in 0..400u32 { e.encode_frame(image::Frame::from_parts(image::RgbaImage::from_fn(480, 360, |x, y| image::Rgba([(x + k) as u8, y as u8, 90, 255])), 0, 0, image::Delay::from_numer_denom_ms(40, 1))).unwrap(); }
    }
    let p = crate::media::try_open("long.gif", crate::media::Src::Path(f)).unwrap();
    println!("proof: a GIF of 400 pictures takes {} MB, with {} of them", p.weight() >> 20, p.frames.len());
    assert!(p.frames.len() >= 100 && p.weight() < 48 << 20, "{} MB", p.weight() >> 20);
    let long: u32 = p.frames.iter().map(|f| f.1).sum();
    assert!((15_900..=16_100).contains(&long), "{long} ms");
    // Any moment has a picture, and time never runs backwards.
    let mut last = 0;
    for t in 0..long as u64 { let (n, left) = crate::art::frame_at(&p.frames, t); assert!(n >= last && left > 0); last = n }
    let _ = std::fs::remove_dir_all(d);
}

/// P6: pictures are opened when they are looked at, at the size a chat needs, and let go again.
#[test]
fn pictures_out_of_sight_are_let_go() {
    let mut r = Rig::new("pics", many(1));
    let store = r.a.live.as_ref().unwrap().core.store.clone();
    let conv = talk(r.a.live.as_ref().unwrap().core.me(), r.friend);
    let list: Vec<Entry> = (0..60u8).map(|k| {
        let mut b = std::io::Cursor::new(vec![]);
        image::RgbImage::from_fn(2400, 1600, |x, y| image::Rgb([k * 4, (x / 10) as u8, (y / 7) as u8])).write_to(&mut b, image::ImageFormat::Jpeg).unwrap();
        let b = b.into_inner();
        let hash = store.keep_file(&b).unwrap();
        Entry::new(&r.key, conv, k as u64 + 2, now() + k as i64, now(), &say(format!("Message {k}"), vec![Part::File { name: format!("{k}.jpg"), len: b.len() as u64, hash, kind: FileKind::Picture }]))
    }).collect();
    store.take(&conv, &[r.friend], list).unwrap();
    r.a.lay_out(&To(r.friend, 0));
    r.a.to_end(View::Dm(0));
    let mut most = (0, 0);
    let mut seen = std::collections::HashSet::new();
    for _ in 0..500 {
        // What was opened in the last two seconds always stays. A fast computer would be through all of them by then.
        std::thread::sleep(Duration::from_millis(100));
        r.wheel(200.0);
        r.wait("pictures", |a| !a.live.as_ref().unwrap().shelf.opening());
        r.frame(vec![]);
        let s = &r.a.live.as_ref().unwrap().shelf;
        for (h, a) in &s.open { if matches!(a, Att::Photo(_)) { seen.insert(*h); } }
        most = (most.0.max(s.open.values().map(|a| if let Att::Photo(p) = a { p.weight() } else { 0 }).sum::<usize>()), most.1.max(r.tex.values().sum::<usize>()));
        if seen.len() == 60 { break }
    }
    println!("proof: scrolling past 60 photos takes at most {} MB of memory and {} MB on the graphics card", most.0 >> 20, most.1 >> 20);
    assert_eq!(seen.len(), 60, "not every picture was opened");
    assert!(most.0 < 160 << 20 && most.1 < 160 << 20, "{} and {} MB", most.0 >> 20, most.1 >> 20);
}

/// A picture that is gone from this computer says so, keeps its message, and does not ask again and again.
#[test]
fn a_picture_that_is_elsewhere_leaves_its_place() {
    let part = |k: FileKind| Part::File { name: "x.png".into(), len: 5000, hash: [7; 32], kind: k };
    let mut r = Rig::new("away", [say("Message 0".into(), vec![part(FileKind::Picture)]), say("Message 1".into(), vec![part(FileKind::Voice(3.0, vec![90; 42]))])].into_iter());
    r.settle();
    assert!(matches!(r.a.live.as_ref().unwrap().shelf.hunt.get(&[7; 32]), Some(crate::pages::Hunt::Off(_))));
    assert_eq!(r.msgs().iter().map(|m| m.att.len()).sum::<usize>(), 2);
}

/// Clearing a chat holds after a restart, and new messages show up as always.
#[test]
fn a_cleared_chat_is_empty_after_a_restart() {
    let mut r = Rig::new("clear", many(300));
    let ctx = r.ctx.clone();
    r.a.clear_chat(&ctx, 0, false);
    r.settle();
    assert!(r.msgs().is_empty());
    let (d, key) = (r.dir.clone(), r.key.clone());
    r.a.live = None;
    r.dir = PathBuf::from("/nowhere/at/all");
    drop(r);
    let mut r = Rig::open(d, key);
    assert!(r.msgs().is_empty());
    let ctx = r.ctx.clone();
    r.a.post_live(&ctx, To(r.friend, 0), "Message 5".into(), vec![], None, vec![]);
    assert_eq!(r.msgs().len(), 1);
}

/// Links: only web pages, always with the address a browser would really go to.
#[test]
fn links_show_where_they_really_go() {
    use crate::kit::link_of;
    let to = |s: &str| link_of(s);
    assert_eq!(to("https://example.com/a?b=c#d").as_deref(), Some("https://example.com/a?b=c#d"));
    assert_eq!(to("HTTPS://Example.COM").as_deref(), Some("https://example.com/"));
    assert_eq!(to("www.example.com").as_deref(), Some("https://www.example.com/"));
    // Dressed up as someone else.
    assert_eq!(url::Url::parse(&to("https://google.com@evil.example/x").unwrap()).unwrap().host_str(), Some("evil.example"));
    assert_eq!(url::Url::parse(&to("https://google.com\\@evil.example").unwrap()).unwrap().host_str(), Some("google.com"));
    assert!(to("https://\u{0430}pple.com").unwrap().contains("xn--"));
    assert!(!to("https://example.com/\u{202E}gpj.exe").unwrap().contains('\u{202E}'));
    // Not web pages, or not addresses at all. None of them may do anything, or end the app.
    for s in ["javascript:alert(1)", "file:///C:/Windows/system32/calc.exe", "ms-settings:", "\\\\server\\share", "http", "https", "http:", "https://", "httpster", "http:/x", "www.", "https://nodots", "ü", "你好", "", "h\u{202E}ttps://x.y"] { assert_eq!(to(s), None, "{s}"); }
}

/// The question comes for every single click, and one no ends it.
#[test]
fn a_link_never_opens_by_itself() {
    let mut r = Rig::new("link", std::iter::once(say("https://example.com/some/page".into(), vec![])));
    for _ in 0..2 {
        // Look for the link with the pointer and click it.
        let mut hit = false;
        'find: for y in (120..800).step_by(6) { for x in [420.0, 440.0] {
            let p = pos2(x, y as f32);
            for down in [true, false] { r.frame(vec![Event::PointerMoved(p), Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE }]); }
            r.frame(vec![]);
            if r.a.leaving.is_some() { hit = true; break 'find }
            r.frame(vec![Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
            r.a.modal = Modal_::None; r.a.profile = None;
        } }
        assert!(hit, "clicking the link did nothing");
        assert_eq!(r.a.leaving.as_deref(), Some("https://example.com/some/page"));
        r.a.leaving = None;
        r.t += 2.0;
        r.settle();
    }
}

/// Start a server and open a room of it.
fn server(r: &mut Rig) -> View {
    let mut c = starter("The Shed", crate::icons::DOOR_OPEN, hex(0x34608A), 1, &[], &mut r.a.d.next);
    if c.groups.is_empty() { c.groups.push(Group { id: 71, name: "Talk".into(), open: true, chans: vec![] }) }
    if !c.groups[0].chans.iter().any(|x| x.kind == ChanKind::Text) { c.groups[0].chans.insert(0, Channel { id: 72, name: "hall".into(), icon: crate::icons::HASH, kind: ChanKind::Text, topic: String::new(), unread: 0, mentions: 0, access: vec![], writers: vec![], away: false, muted: false, msgs: vec![], voice: vec![] }) }
    let ch = c.groups[0].chans.iter().find(|x| x.kind == ChanKind::Text).unwrap().id;
    r.a.d.comms.push(c);
    r.wait("the server to be shared", |a| a.d.comms.last().unwrap().space.is_some());
    let v = View::Chan(r.a.d.comms.len() - 1, ch);
    r.a.go(v);
    r.settle();
    v
}

/// Somebody who stops to think is still typing, for a while. Their message ends it at once.
#[test]
fn typing_lasts_through_a_pause() {
    let mut r = Rig::new("typing", many(1));
    let room = server(&mut r);
    let ctx = r.ctx.clone();
    for v in [View::Dm(0), room] {
        let to = r.a.to(v).unwrap();
        let sees = |r: &Rig, at: f64| r.a.under_box(v, at).is_some_and(|u| u == (true, "Friend is typing".into()));
        let now = r.t;
        assert!(!sees(&r, now));
        r.a.live.as_mut().unwrap().typing.insert((to, r.friend), now);
        assert!(sees(&r, now) && sees(&r, now + TYPING - 0.1) && !sees(&r, now + TYPING + 0.1));
        let e = Entry::new(&r.key, talk(r.a.live.as_ref().unwrap().core.me(), r.friend), 9, 9, 9, &say("There".into(), vec![]));
        r.a.heard_from(&ctx, to, vec![e]);
        assert!(!sees(&r, now));
    }
}

/// Messages in a server are kept once, by the core, and are all there after a restart.
#[test]
fn a_server_keeps_its_messages_without_saving_them_twice() {
    let mut r = Rig::new("server", many(1));
    let v = server(&mut r);
    let to = r.a.to(v).unwrap();
    let ctx = r.ctx.clone();
    for k in 0..150 { r.a.post_live(&ctx, to, format!("Message {k} in here"), vec![], None, vec![]) }
    r.settle();
    assert_eq!(number(r.a.msgs(v).last().unwrap()), 149);
    assert!(!String::from_utf8(r.a.as_kept().unwrap()).unwrap().contains("in here"));
    r.a.save_now();
    let (d, key) = (r.dir.clone(), r.key.clone());
    r.a.live = None;
    r.dir = PathBuf::from("/nowhere/at/all");
    drop(r);
    let mut r = Rig::open(d, key);
    r.a.go(v);
    r.settle();
    assert_eq!(number(r.a.msgs(v).last().unwrap()), 149);
    assert_eq!(r.a.msgs(v).len(), 100);
    for _ in 0..60 { r.wheel(300.0) }
    assert_eq!(number(r.a.msgs(v).first().unwrap()), 0);
}

/// Sharing an event used to send nothing but text. It has to arrive as the event, for people outside of its server too,
/// who can sign up right there.
#[test]
fn an_event_in_a_message_can_be_joined() {
    let (mut a, mut b, base) = two("event");
    // A server that only Ann is in, with one event.
    let c = starter("The Den", crate::icons::DOOR_OPEN, hex(0x34608A), 1, &[], &mut a.a.d.next);
    a.a.d.comms.push(c);
    both(&mut a, &mut b, "the server", |a, _| a.d.comms[0].space.is_some());
    let from = a.a.d.comms[0].space.unwrap();
    a.a.d.comms[0].stuff.events.push(crate::data::Event { id: 4242, title: "Game night".into(), day: 6, time: "7:00 PM".into(), slots: vec![crate::data::slot("Going", crate::icons::HAND_WAVING, 4), crate::data::slot("Snacks", crate::icons::COFFEE, 1)], signed: vec![(ME, 0)], note: "Bring a chair".into(), banner: 2, reserve: false, multi: false, guests: vec![], more: vec![] });
    both(&mut a, &mut b, "the event to be kept", |a, _| a.live.as_ref().unwrap().core.space(&from, |s| s.things.contains_key("event/4242")).unwrap());
    let da = a.a.dm_for(a.a.d.friends[0]);
    a.a.post(View::Dm(da), String::new(), vec![Att::Event(crate::data::EventAt(a.a.d.comms[0].key, 4242))], None);
    fn plan(a: &App) -> Option<&crate::plans::Plan> { a.d.dms.first()?.msgs.last()?.att.iter().find_map(|x| if let Att::Plan(p) = x { Some(&**p) } else { None }) }
    let ev = |a: &App| plan(a).and_then(|p| p.ev.clone());
    both(&mut a, &mut b, "the card", |_, b| plan(b).is_some());
    let e = ev(&b.a).unwrap();
    assert_eq!((e.title.as_str(), e.note.as_str(), e.filled(), e.slots.len()), ("Game night", "Bring a chair", (1, 5), 2));
    assert!(b.a.d.comms.is_empty() && e.signed.is_empty(), "who is in the server stays in there");
    // Ben takes a place on the card, and Ann's server knows.
    let msg = b.a.d.dms[0].msgs.last().unwrap().id;
    let ctx = b.ctx.clone();
    b.a.go(View::Dm(0));
    b.settle();
    b.a.plan_sign(&ctx, View::Dm(0), msg, 1, true);
    assert_eq!(ev(&b.a).unwrap().filled(), (2, 5));
    let ben = a.a.d.friends[0];
    both(&mut a, &mut b, "the sign-up", |a, _| a.event_in(&from, 4242).is_some_and(|e| e.signed.contains(&(ben, 1)) && e.filled() == (2, 5)));
    both(&mut a, &mut b, "it to be kept in the server", |a, _| a.live.as_ref().unwrap().core.space(&from, |s| s.things.keys().any(|k| k.starts_with("guest/4242/"))).unwrap());
    // What changes in the server shows on the card, and nobody is counted twice.
    a.a.d.comms[0].stuff.events[0].title = "Film night".into();
    both(&mut a, &mut b, "the new name", |_, b| ev(b).is_some_and(|e| e.title == "Film night"));
    assert_eq!(ev(&b.a).unwrap().filled(), (2, 5));
    // Once it is quiet, nothing more is said about it.
    let count = |r: &Rig| r.a.live.as_ref().unwrap().core.store.all(&talk(r.a.live.as_ref().unwrap().core.me(), r.a.key_of(r.a.d.friends[0]).unwrap())).len();
    let n = count(&a);
    for _ in 0..200 { a.frame(vec![]); b.frame(vec![]); a.t += 0.05; b.t += 0.05 }
    assert_eq!(count(&a), n);
    b.a.plan_sign(&ctx, View::Dm(0), msg, 1, false);
    both(&mut a, &mut b, "Ben to be out again", |a, _| a.event_in(&from, 4242).is_some_and(|e| e.filled() == (1, 5)));
    a.a.d.comms[0].stuff.events.clear();
    both(&mut a, &mut b, "it to be gone", |_, b| plan(b).is_some_and(|p| p.ev.is_none()));
    println!("proof: an event sent to a friend outside of the server can be joined, follows changes, and lets go again");
    drop((a, b));
    let _ = std::fs::remove_dir_all(base);
}

/// Muting works before there is a call, is still there after a restart, and the next call starts with it.
#[test]
fn a_call_starts_as_muted_as_i_was() {
    let ctx = Context::default();
    let mut a = App::bare(&ctx);
    let room = |a: &App, k: usize| View::Chan(0, a.d.comms[0].groups[2].chans[k].id);
    let now = |a: &App| { let c = a.call.as_ref().unwrap(); (c.muted, c.deaf) };
    a.toggle_mute();
    assert!(a.call.is_none() && a.prefs.muted);
    let v = room(&a, 0);
    a.join(&ctx, v);
    assert_eq!(now(&a), (true, false));
    // What changes during a call counts for the next one as well.
    a.toggle_mute();
    a.leave_call();
    a.join(&ctx, v);
    assert_eq!(now(&a), (false, false));
    a.leave_call();
    // Deafening mutes too, and hearing again brings back what was before, also with a call in between.
    for before in [false, true] {
        assert_eq!(a.prefs.muted, before);
        a.toggle_deaf();
        assert_eq!(a.hushed(), (true, true, before));
        a.join(&ctx, v);
        assert_eq!(now(&a), (true, true));
        a.toggle_deaf();
        assert_eq!(now(&a), (before, false));
        a.leave_call();
        if !before { a.toggle_mute() }
    }
    // Speaking means hearing too.
    a.toggle_deaf();
    a.toggle_mute();
    assert_eq!(a.hushed().0 || a.hushed().1, false);
}

/// A role that may only listen mutes me, but that isn't what I chose.
#[test]
fn being_held_silent_is_not_remembered() {
    let ctx = Context::default();
    let mut a = App::bare(&ctx);
    let v = View::Chan(0, a.d.comms[0].groups[2].chans[0].id);
    a.d.comms[0].owner = 1;
    let speak = crate::data::perm("Speak");
    for r in &mut a.d.comms[0].roles { if r.perms.len() <= speak { r.perms.resize(speak + 1, 1) } r.perms[speak] = 0 }
    assert!(!a.can(0, "Speak"));
    a.join(&ctx, v);
    a.voice_rules(&ctx);
    assert!(a.call.as_ref().unwrap().muted);
    a.toggle_deaf();
    a.toggle_deaf();
    a.leave_call();
    assert_eq!(a.hushed(), (false, false, false));
}

/// Settings from before there was something to remember, and a restart.
#[test]
fn older_settings_still_open_and_muting_survives() {
    let old: crate::app::Prefs = serde_json::from_str(r#"{"theme":3,"mic":"Desk"}"#).unwrap();
    assert_eq!((old.theme, old.mic.as_str(), old.muted, old.deaf), (3, "Desk", false, false));
    let mut r = Rig::new("hush", many(1));
    r.a.toggle_deaf();
    r.a.save_now();
    let (d, key) = (r.dir.clone(), r.key.clone());
    r.a.live = None;
    r.dir = PathBuf::from("/nowhere/at/all");
    drop(r);
    let r = Rig::open(d, key);
    assert_eq!(r.a.hushed(), (true, true, false));
}

/// A chosen picture waits in its frame. Escape forgets it, the arrow keys move it, and Enter cuts it out of the file.
#[test]
fn a_picture_can_be_moved_in_its_frame() {
    use crate::views::crop::{Cut, For};
    let mut r = Rig::new("crop", many(1));
    let f = r.dir.join("wide.png");
    image::RgbImage::from_fn(1200, 400, |x, _| image::Rgb(if x < 600 { [255, 0, 0] } else { [0, 0, 255] })).save(&f).unwrap();
    let press = |key| vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }];
    let open = |r: &mut Rig, key| { r.a.chosen(&r.ctx.clone(), For::Face, crate::media::look_over(f.clone(), true)); r.settle(); r.frame(press(key)); };
    open(&mut r, egui::Key::Escape);
    r.settle();
    assert!(r.a.modal == Modal_::None && r.a.crop.is_none() && r.a.d.users[ME].pic.is_none());
    open(&mut r, egui::Key::ArrowLeft);
    assert!(r.a.crop.as_ref().unwrap().cut.at.x > Cut::START.at.x);
    // The wheel zooms where the pointer is.
    r.frame(vec![Event::PointerMoved(pos2(680.0, 400.0))]);
    r.wheel(300.0);
    assert!(r.a.crop.as_ref().unwrap().cut.zoom > 1.5);
    r.a.crop.as_mut().unwrap().cut = Cut { zoom: 1.0, at: vec2(0.0, 0.5) };
    r.frame(press(egui::Key::Enter));
    assert!(r.a.modal == Modal_::None && r.a.crop.is_none());
    r.wait("the picture", |a| a.d.users[ME].pic.is_some());
    // Something that isn't a picture gets no frame.
    r.a.chosen(&r.ctx.clone(), For::Face, crate::media::look_over(r.dir.join("porchlight.db"), true));
    assert!(r.a.modal == Modal_::None && r.a.toast.as_ref().is_some_and(|t| t.0.contains("isn't a picture")));
}

/// Two people who are friends, each with an app of their own, as if on two computers.
fn two(n: &str) -> (Rig, Rig, PathBuf) {
    let base = dir(n);
    std::fs::create_dir_all(base.join("book")).unwrap();
    let rig = |n: &str| {
        let ctx = Context::default();
        let mut a = App::bare(&ctx);
        a.shots = None;
        a.move_into(&ctx, n, None, base.join(n), opts(&base)).unwrap();
        a.prefs.sounds = false;
        Rig { a, ctx, t: 1.0, dir: base.join(n), friend: [0; 32], key: SecretKey::generate(), rest: Duration::ZERO, tex: Default::default() }
    };
    let (mut a, mut b) = (rig("Ann"), rig("Ben"));
    let code = |r: &Rig| r.a.live.as_ref().unwrap().core.code();
    let (ca, cb) = (code(&a), code(&b));
    a.a.live.as_ref().unwrap().core.ask(&cb).unwrap();
    b.a.live.as_ref().unwrap().core.ask(&ca).unwrap();
    both(&mut a, &mut b, "each other", |a, b| a.d.friends.len() == 1 && b.d.friends.len() == 1);
    (a, b, base)
}
fn beat(a: &mut Rig, b: &mut Rig) { a.frame(vec![]); b.frame(vec![]); a.t += 0.05; b.t += 0.05; std::thread::sleep(Duration::from_millis(5)) }
fn both(a: &mut Rig, b: &mut Rig, what: &str, f: impl Fn(&App, &App) -> bool) { let t = Instant::now(); while !f(&a.a, &b.a) { assert!(t.elapsed().as_secs() < 40, "waited too long for {what}"); beat(a, b) } }
/// Servers of Ann that Ben is in too, each with a hall and a jukebox that has two songs of its own.
fn with_jukeboxes(a: &mut Rig, b: &mut Rig, names: &[&str]) -> Vec<porchlight_core::Conv> {
    let ben = b.a.live.as_ref().unwrap().core.me();
    let mut out = vec![];
    for (n, name) in names.iter().enumerate() {
        let c = starter(name, crate::icons::DOOR_OPEN, hex(0x34608A), 1, &[("Talk", &[("hall", Sort::Text), ("jukebox", Sort::App(AppKind::Jukebox))])], &mut a.a.d.next);
        a.a.d.comms.push(c);
        both(a, b, "the server", |a, _| a.d.comms.len() == n + 1 && a.d.comms[n].space.is_some());
        let s = a.a.d.comms[n].space.unwrap();
        for k in 0..2 { a.a.d.next += 1; let id = a.a.d.next; a.a.d.comms[n].stuff.tracks.push(crate::data::Track { title: format!("{name} {k}"), by: "Someone".into(), len: 1000, votes: 1, from: ME, art: 1, mine: true, id, vid: format!("vid{n}{k}aaaaaa"), at: now() + k, fans: vec![ME] }) }
        a.a.live.as_ref().unwrap().core.invite(&s, &ben).unwrap();
        both(a, b, "the invitation", |_, b| b.modal == Modal_::Invited(s));
        let ctx = b.ctx.clone();
        b.a.modal = Modal_::None;
        b.a.answer_invite(&ctx, s, true);
        both(a, b, "the queue on both sides", |a, b| [a, b].iter().all(|x| x.comm_by(&s).is_some_and(|c| songs(x, c).len() == 2)));
        out.push(s);
    }
    out
}
/// What is in a server's queue.
fn songs(a: &App, c: usize) -> Vec<String> { a.d.comms[c].stuff.tracks.iter().map(|t| t.title.clone()).collect() }
fn hall(a: &App, s: &porchlight_core::Conv, juke: bool) -> View { let c = a.comm_by(s).unwrap(); View::Chan(c, a.d.comms[c].groups[0].chans[juke as usize].id) }

/// Open a jukebox and press Listen.
fn listen(r: &mut Rig, s: &porchlight_core::Conv) { let (v, ctx) = (hall(&r.a, s, true), r.ctx.clone()); r.a.go(v); r.a.tune(&ctx, Some(*s)) }
fn at(x: &App) -> Vec<porchlight_core::Conv> { x.d.comms.iter().filter_map(|c| c.space).filter(|s| x.listeners(s).contains(&ME)).collect() }
/// Where someone sees the other one listening.
fn other(x: &App) -> Vec<porchlight_core::Conv> { x.d.comms.iter().filter_map(|c| c.space).filter(|s| x.listeners(s).iter().any(|u| *u != ME)).collect() }

/// The music used to stop as soon as its page was out of sight, and with the window minimized the queue stood still.
#[test]
fn the_jukebox_goes_on_while_i_look_elsewhere() {
    let (mut a, mut b, base) = two("juke-on");
    let s = with_jukeboxes(&mut a, &mut b, &["Attic", "Barn"]);
    listen(&mut a, &s[0]);
    both(&mut a, &mut b, "the music", |a, b| a.juke.on == Some(s[0]) && other(b) == [s[0]] && a.juke_plays(0).is_some());
    assert!(a.a.juke_away().is_none(), "its page is open");
    let dm = View::Dm(a.a.dm_for(a.a.d.friends[0]));
    let places = [hall(&a.a, &s[0], false), View::Friends, hall(&a.a, &s[1], false), dm, View::Store(None)];
    for v in places {
        a.a.go(v);
        for _ in 0..20 { beat(&mut a, &mut b) }
        assert!(at(&a.a) == [s[0]] && other(&b.a) == [s[0]] && a.a.d.comms[0].stuff.now.held.is_none(), "stopped at {v:?}");
        assert_eq!(a.a.juke_away().map(|x| (x.0, x.2)), Some((hall(&a.a, &s[0], true), "Attic".into())));
        assert!(in_sight(&a.a), "{:?} at {v:?}", a.a.juke.seat);
    }
    a.a.page = Page::Settings;
    for _ in 0..20 { beat(&mut a, &mut b) }
    assert!(in_sight(&a.a));
    assert!(at(&a.a) == [s[0]] && other(&b.a) == [s[0]]);
    a.a.page = Page::App;
    // The next song begins although nobody looks at the queue.
    fn song(x: &App, s: &porchlight_core::Conv) -> u64 { let c = x.comm_by(s).unwrap(); x.d.comms[c].stuff.now.song }
    fn wind(x: &mut App) { x.d.comms[0].stuff.now.since -= 1_000_000 }
    let was = song(&a.a, &s[0]);
    wind(&mut a.a);
    both(&mut a, &mut b, "the next song", |a, b| song(a, &s[0]) != was && song(a, &s[0]) != 0 && song(b, &s[0]) == song(a, &s[0]));
    // The same while the window is minimized, where nothing is drawn at all. This song was the last one.
    wind(&mut a.a);
    let (t, ctx) = (Instant::now(), a.ctx.clone());
    while song(&b.a, &s[0]) != 0 {
        assert!(t.elapsed().as_secs() < 20, "a minimized window doesn't get past the end of a song");
        let _ = ctx.run_logic(&RawInput::default(), |c| a.a.unseen(c));
        b.frame(vec![]);
        b.t += 0.05;
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(at(&a.a) == [s[0]] && other(&b.a) == [s[0]]);
    a.t += t.elapsed().as_secs_f64() + 1.0;
    a.settle();
    // The small card at the bottom left ends it. With the queue empty it has no picture.
    assert!(a.a.juke.seat.is_none() && a.a.juke_away().is_some());
    let x = a.a.juke.edge - 32.0;
    for y in (a.a.juke.seat.map_or(600, |r| r.bottom() as i32)..800).step_by(8) {
        for down in [true, false] { let p = pos2(x, y as f32); a.frame(vec![Event::PointerMoved(p), Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE }]); }
        if a.a.juke.on.is_none() { break }
    }
    assert!(a.a.juke.on.is_none(), "found no way to stop it");
    both(&mut a, &mut b, "nobody to listen", |a, b| at(a).is_empty() && other(b).is_empty());
    println!("proof: the jukebox plays on through other tabs, other servers, settings and a minimized window");
    drop((a, b));
    let _ = std::fs::remove_dir_all(base);
}

/// YouTube's picture is where one can see it, and as large as they ask.
fn in_sight(a: &App) -> bool { a.juke.seat.is_some_and(|r| r.width() >= 199.9 && r.height() >= 199.9 && Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 860.0)).contains_rect(r)) }

/// The picture is a window on top of ours. It has a place on every page, steps aside for what must be seen, and leaves the
/// list of channels usable.
#[test]
fn the_jukebox_has_a_picture_everywhere() {
    let (mut a, mut b, base) = two("juke-seat");
    let s = with_jukeboxes(&mut a, &mut b, &["Attic", "Barn"]);
    listen(&mut a, &s[0]);
    both(&mut a, &mut b, "the music", |a, _| a.juke_plays(0).is_some());
    a.settle();
    let page = a.a.juke.seat.unwrap();
    assert!(in_sight(&a.a) && page.left() > a.a.juke.edge, "on its page");
    let v = hall(&a.a, &s[1], false);
    a.a.go(v);
    a.settle();
    let dock = a.a.juke.seat.unwrap();
    assert!(in_sight(&a.a) && dock.right() < a.a.juke.edge && dock.bottom() < 760.0, "above my name: {dock:?}");
    // Something that opens over it hides it, and only for as long. The music doesn't notice.
    let ctx = a.ctx.clone();
    let menu = |r: &mut Rig, at: Pos2| { r.frame(vec![]); let _ = r.ctx.clone().run_ui(RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 860.0))), ..Default::default() }, |ui| { Area::new(Id::unique("a menu")).order(Order::Foreground).fixed_pos(at).show(ui.ctx(), |ui| ui.allocate_space(vec2(100.0, 100.0))); r.a.frame(ui) }); };
    menu(&mut a, dock.center());
    menu(&mut a, dock.center());
    assert!(a.a.juke.seat.is_none() && a.a.juke.on == Some(s[0]));
    a.settle();
    assert_eq!(a.a.juke.seat, Some(dock));
    menu(&mut a, pos2(900.0, 300.0));
    menu(&mut a, pos2(900.0, 300.0));
    assert_eq!(a.a.juke.seat, Some(dock), "a menu somewhere else");
    a.settle();
    // The chat bubble moves over.
    let r = Rect::from_min_size(dock.center(), Vec2::splat(62.0));
    assert!(!Rect::from_min_size(a.a.beside_juke(r, Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 860.0))), r.size()).intersects(dock));
    // During a call as well, and where everything is drawn smaller.
    a.a.join(&ctx, hall(&b.a, &s[0], false));
    a.settle();
    assert!(a.a.call.is_some() && a.a.juke.on == Some(s[0]) && in_sight(&a.a));
    a.a.call.as_mut().unwrap().full = true;
    a.settle();
    assert!(in_sight(&a.a), "with the call over the whole window");
    a.a.leave_call();
    a.a.page = Page::Community(1);
    a.settle();
    assert!(in_sight(&a.a));
    a.a.page = Page::App;
    a.a.prefs.zoom = 0.8;
    a.settle();
    assert!(a.a.juke.seat.unwrap().width() * 0.8 >= 199.9 && a.a.juke.seat.unwrap().height() * 0.8 >= 199.9, "{:?}", a.a.juke.seat);
    a.a.prefs.zoom = 1.0;
    a.settle();
    // The smallest window there is.
    for _ in 0..30 { a.t += 1.0 / 60.0; let i = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(920.0, 600.0))), time: Some(a.t), focused: true, ..Default::default() }; let app = &mut a.a; let _ = ctx.run_ui(i, |ui| app.frame(ui)); }
    let small = a.a.juke.seat.unwrap();
    assert!(small.width() >= 199.9 && small.height() >= 199.9 && small.bottom() < 600.0 && small.top() > 46.0 + 130.0 && small.right() < 920.0, "{small:?}");
    println!("proof: the picture is in sight on every page, at 200 by 200 or more, and steps aside for menus");
    drop((a, b));
    let _ = std::fs::remove_dir_all(base);
}

/// Only Listen joins a jukebox, and joining a second leaves the first, for everyone who can see it.
#[test]
fn nobody_is_at_two_jukeboxes() {
    let (mut a, mut b, base) = two("juke-one");
    let s = with_jukeboxes(&mut a, &mut b, &["Attic", "Barn"]);
    let held = |x: &App, c: usize| x.d.comms[c].stuff.now.held.is_some();
    let go = |r: &mut Rig, s: &porchlight_core::Conv, j: bool| { let v = hall(&r.a, s, j); r.a.go(v) };
    // Looking at one is not joining it.
    go(&mut a, &s[0], true);
    for _ in 0..20 { beat(&mut a, &mut b); assert!(at(&a.a).is_empty() && other(&b.a).is_empty()) }
    listen(&mut a, &s[0]);
    both(&mut a, &mut b, "Ann at the first", |a, b| at(a) == [s[0]] && other(b) == [s[0]] && b.juke_plays(0).is_some());
    go(&mut a, &s[0], false);
    beat(&mut a, &mut b);
    // Nor does looking at a second one take her away from the first.
    go(&mut a, &s[1], true);
    for _ in 0..20 { beat(&mut a, &mut b); assert!(at(&a.a) == [s[0]] && other(&b.a) == [s[0]] && !held(&a.a, 0)) }
    listen(&mut a, &s[1]);
    // Neither of them may ever see her at both, not even for a moment.
    let t = Instant::now();
    while other(&b.a) != [s[1]] || !held(&b.a, 0) { assert!(t.elapsed().as_secs() < 40); beat(&mut a, &mut b); assert!(at(&a.a).len() < 2 && other(&b.a).len() < 2) }
    assert!(at(&a.a) == [s[1]] && a.a.tuned_in(1) && !a.a.tuned_in(0));
    // The last one to leave the first held its song. The note is only where somebody listens.
    assert!(held(&a.a, 0) && b.a.juke_plays(0).is_none());
    both(&mut a, &mut b, "the song at the second", |a, b| !held(a, 1) && b.juke_plays(1).is_some());
    // Ben goes to the first. Music plays in both now, and each of them is at one.
    listen(&mut b, &s[0]);
    both(&mut a, &mut b, "each at their own", |a, b| at(a) == [s[1]] && other(a) == [s[0]] && at(b) == [s[0]] && other(b) == [s[1]] && a.juke_plays(0).is_some());
    assert!(a.a.tuned_in(1) && !a.a.tuned_in(0) && !held(&a.a, 0));
    // Another jukebox in a window of its own is only looked at.
    let v = hall(&a.a, &s[0], true);
    a.a.popped.push((99, v));
    for _ in 0..20 { beat(&mut a, &mut b); assert_eq!(at(&a.a), [s[1]]) }
    a.a.popped.clear();
    // Leaving lasts until she presses Listen again, also when its page is opened anew.
    let ctx = a.ctx.clone();
    a.a.tune(&ctx, None);
    for _ in 0..20 { beat(&mut a, &mut b) }
    assert!(at(&a.a).is_empty() && other(&b.a).is_empty());
    go(&mut a, &s[1], false);
    beat(&mut a, &mut b);
    go(&mut a, &s[1], true);
    for _ in 0..20 { beat(&mut a, &mut b); assert!(at(&a.a).is_empty()) }
    listen(&mut a, &s[1]);
    both(&mut a, &mut b, "her to be back", |a, b| at(a) == [s[1]] && other(b) == [s[1]]);
    // A word that got lost is said again, and a word from outside of a server counts for nothing.
    let ann = a.a.live.as_ref().unwrap().core.me();
    b.a.juke.tuned.insert(ann, s[0]);
    both(&mut a, &mut b, "the truth", |_, b| other(b) == [s[1]]);
    b.a.juke.tuned.insert([7; 32], s[1]);
    assert_eq!(b.a.listeners(&s[1]).len(), 1);
    println!("proof: whoever comes to one jukebox leaves the other, on both computers");
    drop((a, b));
    let _ = std::fs::remove_dir_all(base);
}

/// The open server's queue is swapped in by the server's place in the list, and that changes when one before it goes.
#[test]
fn a_server_that_goes_mixes_up_no_queues() {
    let (mut a, mut b, base) = two("juke-move");
    let names = ["Attic", "Barn", "Cellar"];
    let s = with_jukeboxes(&mut a, &mut b, &names);
    let own = |x: &App| x.d.comms.iter().enumerate().all(|(c, m)| { let l = songs(x, c); l.len() == 2 && l.iter().all(|t| t.starts_with(&m.name)) });
    listen(&mut a, &s[1]);
    both(&mut a, &mut b, "the music", |a, b| at(a) == [s[1]] && other(b) == [s[1]]);
    let v = hall(&a.a, &s[2], false);
    a.a.go(v);
    for _ in 0..10 { beat(&mut a, &mut b) }
    // One goes, and those behind it move up.
    let gone = a.a.comm_by(&s[0]).unwrap();
    a.a.leave_space(gone);
    for _ in 0..30 { beat(&mut a, &mut b); assert!(at(&a.a) == [s[1]] && own(&a.a) && own(&b.a)) }
    assert!(a.a.d.comms.len() == 2 && other(&b.a) == [s[1]] && a.a.juke_away().unwrap().2 == "Barn");
    // Nobody can listen to a jukebox that isn't there any more.
    let c = a.a.comm_by(&s[1]).unwrap();
    a.a.d.comms[c].groups[0].chans.pop();
    both(&mut a, &mut b, "the end of it", |a, b| a.juke.on.is_none() && at(a).is_empty() && other(b).is_empty());
    listen(&mut a, &s[2]);
    both(&mut a, &mut b, "the other one", |a, _| at(a) == [s[2]]);
    let c = a.a.comm_by(&s[2]).unwrap();
    a.a.leave_space(c);
    both(&mut a, &mut b, "leaving the server", |a, b| a.juke.on.is_none() && other(b).is_empty());
    println!("proof: servers that go leave every queue where it belongs");
    drop((a, b));
    let _ = std::fs::remove_dir_all(base);
}

// ---- Apps: nothing of them is shared between servers.
use crate::apps::many as in_words;
use crate::data::{AppKind, BoardCard, Doc, Event as Plans, EventAt, Slot, Sort, slot};
use crate::plans::Draft;

impl Rig {
    /// A server with every kind of app that works but the jukebox, and one or more things in each.
    fn apps(&mut self, name: &str) -> usize {
        let c = starter(name, crate::icons::DOOR_OPEN, hex(0x34608A), 1, &[("Talk", &[("hall", Sort::Text), ("tasks", Sort::App(AppKind::Boards)), ("plans", Sort::App(AppKind::Muster)), ("notes", Sort::App(AppKind::Pages))])], &mut self.a.d.next);
        self.a.d.comms.push(c);
        let c = self.a.d.comms.len() - 1;
        for k in 0..2 { let id = self.id(); self.a.d.comms[c].stuff.cards.push(BoardCard { id, title: format!("{name} card {k}"), tag: 0, who: vec![], due: String::new(), done: (0, 0), col: 0 }); }
        for k in 0..2 { let id = self.id(); self.a.d.comms[c].stuff.events.push(party(id, &format!("{name} event {k}"))); }
        for k in 0..2 { let id = self.id(); self.a.d.comms[c].stuff.docs.push(Doc { id, title: format!("{name} page {k}"), icon: crate::icons::NOTE, body: format!("{name} words"), by: ME, checks: vec![] }); }
        self.wait("the server to be shared", |a| a.d.comms[c].space.is_some());
        c
    }
    fn id(&mut self) -> usize { self.a.d.next += 1; self.a.d.next }
    fn room(&self, c: usize, k: usize) -> View { View::Chan(c, self.a.d.comms[c].groups[0].chans[k].id) }
    /// Click on something by its name.
    fn click(&mut self, name: &str) {
        crate::shots::watch();
        for _ in 0..12 { self.frame(vec![]) }
        let pos = crate::shots::place(name).unwrap_or_else(|| panic!("no {name} to click on")).center();
        for down in [true, false] { self.frame(vec![Event::PointerMoved(pos), Event::PointerButton { pos, button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE }]) }
        self.frame(vec![]);
    }
    fn press(&mut self, key: egui::Key, modifiers: Modifiers) { for pressed in [true, false] { self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]) } }
    fn put(&self, c: usize, list: Vec<(String, Option<Vec<u8>>)>) { self.a.live.as_ref().unwrap().core.write_in(&self.a.d.comms[c].space.unwrap(), &What::Put(list)).unwrap(); }
    fn holds(&self, c: usize, start: &str) -> usize { self.a.rules(c, |s| s.things.keys().filter(|k| k.starts_with(start)).count()).unwrap() }
    /// The same again after a restart.
    fn again(mut self) -> Self {
        self.a.save_now();
        let (d, key) = (std::mem::replace(&mut self.dir, PathBuf::from("/nowhere/at/all")), self.key.clone());
        self.a.live = None;
        drop(self);
        Self::open(d, key)
    }
}
fn party(id: usize, title: &str) -> Plans { Plans { id, title: title.into(), day: 6, time: "7:00 PM".into(), slots: vec![slot("Going", crate::icons::HAND_WAVING, 4), slot("Food", crate::icons::COFFEE, 2), slot("Tidy up", crate::icons::BROOM, 2)], signed: vec![], note: String::new(), banner: 2, reserve: false, multi: false, guests: vec![], more: vec![] } }
fn titles(a: &App, c: usize) -> Vec<&str> { a.d.comms[c].stuff.events.iter().map(|e| e.title.as_str()).collect() }
const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

/// Saving an event used to go to whichever server was drawn last, which was another one when that was in a window of its
/// own, or after Ctrl Tab.
#[test]
fn a_dialog_stays_with_its_server() {
    let mut r = Rig::new("dialog", many(1));
    let (a, b) = (r.apps("Attic"), r.apps("Barn"));
    let (pa, pb) = (r.room(a, 2), r.room(b, 2));
    r.a.open_tab(pa);
    r.a.pop_out(pb);
    r.a.go(pa);
    let at = EventAt(r.a.d.comms[a].key, r.a.d.comms[a].stuff.events[0].id);
    r.a.modal = Modal_::EditEvent(at);
    r.settle();
    r.a.ev.as_mut().unwrap().1.ev.title = "Changed".into();
    r.press(egui::Key::T, CTRL);
    r.press(egui::Key::Tab, CTRL);
    r.a.go(pb);
    r.click("Save");
    assert!(r.a.modal == Modal_::None);
    assert_eq!((titles(&r.a, a), titles(&r.a, b)), (vec!["Changed", "Attic event 1"], vec!["Barn event 0", "Barn event 1"]));
    // A card goes to the board it was asked for, too.
    r.a.modal = Modal_::NewCard(at.0, 3);
    r.settle();
    *r.a.s("nc") = "Sweep".into();
    r.click("Add card");
    assert!(r.a.d.comms[a].stuff.cards.iter().any(|x| x.title == "Sweep" && x.col == 3) && r.a.d.comms[b].stuff.cards.len() == 2);
    // What was typed for one event used to turn up in the next one.
    r.a.modal = Modal_::EditEvent(at);
    r.settle();
    r.press(egui::Key::K, CTRL);
    r.settle();
    assert!(r.a.modal == Modal_::Switcher);
    r.a.modal = Modal_::NewEvent(r.a.d.comms[b].key, 0, None);
    r.settle();
    assert_eq!(r.a.ev.as_ref().unwrap().1.ev.title, "");
}

/// Undo is remembered by the name of a text box. Two pages with the same name put the words of one server into another.
#[test]
fn undo_stays_on_its_page() {
    let mut r = Rig::new("undo", many(1));
    let (a, b) = (r.apps("Attic"), r.apps("Barn"));
    for (c, words) in [(a, " and more"), (b, "")] {
        let v = r.room(c, 3);
        r.a.go(v);
        r.settle();
        let id = Id::unique(("doc", r.a.d.comms[c].key, r.a.d.comms[c].stuff.docs[0].id));
        r.ctx.memory_mut(|m| m.request_focus(id));
        r.settle();
        assert!(r.ctx.memory(|m| m.has_focus(id)), "the page has no such box");
        if words.is_empty() { r.press(egui::Key::Z, CTRL) } else { r.frame(vec![Event::Text(words.into())]) }
        r.t += 2.0;
        r.settle();
    }
    let body = |r: &Rig, c: usize| r.a.d.comms[c].stuff.docs[0].body.clone();
    assert!(body(&r, a).contains("and more"), "{}", body(&r, a));
    assert_eq!(body(&r, b), "Barn words");
}

/// A channel and a card were both dragged as a bare number, so a channel let go over a board was looked up as a card.
#[test]
fn a_channel_dropped_on_a_board_does_nothing() {
    let mut r = Rig::new("drag", many(1));
    let (a, b) = (r.apps("Attic"), r.apps("Barn"));
    let v = r.room(a, 1);
    r.a.go(v);
    crate::shots::watch();
    r.settle();
    let (from, to) = (crate::shots::place("hall").unwrap().center(), crate::shots::place("Add a card here").unwrap().center() + vec2(0.0, 200.0));
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    r.frame(vec![Event::PointerMoved(from), button(from, true)]);
    for k in 1..=20 { r.frame(vec![Event::PointerMoved(from + (to - from) * (k as f32 / 20.0))]) }
    assert!(DragAndDrop::has_payload_of_type::<ChanDrag>(&r.ctx));
    r.frame(vec![button(to, false)]);
    r.settle();
    assert!(r.a.d.comms[a].stuff.cards.iter().all(|x| x.col == 0));
    // A card does move, but not one from another server.
    for (c, col) in [(b, 0), (a, 3)] {
        r.frame(vec![Event::PointerMoved(to), button(to, true)]);
        DragAndDrop::set_payload(&r.ctx, CardDrag(r.a.d.comms[c].key, r.a.d.comms[c].stuff.cards[0].id));
        r.frame(vec![Event::PointerMoved(to)]);
        r.frame(vec![button(to, false)]);
        r.settle();
        assert_eq!(r.a.d.comms[c].stuff.cards[0].col, col);
    }
}

/// Which page or event is open used to be one number for all servers, and a place in the list at that.
#[test]
fn what_is_open_is_remembered_for_each_server() {
    let mut r = Rig::new("open", many(1));
    let (a, b) = (r.apps("Attic"), r.apps("Barn"));
    let (pa, pb) = (r.room(a, 2), r.room(b, 2));
    let ids = |r: &Rig, c: usize| r.a.d.comms[c].stuff.events.iter().map(|e| e.id).collect::<Vec<_>>();
    let (ia, ib) = (ids(&r, a), ids(&r, b));
    r.a.go(pa);
    r.click("Attic event 1");
    let on = |r: &Rig| (r.a.on_item(a, AppKind::Muster), r.a.on_item(b, AppKind::Muster));
    assert_eq!(on(&r), (ia[1], ib[0]));
    let here = r.a.spot();
    r.a.go(pb);
    r.settle();
    // The way back is called by what is there, not by what is open now.
    assert!(r.a.exists(here) && r.a.spot_name(here) == "Attic event 1");
    // A window of its own takes it along and then goes its own way.
    r.a.go(pa);
    let w = r.a.next_pop;
    r.a.pop_out(pa);
    r.a.win = w;
    assert_eq!(on(&r).0, ia[1]);
    r.a.open_item(a, AppKind::Muster, ia[0]);
    r.a.win = 0;
    assert_eq!(on(&r).0, ia[1]);
    // It stays when someone removes the one before it.
    r.a.d.comms[a].stuff.events.remove(0);
    assert_eq!(on(&r).0, ia[1]);
    r.a.d.comms[a].stuff.events.clear();
    assert!(on(&r).0 == 0 && !r.a.exists(here));
    r.settle();
}

/// While the dialog is open others go on signing up, change the event and delete others.
#[test]
fn saving_an_event_keeps_what_others_did() {
    let mut was = party(1, "Dinner");
    was.signed = vec![(ME, 2), (5, 0)];
    let names = |e: &Plans| e.slots.iter().filter(|s| s.max > 0).map(|s| s.name.clone()).collect::<Vec<_>>();
    // Only the title was changed, and meanwhile someone signed up and changed the time.
    let mut d = Draft::of(was.clone());
    d.ev.title = "Late dinner".into();
    let mut cur = was.clone();
    cur.signed.push((6, 1));
    cur.time = "9:00 PM".into();
    cur.slots[1].max = 5;
    d.done().onto(&mut cur);
    assert_eq!((cur.title.as_str(), cur.time.as_str(), cur.signed.len(), cur.slots[1].max), ("Late dinner", "9:00 PM", 3, 5));
    // A role goes that nobody but me is behind of: I move along.
    let mut d = Draft::of(was.clone());
    d.remove(1);
    let mut cur = was.clone();
    d.clone().done().onto(&mut cur);
    assert_eq!((names(&cur), cur.slots.len(), cur.signed.clone()), (vec!["Going".to_owned(), "Tidy up".into()], 2, vec![(ME, 1), (5, 0)]));
    // Someone else took a place behind it. Only they can change what they said, so the list keeps its order around a gap.
    let mut cur = was.clone();
    cur.signed.push((6, 2));
    d.add(Slot { name: String::new(), icon: crate::icons::FLAG, max: 2 });
    d.clone().done().onto(&mut cur);
    assert_eq!(names(&cur), ["Going", "Tidy up", "Anyone"]);
    assert!(cur.signed.iter().filter(|x| x.0 == 6 || x.0 == ME).all(|x| cur.slots[x.1].name == "Tidy up") && cur.filled() == (3, 8), "{:?}", cur.signed);
    // The one with a gap opens without it, and saves without a change.
    let mut again = cur.clone();
    let d = Draft::of(cur.clone());
    assert_eq!(d.ev.slots.len(), 3);
    d.onto(&mut again);
    assert!(again.slots == cur.slots && again.signed == cur.signed);

    // The same for real, with two people in the server.
    let (mut a, mut b, base) = two("meanwhile");
    let c = a.apps("Attic");
    let s = invite(&mut a, &mut b, c);
    let (id, first) = (a.a.d.comms[c].stuff.events[1].id, a.a.d.comms[c].stuff.events[0].id);
    a.a.modal = Modal_::EditEvent(EventAt(a.a.d.comms[c].key, id));
    a.settle();
    a.a.ev.as_mut().unwrap().1.ev.title = "Changed".into();
    let cb = b.a.comm_by(&s).unwrap();
    let ctx = b.ctx.clone();
    b.a.sign(&ctx, EventAt(b.a.d.comms[cb].key, id), 1, true);
    b.a.d.comms[cb].stuff.events.retain(|e| e.id != first);
    both(&mut a, &mut b, "what the other did", |a, _| a.d.comms[c].stuff.events.len() == 1 && a.event_in(&s, id).is_some_and(|e| e.signed.len() == 1));
    a.click("Save");
    both(&mut a, &mut b, "the new title", |_, b| titles(b, cb) == ["Changed"]);
    assert!(b.a.event_in(&s, id).unwrap().signed == [(ME, 1)] && a.a.event_in(&s, id).unwrap().signed.len() == 1);
    // A dialog for something that is gone closes by itself.
    a.a.modal = Modal_::EditEvent(EventAt(a.a.d.comms[c].key, id));
    a.settle();
    b.a.d.comms[cb].stuff.events.clear();
    both(&mut a, &mut b, "the dialog to close", |a, _| a.modal == Modal_::None);
    drop((a, b));
    let _ = std::fs::remove_dir_all(base);
}
/// Ben comes into a server of Ann's.
fn invite(a: &mut Rig, b: &mut Rig, c: usize) -> porchlight_core::Conv {
    let (s, ben) = (a.a.d.comms[c].space.unwrap(), b.a.live.as_ref().unwrap().core.me());
    a.a.live.as_ref().unwrap().core.invite(&s, &ben).unwrap();
    both(a, b, "the invitation", |_, b| b.modal == Modal_::Invited(s));
    let ctx = b.ctx.clone();
    b.a.modal = Modal_::None;
    b.a.answer_invite(&ctx, s, true);
    both(a, b, "everything in the server", |a, b| b.comm_by(&s).is_some_and(|k| { let (x, y) = (&a.d.comms[c].stuff, &b.d.comms[k].stuff); x.events.len() == y.events.len() && x.cards.len() == y.cards.len() && !y.events.is_empty() }));
    s
}

/// Leaving a server moves the others up in the list. Windows of their own went on to a place that was no longer there, and
/// unsent words turned up in another server.
#[test]
fn leaving_a_server_mixes_nothing_up() {
    let mut r = Rig::new("leave", many(1));
    let (a, b, c) = (r.apps("Attic"), r.apps("Barn"), r.apps("Cellar"));
    let (va, vb, vc) = (r.room(a, 0), r.room(b, 0), r.room(c, 0));
    for (v, s) in [(va, "for the attic"), (vc, "for the cellar")] { let k = r.a.key(v); r.a.drafts.insert(k, s.into()); }
    r.a.pop_out(vc);
    let w = r.a.popped[0].0;
    r.a.pop_hist.insert(w, (vec![va, vb, vc], vec![vc]));
    r.a.open_item(c, AppKind::Pages, r.a.d.comms[c].stuff.docs[1].id);
    r.settle();
    r.a.leave_space(a);
    let on = |v: View| if let View::Chan(c, ch) = v { View::Chan(c - 1, ch) } else { v };
    assert_eq!(r.a.pop_hist[&w], (vec![on(vb), on(vc)], vec![on(vc)]));
    assert_eq!(r.a.on_item(c - 1, AppKind::Pages), r.a.d.comms[c - 1].stuff.docs[1].id);
    r.settle();
    assert_eq!((r.a.drafts.get(&r.a.key(on(vc))).map(String::as_str), r.a.drafts.values().any(|d| d == "for the attic")), (Some("for the cellar"), false));
    // Saved the way it always was, by the place in the list.
    let raw = String::from_utf8(r.a.as_kept().unwrap()).unwrap();
    assert!(raw.contains(&format!("\"{:?}\":\"for the cellar\"", on(vc))), "{raw}");
    let r = r.again();
    assert_eq!(r.a.drafts.get(&r.a.key(on(vc))).map(String::as_str), Some("for the cellar"));
}

/// A kind of channel from a newer version used to become a text channel, for everybody, as soon as anything about it was
/// changed here.
#[test]
fn a_channel_from_a_newer_version_stays_what_it_is() {
    use porchlight_core::space::Room;
    let mut r = Rig::new("newer", many(1));
    let c = r.apps("Attic");
    let group = r.a.d.comms[c].groups[0].id as u64;
    let room = |r: &Rig| r.a.rules(c, |s| s.room(900)).unwrap().unwrap();
    r.put(c, vec![("chan/900".into(), Some(crate::world::b(&Room { name: "future".into(), icon: crate::icons::PUZZLE_PIECE.into(), kind: 42, topic: String::new(), access: vec![], writers: vec![], away: false, group, pos: 9 })))]);
    let (ctx, s) = (r.ctx.clone(), r.a.d.comms[c].space.unwrap());
    r.a.unflat(&ctx, &s);
    for _ in 0..2 {
        assert_eq!(r.a.d.comms[c].chan(900).unwrap().kind, ChanKind::Unknown(42));
        let v = View::Chan(c, 900);
        r.a.go(v);
        r.settle();
        let name = format!("{} again", room(&r).name);
        r.a.d.comms[c].chan_mut(900).unwrap().name = name.clone();
        r.a.d.comms[c].groups[0].chans.reverse();
        let ctx = r.ctx.clone();
        let t = Instant::now();
        while room(&r).name != name { assert!(t.elapsed().as_secs() < 20, "the new name was never told"); r.t += 0.5; r.frame(vec![]); let now = r.t; r.a.mind_spaces(&ctx, now) }
        assert_eq!(room(&r).kind, 42);
        // What is saved has to open in 0.3.0, which knows no such kind.
        assert!(!String::from_utf8(r.a.as_kept().unwrap()).unwrap().contains("Unknown"));
        r = r.again();
    }
}

/// "Everything in it goes too" used to be a promise that nobody kept.
#[test]
fn an_app_takes_its_things_along() {
    let (mut a, mut b, base) = two("remove");
    let c = a.apps("Attic");
    let extra = a.a.add_app(c, AppKind::Boards);
    let s = invite(&mut a, &mut b, c);
    let cb = b.a.comm_by(&s).unwrap();
    let ctx = b.ctx.clone();
    let id = b.a.d.comms[cb].stuff.events[0].id;
    b.a.sign(&ctx, EventAt(b.a.d.comms[cb].key, id), 0, true);
    both(&mut a, &mut b, "the sign-up", |a, _| a.event_in(&s, id).is_some_and(|e| e.signed.len() == 1));
    // A card of the event in a private chat, to see what becomes of it.
    let dm = a.a.dm_for(a.a.d.friends[0]);
    a.a.post(View::Dm(dm), String::new(), vec![Att::Event(EventAt(a.a.d.comms[c].key, id))], None);
    let has = |b: &App| b.d.dms.first().and_then(|d| d.msgs.last()).is_some_and(|m| m.att.iter().any(|x| matches!(x, Att::Plan(p) if b.event_in(&p.from, p.id).is_some())));
    both(&mut a, &mut b, "the card", |_, b| has(b));
    let body = |a: &App| if let Modal_::Confirm(_, body, _) = &a.modal { body.clone() } else { String::new() };
    // There is a second board, so the cards stay.
    a.a.ask_drop(c, extra);
    assert!(body(&a.a).starts_with("2 cards in it stay"), "{}", body(&a.a));
    a.click("Delete");
    both(&mut a, &mut b, "the channel to go", |_, b| b.d.comms[cb].chan(extra).is_none());
    assert_eq!((a.a.d.comms[c].stuff.cards.len(), a.holds(c, "card/")), (2, 2));
    let View::Chan(_, tasks) = a.room(c, 1) else { panic!() };
    a.a.ask_drop(c, tasks);
    assert!(body(&a.a).starts_with("2 cards in it go too"), "{}", body(&a.a));
    a.click("Delete");
    both(&mut a, &mut b, "the cards to go", |_, b| b.d.comms[cb].stuff.cards.is_empty());
    // The same from the page with the apps, with everything that hangs on an event.
    a.a.ask_remove(c, AppKind::Muster);
    assert!(body(&a.a).contains("\"plans\" and 2 events go"), "{}", body(&a.a));
    a.click("Remove");
    both(&mut a, &mut b, "the plans to go", |_, b| b.d.comms[cb].stuff.events.is_empty() && !has(b));
    assert_eq!((a.holds(c, "card/"), a.holds(c, "event/"), a.holds(c, "sign/"), a.holds(c, "doc/")), (0, 0, 0, 2));
    // Adding it again starts with an empty one.
    a.a.add_app(c, AppKind::Boards);
    a.settle();
    assert!(a.a.d.comms[c].stuff.cards.is_empty());
    // A jukebox: the songs, the votes and what is on.
    let juke = a.a.add_app(c, AppKind::Jukebox);
    let song = a.id();
    a.a.d.comms[c].stuff.tracks.push(crate::data::Track { title: "Tune".into(), by: "Someone".into(), len: 1000, votes: 1, from: ME, art: 1, mine: true, id: song, vid: "vid00000000".into(), at: now(), fans: vec![ME] });
    a.a.play_song(c, Some(0));
    both(&mut a, &mut b, "the song", |_, b| b.d.comms[cb].stuff.tracks.len() == 1 && b.d.comms[cb].stuff.now.song == song as u64);
    a.a.ask_drop(c, juke);
    assert!(body(&a.a).starts_with("1 song in it goes too"), "{}", body(&a.a));
    a.click("Delete");
    both(&mut a, &mut b, "the song to go", |_, b| b.d.comms[cb].stuff.tracks.is_empty() && b.d.comms[cb].stuff.now.song == 0);
    assert_eq!((a.holds(c, "track/"), a.holds(c, "vote/"), a.holds(c, "juke/")), (0, 0, 0));
    // Pages go one by one, too.
    let (key, doc) = (a.a.d.comms[c].key, a.a.d.comms[c].stuff.docs[0].id);
    let ctx = a.ctx.clone();
    a.a.act(&ctx, Act::DeleteDoc(key, doc));
    both(&mut a, &mut b, "the page to go", |_, b| b.d.comms[cb].stuff.docs.len() == 1);
    assert_eq!((in_words(AppKind::Boards, 1), in_words(AppKind::Boards, 0)), ("1 card".into(), "0 cards".into()));
    drop((a, b));
    let _ = std::fs::remove_dir_all(base);
}

/// `/event` in a private chat used to make an event that nobody could see.
#[test]
fn an_event_from_a_private_chat_arrives_there() {
    let (mut a, mut b, base) = two("slash");
    let dm = View::Dm(a.a.dm_for(a.a.d.friends[0]));
    a.a.go(dm);
    // Without any server it says what is missing.
    a.a.plan_from(dm);
    a.settle();
    assert!(a.a.modal == Modal_::EventWhere(dm));
    a.a.modal = Modal_::None;
    // A server without plans gets them on the way.
    let c = starter("The Den", crate::icons::DOOR_OPEN, hex(0x34608A), 1, &[("Talk", &[("hall", Sort::Text)])], &mut a.a.d.next);
    a.a.d.comms.push(c);
    both(&mut a, &mut b, "the server", |a, _| a.d.comms[0].space.is_some());
    a.a.plan_from(dm);
    a.click("The Den");
    let key = a.a.d.comms[0].key;
    assert!(a.a.modal == Modal_::NewEvent(key, 0, Some(dm)) && a.a.app_room(0, AppKind::Muster).is_some());
    a.settle();
    a.a.ev.as_mut().unwrap().1.ev.title = "Soup".into();
    a.click("Create and send");
    assert_eq!(titles(&a.a, 0), ["Soup"]);
    both(&mut a, &mut b, "the card", |_, b| b.d.dms.first().and_then(|d| d.msgs.last()).is_some_and(|m| m.att.iter().any(|x| matches!(x, Att::Plan(p) if p.ev.as_ref().is_some_and(|e| e.title == "Soup")))));
    // With one server that has plans there is nothing to ask.
    a.a.plan_from(dm);
    assert!(a.a.modal == Modal_::NewEvent(key, 0, Some(dm)));
    drop((a, b));
    let _ = std::fs::remove_dir_all(base);
}

/// What version 0.3.0 saved, word for word. It still kept cards, events and pages from before they belonged to servers.
#[test]
fn what_an_older_version_saved_is_all_there() {
    let (d, key) = (dir("older"), SecretKey::generate());
    std::fs::create_dir_all(d.join("book")).unwrap();
    { let c = Core::open(&d, None, opts(&d), |_| {}).unwrap(); c.store.put_raw("window", include_bytes!("old_state.json")).unwrap(); }
    let mut r = Rig::open(d, key);
    for _ in 0..2 {
        let cm = &r.a.d.comms[0];
        let s = &cm.stuff;
        let mut have: Vec<String> = s.cards.iter().map(|x| x.title.clone()).chain(s.events.iter().map(|x| x.title.clone())).chain(s.docs.iter().map(|x| x.title.clone())).chain(cm.groups[0].chans.iter().map(|x| format!("{} {:?}", x.name, x.kind))).collect();
        have.sort();
        assert_eq!(have, ["Loose card", "Loose event", "Loose page", "Own card", "Own event", "Own page", "hall Text", "jukebox App(Jukebox)", "notes App(Pages)", "plans App(Muster)", "tasks App(Boards)"]);
        assert!(s.cards.iter().all(|x| x.who == [ME] && x.done == (1, 3) && x.due == "Fri") && s.events.iter().all(|x| x.signed == [(ME, 0)]) && s.docs.iter().all(|x| x.checks == [("One".to_owned(), true)] && x.body == "Words"));
        assert_eq!(r.a.drafts.get(&r.a.key(View::Chan(0, 71))).map(String::as_str), Some("half a sentence"));
        assert_eq!(r.a.last_chan.get(&0), Some(&73));
        assert_eq!((r.holds(0, "card/"), r.holds(0, "event/"), r.holds(0, "doc/"), r.holds(0, "track/")), (2, 2, 2, 1));
        r = r.again();
    }
}

/// The places in a role's list are part of the format, and the core goes by them.
#[test]
fn permissions_keep_their_numbers() {
    use crate::data::perm;
    use porchlight_core::space::may;
    for (name, n) in [("Manage community", may::COMMUNITY), ("Manage roles", may::ROLES), ("Manage channels", may::ROOMS), ("Invite people", may::INVITE), ("Remove members", may::REMOVE), ("Ban members", may::BAN), ("Send messages", may::SEND), ("Pin and remove messages", may::TIDY), ("Use apps", may::USE_APPS), ("Manage apps", may::MANAGE_APPS)] { assert_eq!(perm(name), n, "{name}") }
}
