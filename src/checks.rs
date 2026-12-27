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
    let base = dir("event");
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
    fn both(a: &mut Rig, b: &mut Rig, what: &str, f: impl Fn(&App, &App) -> bool) { let t = Instant::now(); while !f(&a.a, &b.a) { assert!(t.elapsed().as_secs() < 40, "waited too long for {what}"); a.frame(vec![]); b.frame(vec![]); a.t += 0.05; b.t += 0.05; std::thread::sleep(Duration::from_millis(5)) } }
    both(&mut a, &mut b, "each other", |a, b| a.d.friends.len() == 1 && b.d.friends.len() == 1);
    // A server that only Ann is in, with one event.
    let c = starter("The Den", crate::icons::DOOR_OPEN, hex(0x34608A), 1, &[], &mut a.a.d.next);
    a.a.d.comms.push(c);
    both(&mut a, &mut b, "the server", |a, _| a.d.comms[0].space.is_some());
    let from = a.a.d.comms[0].space.unwrap();
    a.a.load_stuff(Some(0));
    a.a.d.events.push(crate::data::Event { id: 4242, title: "Game night".into(), day: 6, time: "7:00 PM".into(), slots: vec![crate::data::slot("Going", crate::icons::HAND_WAVING, 4), crate::data::slot("Snacks", crate::icons::COFFEE, 1)], signed: vec![(ME, 0)], note: "Bring a chair".into(), banner: 2, reserve: false, multi: false, guests: vec![], more: vec![] });
    both(&mut a, &mut b, "the event to be kept", |a, _| a.live.as_ref().unwrap().core.space(&from, |s| s.things.contains_key("event/4242")).unwrap());
    let da = a.a.dm_for(a.a.d.friends[0]);
    a.a.post(View::Dm(da), String::new(), vec![Att::Event(4242)], None);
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
    a.a.load_stuff(Some(0));
    a.a.d.events[0].title = "Film night".into();
    both(&mut a, &mut b, "the new name", |_, b| ev(b).is_some_and(|e| e.title == "Film night"));
    assert_eq!(ev(&b.a).unwrap().filled(), (2, 5));
    // Once it is quiet, nothing more is said about it.
    let count = |r: &Rig| r.a.live.as_ref().unwrap().core.store.all(&talk(r.a.live.as_ref().unwrap().core.me(), r.a.key_of(r.a.d.friends[0]).unwrap())).len();
    let n = count(&a);
    for _ in 0..200 { a.frame(vec![]); b.frame(vec![]); a.t += 0.05; b.t += 0.05 }
    assert_eq!(count(&a), n);
    b.a.plan_sign(&ctx, View::Dm(0), msg, 1, false);
    both(&mut a, &mut b, "Ben to be out again", |a, _| a.event_in(&from, 4242).is_some_and(|e| e.filled() == (1, 5)));
    a.a.load_stuff(Some(0));
    a.a.d.events.clear();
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
