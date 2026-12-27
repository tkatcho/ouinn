//! Screenshot tour for checking the interface without clicking through it.
//! Run with `PORCHLIGHT_SHOTS=some/folder cargo run` and it saves one PNG per screen.
use crate::app::*;
use crate::data::EventAt;
use crate::media::Raw;
use crate::views::crop::{Crop, Cut, For};
use eframe::egui::{Context, Event, Modifiers, PointerButton, Popup, RawInput, Rect, ViewportCommand, pos2, vec2};
use std::path::PathBuf;

pub struct Shots { dir: PathBuf, k: usize, wait: u32, only: Option<String> }

thread_local! { /// Where everything with a name was drawn last, while the tour runs.
    static PLACES: std::cell::RefCell<Option<std::collections::HashMap<String, Rect>>> = const { std::cell::RefCell::new(None) }; }
pub fn drawn(name: &str, r: Rect) { PLACES.with(|p| if let Some(m) = p.borrow_mut().as_mut() { m.insert(name.to_owned(), r); }) }

/// For tests: keep track of places without a tour, and where something was drawn.
#[cfg(test)]
pub fn watch() { PLACES.with(|p| *p.borrow_mut() = Some(Default::default())) }
#[cfg(test)]
pub fn place(name: &str) -> Option<Rect> { PLACES.with(|p| p.borrow().as_ref()?.get(name).copied()) }

/// Screens where the pointer rests on something, by its name, and whether it is clicked first.
const POINT: &[(&str, &str, bool)] = &[
    ("rail_hover", "Saltmarsh Runners", false),
    ("forward", "Forward", false),
    ("inbox", "Inbox", true),
    ("me_devices", "Choose a microphone", true),
    ("inbox_empty", "Inbox", true),
];

type Setup = fn(&mut App, &Context);
const TOUR: &[(&str, Setup)] = &[
    ("welcome", |a, _| a.page = Page::Welcome),
    ("chat", |a, _| { a.page = Page::App; let v = a.tabs[0]; a.go(v); a.to_end(v) }),
    ("thread", |a, _| { let v = a.view(); let id = a.msgs(v).iter().find(|m| !m.thread.is_empty()).unwrap().id; a.side = Side::Thread(id); a.flash = None }),
    ("dm", |a, _| { a.side = Side::Members; a.go(View::Dm(0)) }),
    ("dm_call", |a, c| { a.go(View::Dm(0)); a.join(c, View::Dm(0)); a.call.as_mut().unwrap().sharing = Some(2) }),
    ("dm_call_open", |a, _| { let c = a.call.as_mut().unwrap(); c.open = true; c.watching = Some(ME) }),
    ("friends", |a, _| { a.call = None; a.go(View::Friends) }),
    ("call_share", |a, c| { let v = a.d.comms[1].groups[2].chans[0].id; a.go(View::Chan(1, v)); a.join(c, View::Chan(1, v)); a.call.as_mut().unwrap().tool = 1 }),
    ("call_grid", |a, _| { let c = a.call.as_mut().unwrap(); c.watching = None; c.cam = true }),
    ("boards", |a, _| { let v = a.d.comms[0].groups[1].chans[0].id; a.go(View::Chan(0, v)) }),
    ("muster", |a, _| { a.call = None; let v = a.d.comms[1].groups[1].chans[0].id; a.go(View::Chan(1, v)) }),
    ("keepside", |a, _| { let v = a.d.comms[1].groups[1].chans[1].id; a.go(View::Chan(1, v)) }),
    ("pages", |a, _| { let v = a.d.comms[0].groups[1].chans[1].id; a.go(View::Chan(0, v)) }),
    ("jukebox", |a, _| { let v = a.d.comms[2].groups[0].chans[1].id; a.go(View::Chan(2, v)) }),
    ("store", |a, _| a.go(View::Store(None))),
    ("store_app", |a, _| a.go(View::Store(Some(1)))),
    ("blank", |a, _| a.open_tab(View::Blank)),
    ("switcher", |a, _| a.modal = Modal_::Switcher),
    ("create", |a, _| a.modal = Modal_::Create),
    ("import", |a, _| { *a.i("create") = 1; *a.s("import") = "https://discord.new/abc123".into() }),
    ("invite", |a, _| a.modal = Modal_::Invite(0)),
    ("sharepick", |a, _| a.modal = Modal_::ShareScreen),
    ("install", |a, _| a.modal = Modal_::Install(1)),
    ("rail_wide", |a, _| { a.modal = Modal_::None; a.rail_w = 220.0; a.float.open = true }),
    ("float_chat", |a, _| a.float.dm = Some(1)),
    ("float_bubble", |a, _| a.float.bubble = true),
    ("shareevent", |a, _| { a.float.open = false; a.modal = Modal_::ShareEvent(EventAt(a.d.comms[1].key, 1)) }),
    ("newevent", |a, _| { a.float.open = false; a.modal = Modal_::NewEvent(a.d.comms[1].key, 0, None) }),
    ("profile", |a, c| { a.modal = Modal_::None; let v = a.tabs[0]; a.go(v); let porch = a.d.comms[0].groups[0].chans[1].id; a.go(View::Chan(0, porch)); a.side = Side::Members; a.show_profile(c, 5, pos2(420.0, 200.0)) }),
    ("watch", |a, _| { a.profile = None; a.go(View::Mod(0)) }),
    ("watch_drill", |a, c| a.practice = Some(c.input(|i| i.time) - 14.0)),
    ("set_account", |a, _| { a.practice = None; a.page = Page::Settings; *a.i("set") = 0 }),
    ("set_profile", |a, _| *a.i("set") = 1),
    ("set_look", |a, _| *a.i("set") = 2),
    ("set_voice", |a, _| *a.i("set") = 3),
    ("set_notify", |a, _| *a.i("set") = 4),
    ("set_privacy", |a, _| *a.i("set") = 6),
    ("set_keys", |a, _| *a.i("set") = 8),
    ("set_stream", |a, _| *a.i("set") = 9),
    ("set_lang", |a, _| *a.i("set") = 11),
    ("c_overview", |a, _| { a.page = Page::Community(0); *a.i("cset") = 0 }),
    ("c_roles", |a, _| *a.i("cset") = 1),
    ("c_channels", |a, _| *a.i("cset") = 2),
    ("c_members", |a, _| *a.i("cset") = 3),
    ("c_emoji", |a, _| *a.i("cset") = 4),
    ("c_apps", |a, _| *a.i("cset") = 5),
    ("c_safety", |a, _| *a.i("cset") = 6),
    ("c_log", |a, _| *a.i("cset") = 7),
    ("light_chat", |a, _| { a.page = Page::App; a.prefs.theme = 1; let v = View::Chan(0, a.d.comms[0].groups[0].chans[1].id); a.go(v); a.side = Side::Members }),
    ("light_boards", |a, _| { let v = a.d.comms[0].groups[1].chans[0].id; a.go(View::Chan(0, v)) }),
    ("harbor_chat", |a, _| { a.prefs.theme = 4; let v = a.d.comms[1].groups[0].chans[0].id; a.go(View::Chan(1, v)) }),
    ("rail_open", |a, _| { a.prefs.theme = 0; a.float.open = false; a.side = Side::Members; a.rail_w = 74.0; let v = View::Chan(0, a.d.comms[0].groups[0].chans[1].id); a.go(v) }),
    ("rail_hover", |a, _| a.rail_w = 220.0),
    ("forward", |a, _| a.rail_w = 74.0),
    ("inbox", |_, _| {}),
    ("me_card", |a, c| { let v = a.d.comms[0].groups[2].chans[0].id; a.join(c, View::Chan(0, v)); a.pip = None }),
    ("me_devices", |_, _| {}),
    ("me_muted", |a, _| a.toggle_deaf()),
    ("crop_face", |a, _| { a.page = Page::Settings; *a.i("set") = 1; framed(a, For::Face, 5, Cut { zoom: 1.7, at: vec2(0.45, 0.55) }) }),
    ("crop_icon", |a, _| { a.page = Page::Community(0); *a.i("cset") = 0; framed(a, For::Icon(0), 1, Cut::START) }),
    ("crop_banner", |a, _| { a.page = Page::Community(0); framed(a, For::Banner(0), 5, Cut { zoom: 1.2, at: vec2(0.5, 0.6) }) }),
    ("small", |a, c| { if a.call.is_some() { a.toggle_deaf(); a.leave_call() } a.prefs.theme = 0; c.send_viewport_cmd(ViewportCommand::InnerSize(vec2(920.0, 600.0))); let v = View::Chan(0, a.d.comms[0].groups[0].chans[1].id); a.go(v) }),
    // What somebody who just started sees. The made-up people don't come back after this.
    ("inbox_empty", |a, c| { c.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1360.0, 860.0))); a.go(View::Friends); a.tabs = vec![View::Friends]; a.cur = 0; a.d.notices.clear(); a.d.dms.clear() }),
    ("messages_empty", |a, _| { a.float = Default::default(); a.float.open = true }),
];

/// One of the app's own scenes, as if somebody had chosen it from their files.
fn framed(a: &mut App, what: For, scene: u8, cut: Cut) {
    let img = std::sync::Arc::new(crate::art::scene_image(scene));
    if let Some(pic) = crate::media::pasted(&img) { a.crop = Some(Crop { what, raw: Raw { path: PathBuf::new(), size: [img.width() as u32, img.height() as u32], pic }, cut }); a.modal = Modal_::Crop }
}

impl Shots {
    pub fn from_env() -> Option<Self> {
        let dir = PathBuf::from(std::env::var_os("PORCHLIGHT_SHOTS")?);
        std::fs::create_dir_all(&dir).ok()?;
        PLACES.with(|p| *p.borrow_mut() = Some(Default::default()));
        Some(Self { dir, k: 0, wait: 0, only: std::env::var("PORCHLIGHT_ONLY").ok() })
    }
    pub fn name(&self) -> &'static str { TOUR.get(self.k).map_or("", |t| t.0) }
    fn skips(&self, name: &str) -> bool { self.only.as_ref().is_some_and(|o| !o.split(',').any(|x| x == name)) }
    /// The pointer goes where the tour wants it, whatever the real one does.
    pub fn point(&self, raw: &mut RawInput) {
        raw.events.retain(|e| !matches!(e, Event::PointerMoved(_) | Event::PointerButton { .. } | Event::PointerGone));
        let on = POINT.iter().find(|p| p.0 == self.name() && !self.skips(p.0));
        let at = on.and_then(|p| PLACES.with(|m| m.borrow().as_ref()?.get(p.1).map(|r| r.center())));
        let Some(pos) = at.filter(|_| self.wait > 2) else { return raw.events.push(Event::PointerGone) };
        raw.events.push(Event::PointerMoved(pos));
        if on.is_some_and(|p| p.2) && (self.wait == 4 || self.wait == 5) { raw.events.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed: self.wait == 4, modifiers: Modifiers::NONE }) }
    }
    pub fn tick(&mut self, ctx: &Context, app: &mut App) {
        ctx.request_repaint();
        let Some((name, setup)) = TOUR.get(self.k) else { ctx.send_viewport_cmd(ViewportCommand::Close); return };
        let skip = self.skips(name);
        if self.wait == 0 {
            Popup::close_all(ctx);
            if app.crop.take().is_some() { app.modal = Modal_::None; app.page = Page::App }
            setup(app, ctx)
        }
        // Notes come and go by themselves and would cover something. Menus need a moment to be all there.
        app.toast = None;
        let shot = if POINT.iter().any(|p| p.0 == *name) { 45 } else { 14 };
        if self.wait == shot - 1 && crate::art::drawing() { return }
        self.wait += 1;
        if skip { if self.wait > 2 { self.k += 1; self.wait = 0 } return }
        if self.wait == shot {
            let path = self.dir.join(format!("{:02}_{name}.png", self.k));
            ctx.request_screenshot(move |img| {
                let raw: Vec<u8> = img.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b(), 255]).collect();
                let _ = image::save_buffer(path, &raw, img.width() as u32, img.height() as u32, image::ColorType::Rgba8);
            });
        }
        if self.wait > shot + 3 { self.k += 1; self.wait = 0 }
    }
}
