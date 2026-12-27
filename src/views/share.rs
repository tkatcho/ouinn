//! Sharing a screen and showing a camera: choosing what, how sharp, and which sound goes along.
use crate::app::*;
use crate::art;
use crate::capture::{Feed, Finder, Quality, Sound, Source, Tap, What};
use crate::icons as i;
use crate::kit::*;
use crate::theme::*;
use crate::video::{Sending, Slot};
use porchlight_core::show::{CAMERA, SCREEN};
use eframe::egui::*;

pub const TALLS: [&str; 4] = ["720p", "1080p", "1440p", "Full size"];
pub const RATES: [&str; 3] = ["15", "30", "60"];
const CAMS: [&str; 2] = ["720p", "1080p"];

/// Pictures on their way to a friend, the slot they come from, and how they are made.
type Out = Option<(Sending, std::sync::Arc<Slot>)>;

/// Everything this computer is showing or listening to for a call.
#[derive(Default)]
pub struct Eyes {
    share: Option<Feed>, cam: Option<Feed>, tap: Option<Tap>,
    share_tex: Option<TextureHandle>, cam_tex: Option<TextureHandle>,
    out: [Out; 2], finder: Finder, found: Vec<(Source, Option<TextureHandle>)>, turn: u32, looked: f64,
    pick: Option<Source>, sound: Sound, /// They chose the sound themselves, so picking something else leaves it alone.
    own_sound: bool,
    /// The settings page wants to see the camera, and when it last said so.
    preview: bool, seen: f64, cams_at: f64, cam_err: Option<String>,
}

fn upload(ctx: &Context, tex: &mut Option<TextureHandle>, feed: &Feed, name: &str) {
    let Some(img) = feed.fresh() else { return };
    match tex { Some(t) => t.set(img, TextureOptions::LINEAR), None => *tex = Some(ctx.load_texture(name, img, TextureOptions::LINEAR)) }
}
fn cased(s: &str) -> String { let mut c = s.chars(); c.next().map(|x| x.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }

/// Fill `r` with the middle of a picture, flipped like a mirror if asked.
fn cover(q: &Painter, r: Rect, t: &TextureHandle, round: CornerRadius, flip: bool) {
    let s = t.resolution_vec2();
    let k = (r.width() / s.x).max(r.height() / s.y);
    let part = r.size() / (s * k);
    let mut uv = Rect::from_center_size(pos2(0.5, 0.5), part);
    if flip { std::mem::swap(&mut uv.min.x, &mut uv.max.x) }
    q.add(epaint::RectShape::filled(r, round, Color32::WHITE).with_texture(t.id(), uv));
}

/// Little bars that move with the sound.
fn bars(q: &Painter, r: Rect, level: f32, on: Color32, off: Color32) {
    let n = (r.width() / 7.0) as usize;
    for k in 0..n { q.rect_filled(Rect::from_min_size(r.min + vec2(k as f32 * 7.0, 0.0), vec2(4.5, r.height())), 2.0, if (k as f32) < level * n as f32 { on } else { off }); }
}

/// Choices for the most a stream may send, in megabits a second. 0 leaves it open.
const UP: [u32; 5] = [0, 2, 4, 8, 15];
impl App {
    /// Whether I opened someone's screen, here or in a window of its own.
    pub fn watched(&self, who: usize) -> bool { !self.real() || self.call.as_ref().is_some_and(|c| c.watching == Some(who) || c.split.contains(&who) || c.out.contains(&who)) }
    /// Send what I show to the friend in the call, and stop when it is over.
    fn send_out(&mut self) {
        let who = (!self.mates().is_empty()).then_some(());
        let on = [self.call.as_ref().is_some_and(|c| c.sharing.is_some()), self.call.as_ref().is_some_and(|c| c.cam)];
        for (k, kind) in [SCREEN, CAMERA].into_iter().enumerate() {
            let feed = if k == 0 { &self.eyes.share } else { &self.eyes.cam };
            let want = feed.as_ref().filter(|_| on[k]).map(|f| (f.slot(), f.quality.fps)).filter(|_| who.is_some());
            let Some(l) = &self.live else { continue };
            if let Some((s, _)) = &want { s.cap.store(self.prefs.up_limit * 1_000_000, std::sync::atomic::Ordering::Relaxed) }
            let Some((slot, fps)) = want else { if self.eyes.out[k].take().is_some() { l.core.unshow(kind) } continue };
            if self.eyes.out[k].as_ref().is_some_and(|o| std::sync::Arc::ptr_eq(&o.1, &slot)) { continue }
            self.eyes.out[k] = None;
            self.eyes.out[k] = Some((Sending::start(slot.clone(), l.core.show(kind), fps), slot));
        }
        if let Some(t) = &self.eyes.tap { t.line(who.filter(|_| on[0]).and_then(|_| Some(self.live.as_ref()?.core.voices()))) }
    }
    /// Open and close what the call needs, and bring in new pictures. Runs once a frame.
    pub fn eyes(&mut self, ctx: &Context) { self.open_eyes(ctx); self.send_out() }
    fn open_eyes(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        let sharing = self.call.as_ref().is_some_and(|c| c.sharing.is_some());
        let asking = self.modal == Modal_::ShareScreen;
        if !sharing && self.eyes.share.take().is_some() { self.eyes.share_tex = None }
        if !sharing && !asking { self.eyes.tap = None; self.eyes.pick = None }
        // Taken down by the other side: the window closed, or the system said no.
        if let Some(f) = &self.eyes.share && f.over() {
            let why = f.error().unwrap_or(if f.from.what == What::Window { "That window was closed, so sharing stopped".into() } else { "Sharing stopped".into() });
            self.stop_share();
            self.say(ctx, why);
        }
        if let Some(f) = &self.eyes.share { upload(ctx, &mut self.eyes.share_tex, f, "share") }
        if let Some(e) = self.eyes.tap.as_ref().and_then(|t| t.error()) { self.eyes.tap = None; self.eyes.sound = Sound::Off; self.say(ctx, e) }

        if self.eyes.preview && now - self.eyes.seen > 0.7 { self.eyes.preview = false }
        let want = self.eyes.preview || self.call.as_ref().is_some_and(|c| c.cam);
        let q = Quality::pick(self.prefs.cam_quality, 1);
        if !want { self.eyes.cam = None; self.eyes.cam_tex = None; return }
        if self.eyes.finder.cams().is_none() || self.eyes.cams_at == 0.0 { if self.eyes.cams_at == 0.0 { self.eyes.cams_at = now.max(0.01); self.eyes.finder.look_cams(ctx) } }
        let Some(cams) = self.eyes.finder.cams() else { return };
        let Some(dev) = cams.iter().find(|c| c.name == self.prefs.cam).or(cams.first()).cloned() else { self.eyes.cams_at = 0.0; return self.cam_off(ctx, "No camera found".into()) };
        if self.eyes.cam.as_ref().is_none_or(|f| f.from.key != dev.key || f.quality != q) {
            // One user at a time: the old one has to let go first.
            self.eyes.cam = None;
            self.eyes.cam_tex = None;
            self.eyes.cam = Some(Feed::open(ctx, &dev, q, false));
        }
        let f = self.eyes.cam.as_ref().unwrap();
        if f.over() { let why = f.error().unwrap_or("Your camera stopped".into()); self.eyes.cams_at = 0.0; self.cam_off(ctx, why) } else { upload(ctx, &mut self.eyes.cam_tex, f, "camera") }
    }
    fn cam_off(&mut self, ctx: &Context, why: String) {
        self.eyes.cam = None;
        self.eyes.cam_tex = None;
        self.eyes.preview = false;
        self.eyes.cam_err = Some(why.clone());
        if let Some(c) = &mut self.call && c.cam { c.cam = false; self.say(ctx, why) }
    }
    pub fn stop_share(&mut self) { if let Some(c) = &mut self.call { c.sharing = None; if c.watching == Some(ME) { c.watching = None } c.split.retain(|w| *w != ME); c.out.retain(|w| *w != ME); } }
    pub fn cam_button(&mut self, _: &Context) { if let Some(c) = &mut self.call { c.cam = !c.cam } }
    pub fn share_button(&mut self) { if self.call.as_ref().is_some_and(|c| c.sharing.is_some()) { self.stop_share() } else { self.modal = Modal_::ShareScreen } }

    /// My camera, if it is on and has sent something. Everyone else sees it the right way around.
    pub fn my_camera(&self, q: &Painter, r: Rect, round: impl Into<CornerRadius>) -> bool {
        let Some(t) = &self.eyes.cam_tex else { return false };
        cover(q, r, t, round.into(), self.prefs.mirror);
        true
    }
    /// How wide my shared picture is for its height.
    pub fn shape_of(&self, who: usize) -> f32 { if who == ME { self.eyes.share_tex.as_ref() } else { self.picture_of(who, SCREEN) }.map_or(16.0 / 9.0, |t| t.aspect_ratio()) }
    /// How sharp a friend's screen arrives.
    pub fn their_share(&self, who: usize) -> Option<(String, String, String)> { let t = self.picture_of(who, SCREEN)?; let [w, h] = t.resolution(); Some((String::new(), format!("{h}p"), format!("Arriving at {w} x {h}. It gets smaller by itself when the connection can't keep up"))) }
    /// A friend's camera. `false` until the first picture is here.
    pub fn their_camera(&self, q: &Painter, r: Rect, who: usize, round: impl Into<CornerRadius>) -> bool { let Some(t) = self.picture_of(who, CAMERA) else { return false }; cover(q, r, t, round.into(), false); true }
    /// What I am sharing. `false` if there is nothing real to draw.
    pub fn my_screen(&self, q: &Painter, r: Rect, round: impl Into<CornerRadius>) -> bool {
        let Some(f) = &self.eyes.share else { return false };
        // While another window is in front, one a second is enough to see that it works.
        f.looked(std::time::Duration::from_millis(if art::awake(q.ctx()) { 90 } else { 1000 }));
        match &self.eyes.share_tex {
            Some(t) => cover(q, r, t, round.into(), false),
            None => { q.rect_filled(r, round, pal().side); q.text(r.center(), Align2::CENTER_CENTER, "Starting", font(15.0, W::S), pal().sub); }
        }
        true
    }
    /// What I am sharing and how, in a few words: name, quality, and what is really going out.
    pub fn my_share(&self) -> Option<(String, String, String)> {
        let f = self.eyes.share.as_ref()?;
        let [w, h] = f.size();
        let name = if f.from.what == What::Window { cased(&f.from.app) } else { f.from.name.clone() };
        let tall = if f.quality.tall == 0 { format!("{h}p") } else { format!("{}p", f.quality.tall) };
        let words = match self.eyes.out[0].as_ref().map(|o| o.0.stats()) {
            Some(s) if s.w > 0 => format!("{} watching. Sending {} x {}, {} pictures and {:.1} Mbit in the last second. {}\nMade by: {}{}", s.lookers, s.w, s.h, s.fps, s.bits as f32 / 1e6, if s.held { "Held back because the connection can't keep up" } else { "A still screen needs fewer" }, s.by, s.why.map_or(String::new(), |w| format!(" ({w})"))),
            Some(_) => "Nobody is watching yet, so nothing is sent".into(),
            _ => format!("{w} x {h}"),
        };
        Some((name, format!("{tall} {}", f.quality.fps), words))
    }
    pub fn my_sound(&self) -> Option<(String, f32)> { self.eyes.tap.as_ref().filter(|t| t.from != Sound::Off).map(|t| (t.from.name(), t.level())) }

    pub fn share_modal(&mut self, ctx: &Context) -> bool {
        let p = pal();
        let now = ctx.input(|i| i.time);
        // Windows come, go and change while this is open.
        if now - self.eyes.looked > 2.5 || self.eyes.looked == 0.0 { self.eyes.looked = now.max(0.01); self.eyes.finder.look(ctx) }
        ctx.request_repaint_after(std::time::Duration::from_millis(400));
        if self.eyes.turn != self.eyes.finder.turn() {
            self.eyes.turn = self.eyes.finder.turn();
            let mut old = std::mem::take(&mut self.eyes.found);
            self.eyes.found = self.eyes.finder.take().into_iter().map(|(s, img)| {
                let had = old.iter().position(|o| o.0.key == s.key).and_then(|k| old.swap_remove(k).1);
                let t = match (img, had) { (Some(img), Some(mut t)) => { t.set(img, TextureOptions::LINEAR); Some(t) } (Some(img), None) => Some(ctx.load_texture("thumb", img, TextureOptions::LINEAR)), (None, had) => had };
                (s, t)
            }).collect();
            if self.eyes.pick.as_ref().is_some_and(|x| !self.eyes.found.iter().any(|f| f.0.key == x.key)) { self.eyes.pick = None }
        }
        // With one screen there is nothing to choose.
        let mut one = self.eyes.found.iter().filter(|f| f.0.what == What::Screen);
        if self.eyes.pick.is_none() && self.eyes.share.is_none() && *self.n.get("sh").unwrap_or(&0) == 0 && let (Some(s), None) = (one.next(), one.next()) { if !self.eyes.own_sound { self.eyes.sound = Sound::All } self.eyes.pick = Some(s.0.clone()) }
        let live = self.eyes.share.is_some();
        if live && self.eyes.pick.is_none() { self.eyes.pick = self.eyes.share.as_ref().map(|f| f.from.clone()) }
        let mut go = false;
        let shut = modal(ctx, "share", 780.0, if live { "Change what you share" } else { "Share your screen" }, "", |ui| {
            let mut tab = *self.i("sh");
            let count = |w| self.eyes.found.iter().filter(|f| f.0.what == w).count();
            let names = [format!("Screens  {}", count(What::Screen)), format!("Windows  {}", count(What::Window))];
            seg(ui, "sh", &mut tab, &[&names[0], &names[1]]);
            *self.i("sh") = tab;
            ui.add_space(8.0);
            let show = if tab == 0 { What::Screen } else { What::Window };
            let list: Vec<(Source, Option<TextureHandle>)> = self.eyes.found.iter().filter(|f| f.0.what == show).cloned().collect();
            let high = (ui.ctx().content_rect().height() - 430.0).clamp(150.0, 366.0);
            ScrollArea::vertical().id_salt(("sources", tab)).max_height(high).min_scrolled_height(high).auto_shrink([false, false]).show(ui, |ui| {
                if list.is_empty() {
                    ui.add_space(high * 0.4);
                    ui.vertical_centered(|ui| label(ui, if self.eyes.turn == 0 { "Looking around" } else if tab == 0 { "No screens found" } else { "No open windows" }, 15.0, W::M, p.sub));
                    return;
                }
                let cols = if list.len() == 1 { 1 } else if list.len() == 2 || list.len() == 4 && tab == 0 { 2 } else { 3 };
                let gap = 14.0;
                let w = if cols == 1 { 420.0 } else { ((ui.available_width() - 12.0 - gap * (cols as f32 - 1.0)) / cols as f32).floor() };
                ui.spacing_mut().item_spacing = vec2(gap, 10.0);
                for row in list.chunks(cols) { ui.horizontal(|ui| for (s, t) in row {
                    let pic = vec2(w, (w * 9.0 / 16.0).round());
                    let (r, resp) = ui.allocate_exact_size(pic + vec2(0.0, 44.0), Sense::click());
                    let resp = named(resp, Role::RadioButton, &s.name).on_hover_cursor(CursorIcon::PointingHand);
                    let b = Rect::from_min_size(r.min, pic).shrink(3.0);
                    let on = self.eyes.pick.as_ref().is_some_and(|x| x.key == s.key);
                    ui.painter().rect_filled(b, 10.0, p.side);
                    match t {
                        Some(t) => { let a = t.aspect_ratio(); let sz = if a > b.width() / b.height() { vec2(b.width(), b.width() / a) } else { vec2(b.height() * a, b.height()) }; cover(ui.painter(), Rect::from_center_size(b.center(), sz), t, CornerRadius::same(if sz.x > b.width() - 2.0 && sz.y > b.height() - 2.0 { 10 } else { 4 }), false) }
                        None => { ui.painter().text(b.center() - vec2(0.0, 9.0), Align2::CENTER_CENTER, i::APP_WINDOW, ico(30.0), p.faint); ui.painter().text(b.center() + vec2(0.0, 18.0), Align2::CENTER_CENTER, if s.size[0] == 0 { "Minimized" } else { "No preview" }, font(12.5, W::M), p.sub); }
                    }
                    if on { ui.painter().rect_stroke(b, 10.0, Stroke::new(3.0, p.accent), StrokeKind::Outside); let c = b.right_top() + vec2(-15.0, 15.0); ui.painter().circle_filled(c, 11.0, p.accent); ui.painter().text(c, Align2::CENTER_CENTER, i::CHECK, ico(14.0), ink_on(p.accent)); }
                    else if resp.hovered() { ui.painter().rect_stroke(b, 10.0, Stroke::new(2.0, p.faint), StrokeKind::Outside); }
                    text_l(ui.painter(), pos2(b.left() + 2.0, b.bottom() + 14.0), &s.name, font(14.0, W::S), p.text, b.width() - 4.0);
                    let sub = match s.what { What::Screen => format!("{} x {}", s.size[0], s.size[1]), _ => cased(&s.app) };
                    text_l(ui.painter(), pos2(b.left() + 2.0, b.bottom() + 32.0), &sub, font(12.5, W::R), p.sub, b.width() - 4.0);
                    if resp.clicked() && !on {
                        if !self.eyes.own_sound { self.eyes.sound = if s.what == What::Window { Sound::App(s.pid, cased(&s.app)) } else { Sound::All } }
                        self.eyes.pick = Some(s.clone());
                    }
                    go |= resp.double_clicked();
                }); }
            });
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().rect_filled(r, 0.0, p.line);
            ui.add_space(4.0);
            let row = |ui: &mut Ui, name: &str, add: &mut dyn FnMut(&mut Ui)| { ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(118.0, 36.0), Sense::hover());
                ui.painter().text(r.left_center(), Align2::LEFT_CENTER, name, font(14.5, W::S), p.text);
                add(ui)
            }); };
            row(ui, "Sharpness", &mut |ui| { seg(ui, "shq", &mut self.prefs.quality, &TALLS); });
            row(ui, "Smoothness", &mut |ui| { seg(ui, "shf", &mut self.prefs.fps, &RATES); label(ui, ["Saves the most, for slides and reading", "Fine for most things", "For games and video"][self.prefs.fps.min(2)], 13.5, W::R, p.sub); });
            row(ui, "Sound", &mut |ui| self.sound_pick(ui));
            row(ui, "Upload limit", &mut |ui| { let mut k = UP.iter().position(|x| *x == self.prefs.up_limit).unwrap_or(0); if seg(ui, "shu", &mut k, &["Automatic", "2 Mbit", "4 Mbit", "8 Mbit", "15 Mbit"]) { self.prefs.up_limit = UP[k] } });
            row(ui, "Mouse pointer", &mut |ui| { toggle(ui, &mut self.prefs.pointer, "Show my mouse pointer"); label(ui, "Show it to everyone watching", 13.5, W::R, p.sub); });
            ui.add_space(6.0);
            let ok = self.eyes.pick.is_some();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                go |= btn_ex(ui, Kind::Primary, None, if live { "Save changes" } else { "Start sharing" }, 0.0, 38.0, ok).clicked() || ok && ui.input(|i| i.key_pressed(Key::Enter));
                let stop = btn(ui, Kind::Ghost, None, "Cancel").clicked();
                if live && btn(ui, Kind::Danger, None, "Stop sharing").clicked() { self.stop_share(); return true }
                stop
            }).inner
        });
        if go && ok_to_go(&self.eyes) { self.start_share(ctx); return true }
        shut
    }

    fn start_share(&mut self, ctx: &Context) {
        let (Some(s), q) = (self.eyes.pick.clone(), Quality::pick(self.prefs.quality, self.prefs.fps)) else { return };
        let Some(c) = &mut self.call else { return };
        let new = self.eyes.share.as_ref().is_none_or(|f| f.from.key != s.key);
        if new { c.strokes.retain(|x| x.on != ME); self.eyes.share_tex = None }
        c.sharing = Some(2);
        // Changing the quality leaves the view alone.
        if new && !c.out.contains(&ME) { c.watching = Some(ME); c.split.clear() }
        if new || self.eyes.share.as_ref().is_some_and(|f| f.quality != q || f.cursor != self.prefs.pointer) { self.eyes.share = Some(Feed::open(ctx, &s, q, self.prefs.pointer)) }
        if self.eyes.tap.as_ref().is_none_or(|t| t.from != self.eyes.sound) { self.eyes.tap = Some(Tap::open(&self.eyes.sound)) }
    }

    /// Which sound goes along, with a meter to see that it is really there.
    fn sound_pick(&mut self, ui: &mut Ui) {
        let p = pal();
        let now = ui.input(|i| i.time);
        let key = Id::unique("share_mics");
        if ui.data(|d| d.get_temp::<f64>(key)).is_none_or(|t| now - t > 3.0) { self.audio.look(); ui.data_mut(|d| { d.insert_temp(key, now); }); }
        let b = btn_ex(ui, Kind::Soft, Some(if self.eyes.sound == Sound::Off { i::SPEAKER_SLASH } else { i::SPEAKER_HIGH }), &line_short(&self.eyes.sound.name()), 270.0, 34.0, true);
        let mut set = None;
        Popup::menu(&b).align(RectAlign::TOP_START).width(300.0).show(|ui| {
            ui.set_width(300.0);
            ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                let mut one = |ui: &mut Ui, icon: &str, s: Sound, text: &str| { let on = self.eyes.sound == s; if menu_item_w(ui, 300.0, icon, text, if on { "Chosen" } else { "" }, false).clicked() { set = Some(s) } };
                one(ui, i::SPEAKER_SLASH, Sound::Off, "No sound");
                one(ui, i::MONITOR, Sound::All, "Everything on this computer");
                let mut apps: Vec<(u32, String)> = vec![];
                if let Some(x) = self.eyes.pick.as_ref().filter(|x| x.what == What::Window) { apps.push((x.pid, cased(&x.app))) }
                for (s, _) in &self.eyes.found { if s.what == What::Window && !apps.iter().any(|a| a.0 == s.pid) { apps.push((s.pid, cased(&s.app))) } }
                if !apps.is_empty() { menu_sep(ui); label(ui, "Only one program", 12.5, W::S, p.sub); }
                for (pid, n) in apps { one(ui, i::APP_WINDOW, Sound::App(pid, n.clone()), &n) }
                let mics = self.audio.found().0;
                if !mics.is_empty() { menu_sep(ui); label(ui, "A microphone or line in", 12.5, W::S, p.sub); }
                for m in mics { one(ui, i::MICROPHONE, Sound::Device(m.clone()), &m) }
            });
        });
        if let Some(s) = set { self.eyes.sound = s; self.eyes.own_sound = true }
        // Listen in as soon as there is something to share, so silence shows before anyone joins.
        if self.eyes.pick.is_some() && self.eyes.tap.as_ref().is_none_or(|t| t.from != self.eyes.sound) { self.eyes.tap = Some(Tap::open(&self.eyes.sound)) }
        let (r, _) = ui.allocate_exact_size(vec2(140.0, 14.0), Sense::hover());
        if self.eyes.sound != Sound::Off { ui.ctx().request_repaint_after(std::time::Duration::from_millis(40)); bars(ui.painter(), r, self.my_sound().map_or(0.0, |s| s.1), p.leaf, p.active) }
    }

    /// Camera choice and a live picture, for the settings page.
    pub fn camera_settings(&mut self, ui: &mut Ui) {
        let p = pal();
        let now = ui.input(|i| i.time);
        let list = self.eyes.finder.cams();
        // Keep looking until there is one, then now and again.
        if self.eyes.cams_at == 0.0 || now - self.eyes.cams_at > if list.as_ref().is_some_and(|l| !l.is_empty()) { 8.0 } else { 3.0 } { self.eyes.cams_at = now.max(0.01); self.eyes.finder.look_cams(ui.ctx()) }
        let list = list.unwrap_or_default();
        super::settings::opt(ui, "Camera", "What people see you through", |ui| {
            let cur = if self.prefs.cam.is_empty() { list.first().map(|c| c.name.clone()).unwrap_or("No camera found".into()) } else { self.prefs.cam.clone() };
            ComboBox::from_id_salt("dev_cam").width(250.0).truncate().selected_text(cur).show_ui(ui, |ui| {
                for c in &list { ui.selectable_value(&mut self.prefs.cam, c.name.clone(), &c.name); }
                if list.is_empty() { label(ui, "Plug one in and it shows up here", 14.0, W::R, p.sub); }
            });
        });
        super::settings::opt(ui, "Camera sharpness", "Your camera uses the closest it can do", |ui| { seg(ui, "camq", &mut self.prefs.cam_quality, &CAMS); });
        super::settings::opt(ui, "Mirror my video", "Only you see it flipped", |ui| { toggle(ui, &mut self.prefs.mirror, "Mirror my video"); });
        let w = ui.available_width().min(520.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, w * 9.0 / 16.0), Sense::hover());
        if self.eyes.preview { self.eyes.seen = now }
        if self.eyes.preview && self.my_camera(ui.painter(), r, 14) {
            let b = Rect::from_min_size(r.right_top() + vec2(-86.0, 10.0), vec2(76.0, 30.0));
            let x = named(ui.interact(b, Id::unique("cam_stop"), Sense::click()), Role::Button, "Stop camera test").on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().rect_filled(b, 10.0, Color32::from_black_alpha(if x.hovered() { 220 } else { 160 }));
            ui.painter().text(b.center(), Align2::CENTER_CENTER, "Stop", font(13.5, W::S), Color32::WHITE);
            if x.clicked() { self.eyes.preview = false }
        } else {
            ui.painter().rect_filled(r, 14.0, p.side);
            let on = self.eyes.preview;
            let s = if on { "Starting your camera".to_owned() } else { self.eyes.cam_err.clone().unwrap_or("Nobody sees this but you".into()) };
            ui.painter().text(r.center() - vec2(0.0, 48.0), Align2::CENTER_CENTER, i::VIDEO_CAMERA, ico(34.0), p.faint);
            ui.painter().text(r.center() - vec2(0.0, 14.0), Align2::CENTER_CENTER, s, font(14.5, W::M), p.sub);
            if !on { at(ui, UiBuilder::new().max_rect(Rect::from_center_size(r.center() + vec2(0.0, 28.0), vec2(150.0, 38.0))), |ui| if btn_ex(ui, Kind::Primary, None, "Test my camera", 150.0, 38.0, true).clicked() { self.eyes.preview = true; self.eyes.seen = now; self.eyes.cam_err = None }); }
        }
        ui.add_space(8.0);
    }

    /// While my camera is on but has not sent anything yet.
    pub fn camera_wait(&self, q: &Painter, r: Rect) { q.rect_filled(r, 14.0, pal().side); q.text(r.center(), Align2::CENTER_CENTER, i::VIDEO_CAMERA, ico(26.0), pal().faint); }

    /// Someone's shared screen, real or made up.
    pub fn paint_share(&self, q: &Painter, r: Rect, who: usize, round: impl Into<CornerRadius> + Copy) {
        if who == ME && self.my_screen(q, r, round) { return }
        if self.real() && who != ME {
            if !self.watched(who) { q.rect_filled(r, round, pal().side); return }
            match self.picture_of(who, SCREEN) { Some(t) => cover(q, r, t, round.into(), false), None => { q.rect_filled(r, round, pal().side); q.text(r.center(), Align2::CENTER_CENTER, "Waiting for the picture", font(15.0, W::S), pal().sub); } }
            return;
        }
        art::paint_scene(q, r, self.stream_scene(who), round);
    }
}
fn ok_to_go(e: &Eyes) -> bool { e.pick.is_some() }
fn line_short(s: &str) -> String { if s.chars().count() > 30 { s.chars().take(29).collect::<String>().trim_end().to_owned() + "…" } else { s.to_owned() } }
