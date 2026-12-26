//! The jukebox. The queue, the votes and the moment a song began belong to the server, so everyone hears the same bar.
//! The sound comes from YouTube's own player, which each listener's computer runs for itself.
use crate::app::*;
use crate::data::*;
use crate::media::Back;
use crate::world::Now;
use eframe::egui::{Context, Rect};
use porchlight_core::{Conv, Key};
use std::collections::HashMap;

/// A video's number is eleven of these characters. Nothing else ever gets near a web page.
pub fn is_id(s: &str) -> bool { s.len() == 11 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') }

/// The video a link leads to. Knows YouTube, YouTube Music and the short form.
pub fn find_id(s: &str) -> Option<String> {
    let s = s.trim();
    if is_id(s) { return Some(s.into()) }
    let s = s.strip_prefix("https://").or(s.strip_prefix("http://")).unwrap_or(s);
    let (host, rest) = s.split_once('/')?;
    let host = host.to_lowercase();
    let first = |x: &str| x.split(['?', '&', '/', '#']).next().unwrap_or("").to_owned();
    let id = match host.as_str() {
        "youtu.be" => first(rest),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" | "www.youtube-nocookie.com" => match rest.split_once('/') {
            Some(("shorts" | "embed" | "live" | "v", x)) => first(x),
            _ => rest.split_once('?')?.1.split(['&', '#']).find_map(|q| q.strip_prefix("v="))?.to_owned(),
        },
        _ => return None,
    };
    is_id(&id).then_some(id)
}

/// Small answers from the web, with an end to how long and how much.
pub fn fetch(url: &str, most: u64) -> Result<Vec<u8>, String> {
    let a: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(20))).https_only(true).user_agent("Porchlight").build().into();
    let mut r = a.get(url).call().map_err(|e| match e { ureq::Error::StatusCode(c) => format!("status {c}"), _ => "no connection".into() })?;
    r.body_mut().with_config().limit(most).read_to_vec().map_err(|_| "no connection".into())
}
fn look_up(id: &str) -> Result<(String, String, String), String> {
    // Where there is no internet to try it with.
    if test() { return Ok((id.into(), format!("Song {}", &id[..4]), "A test".into())) }
    let raw = fetch(&format!("https://www.youtube.com/oembed?format=json&url=https://www.youtube.com/watch?v={id}"), 64 << 10).map_err(|e| match e.as_str() { "status 401" | "status 403" => "YouTube doesn't let this one play in other apps".to_owned(), "status 400" | "status 404" => "That video doesn't exist, or is private".into(), _ => "Couldn't reach YouTube. Try again in a moment".into() })?;
    let v: serde_json::Value = serde_json::from_slice(&raw).map_err(|_| "YouTube sent something odd. Try again")?;
    let get = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").chars().filter(|c| !c.is_control()).take(200).collect::<String>();
    // Channels made by YouTube Music carry this ending.
    Ok((id.into(), get("title"), get("author_name").trim_end_matches(" - Topic").to_owned()))
}

fn test() -> bool { std::env::var_os("PORCHLIGHT_TEST_SONGS").is_some() }

#[derive(Default)]
pub struct Juke { /// The server I am listening to.
    pub on: Option<Conv>, pub tuned: HashMap<Key, Conv>, told: Option<Conv>, pub busy: bool, to: Option<Conv>, /// Whose jukebox is on screen this frame, and whose was a moment ago. Being there is listening.
    pub seen: Option<Conv>, room: Option<Conv>, wake: bool, web: player::Web, late: f64, /// Where the picture goes this frame.
    pub spot: Option<Rect>, /// Songs that wouldn't play here, and why. They stay in the queue, but are passed over.
    pub bad: HashMap<String, String> }

/// Milliseconds into the song.
pub fn at(n: &Now) -> i64 { n.held.unwrap_or_else(|| porchlight_core::now() - n.since).max(0) }
/// The most wanted song, and the oldest among equals.
pub fn next(tracks: &[Track], but: u64, bad: &HashMap<String, String>) -> Option<usize> { (0..tracks.len()).filter(|k| tracks[*k].id as u64 != but && !bad.contains_key(&tracks[*k].vid)).min_by_key(|k| (-tracks[*k].votes, tracks[*k].at, tracks[*k].id)) }

impl App {
    pub fn add_song(&mut self, ctx: &Context, conv: Conv) {
        let s = self.s("juke").trim().to_owned();
        let Some(id) = find_id(&s) else { return self.say(ctx, "Paste a link from YouTube or YouTube Music") };
        self.s("juke").clear();
        (self.juke.busy, self.juke.to) = (true, Some(conv));
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || { let _ = tx.send(Back::Song(look_up(&id))); ctx.request_repaint() });
    }
    pub fn song_found(&mut self, ctx: &Context, r: Result<(String, String, String), String>) {
        self.juke.busy = false;
        let Some(c) = self.juke.to.take().and_then(|s| self.comm_by(&s)) else { return };
        let (vid, title, by) = match r { Ok(x) => x, Err(e) => return self.say(ctx, e) };
        let had = self.stuff_of;
        self.load_stuff(Some(c));
        if self.d.tracks.iter().any(|t| t.vid == vid) { self.say(ctx, "That one is in the queue already") } else {
            self.d.next += 1;
            let art = vid.bytes().fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) % 10;
            self.d.tracks.push(Track { title: if title.is_empty() { "A song".into() } else { title }, by, len: if test() { 14 } else { 0 }, votes: 1, from: ME, art: art as u8, mine: true, id: self.d.next, vid, at: porchlight_core::now(), fans: vec![ME] });
        }
        self.load_stuff(had);
    }
    pub fn tune(&mut self, conv: Option<Conv>) { self.juke.bad.clear(); self.juke.on = conv; self.juke.wake = conv.is_some(); }
    pub fn play_song(&mut self, k: Option<usize>) { self.d.now = k.map(|k| Now { song: self.d.tracks[k].id as u64, since: porchlight_core::now(), held: None }).unwrap_or_default() }
    /// The song that is on goes, and the most wanted one begins.
    pub fn next_song(&mut self) {
        let old = self.d.now.song;
        let n = next(&self.d.tracks, old, &self.juke.bad).map(|k| self.d.tracks[k].id);
        self.d.tracks.retain(|t| t.id as u64 != old);
        let k = n.and_then(|n| self.d.tracks.iter().position(|t| t.id == n));
        self.play_song(k)
    }

    /// Keep the queue going and the player in step. Runs once a frame.
    pub fn mind_juke(&mut self, ctx: &Context, now: f64) {
        if !self.real() { return }
        let seen = self.juke.seen.take();
        if seen != self.juke.room { self.juke.room = seen; self.tune(seen) }
        if self.juke.on.is_some_and(|s| self.comm_by(&s).is_none()) { self.juke.on = None }
        let on = self.juke.on;
        if self.juke.told != on {
            let was = std::mem::replace(&mut self.juke.told, on);
            let l = self.live.as_ref().unwrap();
            for k in l.keys.iter().flatten() { if l.core.online(k) { l.core.call(k, porchlight_core::Call::Tuned(on)) } }
            // The last listener leaves the needle where it is.
            if let Some(c) = was.and_then(|s| self.comm_by(&s)) && !self.juke.tuned.values().any(|s| Some(*s) == was) { let had = self.stuff_of; self.load_stuff(Some(c)); if self.d.now.song != 0 && self.d.now.held.is_none() { self.d.now.held = Some(at(&self.d.now)) } self.load_stuff(had) }
        }
        let Some((s, c)) = on.and_then(|s| Some((s, self.comm_by(&s)?))) else { self.juke.web.rest(now); return };
        let had = self.stuff_of;
        self.load_stuff(Some(c));
        let me = self.live.as_ref().unwrap().core.me();
        let first = self.juke.tuned.iter().filter(|t| *t.1 == s).all(|t| *t.0 > me);
        let alone = !self.juke.tuned.values().any(|t| *t == s);
        // The needle was lifted when the last one left.
        if std::mem::take(&mut self.juke.wake) && alone && let Some(h) = self.d.now.held { self.d.now = Now { since: porchlight_core::now() - h, held: None, ..self.d.now } }
        let heard = self.juke.web.heard();
        let k = self.d.tracks.iter().position(|t| t.id as u64 == self.d.now.song);
        match k {
            None => if first && let Some(k) = next(&self.d.tracks, 0, &self.juke.bad) { self.play_song(Some(k)) } else if self.d.tracks.is_empty() && self.d.now != Now::default() && first { self.d.now = Now::default() },
            Some(k) => {
                // The player knows how long it is.
                if let Some((vid, _, len)) = &heard && *vid == self.d.tracks[k].vid && *len > 1.0 && self.d.tracks[k].len == 0 { self.d.tracks[k].len = *len as u32 + 1 }
                let (pos, len) = (at(&self.d.now) / 1000, self.d.tracks[k].len as i64);
                let broken = self.juke.web.broken(&self.d.tracks[k].vid);
                if let Some(w) = broken { self.juke.bad.insert(self.d.tracks[k].vid.clone(), w); }
                let over = len > 0 && pos >= len && self.d.now.held.is_none();
                // Nobody was here for a while, so it starts over instead of racing through the queue.
                if over && alone && pos > len + 30 { self.d.now.since = porchlight_core::now() }
                else if first && self.juke.bad.contains_key(&self.d.tracks[k].vid) { let n = next(&self.d.tracks, 0, &self.juke.bad); self.play_song(n); self.juke.late = 0.0 }
                else if over && first { self.next_song(); self.juke.late = 0.0 }
                // Whoever should have done it may be gone.
                else if over { if self.juke.late == 0.0 { self.juke.late = now } else if now - self.juke.late > 5.0 { self.next_song(); self.juke.late = 0.0 } }
                else { self.juke.late = 0.0 }
            }
        }
        let cur = self.d.tracks.iter().find(|t| t.id as u64 == self.d.now.song).map(|t| t.vid.clone());
        let (n, vol) = (self.d.now, if self.prefs.media_off { 0.0 } else { self.prefs.media * self.prefs.output.sqrt() });
        self.load_stuff(had);
        let spot = self.juke.spot.take();
        self.juke.web.follow(cur.as_deref(), at(&n) as f64 / 1000.0, n.held.is_some(), vol, spot, ctx.pixels_per_point(), now);
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
    }
    pub fn listeners(&self, s: &Conv) -> Vec<usize> { let Some(l) = &self.live else { return vec![] }; let mut v: Vec<usize> = self.juke.tuned.iter().filter(|t| t.1 == s).filter_map(|t| l.keys.iter().position(|k| k.as_ref() == Some(t.0))).collect(); v.sort(); if self.juke.on.as_ref() == Some(s) { v.insert(0, ME) } v }
    /// The title that is on at a server right now, and how many hear it.
    pub fn juke_plays(&self, c: usize) -> Option<(&str, usize)> {
        let who = self.listeners(&self.space_of(c)?).len();
        let (t, n) = if self.stuff_of == Some(c) { (&self.d.tracks, &self.d.now) } else { (&self.d.comms[c].stuff.tracks, &self.d.comms[c].stuff.now) };
        if who == 0 || n.held.is_some() { return None }
        t.iter().find(|t| t.id as u64 == n.song).map(|t| (t.title.as_str(), who))
    }
    /// Whether an app from the shelf is in a server. In a real one that means its channel is there.
    pub fn has_app(&self, c: usize, k: usize) -> bool { match STORE[k].kind { Some(a) if self.real() => self.d.comms[c].groups.iter().flat_map(|g| &g.chans).any(|x| x.kind == ChanKind::App(a)), _ => self.installed.contains(&(c, k)) } }
    /// A server has one jukebox. This is its channel.
    pub fn juke_room(&self, c: usize) -> Option<usize> { self.d.comms[c].groups.iter().flat_map(|g| &g.chans).filter(|x| x.kind == ChanKind::App(AppKind::Jukebox)).map(|x| x.id).min() }
    pub fn juke_works() -> bool { player::WORKS }
}

/// The page around YouTube's player. It takes nothing from outside but numbers and a video's eleven characters, and can
/// load nothing but the player.
#[allow(dead_code)]
fn page(nonce: &str, from: &str) -> String {
    format!(r#"<!doctype html><html><head><meta charset="utf-8"><meta name="referrer" content="strict-origin-when-cross-origin">
<style>html,body,#p{{margin:0;width:100%;height:100%;background:#141017;overflow:hidden}}</style></head><body><div id="p"></div>
<script nonce="{nonce}">
let p=null,ready=false,cur='',want=null;
function say(m){{window.ipc.postMessage(JSON.stringify(m))}}
function onYouTubeIframeAPIReady(){{p=new YT.Player('p',{{width:'100%',height:'100%',playerVars:{{autoplay:1,controls:0,disablekb:1,rel:0,playsinline:1,origin:'{from}',widget_referrer:'{from}'}},events:{{onReady:()=>{{ready=true;if(want)go(...want)}},onError:e=>say({{k:'e',v:cur,c:e.data}})}}}})}}
function go(v,t,vol,held){{want=[v,t,vol,held];if(!ready)return;p.setVolume(vol);
 if(!v){{if(cur){{p.stopVideo();cur=''}}return}}
 if(v!==cur){{cur=v;held?p.cueVideoById(v,t):p.loadVideoById(v,t);return}}
 const s=p.getPlayerState();
 if(held){{if(s===1||s===3)p.pauseVideo();return}}
 if(s===2||s===5)p.playVideo();
 if(s===1&&Math.abs(p.getCurrentTime()-t)>2)p.seekTo(t,true)}}
setInterval(()=>{{if(ready&&cur&&p.getPlayerState()===1&&(p.getVideoUrl()||'').includes(cur))say({{k:'t',v:cur,t:p.getCurrentTime()||0,d:p.getDuration()||0}})}},1000);
setTimeout(()=>{{if(!ready)say({{k:'f'}})}},15000);
</script><script nonce="{nonce}" src="https://www.youtube.com/iframe_api"></script></body></html>"#)
}

/// Serves the one page, to this computer only and only at an address that nobody can guess. It goes by the name
/// `localhost`, because YouTube turns away players on a page whose address is only a number.
#[allow(dead_code)]
fn serve() -> std::io::Result<String> {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0")?;
    let port = l.local_addr()?.port();
    let word = || blake3::hash(format!("{:?}{}{:p}", std::time::SystemTime::now(), std::process::id(), &l).as_bytes()).to_hex()[..32].to_owned();
    let (path, nonce) = (word(), word());
    let from = format!("http://localhost:{port}");
    let url = format!("{from}/{path}");
    // The name can mean either kind of address.
    let both = [Some(l), std::net::TcpListener::bind(("::1", port)).ok()];
    for l in both.into_iter().flatten() {
        let (path, nonce, from) = (path.clone(), nonce.clone(), from.clone());
        std::thread::spawn(move || for c in l.incoming().flatten() {
            let mut c = c;
            let _ = c.set_read_timeout(Some(std::time::Duration::from_secs(5)));
            let (mut b, mut n) = ([0u8; 8192], 0);
            while n < b.len() && !b[..n].windows(4).any(|w| w == b"\r\n\r\n") { match c.read(&mut b[n..]) { Ok(k) if k > 0 => n += k, _ => break } }
            let ask = String::from_utf8_lossy(&b[..n]).to_lowercase();
            let ok = ask.starts_with(&format!("get /{path} ")) && ask.contains(&format!("\r\nhost: localhost:{port}\r\n"));
            let body = if ok { page(&nonce, &from) } else { String::new() };
            let _ = write!(c, "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: strict-origin-when-cross-origin\r\nContent-Security-Policy: default-src 'none'; script-src 'nonce-{nonce}' https://www.youtube.com https://s.ytimg.com; frame-src https://www.youtube.com https://www.youtube-nocookie.com; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\r\nConnection: close\r\n\r\n{body}", if ok { "200 OK" } else { "404 Not Found" }, body.len());
        });
    }
    Ok(url)
}
/// What an answer from the player means.
#[allow(dead_code)]
fn meaning(c: i64) -> String { match c { 100 => "This video is gone, or private".into(), 101 | 150 => "YouTube doesn't let this one play in other apps".into(), c => format!("YouTube couldn't play this one (error {c})") } }

#[cfg(windows)]
mod player {
    use super::{meaning, serve};
    use eframe::egui::Rect;
    use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
    use std::sync::{Arc, Mutex};
    use wry::dpi::{PhysicalPosition, PhysicalSize};
    pub const WORKS: bool = true;

    struct Host;
    impl HasWindowHandle for Host { fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> { let w = std::num::NonZeroIsize::new(crate::door::window_number()).ok_or(HandleError::Unavailable)?; Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(w))) }) } }
    #[derive(Default)]
    struct Said { time: Option<(String, f64, f64)>, bad: Option<(String, i64)>, off: bool }
    #[derive(Default)]
    pub struct Web { view: Option<(wry::WebView, wry::WebContext)>, said: Arc<Mutex<Said>>, last: (String, f64, bool, u32, f64), shown: Option<[i32; 4]>, failed: Option<String>, idle: f64 }

    impl Web {
        pub fn close(&mut self) { self.view = None; self.shown = None; self.last = Default::default(); self.failed = None; self.idle = 0.0; *self.said.lock().unwrap_or_else(|e| e.into_inner()) = Said::default() }
        /// Silent and out of sight, but ready, so that coming back takes no time. Gone after a while.
        pub fn rest(&mut self, now: f64) {
            self.failed = None;
            let Some((v, _)) = &self.view else { return };
            if self.shown.take().is_some() { let _ = v.set_visible(false); }
            if !self.last.0.is_empty() { let _ = v.evaluate_script("go('',0,0,false)"); self.last = Default::default(); *self.said.lock().unwrap_or_else(|e| e.into_inner()) = Said::default() }
            if self.idle == 0.0 { self.idle = now } else if now - self.idle > 600.0 { self.close() }
        }
        /// What the player reports: which video, how far in, and how long it is.
        pub fn heard(&self) -> Option<(String, f64, f64)> { self.said.lock().unwrap_or_else(|e| e.into_inner()).time.clone() }
        pub fn broken(&mut self, id: &str) -> Option<String> { let mut s = self.said.lock().unwrap_or_else(|e| e.into_inner()); let (v, c) = s.bad.take()?; (v == id).then(|| meaning(c)) }
        pub fn trouble(&self) -> Option<&str> { self.failed.as_deref() }
        fn open(&mut self) -> Result<(), String> {
            let url = serve().map_err(|e| e.to_string())?;
            let mut cx = wry::WebContext::new(Some(crate::live::home().join("web")));
            let (said, own) = (self.said.clone(), url.clone());
            use wry::WebViewBuilderExtWindows;
            let v = wry::WebViewBuilder::new_with_web_context(&mut cx).with_url(&url).with_autoplay(true).with_devtools(false).with_clipboard(false).with_visible(false).with_focused(false).with_background_color((20, 16, 23, 255))
                .with_additional_browser_args("--autoplay-policy=no-user-gesture-required --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection")
                // It stays on its page, opens no windows and saves no files.
                .with_navigation_handler(move |u| u == own || u.starts_with("https://www.youtube.com/embed/") || u.starts_with("https://www.youtube-nocookie.com/embed/") || u == "about:blank")
                .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
                .with_download_started_handler(|_, _| false)
                .with_ipc_handler(move |r| {
                    let Ok(m) = serde_json::from_str::<serde_json::Value>(&r.body().chars().take(400).collect::<String>()) else { return };
                    if m["k"] == "f" { said.lock().unwrap_or_else(|e| e.into_inner()).off = true; return }
                    let Some(v) = m["v"].as_str().filter(|v| super::is_id(v)) else { return };
                    let mut s = said.lock().unwrap_or_else(|e| e.into_inner());
                    match m["k"].as_str() { Some("t") => s.time = Some((v.into(), m["t"].as_f64().unwrap_or(0.0), m["d"].as_f64().unwrap_or(0.0).clamp(0.0, 86_400.0))), Some("e") => s.bad = Some((v.into(), m["c"].as_i64().unwrap_or(0))), _ => {} }
                }).build_as_child(&Host).map_err(|e| e.to_string())?;
            self.view = Some((v, cx));
            Ok(())
        }
        pub fn follow(&mut self, id: Option<&str>, at: f64, held: bool, vol: f32, spot: Option<Rect>, ppp: f32, now: f64) {
            self.idle = 0.0;
            if self.view.is_none() {
                if id.is_none() || self.failed.is_some() { return }
                if let Err(e) = self.open() { self.failed = Some(e); return }
            }
            if std::mem::take(&mut self.said.lock().unwrap_or_else(|e| e.into_inner()).off) { self.view = None; self.shown = None; self.failed = Some("YouTube didn't answer. Check your connection, then press Listen again".into()); return }
            let Some((v, _)) = &self.view else { return };
            let to = spot.map(|r| { let r = r * ppp; [r.left() as i32, r.top() as i32, r.width() as i32, r.height() as i32] });
            if to != self.shown {
                if let Some(r) = to { let _ = v.set_bounds(wry::Rect { position: PhysicalPosition::new(r[0], r[1]).into(), size: PhysicalSize::new(r[2].max(1), r[3].max(1)).into() }); }
                if to.is_some() != self.shown.is_some() { let _ = v.set_visible(to.is_some()); }
                self.shown = to;
            }
            let id = id.filter(|i| super::is_id(i)).unwrap_or("");
            let vol = (vol.clamp(0.0, 1.0) * 100.0) as u32;
            if self.last.0 == id && self.last.2 == held && self.last.3 == vol && now - self.last.4 < 2.0 { return }
            self.last = (id.into(), at, held, vol, now);
            let _ = v.evaluate_script(&format!("go('{id}',{:.2},{vol},{held})", at.clamp(0.0, 1e6)));
        }
    }
}
#[cfg(not(windows))]
mod player {
    pub const WORKS: bool = false;
    #[derive(Default)]
    pub struct Web(String);
    impl Web {
        pub fn rest(&mut self, _: f64) { self.0.clear() }
        pub fn heard(&self) -> Option<(String, f64, f64)> { None }
        pub fn broken(&mut self, id: &str) -> Option<String> { (super::test() && id == self.0 && id.starts_with("bad")).then(|| super::meaning(150)) }
        pub fn trouble(&self) -> Option<&str> { None }
        #[allow(clippy::too_many_arguments)]
        pub fn follow(&mut self, id: Option<&str>, _: f64, _: bool, _: f32, _: Option<eframe::egui::Rect>, _: f32, _: f64) { self.0 = id.unwrap_or("").into() }
    }
}
impl Juke { pub fn trouble(&self) -> Option<&str> { self.web.trouble() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links_lead_to_videos_and_nothing_else() {
        for l in ["https://www.youtube.com/watch?v=dQw4w9WgXcQ", "https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RDAMVM", "youtu.be/dQw4w9WgXcQ?si=abc", "https://youtube.com/shorts/dQw4w9WgXcQ", " dQw4w9WgXcQ ", "https://www.youtube.com/watch?list=PL1&v=dQw4w9WgXcQ#t=3"] { assert_eq!(find_id(l).as_deref(), Some("dQw4w9WgXcQ"), "{l}") }
        for l in ["https://evil.example/watch?v=dQw4w9WgXcQ", "https://www.youtube.com/watch?v=');alert(1)//", "https://youtube.com.evil.example/watch?v=dQw4w9WgXcQ", "https://www.youtube.com/watch?v=dQw4w9WgXc", "javascript:alert(1)", "hello", ""] { assert_eq!(find_id(l), None, "{l}") }
    }
    #[test]
    fn the_most_wanted_goes_first() {
        let t = |id, votes, at| Track { title: String::new(), by: String::new(), len: 0, votes, from: 0, art: 0, mine: false, id, vid: String::new(), at, fans: vec![] };
        let none = HashMap::new();
        let v = [t(1, 1, 5), t(2, 3, 9), t(3, 3, 7), t(4, 0, 1)];
        assert_eq!(next(&v, 0, &none), Some(2));
        assert_eq!(next(&v, 3, &none), Some(1));
        assert_eq!(next(&v[..1], 1, &none), None);
    }
    #[test]
    fn the_page_only_answers_to_its_own_name() {
        use std::io::{Read, Write};
        let url = serve().unwrap();
        let (host, path) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let port: u16 = host.strip_prefix("localhost:").unwrap().parse().unwrap();
        let ask = |p: &str, h: &str| { let mut c = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap(); write!(c, "GET /{p} HTTP/1.1\r\nHost: {h}\r\n\r\n").unwrap(); let mut s = String::new(); c.read_to_string(&mut s).unwrap(); s };
        let good = ask(path, host);
        assert!(good.starts_with("HTTP/1.1 200") && good.contains(&format!("origin:'http://{host}'")));
        if let Some(d) = std::env::var_os("PORCHLIGHT_PAGE") { std::fs::write(d, good.split("\r\n\r\n").nth(1).unwrap()).unwrap() }
        assert!(ask("else", host).starts_with("HTTP/1.1 404") && ask(path, "evil.example").starts_with("HTTP/1.1 404"));
    }
}
