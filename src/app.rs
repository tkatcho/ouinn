//! Application state, navigation and the window shell.
use crate::art;
use crate::data::{Event, *};
use crate::icons as i;
use crate::kit::*;
use crate::theme::*;
use eframe::egui::{self, *};

use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View { Friends, Dm(usize), Chan(usize, usize), Store(Option<usize>), Plus, Mod(usize), Blank,
    /// A friend without a conversation yet. Navigating here opens one.
    Person(usize) }

#[derive(Clone, Copy, PartialEq)]
pub enum Side { None, Members, Pins, Search, Thread(usize), Chat }

#[derive(Clone, PartialEq)]
pub enum Modal_ {
    None, Create, Invite(usize), Switcher, NewChannel(usize), Media(Att0), Install(usize), Lumens(usize), Confirm(String, String, Act), ShareScreen, NewEvent, EditEvent(usize), NewCard(usize), NewDm, Leave(usize),
}
#[derive(Clone, PartialEq)]
pub struct Att0 { pub scene: u8, pub caption: String, pub video: bool }
#[derive(Clone, Copy, PartialEq)]
pub enum Act { DeleteMsg(View, usize), Kick(usize, usize), Ban(usize, usize), DeleteRole(usize, usize), DeleteChan(usize, usize), SignOut }

#[derive(Clone, Copy, PartialEq)]
pub enum Page { App, Welcome, Settings, Community(usize) }

pub struct Stroke_ { pub color: Color32, pub w: f32, pub pts: Vec<Pos2>, pub who: usize, /// Straight corners, for boxes and arrows.
    pub hard: bool }
pub struct Ping { pub at: Pos2, pub born: f32, pub who: usize }
pub struct Floater { pub name: &'static str, pub x: f32, pub born: f32 }

pub struct Call {
    pub at: View,
    pub since: f64,
    pub muted: bool,
    pub deaf: bool,
    pub cam: bool,
    pub sharing: Option<u8>,
    pub watching: Option<usize>,
    pub full: bool,
    pub tool: usize,
    pub ink: usize,
    pub thick: f32,
    pub strokes: Vec<Stroke_>,
    pub undone: Vec<Stroke_>,
    /// A stroke is being drawn right now.
    pub live: bool,
    pub pings: Vec<Ping>,
    pub floaters: Vec<Floater>,
    pub noise: bool,
}

pub struct Prefs {
    pub theme: usize, pub custom_bg: [u8; 3], pub custom_accent: [u8; 3], pub zoom: f32, pub compact: bool, pub reduce_motion: bool, pub lite: bool, pub role_colors: usize, pub gap: f32,
    pub input: f32, pub output: f32, pub ptt: bool, pub noise: bool, pub echo: bool, pub quality: usize, pub mic_test: bool, pub mirror: bool,
    pub notify: usize, pub sounds: bool, pub flash: bool, pub quiet_on: bool, pub preview_text: bool,
    pub previews: bool, pub autoplay: bool, pub send_enter: usize, pub spell: bool,
    pub dm_who: usize, pub friend_who: usize, pub activity: bool, pub typing: bool, pub receipts: bool,
    pub streamer: bool, pub stream_hide: [bool; 4], pub overlay: bool, pub overlay_pos: usize, pub overlay_alpha: f32, pub tray: bool, pub boot: bool, pub hw: bool, pub dev: bool, pub lang: usize,
}

pub struct App {
    pub d: Data,
    pub page: Page,
    pub tabs: Vec<View>,
    pub cur: usize,
    pub popped: Vec<(u64, View)>,
    pub back: Vec<View>,
    pub fwd: Vec<View>,
    pub last_chan: HashMap<usize, usize>,
    pub side: Side,
    pub modal: Modal_,
    pub drafts: HashMap<String, String>,
    pub reply: HashMap<String, usize>,
    pub editing: Option<(usize, String)>,
    pub fmt_bar: bool,
    
    pub picker_q: String,
    pub picker_tab: usize,
    pub q: HashMap<&'static str, String>,
    pub n: HashMap<&'static str, usize>,
    pub profile: Option<(usize, Pos2, ViewportId)>,
    pub call: Option<Call>,
    pub volumes: HashMap<usize, f32>,
    pub prefs: Prefs,
    pub toast: Option<(String, f64)>,
    pub flash: Option<(usize, f64)>,
    pub installed: HashSet<(usize, usize)>,
    pub saved_look: Option<User>,
    pub practice: Option<f64>,
    pub lockdown: bool,
    pub held: Vec<(String, u32, &'static str)>,
    pub console: Vec<(String, u8)>,
    pub playing: (bool, f64),
    
    pub plus: bool,
    pub my_lumens: u32,
    pub shots: Option<crate::shots::Shots>,
    pub started: bool,
    pub next_pop: u64,
    pub scroll_down: bool,
    pub rail_w: f32,
    /// Set while drawing the floating chat so its widget ids differ from the main view's.
    pub salt: u8,
    pub float: Float,
    pub ev: Option<Event>,
}

/// The floating messages window, which can shrink to a draggable bubble.
#[derive(Default)]
pub struct Float { pub open: bool, pub bubble: bool, pub dm: Option<usize>, pub at: Option<Pos2> }

pub const ME: usize = 0;

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        apply(&cc.egui_ctx, DUSK);
        let d = Data::demo();
        let porch = d.comms[0].groups[0].chans[1].id;
        let den = d.comms[1].groups[2].chans[0].id;
        let mut a = Self {
            page: Page::Welcome, tabs: vec![View::Chan(0, porch), View::Chan(1, den), View::Dm(0)], cur: 0, popped: vec![], back: vec![], fwd: vec![], last_chan: HashMap::new(), side: Side::Members, modal: Modal_::None,
            drafts: HashMap::new(), reply: HashMap::new(), editing: None, fmt_bar: false, picker_q: String::new(), picker_tab: 0, q: HashMap::new(), n: HashMap::new(), profile: None, call: None, volumes: HashMap::new(),
            prefs: Prefs { theme: 0, custom_bg: [40, 30, 52], custom_accent: [255, 140, 160], zoom: 1.0, compact: false, reduce_motion: false, lite: false, role_colors: 0, gap: 1.0, input: 0.8, output: 0.7, ptt: false, noise: true, echo: true, quality: 1, mic_test: false, mirror: true, notify: 1, sounds: true, flash: true, quiet_on: true, preview_text: true, previews: true, autoplay: true, send_enter: 0, spell: true, dm_who: 1, friend_who: 1, activity: true, typing: true, receipts: false, streamer: false, stream_hide: [true, true, true, false], overlay: true, overlay_pos: 0, overlay_alpha: 0.85, tray: true, boot: false, hw: true, dev: false, lang: 0 },
            toast: None, flash: None, installed: [(0, 0), (0, 2), (0, 5), (1, 1), (1, 3), (1, 5), (2, 4), (3, 5)].into(), saved_look: None, practice: None, lockdown: false,
            held: vec![("sunny_deals4u".into(), 0, "Account made today"), ("marlow.k".into(), 212, "Matches a removed member's avatar"), ("tessellate".into(), 1460, "Waiting on the welcome question")],
            console: vec![("Server started on port 24454".into(), 0), ("Teodor joined at the East Sluice".into(), 1), ("Ezra joined at the East Sluice".into(), 1), ("Autosave finished in 212 ms".into(), 0), ("Calla found an Oiled Lantern".into(), 1), ("Tick took 61 ms, running a little behind".into(), 2)],
            playing: (true, 0.0), plus: true, my_lumens: 1, shots: crate::shots::Shots::from_env(), started: false, next_pop: 1, scroll_down: true, rail_w: 74.0, salt: 0, float: Float::default(), ev: None, d,
        };
        a.last_chan.insert(0, porch);
        a
    }

    pub fn view(&self) -> View { self.tabs.get(self.cur).copied().unwrap_or(View::Blank) }
    pub fn user(&self, id: usize) -> &User { &self.d.users[id.min(self.d.users.len() - 1)] }
    pub fn say(&mut self, ctx: &Context, s: impl Into<String>) { self.toast = Some((s.into(), ctx.input(|i| i.time))); ctx.request_repaint(); }
    pub fn s(&mut self, k: &'static str) -> &mut String { self.q.entry(k).or_default() }
    pub fn i(&mut self, k: &'static str) -> &mut usize { self.n.entry(k).or_default() }

    pub fn go(&mut self, v: View) {
        if let View::Person(u) = v { return self.dm_with(u) }
        self.page = Page::App;
        let old = self.view();
        if old == v { return; }
        self.scroll_down = true;
        self.side = match (self.side, v) {
            (Side::None, _) => Side::None,
            _ => Side::Members,
        };
        self.back.push(old);
        self.fwd.clear();
        if let Some(k) = self.tabs.iter().position(|t| *t == v) { self.cur = k } else if self.tabs.is_empty() { self.tabs.push(v); self.cur = 0 } else { self.tabs[self.cur] = v }
        self.seen(v);
    }
    pub fn open_tab(&mut self, v: View) {
        self.page = Page::App;
        if let Some(k) = self.tabs.iter().position(|t| *t == v) { self.cur = k } else { self.tabs.push(v); self.cur = self.tabs.len() - 1 }
        self.scroll_down = true;
        self.seen(v);
    }
    fn seen(&mut self, v: View) {
        match v {
            View::Chan(c, ch) => {
                self.last_chan.insert(c, ch);
                if let Some(x) = self.d.comms[c].chan_mut(ch) { x.unread = 0; x.mentions = 0 }
            }
            View::Dm(k) => self.d.dms[k].unread = 0,
            _ => {}
        }
    }
    pub fn close_tab(&mut self, k: usize) {
        if k >= self.tabs.len() { return }
        self.tabs.remove(k);
        if self.tabs.is_empty() { self.tabs.push(View::Blank) }
        if self.cur > k || self.cur >= self.tabs.len() { self.cur = self.cur.saturating_sub(1) }
    }
    pub fn pop_out(&mut self, v: View) {
        if let Some(k) = self.tabs.iter().position(|t| *t == v) { self.close_tab(k) }
        self.popped.push((self.next_pop, v));
        self.next_pop += 1;
    }
    pub fn go_comm(&mut self, c: usize) {
        let ch = self.last_chan.get(&c).copied().filter(|x| self.d.comms[c].chan(*x).is_some()).or(self.d.comms[c].first());
        if let Some(ch) = ch { self.go(View::Chan(c, ch)) }
    }

    pub fn title(&self, v: View) -> (&'static str, String) {
        match v {
            View::Friends => (i::USERS, "Friends".into()),
            View::Dm(k) => (i::CHAT_CIRCLE, self.dm_title(k)),
            View::Chan(c, ch) => self.d.comms[c].chan(ch).map(|x| (x.icon, x.name.clone())).unwrap_or((i::HASH, "Removed channel".into())),
            View::Store(None) => (i::STOREFRONT, "App shelf".into()),
            View::Store(Some(k)) => (STORE[k].icon, STORE[k].name.into()),
            View::Plus => (i::LAMP, "Porchlight Plus".into()),
            View::Mod(c) => (i::SHIELD_STAR, format!("Watch · {}", self.d.comms[c].name)),
            View::Blank => (i::PLUS, "New tab".into()),
            View::Person(u) => (i::USER, self.user(u).name.clone()),
        }
    }
    pub fn dm_title(&self, k: usize) -> String {
        let dm = &self.d.dms[k];
        dm.title.clone().unwrap_or_else(|| dm.with.iter().map(|u| self.user(*u).name.clone()).collect::<Vec<_>>().join(", "))
    }
    pub fn comm_of(v: View) -> Option<usize> { match v { View::Chan(c, _) | View::Mod(c) => Some(c), _ => None } }

    pub fn name_color(&self, c: Option<usize>, u: usize) -> Color32 {
        let p = pal();
        if self.prefs.role_colors == 2 { return p.text }
        c.and_then(|c| self.d.comms[c].role_of(u)).filter(|r| r.name != "Everyone").map(|r| if p.dark { r.color } else { mix(r.color, Color32::BLACK, 0.5) }).unwrap_or(p.text)
    }

    pub fn palette(&self) -> Palette {
        let c = |x: [u8; 3]| Color32::from_rgb(x[0], x[1], x[2]);
        let mut p = if self.prefs.theme == 5 { derive(c(self.prefs.custom_bg), c(self.prefs.custom_accent)) } else { preset(self.prefs.theme) };
        p.motion = !(self.prefs.reduce_motion || self.prefs.lite);
        p
    }

    fn keys(&mut self, ctx: &Context) {
        let (k, tab, close, st, stb, mute, deaf, esc, comma, new) = ctx.input_mut(|i| {
            let c = Modifiers::COMMAND;
            let cs = Modifiers::COMMAND | Modifiers::SHIFT;
            (i.consume_key(c, Key::K), i.consume_key(c, Key::T), i.consume_key(c, Key::W), i.consume_key(c, Key::Tab), i.consume_key(cs, Key::Tab), i.consume_key(cs, Key::M), i.consume_key(cs, Key::D), i.key_pressed(Key::Escape), i.consume_key(c, Key::Comma), i.consume_key(cs, Key::O))
        });
        if self.page == Page::Welcome { return }
        if k { self.modal = if self.modal == Modal_::Switcher { Modal_::None } else { self.s("switch").clear(); Modal_::Switcher } }
        if tab { self.open_tab(View::Blank) }
        if close { let c = self.cur; self.close_tab(c) }
        if st || stb { let n = self.tabs.len(); self.cur = if stb { (self.cur + n - 1) % n } else { (self.cur + 1) % n }; self.scroll_down = true }
        if new { let v = self.view(); self.pop_out(v) }
        if comma { self.page = Page::Settings }
        if let Some(c) = &mut self.call { if mute { c.muted = !c.muted } if deaf { c.deaf = !c.deaf } }
        if esc && self.modal == Modal_::None {
            if self.profile.is_some() { self.profile = None } else if self.call.as_ref().is_some_and(|c| c.full) { self.call.as_mut().unwrap().full = false } else if matches!(self.page, Page::Settings | Page::Community(_)) { self.page = Page::App }
        }
    }

    // ---------------------------------------------------------------- shell
    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let p = self.palette();
        if !self.started || p != pal() { apply(&ctx, p); self.started = true }
        if (ctx.zoom_factor() - self.prefs.zoom).abs() > 0.001 { ctx.set_zoom_factor(self.prefs.zoom) }
        self.keys(&ctx);
        match self.page {
            Page::Welcome => self.welcome(ui),
            Page::Settings => self.settings(ui),
            Page::Community(c) => self.community_settings(ui, c),
            Page::App => {
                if self.call.as_ref().is_some_and(|c| c.full) {
                    let at = self.call.as_ref().unwrap().at;
                    CentralPanel::no_frame().frame(Frame::new().fill(p.rail)).show(ui, |ui| self.stage(ui, at));
                } else {
                    self.tab_strip(ui);
                    self.rail(ui);
                    self.sidebar(ui);
                    let v = self.view();
                    CentralPanel::no_frame().frame(Frame::new().fill(p.main)).show(ui, |ui| self.body(ui, v, false));
                    self.rail_handle(ui);
                }
                self.float_chat(&ctx);
            }
        }
        self.pop_windows(&ctx);
        self.overlays(&ctx);
        self.modals(&ctx);
        if let Some(mut s) = self.shots.take() { s.tick(&ctx, self); self.shots = Some(s) }
    }

    fn pop_windows(&mut self, ctx: &Context) {
        let list = std::mem::take(&mut self.popped);
        for (id, mut v) in list {
            let (_, name) = self.title(v);
            let mut keep = true;
            let mut dock = false;
            ctx.show_viewport_immediate(ViewportId::from_hash_of(("pop", id)), ViewportBuilder::default().with_title(format!("{name} · Porchlight")).with_inner_size([760.0, 640.0]).with_min_inner_size([440.0, 380.0]), |ui, _| {
                let (c0, t0) = (self.cur, self.tabs.clone());
                CentralPanel::no_frame().frame(Frame::new().fill(pal().main)).show(ui, |ui| {
                    dock |= self.body(ui, v, true);
                });
                // Navigation inside a popped window stays in that window.
                if (self.cur, &self.tabs) != (c0, &t0) && self.page == Page::App {
                    v = self.view();
                    self.cur = c0;
                    self.tabs = t0;
                }
                let cx = ui.ctx().clone();
                self.overlays(&cx);
                if cx.input(|i| i.viewport().close_requested()) { keep = false }
            });
            if dock { self.open_tab(v) } else if keep { self.popped.push((id, v)) }
        }
    }

    /// Contents of a tab or popped window. Returns true if a popped window asks to dock again.
    pub fn body(&mut self, ui: &mut Ui, v: View, popped: bool) -> bool {
        match v {
            View::Friends => { self.friends(ui); false }
            View::Store(k) => { self.store(ui, k); false }
            View::Plus => { self.plus_page(ui); false }
            View::Mod(c) => { self.watch(ui, c); false }
            View::Blank | View::Person(_) => { self.blank(ui); false }
            View::Dm(k) if k >= self.d.dms.len() => { self.blank(ui); false }
            View::Chan(c, ch) if self.d.comms[c].chan(ch).is_none() => { self.blank(ui); false }
            _ => self.channel(ui, v, popped),
        }
    }

    fn tab_strip(&mut self, ui: &mut Ui) {
        let p = pal();
        Panel::top("tabs").exact_size(46.0).frame(Frame::new().fill(p.rail)).show_separator_line(false).show(ui, |ui| {
            let full = ui.max_rect();
            at(ui, UiBuilder::new().max_rect(Rect::from_min_max(pos2(full.left() + 12.0, full.top()), pos2(full.left() + 80.0, full.bottom()))).layout(Layout::left_to_right(Align::Center)), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if icon_btn_ex(ui, i::ARROW_LEFT, 29.0, "Back", false, if self.back.is_empty() { Some(p.line) } else { None }).clicked() && let Some(v) = self.back.pop() {
                    let cur = self.view(); self.fwd.push(cur); let k = self.cur; self.tabs[k] = v; self.scroll_down = true
                }
                if icon_btn_ex(ui, i::ARROW_RIGHT, 29.0, "Forward", false, if self.fwd.is_empty() { Some(p.line) } else { None }).clicked() && let Some(v) = self.fwd.pop() {
                    let cur = self.view(); self.back.push(cur); let k = self.cur; self.tabs[k] = v; self.scroll_down = true
                }
            });
            // right side
            let right_w = 346.0_f32.min(full.width() * 0.34);
            at(ui, UiBuilder::new().max_rect(Rect::from_min_max(pos2(full.right() - right_w, full.top()), pos2(full.right() - 10.0, full.bottom()))).layout(Layout::right_to_left(Align::Center)), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                self.inbox_button(ui);
                self.messages_button(ui);
                if icon_btn(ui, i::STOREFRONT, "App shelf").clicked() { self.open_tab(View::Store(None)) }
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, 30.0), Sense::click());
                let resp = named(resp, Role::Button, "Search or jump to").on_hover_cursor(CursorIcon::PointingHand);
                ui.painter().rect_filled(r, 9.0, if resp.hovered() { p.active } else { p.main });
                ui.painter().text(pos2(r.left() + 17.0, r.center().y), Align2::CENTER_CENTER, i::MAGNIFYING_GLASS, ico(16.0), p.sub);
                text_l(ui.painter(), pos2(r.left() + 32.0, r.center().y), "Search or jump to", font(13.5, W::R), p.sub, r.width() - 86.0);
                ui.painter().text(pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, if cfg!(target_os = "macos") { "Cmd K" } else { "Ctrl K" }, font(11.5, W::S), p.faint);
                if resp.clicked() { self.s("switch").clear(); self.modal = Modal_::Switcher }
            });
            // tabs
            let area = Rect::from_min_max(pos2(full.left() + 84.0, full.top() + 7.0), pos2(full.right() - right_w - 4.0, full.bottom()));
            let n = self.tabs.len() as f32;
            let tw = ((area.width() - 36.0) / n).clamp(46.0, 196.0);
            let (mut select, mut close, mut pop, mut swap) = (None, None, None, None);
            for k in 0..self.tabs.len() {
                let v = self.tabs[k];
                let r = Rect::from_min_size(pos2(area.left() + k as f32 * tw, area.top()), vec2(tw - 3.0, area.height()));
                let resp = ui.interact(r, Id::unique(("tab", k)), Sense::click_and_drag());
                let (icon, name) = self.title(v);
                resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, k == self.cur, &name));
                let on = k == self.cur;
                let cr = CornerRadius { nw: 11, ne: 11, sw: 0, se: 0 };
                let q = ui.painter().clone();
                if on {
                    q.rect_filled(r, cr, p.main);
                    q.rect_filled(Rect::from_center_size(pos2(r.center().x, r.top() + 1.5), vec2(26.0, 3.0)), 1.5, p.accent);
                } else if resp.hovered() { q.rect_filled(r.with_max_y(r.bottom() - 4.0), 10.0, p.hover) ; }
                let col = if on { p.text } else { p.sub };
                let mut x = r.left() + 12.0;
                match v {
                    View::Dm(d) => { let u = self.d.dms[d].with[0]; avatar(&q, pos2(x + 8.0, r.center().y), 9.0, &User { look: Cosmetics { frame: 0, animated: false, ..self.user(u).look.clone() }, ..self.user(u).clone() }, None); }
                    View::Chan(c, _) | View::Mod(c) => { let cm = &self.d.comms[c]; q.rect_filled(Rect::from_center_size(pos2(x + 8.0, r.center().y), vec2(17.0, 19.0)), art::arch(17.0), cm.color); q.text(pos2(x + 8.0, r.center().y + 1.0), Align2::CENTER_CENTER, icon, ico_fill(11.0), Color32::WHITE); }
                    _ => { q.text(pos2(x + 8.0, r.center().y), Align2::CENTER_CENTER, icon, ico(16.0), col); }
                }
                x += 24.0;
                let show_x = tw > 90.0 && (on || resp.hovered() || ui.rect_contains_pointer(r));
                let live = self.call.as_ref().is_some_and(|c| c.at == v);
                text_l(&q, pos2(x, r.center().y), &name, font(13.5, if on { W::S } else { W::M }), col, r.right() - x - if show_x || live { 28.0 } else { 8.0 });
                if show_x {
                    let xr = Rect::from_center_size(pos2(r.right() - 16.0, r.center().y), Vec2::splat(20.0));
                    let xb = named(ui.interact(xr, Id::unique(("tabx", k)), Sense::click()), Role::Button, "Close tab");
                    if xb.hovered() { q.rect_filled(xr, 6.0, p.active); }
                    q.text(xr.center(), Align2::CENTER_CENTER, i::X, ico(12.0), if xb.hovered() { p.text } else { p.faint });
                    if xb.clicked() { close = Some(k) }
                } else if live {
                    q.circle_filled(pos2(r.right() - 14.0, r.center().y), 4.0, p.leaf);
                } else if self.unread(v) { q.circle_filled(pos2(r.right() - 12.0, r.center().y), 3.5, p.accent); }
                if resp.clicked() { select = Some(k) }
                if resp.middle_clicked() { close = Some(k) }
                if resp.dragged() && let Some(m) = resp.interact_pointer_pos() {
                    select = Some(k);
                    if m.y > full.bottom() + 60.0 {
                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                        let q = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, Id::unique("ghost")));
                        let g = Rect::from_min_size(m + vec2(10.0, 8.0), vec2(214.0, 40.0));
                        q.rect_filled(g, 10.0, p.active);
                        q.rect_stroke(g, 10.0, Stroke::new(1.5, p.accent), StrokeKind::Inside);
                        q.text(pos2(g.left() + 22.0, g.center().y), Align2::CENTER_CENTER, i::ARROW_SQUARE_OUT, ico(18.0), p.accent_text());
                        q.text(pos2(g.left() + 40.0, g.center().y), Align2::LEFT_CENTER, "Let go for a new window", font(13.5, W::S), p.text);
                    } else {
                        let t = (((m.x - area.left()) / tw).floor().max(0.0) as usize).min(self.tabs.len() - 1);
                        if t != k { swap = Some((k, t)) }
                    }
                }
                if resp.drag_stopped() && resp.interact_pointer_pos().is_some_and(|m| m.y > full.bottom() + 60.0) { pop = Some(v) }
                resp.context_menu(|ui| {
                    if menu_item(ui, i::ARROW_SQUARE_OUT, "Open in a new window", "", false).clicked() { pop = Some(v) }
                    if menu_item(ui, i::COPY, "Duplicate tab", "", false).clicked() { self.tabs.insert(k + 1, v) }
                    menu_sep(ui);
                    if menu_item(ui, i::X, "Close tab", "Ctrl W", false).clicked() { close = Some(k) }
                    if menu_item(ui, i::ARROWS_IN, "Close other tabs", "", false).clicked() { self.tabs = vec![v]; self.cur = 0 }
                });
            }
            let ax = area.left() + n * tw + 2.0;
            at(ui, UiBuilder::new().max_rect(Rect::from_min_size(pos2(ax, area.top() + 2.0), Vec2::splat(30.0))), |ui| {
                if icon_btn_ex(ui, i::PLUS, 29.0, "New tab", false, None).clicked() { self.open_tab(View::Blank) }
            });
            if let Some(k) = select && k < self.tabs.len() && self.cur != k { self.cur = k; self.scroll_down = true; let v = self.view(); self.seen(v); if self.side == Side::Chat { self.side = Side::Members } }
            if let Some((a, b)) = swap { self.tabs.swap(a, b); self.cur = b; ui.ctx().set_dragged_id(Id::unique(("tab", b))) }
            if let Some(k) = close { self.close_tab(k) }
            if let Some(v) = pop { self.pop_out(v) }
        });
    }

    pub fn unread(&self, v: View) -> bool {
        match v {
            View::Dm(k) => self.d.dms.get(k).is_some_and(|d| d.unread > 0),
            View::Chan(c, ch) => self.d.comms[c].chan(ch).is_some_and(|c| c.unread > 0),
            _ => false,
        }
    }

    fn rail(&mut self, ui: &mut Ui) {
        let p = pal();
        let rw = self.rail_w;
        let named_rail = rw > 120.0;
        Panel::left("rail").exact_size(rw).frame(Frame::new().fill(p.rail)).show_separator_line(false).show(ui, |ui| {
            ScrollArea::vertical().scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.add_space(8.0);
                let v = self.view();
                let home = matches!(v, View::Friends | View::Dm(_) | View::Store(_) | View::Plus);
                let tile = |ui: &mut Ui, on: bool, name: &str| {
                    let (r, resp) = ui.allocate_exact_size(vec2(rw, 52.0), Sense::click());
                    let resp = named(resp, Role::Button, name).on_hover_cursor(CursorIcon::PointingHand);
                    let k = ui.ctx().animate_bool_with_time(resp.id, on || resp.hovered(), 0.12);
                    let w = 44.0 + 2.0 * k;
                    let t = Rect::from_center_size(pos2(r.left() + 37.0, r.center().y), vec2(w, w * 1.12));
                    if named_rail && k > 0.0 { ui.painter().rect_filled(r.shrink2(vec2(6.0, 0.0)), 12.0, alpha(p.hover, k)); }
                    if on {
                        for g in 0..4 { ui.painter().rect_filled(t.expand(3.0 + g as f32 * 2.0), art::arch(w + 8.0 + g as f32 * 4.0), alpha(p.accent, 0.10)); }
                        ui.painter().rect_stroke(t.expand(2.5), art::arch(w + 5.0), Stroke::new(2.0, p.accent), StrokeKind::Outside);
                    }
                    (t, resp, k)
                };
                let caption = |ui: &Ui, t: Rect, a: &str, b: &str, on: bool| if named_rail {
                    let (x, w) = (t.left() + 58.0, rw - 82.0);
                    text_l(ui.painter(), pos2(x, t.center().y - if b.is_empty() { 0.0 } else { 9.0 }), a, font(14.5, W::S), if on { p.text } else { p.sub }, w);
                    if !b.is_empty() { text_l(ui.painter(), pos2(x, t.center().y + 10.0), b, font(12.5, W::R), p.faint, w); }
                };
                let dm_unread: u32 = self.d.dms.iter().map(|d| d.unread).sum();
                let (t, r, _) = tile(ui, home, "Home");
                art::paint_mark(ui.painter(), t, home || r.hovered());
                if dm_unread > 0 { count_badge(ui.painter(), t.right_bottom() - vec2(3.0, 5.0), dm_unread, p.rail) }
                caption(ui, t, "Home", "", home);
                if r.clicked() { self.go(View::Friends) }
                r.on_hover_text("Home and messages");
                let (r, _) = ui.allocate_exact_size(vec2(74.0, 3.0), Sense::hover());
                ui.painter().rect_filled(Rect::from_center_size(pos2(r.left() + 37.0, r.center().y), vec2(28.0, 2.0)), 1.0, p.line);
                for c in 0..self.d.comms.len() {
                    let on = Self::comm_of(v) == Some(c);
                    let name = self.d.comms[c].name.clone();
                    let (t, r, k) = tile(ui, on, &name);
                    let cm = &self.d.comms[c];
                    let q = ui.painter();
                    q.rect_filled(t, art::arch(t.width()), mix(mix(cm.color, p.rail, if cm.muted { 0.5 } else { 0.22 }), cm.color, k));
                    q.text(t.center() + vec2(0.0, 2.0), Align2::CENTER_CENTER, cm.icon, ico_fill(23.0), alpha(ink_on(cm.color), if cm.muted && !on { 0.6 } else { 1.0 }));
                    let m = cm.mentions();
                    if m > 0 { count_badge(q, t.right_bottom() - vec2(3.0, 5.0), m, p.rail) }
                    else if cm.unread() && !on { q.circle_filled(pos2(5.0, t.center().y), 3.5, p.text); }
                    if cm.groups.iter().flat_map(|g| &g.chans).any(|c| !c.voice.is_empty()) {
                        let q0 = t.right_top() + vec2(-4.0, 7.0);
                        q.circle_filled(q0, 9.0, p.rail);
                        q.circle_filled(q0, 7.0, p.leaf);
                        q.text(q0, Align2::CENTER_CENTER, i::SPEAKER_HIGH, ico_fill(9.0), ink_on(p.leaf));
                    }
                    caption(ui, t, &name, &format!("{} here now", self.d.comms[c].online), on);
                    if r.clicked() { self.go_comm(c) }
                    r.context_menu(|ui| self.comm_menu(ui, c));
                    if !named_rail { r.on_hover_ui(|ui| {
                        let cm = &self.d.comms[c];
                        label(ui, &cm.name, 14.0, W::B, p.text);
                        label(ui, format!("{} here now", cm.online), 12.5, W::R, p.sub);
                    }); }
                }
                let (t, r, h) = tile(ui, false, "Create or import a community");
                ui.painter().rect_filled(t, art::arch(t.width()), mix(p.side, p.active, h));
                ui.painter().text(t.center() + vec2(0.0, 2.0), Align2::CENTER_CENTER, i::PLUS, ico(21.0), if r.hovered() { p.accent_text() } else { p.sub });
                caption(ui, t, "New community", "", r.hovered());
                if r.clicked() { *self.i("create") = 0; self.modal = Modal_::Create }
                r.on_hover_text("Create or import a community");
                ui.add_space(12.0);
            });
        });
    }

    /// Drag the edge of the community rail to show names. Double-click to toggle.
    fn rail_handle(&mut self, ui: &mut Ui) {
        let full = ui.ctx().content_rect();
        let r = Rect::from_min_max(pos2(self.rail_w - 4.0, full.top() + 46.0), pos2(self.rail_w + 4.0, full.bottom()));
        let h = named(ui.interact(r, Id::unique("rail_edge"), Sense::click_and_drag()), Role::Splitter, "Resize the community list").on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
        if h.hovered() || h.dragged() { ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(3.0, r.height())), 1.5, pal().accent); }
        if h.dragged() && let Some(q) = h.interact_pointer_pos() { self.rail_w = if q.x < 128.0 { 74.0 } else { q.x.min(290.0) } }
        if h.double_clicked() { self.rail_w = if self.rail_w > 120.0 { 74.0 } else { 220.0 } }
    }

    pub fn comm_menu(&mut self, ui: &mut Ui, c: usize) {
        if menu_item(ui, i::USER_PLUS, "Invite people", "", false).clicked() { self.modal = Modal_::Invite(c) }
        if menu_item(ui, i::LIGHTBULB, "Light it up", "", false).clicked() { self.modal = Modal_::Lumens(c) }
        menu_sep(ui);
        if menu_item(ui, i::GEAR_SIX, "Community settings", "", false).clicked() { *self.i("cset") = 0; self.page = Page::Community(c) }
        if menu_item(ui, i::SHIELD_STAR, "Open the watch", "", false).clicked() { self.open_tab(View::Mod(c)) }
        if menu_item(ui, i::PLUS_CIRCLE, "Add a channel", "", false).clicked() { self.modal = Modal_::NewChannel(c) }
        if menu_item(ui, i::PUZZLE_PIECE, "Add an app", "", false).clicked() { self.open_tab(View::Store(None)) }
        menu_sep(ui);
        let m = self.d.comms[c].muted;
        if menu_item(ui, if m { i::BELL } else { i::BELL_SLASH }, if m { "Unmute" } else { "Mute" }, "", false).clicked() { self.d.comms[c].muted = !m }
        if menu_item(ui, i::CHECKS, "Mark as read", "", false).clicked() { for ch in self.d.comms[c].groups.iter_mut().flat_map(|g| &mut g.chans) { ch.unread = 0; ch.mentions = 0 } }
        if menu_item(ui, i::SIGN_OUT, "Leave", "", true).clicked() { self.modal = Modal_::Leave(c) }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let p = pal();
        Panel::left("side").default_size(254.0).size_range(212.0..=360.0).resizable(true).frame(Frame::new().fill(p.side).corner_radius(CornerRadius { nw: 14, ..CornerRadius::ZERO })).show_separator_line(false).show(ui, |ui| {
            Panel::bottom("me").frame(Frame::new().inner_margin(Margin::same(8))).show_separator_line(false).show(ui, |ui| self.me_card(ui));
            match Self::comm_of(self.view()) {
                Some(c) => self.channel_list(ui, c),
                None => self.home_list(ui),
            }
        });
    }

    pub fn dm_row(&mut self, ui: &mut Ui, k: usize, on: bool, base: Color32) -> Response {
        let p = pal();
        let title = self.dm_title(k);
        let (r, resp) = row(ui, 52.0, on, &title);
        let bg = if on { p.active } else if resp.hovered() { p.hover } else { base };
        let dm = &self.d.dms[k];
        if dm.with.len() > 1 {
            avatar(ui.painter(), pos2(r.left() + 20.0, r.center().y - 5.0), 11.0, self.user(dm.with[0]), None);
            ui.painter().circle_filled(pos2(r.left() + 31.0, r.center().y + 5.0), 13.0, bg);
            avatar(ui.painter(), pos2(r.left() + 31.0, r.center().y + 5.0), 11.0, self.user(dm.with[1]), None);
        } else { avatar(ui.painter(), pos2(r.left() + 26.0, r.center().y), 17.0, self.user(dm.with[0]), Some(bg)) }
        let last = dm.msgs.last();
        let sub = last.map(|m| if !m.text.is_empty() { m.text.replace("**", "").replace('*', "") } else { match m.att.first() { Some(Att::Loop(_)) => "Sent a loop".into(), Some(Att::Image(..)) => "Sent a picture".into(), _ => "Sent a file".into() } }).unwrap_or_default();
        let x = r.left() + 52.0;
        let w = r.width() - 52.0 - if dm.unread > 0 { 34.0 } else { 12.0 };
        let strong = on || dm.unread > 0;
        text_l(ui.painter(), pos2(x, r.center().y - 9.0), &title, font(14.5, if strong { W::S } else { W::M }), if strong { p.text } else { p.sub }, w);
        text_l(ui.painter(), pos2(x, r.center().y + 10.0), &sub, font(12.5, W::R), p.faint, w);
        if dm.unread > 0 { count_badge(ui.painter(), pos2(r.right() - 18.0, r.center().y), dm.unread, bg) }
        resp
    }

    fn home_list(&mut self, ui: &mut Ui) {
        let p = pal();
        let v = self.view();
        Frame::new().inner_margin(Margin { left: 10, right: 10, top: 12, bottom: 0 }).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (icon, name, to) in [(i::USERS, "Friends", View::Friends), (i::STOREFRONT, "App shelf", View::Store(None)), (i::LAMP, "Porchlight Plus", View::Plus)] {
                let on = v == to || (matches!(v, View::Store(_)) && matches!(to, View::Store(_)));
                let (r, resp) = row(ui, 38.0, on, name);
                ui.painter().text(pos2(r.left() + 20.0, r.center().y), Align2::CENTER_CENTER, icon, if on { ico_fill(19.0) } else { ico(19.0) }, if on { p.accent_text() } else { p.sub });
                text_l(ui.painter(), pos2(r.left() + 40.0, r.center().y), name, font(14.5, if on { W::S } else { W::M }), if on || resp.hovered() { p.text } else { p.sub }, r.width() - 60.0);
                if to == View::Friends && !self.d.incoming.is_empty() { count_badge(ui.painter(), pos2(r.right() - 18.0, r.center().y), self.d.incoming.len() as u32, if on { p.active } else { p.side }) }
                if resp.clicked() { self.go(to) }
                if resp.middle_clicked() { self.open_tab(to) }
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                label(ui, "Messages", 13.0, W::S, p.sub);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| if icon_btn_ex(ui, i::PLUS, 26.0, "New message", false, None).clicked() { self.modal = Modal_::NewDm });
            });
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for k in 0..self.d.dms.len() {
                    let resp = self.dm_row(ui, k, v == View::Dm(k), p.side);
                    if resp.clicked() { self.go(View::Dm(k)) }
                    if resp.middle_clicked() { self.open_tab(View::Dm(k)) }
                    resp.context_menu(|ui| {
                        if menu_item(ui, i::PLUS, "Open in a new tab", "", false).clicked() { self.open_tab(View::Dm(k)) }
                        if menu_item(ui, i::ARROW_SQUARE_OUT, "Open in a new window", "", false).clicked() { self.pop_out(View::Dm(k)) }
                        if menu_item(ui, i::PHONE, "Call", "", false).clicked() { self.go(View::Dm(k)); self.join(ui.ctx(), View::Dm(k)) }
                    });
                }
            });
        });
    }

    fn channel_list(&mut self, ui: &mut Ui, c: usize) {
        let p = pal();
        // header with banner
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::click());
        let resp = named(resp, Role::Button, "Community menu").on_hover_cursor(CursorIcon::PointingHand);
        let cr = CornerRadius { nw: 14, ..CornerRadius::ZERO };
        art::paint_scene(ui.painter(), r, self.d.comms[c].banner, cr);
        let shade = Rect::from_min_max(pos2(r.left(), r.top() + 26.0), r.max);
        ui.painter().add(Shape::gradient_rect(shade, Direction::TopDown, [alpha(p.side, 0.0), p.side]));
        ui.painter().add(Shape::gradient_rect(Rect::from_min_max(pos2(r.left(), r.top() + 52.0), r.max), Direction::TopDown, [alpha(p.side, 0.0), alpha(p.side, 0.9)]));
        let cm = &self.d.comms[c];
        let w = text_l(ui.painter(), pos2(r.left() + 14.0, r.bottom() - 28.0), &cm.name, font(18.5, W::D), p.text, r.width() - 60.0);
        ui.painter().text(pos2(r.left() + 24.0 + w, r.bottom() - 27.0), Align2::CENTER_CENTER, i::CARET_DOWN, ico(13.0), p.sub);
        let sub = format!("{} here now", cm.online);
        ui.painter().circle_filled(pos2(r.left() + 18.0, r.bottom() - 9.0), 3.5, p.leaf);
        text_l(ui.painter(), pos2(r.left() + 27.0, r.bottom() - 9.0), &sub, font(12.5, W::M), p.sub, 120.0);
        for k in 0..3 { ui.painter().text(pos2(r.right() - 48.0 + k as f32 * 15.0, r.bottom() - 9.0), Align2::CENTER_CENTER, i::LIGHTBULB, if k < cm.level() { ico_fill(14.0) } else { ico(14.0) }, if k < cm.level() { p.accent_text() } else { p.faint }); }
        Popup::menu(&resp).width(226.0).show(|ui| self.comm_menu(ui, c));

        Frame::new().inner_margin(Margin { left: 8, right: 8, top: 8, bottom: 0 }).show(ui, |ui| {
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let v = self.view();
                let now = art::now(ui.ctx());
                let (mut act, mut open, mut join, mut fold, mut del, mut drop_to) = (None, None, None, None, None, None);
                for g in 0..self.d.comms[c].groups.len() {
                    let (gname, gopen) = { let g = &self.d.comms[c].groups[g]; (g.name.clone(), g.open) };
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                    let resp = named(resp, Role::Button, &gname);
                    let col = if resp.hovered() { p.text } else { p.faint };
                    ui.painter().text(pos2(r.left() + 9.0, r.center().y + 3.0), Align2::CENTER_CENTER, if gopen { i::CARET_DOWN } else { i::CARET_RIGHT }, ico(11.0), col);
                    text_l(ui.painter(), pos2(r.left() + 20.0, r.center().y + 3.0), &gname, font(13.0, W::S), if resp.hovered() { p.text } else { p.sub }, r.width() - 60.0);
                    if ui.rect_contains_pointer(r) {
                        let br = Rect::from_center_size(pos2(r.right() - 14.0, r.center().y + 3.0), Vec2::splat(22.0));
                        let b = named(ui.interact(br, resp.id.with("+"), Sense::click()), Role::Button, "Add a channel");
                        ui.painter().text(br.center(), Align2::CENTER_CENTER, i::PLUS, ico(14.0), if b.hovered() { p.text } else { p.sub });
                        if b.clicked() { *self.i("newch_group") = g; self.modal = Modal_::NewChannel(c) }
                    }
                    if let Some(id) = resp.dnd_release_payload::<usize>() { drop_to = Some((*id, g, 0)) }
                    if resp.dnd_hover_payload::<usize>().is_some() { ui.painter().rect_filled(Rect::from_min_size(pos2(r.left(), r.bottom() - 1.0), vec2(r.width(), 2.0)), 1.0, p.accent); }
                    if resp.clicked() { fold = Some(g) }
                    for x in 0..self.d.comms[c].groups[g].chans.len() {
                        let ch = &self.d.comms[c].groups[g].chans[x];
                        let on = v == View::Chan(c, ch.id);
                        if !gopen && !on && ch.unread == 0 { continue }
                        let id = ch.id;
                        let unread = ch.unread > 0 && !ch.muted;
                        let (r, resp) = row(ui, 34.0, on, &ch.name);
                        let resp = resp.interact(Sense::click_and_drag());
                        resp.dnd_set_drag_payload(id);
                        let bg = if on { p.active } else if resp.hovered() { p.hover } else { p.side };
                        let live = !ch.voice.is_empty() || self.call.as_ref().is_some_and(|k| k.at == View::Chan(c, id));
                        let col = if on || unread || resp.hovered() { p.text } else if ch.muted { p.faint } else { p.sub };
                        ui.painter().text(pos2(r.left() + 19.0, r.center().y), Align2::CENTER_CENTER, ch.icon, if on || (live && ch.kind == ChanKind::Voice) { ico_fill(18.0) } else { ico(18.0) }, if on { p.accent_text() } else if live && ch.kind == ChanKind::Voice { p.leaf } else if unread { p.text } else { p.faint });
                        let is_app = matches!(ch.kind, ChanKind::App(_));
                        text_l(ui.painter(), pos2(r.left() + 36.0, r.center().y), &ch.name, font(14.5, if on || unread { W::S } else { W::M }), col, r.width() - 36.0 - if is_app || ch.mentions > 0 { 44.0 } else { 14.0 });
                        if ch.mentions > 0 { count_badge(ui.painter(), pos2(r.right() - 18.0, r.center().y), ch.mentions, bg) }
                        else if unread { ui.painter().circle_filled(pos2(r.right() - 16.0, r.center().y), 3.5, p.accent); }
                        else if is_app { ui.painter().text(pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, "app", font(11.0, W::S), p.faint); }
                        let voice = ch.kind == ChanKind::Voice;
                        if resp.clicked() { open = Some((View::Chan(c, id), false)); if voice { join = Some(View::Chan(c, id)) } }
                        if resp.middle_clicked() { open = Some((View::Chan(c, id), true)) }
                        if let Some(d) = resp.dnd_release_payload::<usize>() { drop_to = Some((*d, g, x)) }
                        if resp.dnd_hover_payload::<usize>().is_some_and(|d| *d != id) { ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width(), 2.0)), 1.0, p.accent); }
                        let muted = ch.muted;
                        resp.context_menu(|ui| {
                            if menu_item(ui, i::PLUS, "Open in a new tab", "", false).clicked() { open = Some((View::Chan(c, id), true)) }
                            if menu_item(ui, i::ARROW_SQUARE_OUT, "Open in a new window", "", false).clicked() { act = Some(View::Chan(c, id)) }
                            menu_sep(ui);
                            if menu_item(ui, if muted { i::BELL } else { i::BELL_SLASH }, if muted { "Unmute channel" } else { "Mute channel" }, "", false).clicked() { self.d.comms[c].chan_mut(id).unwrap().muted = !muted }
                            if menu_item(ui, i::LINK, "Copy link", "", false).clicked() { ui.ctx().copy_text(format!("porchlight://channel/{id}")); self.toast = Some(("Link copied".into(), ui.input(|i| i.time))) }
                            if menu_item(ui, i::LOCK_SIMPLE, "Who can see this", "", false).clicked() { *self.i("cset") = 2; self.page = Page::Community(c) }
                            menu_sep(ui);
                            if menu_item(ui, i::TRASH, "Delete channel", "", true).clicked() { del = Some(id) }
                        });
                        // people in voice
                        let ch = &self.d.comms[c].groups[g].chans[x];
                        if voice {
                            let mut who = ch.voice.clone();
                            let mine = self.call.as_ref().is_some_and(|k| k.at == View::Chan(c, id));
                            if mine { who.insert(0, ME) }
                            for w in who {
                                let nm = self.user(w).name.clone();
                                let (r, resp) = row(ui, 30.0, false, &nm);
                                let talk = self.talking(w, now, View::Chan(c, id));
                                let q = pos2(r.left() + 46.0, r.center().y);
                                if talk { ui.painter().circle_stroke(q, 12.0, Stroke::new(2.0, p.leaf)); }
                                avatar(ui.painter(), q, 10.0, &User { look: Cosmetics { frame: 0, animated: false, ..self.user(w).look.clone() }, ..self.user(w).clone() }, None);
                                let sharing = w == 10 || (w == ME && self.call.as_ref().is_some_and(|c| c.sharing.is_some()));
                                text_l(ui.painter(), pos2(r.left() + 63.0, r.center().y), &nm, font(13.5, W::M), if talk { p.text } else { p.sub }, r.width() - 110.0);
                                let mut x = r.right() - 14.0;
                                if sharing { ui.painter().text(pos2(x, r.center().y), Align2::CENTER_CENTER, i::MONITOR_PLAY, ico_fill(15.0), p.rose); x -= 19.0 }
                                if w == 8 || (w == ME && self.call.as_ref().is_some_and(|c| c.muted)) { ui.painter().text(pos2(x, r.center().y), Align2::CENTER_CENTER, i::MICROPHONE_SLASH, ico(14.0), p.faint); }
                                if resp.clicked() { self.show_profile(ui.ctx(), w, r.right_top()) }
                                self.person_menu(&resp, w, Some(c));
                            }
                        }
                    }
                    ui.add_space(6.0);
                }
                if let Some(g) = fold { let g = &mut self.d.comms[c].groups[g]; g.open = !g.open }
                if let Some(v) = join && self.call.as_ref().is_none_or(|k| k.at != v) { self.join(ui.ctx(), v) }
                if let Some((v, tab)) = open { if tab { self.open_tab(v) } else { self.go(v) } }
                if let Some(v) = act { self.pop_out(v) }
                if let Some(id) = del { let n = self.d.comms[c].chan(id).unwrap().name.clone(); self.modal = Modal_::Confirm(format!("Delete {n}?"), "Everything in it goes too. This cannot be undone.".into(), Act::DeleteChan(c, id)) }
                if let Some((id, g, x)) = drop_to {
                    let gs = &mut self.d.comms[c].groups;
                    let mut ch = None;
                    for q in gs.iter_mut() { if let Some(k) = q.chans.iter().position(|c| c.id == id) { ch = Some(q.chans.remove(k)); break } }
                    if let Some(ch) = ch { let n = gs[g].chans.len(); gs[g].chans.insert(x.min(n), ch) }
                }
                ui.add_space(10.0);
            });
        });
    }

    fn me_card(&mut self, ui: &mut Ui) {
        let p = pal();
        ui.spacing_mut().item_spacing.y = 6.0;
        if let Some(call) = &self.call {
            let at = call.at;
            let (_, name) = self.title(at);
            let place = Self::comm_of(at).map(|c| self.d.comms[c].name.clone()).unwrap_or("Direct call".into());
            let mut leave = false;
            Frame::new().fill(p.raised).corner_radius(12).inner_margin(Margin::same(9)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 38.0, 34.0), Sense::click());
                    let resp = named(resp, Role::Button, "Return to call").on_hover_cursor(CursorIcon::PointingHand);
                    ui.painter().text(pos2(r.left() + 9.0, r.top() + 9.0), Align2::CENTER_CENTER, i::WIFI_HIGH, ico_fill(15.0), p.leaf);
                    text_l(ui.painter(), pos2(r.left() + 22.0, r.top() + 9.0), &name, font(14.0, W::S), p.text, r.width() - 22.0);
                    text_l(ui.painter(), pos2(r.left() + 22.0, r.top() + 27.0), &place, font(12.5, W::R), p.sub, r.width() - 22.0);
                    if resp.clicked() { self.go(at) }
                    leave = icon_btn_ex(ui, i::PHONE_DISCONNECT, 32.0, "Leave call", false, Some(p.rose)).clicked();
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let c = self.call.as_mut().unwrap();
                    if icon_btn_ex(ui, if c.cam { i::VIDEO_CAMERA } else { i::VIDEO_CAMERA_SLASH }, 30.0, if c.cam { "Turn camera off" } else { "Turn camera on" }, c.cam, None).clicked() { c.cam = !c.cam }
                    if icon_btn_ex(ui, i::MONITOR_ARROW_UP, 30.0, "Share your screen", c.sharing.is_some(), None).clicked() { if c.sharing.is_some() { c.sharing = None; c.watching = None } else { self.modal = Modal_::ShareScreen } }
                    let c = self.call.as_mut().unwrap();
                    if icon_btn_ex(ui, i::WAVEFORM, 30.0, "Background noise removal", c.noise, None).clicked() { c.noise = !c.noise }
                });
            });
            if leave { self.leave_call() }
        }
        Frame::new().fill(p.raised).corner_radius(12).inner_margin(Margin::symmetric(8, 7)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 102.0, 38.0), Sense::click());
                let resp = named(resp, Role::Button, "Your profile and status").on_hover_cursor(CursorIcon::PointingHand);
                let me = self.user(ME);
                avatar(ui.painter(), pos2(r.left() + 18.0, r.center().y), 15.0, me, Some(p.raised));
                fancy(ui.painter(), pos2(r.left() + 42.0, r.center().y - 8.0), me.name.split(' ').next().unwrap_or(""), 14.0, &me.look, p.text, r.width() - 44.0);
                text_l(ui.painter(), pos2(r.left() + 42.0, r.center().y + 10.0), STATUSES.iter().find(|s| s.0 == me.status).unwrap().1, font(12.0, W::R), p.sub, r.width() - 44.0);
                Popup::menu(&resp).width(230.0).align(RectAlign::TOP_START).show(|ui| {
                    for (s, n) in STATUSES {
                        let w = ui.available_width();
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
                        let resp = named(resp, Role::MenuItem, n);
                        if resp.hovered() { ui.painter().rect_filled(r, 7.0, p.active); }
                        status_dot(ui.painter(), pos2(r.left() + 18.0, r.center().y), 5.0, s, if resp.hovered() { p.active } else { p.raised });
                        ui.painter().text(pos2(r.left() + 36.0, r.center().y), Align2::LEFT_CENTER, n, font(14.0, W::M), p.text);
                        if self.user(ME).status == s { ui.painter().text(pos2(r.right() - 14.0, r.center().y), Align2::CENTER_CENTER, i::CHECK, ico(15.0), p.accent_text()); }
                        if resp.clicked() { self.d.users[ME].status = s; ui.close() }
                    }
                    menu_sep(ui);
                    if menu_item(ui, i::PALETTE, "Edit profile", "", false).clicked() { *self.i("set") = 1; self.page = Page::Settings }
                    if menu_item(ui, i::USER_CIRCLE, "View profile", "", false).clicked() { self.show_profile(ui.ctx(), ME, r.right_top()) }
                    let s = self.prefs.streamer;
                    if menu_item(ui, i::BROADCAST, if s { "Turn off streamer mode" } else { "Turn on streamer mode" }, "", false).clicked() { self.prefs.streamer = !s }
                    menu_sep(ui);
                    if menu_item(ui, i::SIGN_OUT, "Sign out", "", true).clicked() { self.modal = Modal_::Confirm("Sign out?".into(), "Your tabs will be here when you come back.".into(), Act::SignOut) }
                });
                let (m, d) = self.call.as_ref().map(|c| (c.muted, c.deaf)).unwrap_or_default();
                if icon_btn_ex(ui, if m { i::MICROPHONE_SLASH } else { i::MICROPHONE }, 32.0, if m { "Unmute" } else { "Mute" }, false, if m { Some(p.rose) } else { None }).clicked() { if let Some(c) = &mut self.call { c.muted = !m } else { self.say(ui.ctx(), "Join a voice channel first") } }
                if icon_btn_ex(ui, if d { i::SPEAKER_SLASH } else { i::HEADPHONES }, 32.0, if d { "Undeafen" } else { "Deafen" }, false, if d { Some(p.rose) } else { None }).clicked() { if let Some(c) = &mut self.call { c.deaf = !d } else { self.say(ui.ctx(), "Join a voice channel first") } }
                if icon_btn(ui, i::GEAR_SIX, "Settings").clicked() { self.page = Page::Settings }
            });
        });
    }

    pub fn show_profile(&mut self, ctx: &Context, u: usize, at: Pos2) { self.profile = Some((u, at, ctx.viewport_id())) }

    pub fn person_menu(&mut self, resp: &Response, u: usize, c: Option<usize>) {
        resp.context_menu(|ui| {
            if menu_item(ui, i::USER_CIRCLE, "View profile", "", false).clicked() { self.show_profile(ui.ctx(), u, resp.rect.right_top()) }
            if u != ME {
                if menu_item(ui, i::CHAT_CIRCLE, "Message", "", false).clicked() { self.dm_with(u) }
                if menu_item(ui, i::PHONE, "Call", "", false).clicked() { self.dm_with(u); let v = self.view(); self.join(ui.ctx(), v) }
                menu_sep(ui);
                ui.set_max_width(MENU_W);
                label(ui, "Volume for you", 12.5, W::S, pal().sub);
                let v = self.volumes.entry(u).or_insert(1.0);
                ui.horizontal(|ui| { slider(ui, v, 0.0..=2.0, 140.0, "Volume"); label(ui, format!("{:.0}%", *v * 100.0), 12.5, W::M, pal().sub) });
                if let Some(c) = c {
                    menu_sep(ui);
                    if menu_item(ui, i::BOOT, "Remove from community", "", true).clicked() { let n = self.user(u).name.clone(); self.modal = Modal_::Confirm(format!("Remove {n}?"), "They can come back with a new invite.".into(), Act::Kick(c, u)) }
                    if menu_item(ui, i::GAVEL, "Ban", "", true).clicked() { let n = self.user(u).name.clone(); self.modal = Modal_::Confirm(format!("Ban {n}?"), "They will be removed and blocked from rejoining.".into(), Act::Ban(c, u)) }
                }
            }
        });
    }

    pub fn dm_with(&mut self, u: usize) {
        let k = self.d.dms.iter().position(|d| d.with == [u]).unwrap_or_else(|| { self.d.dms.push(Dm { with: vec![u], title: None, msgs: vec![], unread: 0 }); self.d.dms.len() - 1 });
        self.profile = None;
        self.go(View::Dm(k));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) { self.frame(ui) }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] { pal().rail.to_normalized_gamma_f32() }
}
