//! Application state, navigation and the window shell.
use crate::art;
use crate::data::*;
use crate::icons as i;
use crate::kit::*;
use crate::media::{Back, Med};
use crate::theme::*;
use eframe::egui::{self, *};

use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, serde::Serialize, serde::Deserialize)]
pub enum View { Friends, Dm(usize), Chan(usize, usize), Store(Option<usize>), Mod(usize), Blank,
    /// A friend without a conversation yet. Navigating here opens one.
    Person(usize) }

#[derive(Clone, Copy, PartialEq)]
pub enum Side { None, Members, Pins, Thread(usize), Chat }

#[derive(Clone, PartialEq)]
pub enum Modal_ {
    None, Create, Invite(usize), Switcher, NewChannel(usize), Media(Att0), Install(usize), Confirm(String, String, Act), ShareScreen, NewPoll(View), /// The server it is for, the window it was asked for in, and the chat that gets a card of it.
    NewEvent(Srv, u64, Option<View>), EventWhere(View), EditEvent(EventAt), NewCard(Srv, usize), NewDm, Leave(usize), Invited([u8; 32]), ShareEvent(EventAt), Access(usize, usize), MyRoles(usize), HandOver(usize), Find, Crop,
}
#[derive(Clone, PartialEq)]
pub struct Att0 { pub what: Med, pub caption: String }
#[derive(Clone, Copy, PartialEq)]
pub enum Act { DeleteMsg(View, usize), Kick(usize, usize), Ban(usize, usize), DeleteRole(usize, usize), DeleteChan(usize, usize), ClearChat(usize), Own(usize, usize), SignOut, RemoveApp(usize, AppKind), DeleteCard(Srv, usize), DeleteDoc(Srv, usize) }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page { App, Welcome, Settings, Community(usize) }

/// One place you can be, down to the section or item open on it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spot { pub page: Page, pub view: View, pub sub: usize }

/// Someone being dragged to another voice channel: community and person.
#[derive(Clone, Copy)]
pub struct Moving(pub usize, pub usize);
/// A channel or a card being dragged. Each has a type of its own, so one can't be taken for the other.
#[derive(Clone, Copy)]
pub struct ChanDrag(pub Srv, pub usize);
#[derive(Clone, Copy)]
pub struct CardDrag(pub Srv, pub usize);

/// Text just selected in a conversation: where, whose message it began in, and what it says.
pub struct Picked { pub v: View, pub salt: u8, pub msg: usize, pub by: usize, pub text: String, pub at: Pos2 }

/// Catches selected and copied text on its way out, to put emoji names back and to offer quoting.
#[derive(Default)]
pub struct Selected { pub text: Option<String>, /// A selection is being dragged in a conversation.
    pub live: bool }
impl Plugin for Selected {
    fn debug_name(&self) -> &'static str { "porchlight-selected" }
    fn output_hook(&mut self, ctx: &Context, out: &mut FullOutput) {
        for c in &mut out.platform_output.commands {
            match c {
                OutputCommand::CopyText(s) => *s = plain(s),
                OutputCommand::TextSelectionSettled(s) => { *s = plain(s); self.text = Some(s.clone()); ctx.request_repaint() }
                _ => {}
            }
        }
        if self.live && out.platform_output.cursor_icon == CursorIcon::Text { out.platform_output.cursor_icon = CursorIcon::Default }
    }
}

#[derive(Clone)]
pub struct Stroke_ { pub color: Color32, pub w: f32, pub pts: Vec<Pos2>, pub who: usize, /// Whose stream it is drawn on.
    pub on: usize, /// Straight corners, for boxes and arrows.
    pub hard: bool }
pub struct Ping { pub at: Pos2, pub born: f32, pub who: usize, pub on: usize }
pub struct Floater { pub name: &'static str, pub x: f32, pub born: f32 }

pub struct Call {
    pub at: View,
    pub since: f64,
    pub muted: bool,
    pub deaf: bool,
    /// Muted before deafening, so undeafening puts it back.
    pub was_muted: bool,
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
    pub live_on: usize,
    /// More streams shown next to `watching`, up to three.
    pub split: Vec<usize>,
    /// Streams in windows of their own.
    pub out: Vec<usize>,
    /// A private call takes the middle of the page, with the chat beside it. Otherwise it is a bar at the bottom.
    pub open: bool,
    /// What was on before going back, so forward can return to it.
    pub last: Option<(usize, Vec<usize>)>,
    /// Whoever spoke most recently.
    pub focus: usize,
    pub pings: Vec<Ping>,
    pub floaters: Vec<Floater>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub theme: usize, pub custom_bg: [u8; 3], pub custom_accent: [u8; 3], pub zoom: f32, pub compact: bool, pub reduce_motion: bool, pub lite: bool, pub role_colors: usize, pub gap: f32,
    pub input: f32, pub output: f32, /// How loud clips and voice messages are.
    pub media: f32, pub media_off: bool, pub ptt: bool, pub noise: usize, pub echo: bool, pub quality: usize, pub fps: usize, pub cam: String, pub cam_quality: usize, pub pointer: bool, pub even: bool, pub mic: String, pub speaker: String, /// Muted and deafened by my own hand, and muted before deafening. The next call starts like this.
    pub muted: bool, pub deaf: bool, pub was_muted: bool, pub mirror: bool, /// Drawing tools and people under a stream.
    pub shelf: bool,
    pub notify: usize, pub sounds: bool, pub flash: bool, pub quiet_on: bool, pub preview_text: bool,
    pub previews: bool, pub autoplay: bool, pub send_enter: usize, pub spell: bool,
    pub dm_who: usize, pub friend_who: usize, pub activity: bool, pub typing: bool, pub receipts: bool,
    pub streamer: bool, pub stream_hide: [bool; 4], pub overlay: bool, pub overlay_pos: usize, pub overlay_alpha: f32, /// The most that attachments from others may take up, in megabytes, and the same for single conversations by their
    /// number. 0 is no limit.
    /// The most a stream may send, in megabits a second. 0 leaves it open.
    pub up_limit: u32, /// Events I sent to other places.
    pub shares: Vec<crate::plans::Share>, pub room: u32, pub room_in: std::collections::BTreeMap<String, u32>, pub tray: bool, pub boot: bool, pub hw: bool, pub dev: bool, pub lang: usize,
}

impl Default for Prefs { fn default() -> Self { Prefs { shares: vec![], theme: 0, custom_bg: [40, 30, 52], custom_accent: [255, 140, 160], zoom: 1.0, compact: false, reduce_motion: false, lite: false, role_colors: 0, gap: 1.0, input: 0.8, output: 0.7, media: 0.8, media_off: false, ptt: false, noise: 2, echo: true, quality: 1, fps: 2, even: true, cam: String::new(), cam_quality: 0, pointer: true, mic: String::new(), speaker: String::new(), muted: false, deaf: false, was_muted: false, mirror: true, shelf: true, notify: 1, sounds: true, flash: true, quiet_on: true, preview_text: true, previews: true, autoplay: true, send_enter: 0, spell: true, dm_who: 1, friend_who: 1, activity: true, typing: true, receipts: false, streamer: false, stream_hide: [true, true, true, false], overlay: true, overlay_pos: 0, overlay_alpha: 0.85, up_limit: 0, room: 1024, room_in: Default::default(), tray: true, boot: false, hw: true, dev: false, lang: 0 } } }

pub struct App {
    pub d: Data,
    pub ctx: Context,
    /// Real friends, once somebody has moved in. Without it everyone is made up.
    pub live: Option<crate::live::Live>,
    #[cfg(windows)]
    pub tray: Option<tray_icon::TrayIcon>,
    pub page: Page,
    pub tabs: Vec<View>,
    pub cur: usize,
    pub popped: Vec<(u64, View)>,
    pub back: Vec<Spot>,
    pub fwd: Vec<Spot>,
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
    pub call: Option<Call>, /// The picture in the viewer, in full size once it is ready.
    pub large: Option<(u64, Option<std::sync::Arc<crate::media::Pic>>)>, pub shelf_at: f64, pub search: crate::views::find::Search, /// How tall messages turned out to be, for each place they are shown.
    pub rows: HashMap<egui::Id, crate::views::chat::Rows>, /// A link someone clicked, with where it really goes, until they say yes or no.
    pub leaving: Option<String>,
    pub eyes: crate::views::share::Eyes,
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
    /// A server to open once it has arrived.
    pub going: Option<[u8; 32]>, pub juke: crate::juke::Juke, /// When the last picture was drawn, by the computer's clock and by the window's.
    clock: Option<(std::time::Instant, f64)>, pub update: crate::update::Update, /// A picture being put in its frame.
    pub crop: Option<crate::views::crop::Crop>,
    
    pub shots: Option<crate::shots::Shots>,
    pub started: bool,
    pub next_pop: u64,
    /// This conversation should show its end, for a few more frames.
    pub bottom: Option<(View, u8)>,
    pub rail_w: f32,
    pub msg_w: f32,
    /// Set while drawing the floating chat so its widget ids differ from the main view's.
    pub salt: u8,
    pub float: Float,
    /// The event being written, and in which dialog. It is of no use to another one.
    pub ev: Option<(Modal_, crate::plans::Draft)>,
    /// The window being drawn: 0 for the main one, or the number of one that was popped out.
    pub win: u64,
    /// What is open in an app, by window and server, and the tag its board shows. Never the place in a list, because others change those.
    pub open: HashMap<(u64, Srv, AppKind), usize>, pub tags: HashMap<(u64, Srv), usize>,
    pub poll: Poll,
    /// Attachments chosen but not sent yet, per conversation.
    pub pending: HashMap<String, Vec<Att>>,
    pub tx: std::sync::mpsc::Sender<Back>,
    rx: std::sync::mpsc::Receiver<Back>,
    /// The view as of last frame. Any change to it is a step in the history.
    hist: Spot,
    /// Back and forward lists of each popped window.
    pub pop_hist: HashMap<u64, (Vec<View>, Vec<View>)>,
    naving: bool,
    entered: f64,
    /// A side mouse button being held or just let go: forward, where, label, release time.
    side_btn: Option<(bool, Pos2, String, Option<f64>)>,
    /// The docked conversation, if a side button went down over it.
    over_messages: Option<usize>,
    pub quiet: HashSet<usize>,
    pub silenced: HashSet<usize>,
    pub fx: Option<(usize, &'static str, f64)>,
    pub pip: Option<Pos2>,
    /// Open the picker of this message box on the next frame.
    pub open_pick: Option<(String, u8)>,
    /// The message box a voice message is being recorded in.
    pub rec: Option<(String, u8)>,
    pub rec_seen: bool,
    pub audio: crate::audio::Audio,
    /// Where the pointer went down in a conversation: view, copy of it, message and author.
    pub sel_from: Option<(View, u8, usize, usize)>,
    pub picked: Option<Picked>,
    /// The last message removed, so it can be put back.
    pub trash: Option<(View, usize, Msg, f64)>,
    /// The pointer moved far enough while pressed to count as selecting.
    pub sel_moved: bool,
    /// Quoted passages in unsent messages, and where they came from.
    pub quoted: HashMap<String, Vec<(String, usize)>>,
    /// First unread message of a conversation and how many followed, until marked as read.
    pub fresh: HashMap<View, (usize, usize)>,
    /// Scroll to this message, trying for a few frames while the list settles.
    pub jump_to: Option<(usize, u8)>,
    pub sug_open: bool,
    /// Trying out a role: community and role.
    pub as_role: Option<(usize, usize)>,
    /// Roles chosen for a channel that is being made.
    pub new_access: Vec<usize>,
    /// People who muted or deafened themselves, and people who stepped out of a call.
    pub hush: HashSet<usize>,
    pub deafs: HashSet<usize>,
    /// Deafened by someone who runs the place.
    pub shut: HashSet<usize>,
    /// Muted and deafened before a microphone test began.
    pub before_test: Option<(bool, bool)>,
    pub test_seen: bool,
    pub away: Vec<(View, usize)>,
    pub heard: Option<crate::views::voice::Heard>,
    pub next_act: (f64, usize),
    /// A clip with sound was drawn this frame.
    pub clip_seen: bool,
    pub no_sound: bool,
    glide: Option<Glide>,
    pasted: bool,
    pub paste_files: bool,
    /// Where pasted and dropped files go, and whether that box has the cursor.
    pub paste_to: Option<(String, bool)>,
}

/// Scrolling by holding the middle mouse button.
struct Glide { from: Pos2, at: Pos2, moved: bool }

/// The messages panel docked on the right, which can shrink to a draggable bubble.
#[derive(Default)]
pub struct Float { pub open: bool, pub bubble: bool, pub dm: Option<usize>, pub at: Option<Pos2>,
    /// Opened from the rail: keep the shortcut in place while its conversation is open.
    pub kept: Option<usize> }

pub const ME: usize = 0;

/// The cards at the bottom left stand on one grid: this far apart, and in the first row a round thing and the text.
const GAP: f32 = 8.0;
const FACE: f32 = 17.0;
const WORDS: f32 = 42.0;
fn card() -> Frame { Frame::new().fill(pal().raised).corner_radius(14).inner_margin(Margin::same(GAP as i8)) }
/// The first row, without the button at its end. That one goes into the second rect.
fn card_top(ui: &mut Ui, name: &str) -> (Rect, Rect, Response) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
    let (a, b) = r.split_left_right_at_x(r.right() - 32.0);
    let a = a.with_max_x(a.right() - 6.0);
    (a, Rect::from_center_size(b.center(), Vec2::splat(32.0)), named(ui.interact(a, Id::unique(name), Sense::click()), Role::Button, name).on_hover_cursor(CursorIcon::PointingHand))
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut a = Self::bare(&cc.egui_ctx);
        crate::door::know(cc);
        art::warm();
        if a.shots.is_none() {
            #[cfg(windows)]
            { a.tray = crate::door::tray(&cc.egui_ctx) }
            crate::door::listen(cc.egui_ctx.clone());
            if crate::live::lived_in() && let Err(e) = a.move_in(&cc.egui_ctx, "", None) { a.toast = Some((e, 0.0)) }
        }
        a
    }
    /// The window's insides, without a window.
    pub fn bare(ctx: &Context) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        install_fonts(ctx);
        ctx.add_plugin(Selected::default());
        apply(ctx, DUSK);
        let d = Data::demo();
        let porch = d.comms[0].groups[0].chans[1].id;
        let den = d.comms[1].groups[2].chans[0].id;
        let mut a = Self {
            page: Page::Welcome, tabs: vec![View::Chan(0, porch), View::Chan(1, den), View::Dm(0)], cur: 0, popped: vec![], back: vec![], fwd: vec![], last_chan: HashMap::new(), side: Side::Members, modal: Modal_::None,
            drafts: HashMap::new(), reply: HashMap::new(), editing: None, fmt_bar: false, picker_q: String::new(), picker_tab: 0, q: HashMap::new(), n: HashMap::new(), profile: None, call: None, large: None, shelf_at: 0.0, search: Default::default(), rows: HashMap::new(), leaving: None, eyes: Default::default(), volumes: HashMap::new(),
            prefs: Prefs::default(),
            toast: None, flash: None, installed: [(0, 0), (0, 2), (0, 5), (1, 1), (1, 3), (1, 5), (2, 4), (3, 5)].into(), saved_look: None, practice: None, lockdown: false,
            held: vec![("sunny_deals4u".into(), 0, "Account made today"), ("marlow.k".into(), 212, "Matches a removed member's avatar"), ("tessellate".into(), 1460, "Waiting on the welcome question")],
            console: vec![("Server started on port 24454".into(), 0), ("Teodor joined at the East Sluice".into(), 1), ("Ezra joined at the East Sluice".into(), 1), ("Autosave finished in 212 ms".into(), 0), ("Calla found an Oiled Lantern".into(), 1), ("Tick took 61 ms, running a little behind".into(), 2)],
            playing: (true, 0.0), going: None, juke: Default::default(), clock: None, update: Default::default(), crop: None, shots: crate::shots::Shots::from_env(), started: false, next_pop: 1, bottom: Some((View::Chan(0, porch), 3)), rail_w: 74.0, msg_w: 372.0, salt: 0, float: Float::default(), ev: None, win: 0, open: HashMap::new(), tags: HashMap::new(), poll: Poll { q: String::new(), opts: vec![], mine: None, until: String::new() }, pending: HashMap::new(), tx, rx, hist: Spot { page: Page::Welcome, view: View::Chan(0, porch), sub: 0 }, pop_hist: HashMap::new(), naving: false, entered: -9.0, side_btn: None, over_messages: None, quiet: HashSet::new(), silenced: HashSet::new(), fx: None, pip: None, open_pick: None, rec: None, rec_seen: false, audio: Default::default(), sel_from: None, picked: None, trash: None, sel_moved: false, quoted: HashMap::new(), fresh: HashMap::new(), jump_to: None, sug_open: false, as_role: None, new_access: vec![], hush: [8].into(), deafs: HashSet::new(), shut: HashSet::new(), before_test: None, test_seen: false, away: vec![], heard: None, next_act: (0.0, 0), clip_seen: false, no_sound: false, glide: None, pasted: false, paste_files: false, paste_to: None, d, ctx: ctx.clone(), live: None, #[cfg(windows)] tray: None,
        };
        a.last_chan.insert(0, porch);
        a
    }

    pub fn view(&self) -> View { self.tabs.get(self.cur).copied().unwrap_or(View::Blank) }
    pub fn user(&self, id: usize) -> &User { &self.d.users[id.min(self.d.users.len() - 1)] }
    pub fn say(&mut self, ctx: &Context, s: impl Into<String>) { self.toast = Some((s.into(), ctx.input(|i| i.time))); ctx.request_repaint(); }
    pub fn s(&mut self, k: &'static str) -> &mut String { self.q.entry(k).or_default() }
    pub fn i(&mut self, k: &'static str) -> &mut usize { self.n.entry(k).or_default() }

    pub fn to_end(&mut self, v: View) { self.bottom = Some((v, 3)) }
    pub fn go(&mut self, v: View) {
        if let View::Person(u) = v { return self.dm_with(u) }
        self.page = Page::App;
        let old = self.view();
        if old == v { return; }
        self.to_end(v);
        self.side = match (self.side, v) {
            (Side::None, _) => Side::None,
            _ => Side::Members,
        };
        if let Some(k) = self.tabs.iter().position(|t| *t == v) { self.cur = k } else if self.tabs.is_empty() { self.tabs.push(v); self.cur = 0 } else { self.tabs[self.cur] = v }
        self.seen(v);
    }
    pub fn open_tab(&mut self, v: View) {
        self.page = Page::App;
        if let Some(k) = self.tabs.iter().position(|t| *t == v) { self.cur = k } else { self.tabs.push(v); self.cur = self.tabs.len() - 1 }
        self.to_end(v);
        self.seen(v);
    }
    /// Which remembered number says what is open on this page, if any. Apps remember that for each server, see `lists`.
    fn sub_key(&self, page: Page, v: View) -> Option<&'static str> {
        Some(match (page, v) {
            (Page::Settings, _) => "set",
            (Page::Community(_), _) => "cset",
            (Page::Welcome, _) => return None,
            (_, View::Friends) => "friends",
            (_, View::Store(None)) => "store",
            _ => return None,
        })
    }
    /// The app on this page whose things are opened one at a time, and its server.
    fn lists(&self, page: Page, v: View) -> Option<(usize, AppKind)> {
        match (page, v) { (Page::App, View::Chan(c, ch)) => match self.d.comms.get(c)?.chan(ch)?.kind { ChanKind::App(a) if a.info().list.is_some() => Some((c, a)), _ => None }, _ => None }
    }
    /// The title of an app's thing by its number.
    fn item(&self, c: usize, a: AppKind, id: usize) -> Option<String> { a.info().list?(&self.d.comms[c].stuff).into_iter().find(|x| x.0 == id).map(|x| x.1.to_owned()) }
    pub fn spot(&self) -> Spot {
        let (page, view) = (self.page, self.view());
        Spot { page, view, sub: if let Some((c, a)) = self.lists(page, view) { self.on_item(c, a) } else { self.sub_key(page, view).and_then(|k| self.n.get(k)).copied().unwrap_or(0) } }
    }
    pub fn exists(&self, s: Spot) -> bool {
        let v = match s.view { View::Dm(k) => k < self.d.dms.len(), View::Chan(c, ch) => self.d.comms.get(c).is_some_and(|c| c.chan(ch).is_some()), View::Mod(c) => c < self.d.comms.len(), View::Person(_) => false, View::Blank => s.page != Page::App, _ => true };
        // 0 is an app with nothing in it.
        let sub = self.lists(s.page, s.view).is_none_or(|(c, a)| if s.sub == 0 { self.on_item(c, a) == 0 } else { self.item(c, a, s.sub).is_some() });
        v && sub && s.page != Page::Welcome && !matches!(s.page, Page::Community(c) if c >= self.d.comms.len())
    }
    pub fn spot_name(&self, s: Spot) -> String {
        if let Some((c, a)) = self.lists(s.page, s.view) && let Some(n) = self.item(c, a, s.sub) { return n }
        match (s.page, self.sub_key(s.page, s.view)) {
            (Page::Settings, _) => format!("Settings, {}", crate::views::settings::NAV[s.sub.min(crate::views::settings::NAV.len() - 1)].1),
            (Page::Community(c), _) => format!("{}, {}", self.d.comms[c].name, crate::views::community::NAV[s.sub.min(crate::views::community::NAV.len() - 1)].1),
            (_, Some("friends")) => ["Friends", "All friends", "Friend requests", "Blocked"][s.sub.min(3)].into(),
            _ => self.title(s.view).1,
        }
    }
    fn nav_target(&self, forward: bool) -> Option<Spot> {
        let cur = self.spot();
        (if forward { &self.fwd } else { &self.back }).iter().rev().copied().find(|v| *v != cur && self.exists(*v))
    }
    /// One history for the whole window, covering every page and what is open on it.
    pub fn nav(&mut self, forward: bool) {
        let Some(to) = self.nav_target(forward) else { return };
        let cur = self.spot();
        let list = if forward { &mut self.fwd } else { &mut self.back };
        while let Some(x) = list.pop() { if x == to { break } }
        if self.exists(cur) { if forward { self.back.push(cur) } else { self.fwd.push(cur) } }
        self.naving = true;
        self.page = to.page;
        if to.view != cur.view {
            if let Some(k) = self.tabs.iter().position(|t| *t == to.view) { self.cur = k } else { let k = self.cur; self.tabs[k] = to.view }
            if self.side == Side::Chat { self.side = Side::Members }
            self.seen(to.view);
        }
        if let Some((c, a)) = self.lists(to.page, to.view) { if to.sub != 0 { self.open_item(c, a, to.sub) } } else if let Some(k) = self.sub_key(to.page, to.view) { self.n.insert(k, to.sub); }
    }
    /// Notice every change of place, however it happened: links, tabs, sections, shortcuts or closing.
    fn track(&mut self, now: f64) {
        let v = self.spot();
        if v == self.hist { return }
        if !self.naving && self.exists(self.hist) {
            self.back.push(self.hist);
            if self.back.len() > 200 { self.back.remove(0); }
            self.fwd.clear();
        }
        self.naving = false;
        self.hist = v;
        self.entered = now;
    }

    /// What a side button will do from here.
    fn side_label(&self, forward: bool) -> String {
        let c = self.call.as_ref().filter(|c| c.at == self.view() && self.page == Page::App);
        if forward {
            if c.is_some_and(|c| c.watching.is_none() && c.last.is_some()) { return "Back to the stream".into() }
        } else {
            if self.modal != Modal_::None || self.profile.is_some() { return "Close".into() }
            if self.over_messages.is_some() { return "All messages".into() }
            if let Some(c) = c { if c.full { return "Leave full screen".into() } if (c.open || !matches!(c.at, View::Dm(_))) && !c.split.is_empty() { return "One stream".into() } if (c.open || !matches!(c.at, View::Dm(_))) && c.watching.is_some() { return "Everyone".into() } if c.open { return "Small call".into() } }
        }
        self.nav_target(forward).map(|v| self.spot_name(v)).unwrap_or(if forward { "Nothing ahead".into() } else { "Nothing to go back to".into() })
    }
    fn side_go(&mut self, forward: bool) {
        let v = self.view();
        let app = self.page == Page::App;
        if !forward && self.modal != Modal_::None { self.modal = Modal_::None; self.ev = None; return }
        if !forward && self.profile.is_some() { self.profile = None; return }
        if !forward && self.over_messages.is_some() { self.float.dm = None; return }
        if let Some(c) = self.call.as_mut().filter(|c| app && c.at == v) {
            if forward && (c.open || !matches!(c.at, View::Dm(_))) && c.watching.is_none() && let Some((a, b)) = c.last.take() { c.watching = Some(a); c.split = b; return }
            if !forward && c.full { c.full = false; return }
            // A private call in its bar has no pages of its own to go back through.
            let small = matches!(c.at, View::Dm(_)) && !c.open;
            if !forward && !small && let Some(w) = c.watching { if !c.split.is_empty() { c.split.clear() } else { c.last = Some((w, vec![])); c.watching = None } return }
            if !forward && c.open { c.open = false; return }
        }
        self.nav(forward);
    }
    /// Side buttons act when released, like a click. Moving well away first cancels.
    fn side_buttons(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        for (b, f) in [(PointerButton::Extra1, false), (PointerButton::Extra2, true)] {
            let (down, up, at) = ctx.input(|i| (i.pointer.button_pressed(b), i.pointer.button_released(b), i.pointer.latest_pos().unwrap_or_default()));
            if down {
                self.over_messages = self.float.dm.filter(|_| self.page == Page::App && self.float.open && !self.float.bubble && at.x > ctx.content_rect().right() - self.msg_w && at.y > 46.0);
                Popup::close_all(ctx);
                let l = self.side_label(f); self.side_btn = Some((f, at, l, None))
            }
            if up && let Some((g, from, _, None)) = self.side_btn.clone() && g == f {
                if (at - from).length() < 90.0 { self.side_go(f); if let Some(s) = &mut self.side_btn { s.3 = Some(now) } } else { self.side_btn = None }
            }
        }
        let Some((f, _, text, done)) = &self.side_btn else { return };
        let t = done.map(|d| ((now - d) / 0.55) as f32).unwrap_or(0.0);
        if t >= 1.0 { self.side_btn = None; return }
        ctx.request_repaint();
        let p = pal();
        let q = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("side_btn")));
        let a = (1.0 - ((t - 0.45) / 0.55).max(0.0)).powi(2);
        let scr = ctx.content_rect();
        let g = q.layout_no_wrap(text.clone(), font(14.5, W::S), p.text);
        let w = g.size().x + 62.0;
        let push = if done.is_some() { 10.0 * (t * 6.0).min(1.0) } else { 0.0 };
        let r = Rect::from_min_size(pos2(if *f { scr.right() - w - 14.0 + push } else { scr.left() + 14.0 - push }, scr.center().y - 22.0), vec2(w, 44.0));
        q.rect_filled(r, 14.0, alpha(if done.is_some() { p.accent } else { p.raised }, a));
        q.rect_stroke(r, 14.0, Stroke::new(1.5, alpha(p.accent, a)), StrokeKind::Inside);
        let ink = alpha(if done.is_some() { p.accent_ink } else { p.text }, a);
        let (ax, tx) = if *f { (r.right() - 23.0, r.left() + 18.0) } else { (r.left() + 23.0, r.left() + 42.0) };
        q.text(pos2(ax, r.center().y), Align2::CENTER_CENTER, if *f { i::ARROW_RIGHT } else { i::ARROW_LEFT }, ico(20.0), ink);
        q.galley_with_override_text_color(pos2(tx, r.center().y - g.size().y * 0.5), g, ink);
    }

    /// Remember where the unread part of a conversation starts.
    fn mark_new(&mut self, v: View, n: u32) {
        self.fresh.remove(&v);
        // Enough of it has to be there to find the place.
        if self.real() && n > 0 { self.widen(v, n as usize + 40) }
        let m = match v { View::Dm(k) => &self.d.dms[k].msgs, View::Chan(c, ch) => match self.d.comms[c].chan(ch) { Some(x) => &x.msgs, None => return }, _ => return };
        let all = n as usize;
        let n = all.min(m.len());
        if n > 0 { let id = m[m.len() - n].id; self.fresh.insert(v, (id, all)); }
    }

    pub fn seen(&mut self, v: View) {
        match v {
            View::Chan(c, ch) => {
                self.last_chan.insert(c, ch);
                let n = self.d.comms[c].chan(ch).map_or(0, |x| x.unread);
                self.mark_new(v, n);
                if let Some(x) = self.d.comms[c].chan_mut(ch) { x.unread = 0; x.mentions = 0 }
            }
            View::Dm(k) => { let n = self.d.dms[k].unread; self.mark_new(v, n); self.d.dms[k].unread = 0 }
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
        self.carry(0, self.next_pop);
        self.popped.push((self.next_pop, v));
        self.next_pop += 1;
    }
    pub fn go_comm(&mut self, c: usize) {
        let ch = self.last_chan.get(&c).copied().filter(|x| self.sees(c, *x)).or_else(|| self.d.comms[c].groups.iter().flat_map(|g| &g.chans).find(|x| x.kind != ChanKind::Voice && self.sees(c, x.id)).map(|x| x.id));
        if let Some(ch) = ch { self.go(View::Chan(c, ch)) }
    }

    pub fn title(&self, v: View) -> (&'static str, String) {
        match v {
            View::Friends => (i::USERS, "Friends".into()),
            View::Dm(k) => (i::CHAT_CIRCLE, self.dm_title(k)),
            View::Chan(c, ch) => self.d.comms[c].chan(ch).map(|x| (x.icon, x.name.clone())).unwrap_or((i::HASH, "Removed channel".into())),
            View::Store(None) => (i::STOREFRONT, "App shelf".into()),
            View::Store(Some(k)) => crate::apps::on_shelf(k).map_or((i::STOREFRONT, "App shelf".into()), |a| (a.icon, a.name.into())),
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
        c.and_then(|c| self.d.comms[c].role_of(u)).map(|r| if p.dark { r.color } else { mix(r.color, Color32::BLACK, 0.5) }).unwrap_or(p.text)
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
        if st || stb { let n = self.tabs.len(); self.cur = if stb { (self.cur + n - 1) % n } else { (self.cur + 1) % n }; let v = self.view(); self.to_end(v) }
        if new { let v = self.view(); self.pop_out(v) }
        if comma { self.page = Page::Settings }
        if self.trash.is_some() && ctx.memory(|m| m.focused().is_none()) && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z)) { self.undo_remove() }
        if mute { self.toggle_mute() } if deaf { self.toggle_deaf() }
        if self.page == Page::App && matches!(self.modal, Modal_::None | Modal_::Find | Modal_::Switcher) && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) { self.open_find() }
        if esc && self.modal == Modal_::None && !Popup::is_any_open(ctx) {
            if self.profile.is_some() { self.profile = None } else if self.call.as_ref().is_some_and(|c| c.full) { self.call.as_mut().unwrap().full = false } else if matches!(self.page, Page::Settings | Page::Community(_)) { self.page = Page::App }
            else if self.editing.is_some() || std::mem::take(&mut self.sug_open) || self.picked.is_some() {}
            else { let v = self.view(); if self.fresh.remove(&v).is_some() { self.to_end(v); self.say(ctx, "Marked as read") } }
        }
    }

    /// Everything but drawing, for a window that nobody can see. The clock and the focus are those of the last picture, so
    /// they are put right first, or nothing would ever be due and every message would count as read.
    pub fn unseen(&mut self, ctx: &Context) {
        if let Some((t, at)) = self.clock { ctx.input_mut(|i| { i.time = at + t.elapsed().as_secs_f64(); i.focused = false }) }
        self.live_frame(ctx);
    }

    // ---------------------------------------------------------------- shell
    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.clock = Some((std::time::Instant::now(), ctx.input(|i| i.time)));
        let p = self.palette();
        if !self.started || p != pal() { apply(&ctx, p); self.started = true }
        if (ctx.zoom_factor() - self.prefs.zoom).abs() > 0.001 { ctx.set_zoom_factor(self.prefs.zoom) }
        crate::door::keep_keys();
        self.keys(&ctx);
        self.paste_to = None;
        set_people(self.d.users.iter().map(|u| u.handle.clone()));
        if let Some(e) = self.audio.error() { if e.contains("speakers") { self.no_sound = true } else { self.rec = None } self.say(&ctx, e) }
        self.audio.choose(crate::audio::Choice { mic: self.prefs.mic.clone(), speaker: self.prefs.speaker.clone(), wish: crate::clean::Wish { echo: self.prefs.echo, noise: [crate::clean::Noise::Off, crate::clean::Noise::Light, crate::clean::Noise::Strong][self.prefs.noise], even: self.prefs.even }, mic_gain: self.prefs.input * 1.25 });
        self.live_frame(&ctx);
        self.eyes(&ctx);
        self.selecting(&ctx);
        self.rec_seen = false;
        while let Ok(b) = self.rx.try_recv() {
            match b { Back::Chosen(what, r) => self.chosen(&ctx, what, r), Back::Look(what, r) => self.new_look(&ctx, what, r), Back::Files(key, list) => self.attach(&ctx, key, list), Back::Note(s) => self.say(&ctx, s), Back::Opened(k, h, a) => self.opened(&ctx, k, h, a), Back::Face(h, p) => self.face_opened(h, p), Back::MyFace(r) => self.my_face(&ctx, r), Back::Song(r) => self.song_found(&ctx, r), Back::Update(h) => self.update.heard(h), Back::Offered(h) => self.offered(&ctx, *h), Back::Large(id, p) => if self.large.as_ref().is_some_and(|l| l.0 == id) { self.large = Some((id, Some(p))) }, Back::Room(u) => self.roomed(u), Back::Hits(run, list, done) => self.search.heard(run, list, done) }
        }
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
                    self.messages_panel(ui);
                    self.rail(ui);
                    self.sidebar(ui);
                    let v = self.view();
                    CentralPanel::no_frame().frame(Frame::new().fill(p.main)).show(ui, |ui| {
                        // A short fade says "this is a new place" without holding anyone up.
                        let k = ((ui.input(|i| i.time) - self.entered) / 0.18) as f32;
                        if p.motion && k < 1.0 { ui.set_opacity(0.15 + 0.85 * (1.0 - (1.0 - k.max(0.0)).powi(2))); ui.ctx().request_repaint() }
                        self.body(ui, v, false)
                    });
                    self.rail_handle(ui);
                    self.messages_handle(ui);
                }
                self.message_bubble(&ctx);
            }
        }
        self.track(ctx.input(|i| i.time));
        self.pop_windows(&ctx);
        self.stream_windows(&ctx);
        self.pip(&ctx);
        if !std::mem::take(&mut self.test_seen) && self.before_test.is_some() { self.mic_test(false) }
        self.voice_rules(&ctx);
        self.call_sounds(&ctx);
        self.overlays(&ctx);
        self.modals(&ctx);
        self.leave_question(&ctx);
        self.take_input_files(&ctx);
        self.glide_mark(&ctx);
        self.seat_juke(&ctx);
        // Closing keeps it running by the clock, so messages and calls still arrive.
        if crate::door::QUIT.load(std::sync::atomic::Ordering::Relaxed) { ctx.send_viewport_cmd(ViewportCommand::Close) }
        else if ctx.input(|i| i.viewport().close_requested()) && self.live.is_some() && self.prefs.tray && crate::door::hide() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        if self.page != Page::Welcome { self.side_buttons(&ctx) }
        if !std::mem::take(&mut self.clip_seen) && self.audio.current().is_some_and(|x| x >= crate::views::chat::CLIP) { self.audio.pause() }
        if self.picked.is_some() && ctx.input(|i| i.key_pressed(Key::Escape)) { self.picked = None }
        if let Some((_, n)) = &mut self.jump_to { if *n == 0 { self.jump_to = None } else { *n -= 1; ctx.request_repaint() } }
        // Never keep listening once the message box is out of sight. What was said so far is kept.
        if self.rec.is_some() && !self.rec_seen { self.audio.stop() }
        if let Some((_, n)) = &mut self.bottom { if *n == 0 { self.bottom = None } else { *n -= 1; ctx.request_repaint() } }
        if let Some(mut s) = self.shots.take() { s.tick(&ctx, self); self.shots = Some(s) }
    }

    /// Follow text selection in conversations.
    fn selecting(&mut self, ctx: &Context) {
        let sel = ctx.plugin::<Selected>();
        let done = sel.lock().text.take();
        let (press, far) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down() && i.pointer.press_origin().zip(i.pointer.latest_pos()).is_some_and(|(a, b)| a.distance(b) > 5.0)));
        if press { self.sel_from = None; self.sel_moved = false }
        self.sel_moved |= far;
        if let Some(text) = done && let Some((v, salt, msg, by)) = self.sel_from && self.sel_moved && !text.trim().is_empty() {
            let at = ctx.input(|i| i.pointer.latest_pos()).unwrap_or_default();
            self.picked = Some(Picked { v, salt, msg, by, text, at });
        }
        sel.lock().live = self.sel_from.is_some() && ctx.input(|i| i.pointer.primary_down());
    }

    /// Put words into the message box as a quote, ready to be answered.
    pub fn quote(&mut self, ctx: &Context, v: View, msg: usize, by: usize, text: &str) {
        let name = self.user(by).name.clone();
        let mut q = format!("> **{name}**\n");
        // Picking up the name along with the words should not say it twice.
        for l in text.lines().map(str::trim).filter(|l| !l.is_empty() && *l != name) { q += &format!("> {}\n", l.trim_start_matches("> ")) }
        let key = self.key(v);
        self.quoted.entry(key.clone()).or_default().push((q.trim_end().to_owned(), msg));
        let d = self.drafts.entry(key.clone()).or_default();
        d.insert_str(0, &q);
        let n = d.chars().count();
        self.picked = None;
        let id = Id::unique(("draft", key, self.salt));
        caret(ctx, id, n);
        ctx.memory_mut(|m| m.request_focus(id));
    }

    /// Keepers can remove other people's messages. Everyone can remove their own.
    pub fn may_remove(&self, c: Option<usize>, m: &Msg) -> bool {
        m.by == ME || c.is_some_and(|c| self.can(c, "Pin and remove messages"))
    }
    pub fn remove_msg(&mut self, ctx: &Context, v: View, id: usize) {
        if let Some(k) = self.to(v) { return self.remove_live(ctx, k, id) }
        if let Some(k) = self.msgs(v).iter().position(|m| m.id == id) { let m = self.msgs_mut(v).remove(k); self.trash = Some((v, k, m, ctx.input(|i| i.time))) }
    }
    pub fn undo_remove(&mut self) {
        if let Some((v, k, m, _)) = self.trash.take() { let l = self.msgs_mut(v); l.insert(k.min(l.len()), m) }
    }

    /// The marker shown where a middle-button scroll began.
    fn glide_mark(&self, ctx: &Context) {
        let Some(g) = &self.glide else { return };
        if !g.moved { return }
        let p = pal();
        let q = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("glide")));
        q.circle_filled(g.from, 17.0, p.raised);
        q.circle_stroke(g.from, 17.0, Stroke::new(1.5, p.accent));
        q.circle_filled(g.from, 2.5, p.text);
        let d = g.at - g.from;
        let flat = d.x.abs() > d.y.abs() * 1.5;
        for (icon, o, on) in if flat { [(i::CARET_LEFT, vec2(-10.0, 0.0), d.x < -7.0), (i::CARET_RIGHT, vec2(10.0, 0.0), d.x > 7.0)] } else { [(i::CARET_UP, vec2(0.0, -10.0), d.y < -7.0), (i::CARET_DOWN, vec2(0.0, 10.0), d.y > 7.0)] } {
            q.text(g.from + o, Align2::CENTER_CENTER, icon, ico(11.0), if on { p.accent_text() } else { p.faint });
        }
        ctx.set_cursor_icon(CursorIcon::AllScroll);
    }

    fn pop_windows(&mut self, ctx: &Context) {
        let list = std::mem::take(&mut self.popped);
        for (id, mut v) in list {
            let (_, name) = self.title(v);
            self.win = id;
            let mut v0 = v;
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
                // Popped windows keep their own back and forward.
                let before = v0;
                if before != v { let h = self.pop_hist.entry(id).or_default(); h.0.push(before); h.1.clear() }
                let (b, f) = ui.input(|i| (i.pointer.button_released(PointerButton::Extra1), i.pointer.button_released(PointerButton::Extra2)));
                if b || f {
                    let h = self.pop_hist.entry(id).or_default();
                    let to = if f { h.1.pop() } else { h.0.pop() };
                    if let Some(to) = to { if f { h.0.push(v) } else { h.1.push(v) } v = to }
                }
                v0 = v;
                let cx = ui.ctx().clone();
                self.overlays(&cx);
                if cx.input(|i| i.viewport().close_requested()) { keep = false }
            });
            self.win = 0;
            if dock { self.carry(id, 0); self.open_tab(v) } else if keep { self.popped.push((id, v)) }
            if dock || !keep { self.pop_hist.remove(&id); self.open.retain(|k, _| k.0 != id); self.tags.retain(|k, _| k.0 != id) }
        }
    }

    /// Contents of a tab or popped window. Returns true if a popped window asks to dock again.
    pub fn body(&mut self, ui: &mut Ui, v: View, popped: bool) -> bool {
        match v {
            View::Friends => { self.friends(ui); false }
            View::Store(k) => { self.store(ui, k); false }
            View::Mod(c) => { self.watch(ui, c); false }
            View::Blank | View::Person(_) => { self.blank(ui); false }
            View::Dm(k) if k >= self.d.dms.len() => { self.blank(ui); false }
            View::Chan(c, ch) if self.d.comms[c].chan(ch).is_none() => { self.blank(ui); false }
            View::Chan(c, ch) if !self.sees(c, ch) => { ui.add_space(60.0); empty(ui, i::LOCK_SIMPLE, "This channel is private", "It is only open to some roles, and yours isn't one of them."); false }
            _ => self.channel(ui, v, popped),
        }
    }

    fn tab_strip(&mut self, ui: &mut Ui) {
        let p = pal();
        Panel::top("tabs").exact_size(46.0).frame(Frame::new().fill(p.rail)).show_separator_line(false).show(ui, |ui| {
            let full = ui.max_rect();
            at(ui, UiBuilder::new().max_rect(Rect::from_min_max(pos2(full.left() + 12.0, full.top()), pos2(full.left() + 80.0, full.bottom()))).layout(Layout::left_to_right(Align::Center)), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if icon_btn_if(ui, !self.back.is_empty(), i::ARROW_LEFT, 29.0, "Back").clicked() { self.nav(false) }
                if icon_btn_if(ui, !self.fwd.is_empty(), i::ARROW_RIGHT, 29.0, "Forward").clicked() { self.nav(true) }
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
            if let Some(k) = select && k < self.tabs.len() && self.cur != k { self.cur = k; let v = self.view(); self.to_end(v); self.seen(v); if self.side == Side::Chat { self.side = Side::Members } }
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
                // With names, the backgrounds nearly touch, like those of any other list.
                let (tall, gap) = if named_rail { (60.0, 2.0) } else { (52.0, 8.0) };
                ui.spacing_mut().item_spacing.y = gap;
                ui.add_space(8.0);
                let v = self.view();
                let home = matches!(v, View::Friends | View::Dm(_) | View::Store(_));
                // One place in the rail: where its picture goes, and how lit it is. The bar at the edge is long for the open
                // one and short under the pointer. What is left of it without either says that something is new.
                let tile = |ui: &mut Ui, on: bool, fresh: bool, name: &str| {
                    let (r, resp) = ui.allocate_exact_size(vec2(rw, tall), Sense::click());
                    let resp = named(resp, Role::Button, name).on_hover_cursor(CursorIcon::PointingHand);
                    let k = ui.ctx().animate_bool_with_time(resp.id, on || resp.hovered(), 0.12);
                    let lit = ui.ctx().animate_bool_with_time(resp.id.with("on"), on, 0.12);
                    let long = ui.ctx().animate_value_with_time(resp.id.with("bar"), if on { 34.0 } else if resp.hovered() { 16.0 } else if fresh { 8.0 } else { 0.0 }, 0.12);
                    if named_rail && k > 0.0 { ui.painter().rect_filled(Rect::from_min_max(pos2(r.left() + 9.0, r.top()), pos2(r.right() - 8.0, r.bottom())), 13.0, alpha(p.raised, k * (0.6 + 0.3 * lit))); }
                    if long > 0.5 { ui.painter().rect_filled(Rect::from_min_max(pos2(r.left(), r.center().y - long * 0.5), pos2(r.left() + 4.0, r.center().y + long * 0.5)), CornerRadius { nw: 0, sw: 0, ne: 4, se: 4 }, mix(p.text, p.accent, lit)); }
                    (Rect::from_center_size(pos2(r.left() + 37.0, r.center().y), vec2(44.0, 49.0)), resp, k)
                };
                let caption = |ui: &Ui, t: Rect, a: &str, b: &str, on: bool| if named_rail {
                    let (x, w) = (t.left() + 57.0, rw - 88.0);
                    text_l(ui.painter(), pos2(x, t.center().y - if b.is_empty() { 0.0 } else { 9.0 }), a, font(14.5, W::S), if on { p.text } else { p.sub }, w);
                    if !b.is_empty() { text_l(ui.painter(), pos2(x, t.center().y + 10.0), b, font(12.5, W::R), p.faint, w); }
                };
                let dm_unread: u32 = self.d.dms.iter().map(|d| d.unread).sum();
                let (t, r, k) = tile(ui, home, false, "Home");
                let t = Rect::from_center_size(t.center(), Vec2::splat(44.0));
                ui.painter().rect_filled(t, 14.0, if home { p.accent } else { mix(p.raised, p.active, k) });
                ui.painter().text(t.center(), Align2::CENTER_CENTER, i::HOUSE, if home { ico_fill(23.0) } else { ico(23.0) }, if home { p.accent_ink } else { mix(p.sub, p.text, k) });
                if dm_unread > 0 { count_badge(ui.painter(), t.right_bottom() - vec2(3.0, 5.0), dm_unread, p.rail) }
                caption(ui, t, "Home", "", home);
                if r.clicked() { self.go(View::Friends) }
                r.on_hover_text("Home and messages");
                for k in self.rail_dms() {
                    let name = self.dm_title(k);
                    let (t, resp, h) = tile(ui, v == View::Dm(k), false, &format!("Messages from {name}"));
                    let c = t.center();
                    let dm = &self.d.dms[k];
                    if dm.with.len() > 1 {
                        for (n, o) in [vec2(-8.0, -6.0), vec2(8.0, 6.0)].into_iter().enumerate() { ui.painter().circle_filled(c + o, 17.0, p.rail); art::paint_avatar(ui.painter(), c + o, 15.0, self.user(dm.with[n]).seed, 0, false); }
                    } else { avatar(ui.painter(), c, 20.0 + 1.5 * h, self.user(dm.with[0]), None) }
                    if dm.unread > 0 { count_badge(ui.painter(), c + vec2(18.0, 17.0), dm.unread, p.rail) }
                    caption(ui, t, &name, &match dm.unread { 0 => "Open now".to_owned(), 1 => "1 new message".into(), n => format!("{n} new messages") }, true);
                    if resp.clicked() { self.float.kept = Some(k); self.go(View::Dm(k)) }
                    if resp.middle_clicked() { self.open_tab(View::Dm(k)) }
                    resp.context_menu(|ui| {
                        if menu_item(ui, i::SIDEBAR_SIMPLE, "Open in side panel", "", false).clicked() { self.float.open = true; self.float.bubble = false; self.float.dm = Some(k); self.to_end(View::Dm(k)) }
                        if menu_item(ui, i::CHECKS, "Mark as read", "", false).clicked() { self.d.dms[k].unread = 0 }
                        if menu_item(ui, i::BROOM, "Clear chat", "", true).clicked() { *self.i("clear_both") = 0; self.modal = Modal_::Confirm(String::new(), String::new(), Act::ClearChat(k)) }
                    });
                    if !named_rail { resp.on_hover_text(name); }
                }
                let (r, _) = ui.allocate_exact_size(vec2(74.0, 19.0 - 2.0 * gap), Sense::hover());
                ui.painter().rect_filled(Rect::from_center_size(pos2(r.left() + 37.0, r.center().y), vec2(28.0, 2.0)), 1.0, p.line);
                for c in 0..self.d.comms.len() {
                    let on = Self::comm_of(v) == Some(c);
                    let name = self.d.comms[c].name.clone();
                    let (t, r, k) = tile(ui, on, self.d.comms[c].unread() && self.d.comms[c].mentions() == 0, &name);
                    let cm = &self.d.comms[c];
                    let q = ui.painter();
                    comm_icon(q, t, cm, 23.0, if cm.muted { 0.5 } else { 0.22 } * (1.0 - k));
                    let m = cm.mentions();
                    if m > 0 { count_badge(q, t.right_bottom() - vec2(3.0, 5.0), m, p.rail) }
                    let talks = self.voices(c);
                    if !talks.is_empty() {
                        let q0 = t.right_top() + vec2(-4.0, 7.0);
                        q.circle_filled(q0, 9.0, p.rail);
                        q.circle_filled(q0, 7.0, p.leaf);
                        q.text(q0, Align2::CENTER_CENTER, i::SPEAKER_HIGH, ico_fill(9.0), ink_on(p.leaf));
                    }
                    let song = self.juke_plays(c).map(|x| (x.0.to_owned(), x.1));
                    let tuned = self.tuned_in(c);
                    if song.is_some() {
                        let q0 = t.left_top() + vec2(4.0, 7.0);
                        q.circle_filled(q0, 9.0, p.rail);
                        // Lit where I listen myself. There is only one of those, however many others play.
                        q.circle_filled(q0, 7.0, if tuned { p.accent } else { p.active });
                        q.text(q0, Align2::CENTER_CENTER, i::MUSIC_NOTE, ico_fill(9.5), if tuned { p.accent_ink } else { p.sub });
                    }
                    let n: usize = talks.iter().map(|t| t.1.len()).sum();
                    caption(ui, t, &name, &if n > 0 { format!("{} here, {n} in voice", self.d.comms[c].online) } else { format!("{} here now", self.d.comms[c].online) }, on);
                    if r.clicked() { self.go_comm(c) }
                    r.context_menu(|ui| self.comm_menu(ui, c));
                    if !named_rail || n > 0 || song.is_some() { r.on_hover_ui(|ui| {
                        let cm = &self.d.comms[c];
                        ui.spacing_mut().item_spacing.y = 4.0;
                        label(ui, &cm.name, 14.0, W::B, p.text);
                        label(ui, format!("{} here now", cm.online), 12.5, W::R, p.sub);
                        if let Some((title, n)) = &song { ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(icf(i::MUSIC_NOTE, 13.0, p.accent_text()));
                            label(ui, title.chars().take(40).collect::<String>(), 13.0, W::S, p.text);
                            label(ui, match *n { 1 if tuned => "you're listening".to_owned(), n if tuned => format!("you and {} more", n - 1), n => format!("{n} listening") }, 13.0, W::M, p.sub);
                        }); }
                        for (name, who) in &talks { ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(icf(i::SPEAKER_HIGH, 13.0, p.leaf));
                            label(ui, name, 13.0, W::S, p.text);
                            label(ui, who.len().to_string(), 13.0, W::M, p.sub);
                            let (r, _) = ui.allocate_exact_size(vec2(14.0 + who.len().min(5) as f32 * 13.0, 22.0), Sense::hover());
                            for (k, u) in who.iter().take(5).enumerate() { let c = pos2(r.left() + 11.0 + k as f32 * 13.0, r.center().y); ui.painter().circle_filled(c, 10.0, p.raised); art::paint_avatar(ui.painter(), c, 8.5, self.user(*u).seed, 0, false); }
                        }); }
                    }); }
                }
                let (t, r, h) = tile(ui, false, false, "Create or import a community");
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
        if self.can(c, "Invite people") && menu_item(ui, i::USER_PLUS, "Invite people", "", false).clicked() { self.modal = Modal_::Invite(c) }
        if menu_item(ui, i::MAGNIFYING_GLASS, "Search", "Ctrl F", false).clicked() { self.go_comm(c); self.open_find() }
        if self.d.comms[c].roles.iter().any(|r| r.id != 0 && r.self_assign) && menu_item(ui, i::CROWN, "Pick your roles", "", false).clicked() { self.modal = Modal_::MyRoles(c) }
        let (tend, watch, chans) = ((0..crate::views::community::NAV.len()).any(|k| self.may_open(c, k)), self.can(c, "Remove members"), self.can(c, "Manage channels"));
        if tend || watch || chans { menu_sep(ui) }
        if tend && menu_item(ui, i::GEAR_SIX, "Community settings", "", false).clicked() { *self.i("cset") = 0; self.page = Page::Community(c) }
        if watch && menu_item(ui, i::SHIELD_STAR, "Open the watch", "", false).clicked() { self.open_tab(View::Mod(c)) }
        if chans && menu_item(ui, i::PLUS_CIRCLE, "Add a channel", "", false).clicked() { self.modal = Modal_::NewChannel(c) }
        if chans && menu_item(ui, i::PUZZLE_PIECE, "Add an app", "", false).clicked() { self.open_tab(View::Store(None)) }
        menu_sep(ui);
        let m = self.d.comms[c].muted;
        if menu_item(ui, if m { i::BELL } else { i::BELL_SLASH }, if m { "Unmute" } else { "Mute" }, "", false).clicked() { self.d.comms[c].muted = !m }
        if menu_item(ui, i::CHECKS, "Mark as read", "", false).clicked() { for ch in self.d.comms[c].groups.iter_mut().flat_map(|g| &mut g.chans) { ch.unread = 0; ch.mentions = 0 } self.fresh.retain(|v, _| Self::comm_of(*v) != Some(c)) }
        if menu_item(ui, i::SIGN_OUT, "Leave", "", true).clicked() { self.modal = Modal_::Leave(c) }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let p = pal();
        // The jukebox's picture needs a certain width, and enough of the list has to be left above it.
        let shows = self.juke_shows() && self.juke_away().is_some();
        let side = self.juke_side();
        Panel::left("side").default_size(254.0).size_range(if shows { (side + 4.0 * GAP).max(212.0) } else { 212.0 }..=360.0).resizable(true).frame(Frame::new().fill(p.side).corner_radius(CornerRadius { nw: 14, ..CornerRadius::ZERO })).show_separator_line(false).show(ui, |ui| {
            self.juke.edge = ui.max_rect().right();
            let dock = shows && ui.available_height() - side - 176.0 - if self.call.is_some() { 100.0 } else { 0.0 } >= 130.0;
            Panel::bottom("me").frame(Frame::new().inner_margin(Margin::same(8))).show_separator_line(false).show(ui, |ui| self.me_card(ui, dock));
            match Self::comm_of(self.view()) {
                Some(c) => self.channel_list(ui, c),
                None => self.home_list(ui),
            }
        });
    }

    pub fn dm_menu(&mut self, ui: &mut Ui, k: usize) {
        if menu_item(ui, i::SIDEBAR_SIMPLE, "Open in side panel", "", false).clicked() { self.float.open = true; self.float.bubble = false; self.float.dm = Some(k); self.to_end(View::Dm(k)) }
        if menu_item(ui, i::CHECKS, "Mark as read", "", false).clicked() { self.d.dms[k].unread = 0; self.fresh.remove(&View::Dm(k)); }
        menu_sep(ui);
        if menu_item(ui, i::BROOM, "Clear chat", "", true).clicked() { *self.i("clear_both") = 0; self.modal = Modal_::Confirm(String::new(), String::new(), Act::ClearChat(k)) }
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
        let last = self.last_in(k);
        let sub = last.map(|m| if !m.text.is_empty() { m.text.replace("**", "").replace('*', "") } else { match m.att.first() { Some(Att::Loop(_)) => "Sent a GIF".into(), Some(Att::Sticker(_)) => "Sent a sticker".into(), Some(Att::Image(..) | Att::Photo(_)) => "Sent a picture".into(), Some(Att::Voice(_)) => "Sent a voice message".into(), Some(Att::File(f)) if let Some(x) = &f.far && !matches!(x.kind, porchlight_core::FileKind::File | porchlight_core::FileKind::Video) => if x.kind == porchlight_core::FileKind::Picture { "Sent a picture" } else { "Sent a voice message" }.into(), Some(Att::Event(_) | Att::Plan(_)) => "Shared an event".into(), Some(Att::Poll(q)) => format!("Poll: {}", q.q), _ => "Sent a file".into() } }).unwrap_or_default();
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
            for (icon, name, to) in [(i::USERS, "Friends", View::Friends), (i::STOREFRONT, "App shelf", View::Store(None))] {
                let on = v == to || (matches!(v, View::Store(_)) && matches!(to, View::Store(_)));
                let (r, resp) = row(ui, 38.0, on, name);
                ui.painter().text(pos2(r.left() + 20.0, r.center().y), Align2::CENTER_CENTER, icon, if on { ico_fill(19.0) } else { ico(19.0) }, if on { p.accent_text() } else { p.sub });
                text_l(ui.painter(), pos2(r.left() + 40.0, r.center().y), name, font(14.5, if on { W::S } else { W::M }), if on || resp.hovered() { p.text } else { p.sub }, r.width() - 60.0);
                if to == View::Friends && !(self.d.incoming.is_empty() && self.asked().is_empty()) { count_badge(ui.painter(), pos2(r.right() - 18.0, r.center().y), self.asked().len() as u32 + self.d.incoming.len() as u32, if on { p.active } else { p.side }) }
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
                if self.d.dms.is_empty() { self.no_messages(ui, 28.0) }
                for k in 0..self.d.dms.len() {
                    let resp = self.dm_row(ui, k, v == View::Dm(k), p.side);
                    if resp.clicked() { self.go(View::Dm(k)) }
                    if resp.middle_clicked() { self.open_tab(View::Dm(k)) }
                    resp.context_menu(|ui| {
                        if menu_item(ui, i::PLUS, "Open in a new tab", "", false).clicked() { self.open_tab(View::Dm(k)) }
                        if menu_item(ui, i::ARROW_SQUARE_OUT, "Open in a new window", "", false).clicked() { self.pop_out(View::Dm(k)) }
                        if menu_item(ui, i::PHONE, "Call", "", false).clicked() { self.go(View::Dm(k)); self.join(ui.ctx(), View::Dm(k)) }
                        self.dm_menu(ui, k);
                    });
                }
            });
        });
    }

    fn channel_list(&mut self, ui: &mut Ui, c: usize) {
        let p = pal();
        // header with banner. The banner goes first when there is little room.
        let low = ui.available_height() < 260.0;
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), if low { 46.0 } else { 96.0 }), Sense::click());
        let resp = named(resp, Role::Button, "Community menu").on_hover_cursor(CursorIcon::PointingHand);
        let cr = CornerRadius { nw: 14, ..CornerRadius::ZERO };
        comm_banner(ui.painter(), r, &self.d.comms[c], cr);
        let shade = Rect::from_min_max(pos2(r.left(), r.top() + 26.0), r.max);
        if !low { ui.painter().add(Shape::gradient_rect(shade, Direction::TopDown, [alpha(p.side, 0.0), p.side]));
        ui.painter().add(Shape::gradient_rect(Rect::from_min_max(pos2(r.left(), r.top() + 52.0), r.max), Direction::TopDown, [alpha(p.side, 0.0), alpha(p.side, 0.9)])); } else { ui.painter().rect_filled(r, cr, alpha(p.side, 0.8)); }
        let cm = &self.d.comms[c];
        let w = text_l(ui.painter(), pos2(r.left() + 14.0, r.bottom() - 28.0), &cm.name, font(18.5, W::D), p.text, r.width() - 60.0);
        ui.painter().text(pos2(r.left() + 24.0 + w, r.bottom() - 27.0), Align2::CENTER_CENTER, i::CARET_DOWN, ico(13.0), p.sub);
        let sub = format!("{} here now", cm.online);
        ui.painter().circle_filled(pos2(r.left() + 18.0, r.bottom() - 9.0), 3.5, p.leaf);
        text_l(ui.painter(), pos2(r.left() + 27.0, r.bottom() - 9.0), &sub, font(12.5, W::M), p.sub, 120.0);
        Popup::menu(&resp).width(226.0).show(|ui| self.comm_menu(ui, c));

        Frame::new().inner_margin(Margin { left: 8, right: 8, top: 8, bottom: 0 }).show(ui, |ui| {
            self.role_strip(ui, c);
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let v = self.view();
                let now = art::now(ui.ctx());
                let manage = self.can(c, "Manage channels");
                let key = self.d.comms[c].key;
                let (mut act, mut open, mut join, mut fold, mut del, mut drop_to) = (None, None, None, None, None, None);
                let mut moved: Option<(usize, usize)> = None;
                for g in 0..self.d.comms[c].groups.len() {
                    if !manage && !self.d.comms[c].groups[g].chans.iter().any(|x| self.sees(c, x.id)) { continue }
                    let (gname, gopen) = { let g = &self.d.comms[c].groups[g]; (g.name.clone(), g.open) };
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                    let resp = named(resp, Role::Button, &gname);
                    let col = if resp.hovered() { p.text } else { p.faint };
                    ui.painter().text(pos2(r.left() + 9.0, r.center().y + 3.0), Align2::CENTER_CENTER, if gopen { i::CARET_DOWN } else { i::CARET_RIGHT }, ico(11.0), col);
                    text_l(ui.painter(), pos2(r.left() + 20.0, r.center().y + 3.0), &gname, font(13.0, W::S), if resp.hovered() { p.text } else { p.sub }, r.width() - 60.0);
                    if manage && ui.rect_contains_pointer(r) {
                        let br = Rect::from_center_size(pos2(r.right() - 14.0, r.center().y + 3.0), Vec2::splat(22.0));
                        let b = named(ui.interact(br, resp.id.with("+"), Sense::click()), Role::Button, "Add a channel");
                        ui.painter().text(br.center(), Align2::CENTER_CENTER, i::PLUS, ico(14.0), if b.hovered() { p.text } else { p.sub });
                        if b.clicked() { *self.i("newch_group") = g; self.modal = Modal_::NewChannel(c) }
                    }
                    if let Some(d) = resp.dnd_release_payload::<ChanDrag>() && d.0 == key { drop_to = Some((d.1, g, 0)) }
                    if resp.dnd_hover_payload::<ChanDrag>().is_some_and(|d| d.0 == key) { ui.painter().rect_filled(Rect::from_min_size(pos2(r.left(), r.bottom() - 1.0), vec2(r.width(), 2.0)), 1.0, p.accent); }
                    if resp.clicked() { fold = Some(g) }
                    for x in 0..self.d.comms[c].groups[g].chans.len() {
                        let ch = &self.d.comms[c].groups[g].chans[x];
                        let on = v == View::Chan(c, ch.id);
                        if !self.sees(c, ch.id) { continue }
                        if !gopen && !on && ch.unread == 0 { continue }
                        let id = ch.id;
                        let unread = ch.unread > 0 && !ch.muted;
                        let (r, resp) = row(ui, 34.0, on, &ch.name);
                        let resp = resp.interact(Sense::click_and_drag());
                        if manage { resp.dnd_set_drag_payload(ChanDrag(key, id)) }
                        let bg = if on { p.active } else if resp.hovered() { p.hover } else { p.side };
                        let live = ch.kind == ChanKind::App(AppKind::Jukebox) && self.juke_plays(c).is_some() || !ch.voice.is_empty() || self.call.as_ref().is_some_and(|k| k.at == View::Chan(c, id));
                        let col = if on || unread || resp.hovered() { p.text } else if ch.muted { p.faint } else { p.sub };
                        ui.painter().text(pos2(r.left() + 19.0, r.center().y), Align2::CENTER_CENTER, ch.icon, if on || live { ico_fill(18.0) } else { ico(18.0) }, if on { p.accent_text() } else if live && ch.kind == ChanKind::Voice { p.leaf } else if live && ch.kind == ChanKind::App(AppKind::Jukebox) && !self.tuned_in(c) { p.sub } else if live { p.accent_text() } else if unread { p.text } else { p.faint });
                        let is_app = matches!(ch.kind, ChanKind::App(_));
                        text_l(ui.painter(), pos2(r.left() + 36.0, r.center().y), &ch.name, font(14.5, if on || unread { W::S } else { W::M }), col, r.width() - 36.0 - if is_app || ch.mentions > 0 { 44.0 } else { 14.0 });
                        if ch.mentions > 0 { count_badge(ui.painter(), pos2(r.right() - 18.0, r.center().y), ch.mentions, bg) }
                        else if unread { ui.painter().circle_filled(pos2(r.right() - 16.0, r.center().y), 3.5, p.accent); }
                        else if !ch.access.is_empty() { ui.painter().text(pos2(r.right() - 17.0, r.center().y), Align2::CENTER_CENTER, i::LOCK_SIMPLE, ico(14.0), p.faint); }
                        else if is_app { ui.painter().text(pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, "app", font(11.0, W::S), p.faint); }
                        let voice = ch.kind == ChanKind::Voice;
                        let mut over_voice = None;
                        if voice {
                            if resp.dnd_hover_payload::<Moving>().is_some_and(|m| m.0 == c) { over_voice = Some(id) }
                            if let Some(m) = resp.dnd_release_payload::<Moving>() { moved = Some((m.1, id)) }
                        }
                        let top = r;
                        if resp.clicked() { open = Some((View::Chan(c, id), false)); if voice { join = Some(View::Chan(c, id)) } }
                        if resp.middle_clicked() { open = Some((View::Chan(c, id), true)) }
                        if let Some(d) = resp.dnd_release_payload::<ChanDrag>() && d.0 == key { drop_to = Some((d.1, g, x)) }
                        if resp.dnd_hover_payload::<ChanDrag>().is_some_and(|d| d.0 == key && d.1 != id) { ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width(), 2.0)), 1.0, p.accent); }
                        let muted = ch.muted;
                        resp.context_menu(|ui| {
                            if menu_item(ui, i::PLUS, "Open in a new tab", "", false).clicked() { open = Some((View::Chan(c, id), true)) }
                            if menu_item(ui, i::ARROW_SQUARE_OUT, "Open in a new window", "", false).clicked() { act = Some(View::Chan(c, id)) }
                            menu_sep(ui);
                            if !voice && menu_item(ui, if muted { i::BELL } else { i::BELL_SLASH }, if muted { "Unmute channel" } else { "Mute channel" }, "", false).clicked() { self.d.comms[c].chan_mut(id).unwrap().muted = !muted }
                            if menu_item(ui, i::LINK, "Copy link", "", false).clicked() { ui.ctx().copy_text(format!("porchlight://channel/{id}")); self.toast = Some(("Link copied".into(), ui.input(|i| i.time))) }
                            if manage && menu_item(ui, i::LOCK_SIMPLE, "Who can use this", "", false).clicked() { self.modal = Modal_::Access(c, id) }
                            if manage { menu_sep(ui) }
                            if manage && menu_item(ui, i::TRASH, "Delete channel", "", true).clicked() { del = Some(id) }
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
                                let sharing = self.sharers(View::Chan(c, id)).contains(&w);
                                text_l(ui.painter(), pos2(r.left() + 63.0, r.center().y), &nm, font(13.5, W::M), if talk { p.text } else { p.sub }, r.width() - 110.0);
                                let mut x = r.right() - 14.0;
                                if sharing { ui.painter().text(pos2(x, r.center().y), Align2::CENTER_CENTER, i::MONITOR_PLAY, ico_fill(15.0), p.rose); x -= 19.0 }
                                self.voice_marks(ui.painter(), pos2(x, r.center().y), w, 15.0);
                                if w == ME || self.can(c, "Move people") { let resp = resp.interact(Sense::click_and_drag()); resp.dnd_set_drag_payload(Moving(c, w)); }
                                if resp.dnd_hover_payload::<Moving>().is_some_and(|m| m.0 == c) { over_voice = Some(id) }
                                if let Some(m) = resp.dnd_release_payload::<Moving>() { moved = Some((m.1, id)) }
                                if resp.clicked() { self.show_profile(ui.ctx(), w, r.right_top()) }
                                self.person_menu(&resp, w, Some(c));
                            }
                            if over_voice == Some(id) { let r = Rect::from_min_max(top.min, pos2(top.right(), ui.min_rect().bottom())); ui.painter().rect_stroke(r, 9.0, Stroke::new(2.0, p.accent), StrokeKind::Inside); ui.painter().rect_filled(r, 9.0, alpha(p.accent, 0.10)); }
                        }
                    }
                    ui.add_space(6.0);
                }
                if let Some((u, to)) = moved { self.move_person(ui.ctx(), c, u, to) }
                // The person being moved follows the pointer.
                if let Some(m) = DragAndDrop::payload::<Moving>(ui.ctx()) && let Some(q) = ui.ctx().pointer_interact_pos() {
                    let l = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, Id::unique("moving")));
                    let g = l.layout_no_wrap(self.user(m.1).name.clone(), font(13.5, W::S), p.text);
                    let r = Rect::from_min_size(q + vec2(10.0, -16.0), vec2(g.size().x + 44.0, 32.0));
                    l.rect_filled(r, 10.0, p.raised);
                    l.rect_stroke(r, 10.0, Stroke::new(1.5, p.accent), StrokeKind::Inside);
                    art::paint_avatar(&l, r.left_center() + vec2(18.0, 0.0), 11.0, self.user(m.1).seed, 0, false);
                    l.galley(pos2(r.left() + 35.0, r.center().y - g.size().y * 0.5), g, p.text);
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                }
                if let Some(g) = fold { let g = &mut self.d.comms[c].groups[g]; g.open = !g.open }
                if let Some(v) = join && self.call.as_ref().is_none_or(|k| k.at != v) { self.join(ui.ctx(), v) }
                if let Some((v, tab)) = open { if tab { self.open_tab(v) } else { self.go(v) } }
                if let Some(v) = act { self.pop_out(v) }
                if let Some(id) = del { self.ask_drop(c, id) }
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

    /// What I listen to while I'm somewhere else: the picture, and below it where it is from, the way there and the way out.
    pub fn juke_card(&mut self, ui: &mut Ui, picture: bool) {
        let Some((to, song, place)) = self.juke_away() else { return };
        let p = pal();
        let mut leave = false;
        card().show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(GAP);
            if picture {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), self.juke_side()), Sense::hover());
                ui.painter().rect_filled(r, 0.0, p.main);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, i::MUSIC_NOTE, ico_fill(40.0), p.faint);
                self.juke.spot = Some(r);
            }
            let (r, end, resp) = card_top(ui, "Open the jukebox");
            let q = ui.painter();
            q.text(pos2(r.left() + FACE, r.center().y), Align2::CENTER_CENTER, i::MUSIC_NOTE, ico_fill(20.0), p.accent_text());
            let (x, w) = (r.left() + WORDS, r.width() - WORDS);
            text_l(q, pos2(x, r.center().y - 9.0), &song, font(14.0, W::S), if resp.hovered() { p.accent_text() } else { p.text }, w);
            text_l(q, pos2(x, r.center().y + 9.5), &place, font(12.5, W::R), p.sub, w);
            if resp.on_hover_text("Open the jukebox").clicked() { self.go(to) }
            at(ui, UiBuilder::new().max_rect(end), |ui| leave = icon_btn_ex(ui, i::SIGN_OUT, 32.0, "Leave the jukebox", false, Some(p.rose)).clicked());
        });
        if leave { let ctx = ui.ctx().clone(); self.tune(&ctx, None) }
    }

    /// The call I am in, and below it who I am. Both cards stand on the same grid: a round thing at the left, two lines of
    /// text, a button at the right, and two buttons of the same width underneath.
    fn me_card(&mut self, ui: &mut Ui, dock: bool) {
        let p = pal();
        ui.spacing_mut().item_spacing = Vec2::splat(GAP);
        let half = |ui: &Ui| vec2((ui.available_width() - GAP) * 0.5, 32.0);
        // Not when it had to go somewhere else because there is too little room here.
        if dock || !self.juke_shows() { self.juke_card(ui, dock) }
        if let Some(call) = &self.call {
            let (at_, cam, sharing) = (call.at, call.cam, call.sharing.is_some());
            let left = ui.input(|i| i.time) - call.since;
            ui.ctx().request_repaint_after_secs(1.0 - left.fract() as f32);
            let (_, name) = self.title(at_);
            let place = Self::comm_of(at_).map(|c| self.d.comms[c].name.clone()).unwrap_or("Direct call".into());
            let (place, time) = match self.call_words() { Some(w) => (w.to_owned(), String::new()), None => (place, format!(" · {}", clock(left as f32))) };
            let (mut leave, mut film, mut share) = (false, false, false);
            card().show(ui, |ui| {
                let (r, end, resp) = card_top(ui, "Return to call");
                let q = ui.painter();
                q.text(pos2(r.left() + FACE, r.center().y), Align2::CENTER_CENTER, i::WIFI_HIGH, ico_fill(20.0), p.leaf);
                let (x, w) = (r.left() + WORDS, r.width() - WORDS);
                text_l(q, pos2(x, r.center().y - 9.0), &name, font(14.0, W::S), if resp.hovered() { p.accent_text() } else { p.text }, w);
                let long = q.layout_no_wrap(time.clone(), font(12.5, W::R), p.sub).size().x;
                let used = text_l(q, pos2(x, r.center().y + 9.5), &place, font(12.5, W::R), p.sub, w - long);
                text_l(q, pos2(x + used, r.center().y + 9.5), &time, font(12.5, W::R), p.sub, w);
                if resp.on_hover_text("Return to call").clicked() { self.go(at_) }
                at(ui, UiBuilder::new().max_rect(end), |ui| leave = icon_btn_ex(ui, i::PHONE_DISCONNECT, 32.0, "Leave call", false, Some(p.rose)).clicked());
                let size = half(ui);
                ui.horizontal(|ui| {
                    film = slab(ui, size, if cam { i::VIDEO_CAMERA } else { i::VIDEO_CAMERA_SLASH }, if cam { "Turn camera off" } else { "Turn camera on" }, cam, false).clicked();
                    share = slab(ui, size, i::MONITOR_ARROW_UP, if sharing { "Stop sharing" } else { "Share your screen" }, sharing, false).clicked();
                });
            });
            if film { let ctx = ui.ctx().clone(); self.cam_button(&ctx) }
            if share { self.share_button() }
            if leave { self.leave_call() }
        }
        card().show(ui, |ui| {
            let (r, end, resp) = card_top(ui, "Your profile and status");
            let me = self.user(ME);
            avatar(ui.painter(), pos2(r.left() + FACE, r.center().y), 16.0, me, Some(p.raised));
            let (x, w) = (r.left() + WORDS, r.width() - WORDS);
            let (name, all) = fitting(ui.painter(), &me.name, &name_font(14.0, &me.look), w);
            fancy(ui.painter(), pos2(x, r.center().y - 9.0), &name, 14.0, &me.look, p.text, w + 1.0);
            text_l(ui.painter(), pos2(x, r.center().y + 9.5), STATUSES.iter().find(|s| s.0 == me.status).unwrap().1, font(12.5, W::R), p.sub, w);
            let resp = if all { resp } else { let n = me.name.clone(); resp.on_hover_text(n) };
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
                if self.real() { if menu_item(ui, i::SIGN_OUT, "Quit Porchlight", "", true).clicked() { crate::door::QUIT.store(true, std::sync::atomic::Ordering::Relaxed); ui.ctx().request_repaint() } }
                else if menu_item(ui, i::SIGN_OUT, "Sign out", "", true).clicked() { self.modal = Modal_::Confirm("Sign out?".into(), "Your tabs will be here when you come back.".into(), Act::SignOut) }
            });
            at(ui, UiBuilder::new().max_rect(end), |ui| if icon_btn(ui, i::GEAR_SIX, "Settings").clicked() { self.page = Page::Settings });
            let size = half(ui);
            ui.horizontal(|ui| self.hush_buttons(ui, size, 26.0, true));
        });
    }

    pub fn show_profile(&mut self, ctx: &Context, u: usize, at: Pos2) { self.profile = Some((u, at, ctx.viewport_id())) }

    pub fn person_menu(&mut self, resp: &Response, u: usize, c: Option<usize>) {
        resp.context_menu(|ui| {
            label(ui, self.user(u).name.clone(), 13.0, W::S, pal().sub);
            if menu_item(ui, i::USER_CIRCLE, "View profile", "", false).clicked() { self.show_profile(ui.ctx(), u, resp.rect.right_top()) }
            if u == ME && let Some(c) = c { self.move_menu(ui, c, u) }
            if u != ME {
                if matches!(self.view(), View::Chan(..) | View::Dm(_)) && menu_item(ui, i::AT, "Mention", "", false).clicked() { let key = self.key(self.view()); let h = self.user(u).handle.clone(); let d = self.drafts.entry(key).or_default(); if !d.is_empty() && !d.ends_with(' ') { d.push(' ') } d.push_str(&format!("@{h} ")) }
                if menu_item(ui, i::CHAT_CIRCLE, "Message", "", false).clicked() { self.dm_with(u) }
                if menu_item(ui, i::PHONE, "Call", "", false).clicked() { self.dm_with(u); let v = self.view(); self.join(ui.ctx(), v) }
                let v = self.call.as_ref().map(|c| c.at).filter(|v| self.people(*v).contains(&u));
                if v.is_some() {
                menu_sep(ui);
                ui.set_max_width(MENU_W);
                label(ui, "Volume for you", 12.5, W::S, pal().sub);
                let v = self.volumes.entry(u).or_insert(1.0);
                ui.horizontal(|ui| { slider(ui, v, 0.0..=2.0, 140.0, "Volume"); label(ui, format!("{:.0}%", *v * 100.0), 12.5, W::M, pal().sub) });
                let q = self.quiet.contains(&u);
                if menu_item(ui, if q { i::SPEAKER_HIGH } else { i::SPEAKER_SLASH }, if q { "Unmute for me" } else { "Mute for me" }, "", false).clicked() { if q { self.quiet.remove(&u); } else { self.quiet.insert(u); } let n = self.user(u).name.clone(); self.say(ui.ctx(), if q { format!("You can hear {n} again") } else { format!("Only you stopped hearing {n}") }) }
                }
                if let Some(c) = c {
                    if self.can(c, "Mute others") && self.d.comms[c].groups.iter().flat_map(|g| &g.chans).any(|x| x.voice.contains(&u)) {
                        let q = self.silenced.contains(&u);
                        if menu_item(ui, if q { i::MICROPHONE } else { i::MICROPHONE_SLASH }, if q { "Unmute for everyone" } else { "Mute for everyone" }, "", !q).clicked() { if q { self.silenced.remove(&u); } else { self.silenced.insert(u); } let n = self.user(u).name.clone(); self.say(ui.ctx(), if q { format!("{n} can talk again") } else { format!("{n} is muted for everyone") }) }
                        let q = self.shut.contains(&u);
                        if menu_item(ui, if q { i::HEADPHONES } else { i::HEADPHONES_SLASH }, if q { "Undeafen for everyone" } else { "Deafen for everyone" }, "", !q).clicked() { if q { self.shut.remove(&u); } else { self.shut.insert(u); } let n = self.user(u).name.clone(); self.say(ui.ctx(), if q { format!("{n} can hear again") } else { format!("{n} is deafened for everyone") }) }
                        if self.deafs.contains(&u) { ui.add(Label::new(t("They deafened themselves, so only they can undo it.", 12.5, W::R, pal().sub)).wrap()); }
                    }
                    if self.can(c, "Move people") { self.move_menu(ui, c, u) }
                    let (kick, ban) = (self.can(c, "Remove members") && self.outranks(c, u), self.can(c, "Ban members") && self.outranks(c, u));
                    if kick || ban { menu_sep(ui) }
                    if kick && menu_item(ui, i::BOOT, "Remove from community", "", true).clicked() { let n = self.user(u).name.clone(); self.modal = Modal_::Confirm(format!("Remove {n}?"), "They can come back with a new invite.".into(), Act::Kick(c, u)) }
                    if ban && menu_item(ui, i::GAVEL, "Ban", "", true).clicked() { let n = self.user(u).name.clone(); self.modal = Modal_::Confirm(format!("Ban {n}?"), "They will be removed and blocked from rejoining.".into(), Act::Ban(c, u)) }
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
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        // PORCHLIGHT_SLOW says which pages keep the window waiting.
        static SLOW: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let t = std::time::Instant::now();
        self.frame(ui);
        if *SLOW.get_or_init(|| std::env::var_os("PORCHLIGHT_SLOW").is_some()) && t.elapsed().as_millis() > 12 { eprintln!("slow {:?} {:?} {:?} {}", t.elapsed(), self.page, self.view(), self.shots.as_ref().map_or("", |s| s.name())) }
    }
    /// All that runs while the window is minimized. Without it messages would wait until it is opened, and the queue would
    /// stop after the song that is on.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) { if self.live.is_some() && ctx.input(|i| i.viewport().visible() == Some(false)) { self.unseen(ctx) } }
    /// Turns a held middle button into scrolling, and notices pastes that carry files.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        use egui::Event as E;
        if let Some(s) = &self.shots { s.point(raw) }
        let mut out = Vec::with_capacity(raw.events.len() + 1);
        for e in std::mem::take(&mut raw.events) {
            match e {
                E::PointerButton { pos, button: PointerButton::Middle, pressed: true, .. } => { self.glide = Some(Glide { from: pos, at: pos, moved: false }); out.push(e) }
                // The pointer stays put for the interface, so the same list keeps scrolling.
                E::PointerMoved(q) if self.glide.is_some() => { let g = self.glide.as_mut().unwrap(); g.at = q; g.moved |= (q - g.from).length() > 7.0 }
                E::PointerButton { button: PointerButton::Middle, pressed: false, modifiers, .. } => {
                    let g = self.glide.take();
                    let pos = g.as_ref().map(|g| if g.moved { g.at } else { g.from }).unwrap_or_default();
                    // Moving away first stops the release from counting as a middle click.
                    if g.is_some_and(|g| g.moved) { out.push(E::PointerMoved(pos + vec2(0.0, 40.0))); out.push(E::PointerMoved(pos)) }
                    out.push(E::PointerButton { pos, button: PointerButton::Middle, pressed: false, modifiers });
                }
                E::PointerGone | E::WindowFocused(false) => { self.glide = None; out.push(e) }
                E::Paste(_) | E::PasteImage(_) => { self.pasted = true; out.push(e) }
                E::Key { key: Key::V, pressed: false, modifiers, .. } if modifiers.command || ctx.input(|i| i.modifiers.command) => { if !self.pasted { self.paste_files = true } self.pasted = false; out.push(e) }
                e => out.push(e),
            }
        }
        if let Some(g) = &self.glide && g.moved {
            let d = g.at - g.from;
            let speed = |x: f32| if x.abs() < 7.0 { 0.0 } else { x.signum() * ((x.abs() - 7.0) * 0.16).powf(1.25) };
            let axis = if d.y.abs() * 1.5 >= d.x.abs() { vec2(0.0, speed(d.y)) } else { vec2(speed(d.x), 0.0) };
            out.push(E::MouseWheel { unit: MouseWheelUnit::Point, delta: -axis, phase: TouchPhase::Move, source: MouseWheelSource::Unknown, modifiers: Modifiers::NONE });
            ctx.request_repaint();
        }
        raw.events = out;
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { self.hang_up(); if self.live.is_some() { self.save_now() } self.live = None; crate::door::left() }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] { pal().rail.to_normalized_gamma_f32() }
}
