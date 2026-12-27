//! Voice and video calls, screen shares, drawing, pings and reactions.
use crate::app::*;
use crate::art;
use crate::data::*;
use crate::icons as i;
use crate::kit::*;
use crate::theme::*;
use eframe::egui::{self, *};
use eframe::egui::emath::Rot2;

pub const INKS: [u32; 6] = [0xFFC145, 0xF2808E, 0x83B8EB, 0x92CE92, 0xFFFFFF, 0x1B161D];
const REACTS: [&str; 6] = ["clap", "joy", "heart", "scream", "fire", "eyes"];

/// Streams side by side at most.
const MOST: usize = 4;
fn stream_id(who: usize) -> ViewportId { ViewportId::from_hash_of(("stream", who)) }

/// Places for a few wide pictures, as large as they can all be. A row that is not full sits in the middle.
fn tiles(area: Rect, n: usize) -> Vec<Rect> {
    let gap = 10.0;
    let size = |cols: usize| { let rows = n.div_ceil(cols); vec2((area.width() - gap * (cols as f32 - 1.0)) / cols as f32, (area.height() - gap * (rows as f32 - 1.0)) / rows as f32) };
    let wide = |s: Vec2| s.x.min(s.y * 16.0 / 9.0);
    let cols = (1..=n.max(1)).rev().max_by(|a, b| wide(size(*a)).total_cmp(&wide(size(*b)))).unwrap_or(1);
    let mut s = size(cols);
    // Tall leftovers go around the group, not between the pictures.
    if n > 1 { s = vec2(s.x.min(s.y * 16.0 / 9.0), s.y.min(s.x / 1.6)) }
    let rows = n.div_ceil(cols) as f32;
    let top = area.center().y - (rows * s.y + (rows - 1.0) * gap) * 0.5;
    (0..n).map(|k| {
        let row = k / cols;
        let here = if (row + 1) * cols > n { n - row * cols } else { cols };
        let x = area.center().x - (here as f32 * s.x + (here as f32 - 1.0) * gap) * 0.5 + (k % cols) as f32 * (s.x + gap);
        Rect::from_min_size(pos2(x, top + row as f32 * (s.y + gap)), s)
    }).collect()
}

impl App {
    pub fn join(&mut self, ctx: &Context, v: View) {
        self.mic_test(false);
        if self.peer(v).is_some() && !self.ring(ctx, v) { return }
        // Muting and deafening come along from one call to the next.
        let (mut muted, mut deaf, mut was) = self.call.as_ref().map(|c| (c.muted, c.deaf, c.was_muted)).unwrap_or_default();
        let away = matches!(v, View::Chan(c, ch) if self.d.comms[c].chan(ch).is_some_and(|x| x.away));
        if away && !deaf { was = muted; muted = true; deaf = true }
        self.leave_call();
        self.side = if matches!(v, View::Chan(..)) { Side::Members } else { self.side };
        let watch = self.people(v).contains(&10).then_some(10).filter(|_| !self.real());
        self.call = Some(Call { at: v, since: ctx.input(|i| i.time), muted, deaf, was_muted: was, cam: false, sharing: None, watching: watch, full: false, undone: vec![], live: false, live_on: 0, split: vec![], out: vec![], open: false, last: None, focus: self.people(v).first().copied().unwrap_or(ME), tool: 1, ink: 0, thick: 4.0, strokes: if watch.is_some() { demo_ink() } else { vec![] }, pings: vec![], floaters: vec![] });
        if self.call_words().is_none() { self.say(ctx, if away { "You're away. Undeafen when you're back" } else { "You're in" }) }
    }
    pub fn leave_call(&mut self) { if self.call.take().is_some_and(|c| self.peer(c.at).is_some()) { self.hang_up() } }

    pub fn people(&self, v: View) -> Vec<usize> {
        match v { View::Chan(c, ch) => self.d.comms[c].chan(ch).map(|c| c.voice.clone()).unwrap_or_default(), View::Dm(k) if self.peer(v).is_some() => self.d.dms[k].with.iter().copied().filter(|u| self.joined(*u)).collect(), View::Dm(k) => self.d.dms[k].with.clone(), _ => vec![] }
    }

    /// Everyone sharing a screen in this call.
    pub fn sharers(&self, v: View) -> Vec<usize> {
        let who = self.people(v);
        let mut out: Vec<usize> = if who.contains(&10) && !self.real() { [10, 1, 8].into_iter().filter(|u| who.contains(u)).collect() } else { vec![] };
        if self.real() { out.extend(who.iter().copied().filter(|u| self.shows(*u).0)) }
        if self.call.as_ref().is_some_and(|c| c.at == v && c.sharing.is_some()) { out.push(ME) }
        out
    }
    pub fn stream_scene(&self, who: usize) -> u8 {
        if self.real() { return 2 }
        match who { ME => self.call.as_ref().and_then(|c| c.sharing).unwrap_or(2), 10 => 7, 8 => 5, _ => 3 }
    }
    pub fn mic_off(&self, u: usize) -> bool { self.hush.contains(&u) || self.deafs.contains(&u) || self.silenced.contains(&u) || (u == ME && self.call.as_ref().is_some_and(|c| c.muted)) }

    /// Simulated speech so tiles and rows light up.
    pub fn talking(&self, u: usize, now: f32, v: View) -> bool {
        // Only people in the call can tell who is speaking.
        if self.call.as_ref().is_none_or(|c| c.at != v || c.deaf) { return false }
        if u != ME && let Some((_, on)) = self.voice_of(u) { return on && !self.mic_off(u) }
        if !pal().motion && !self.real() { return u == 1 || u == 3 }
        if u != ME && self.mic_off(u) { return false }
        if u == ME { return self.call.as_ref().is_some_and(|c| c.at == v && !c.muted) && self.audio.mic().1 }
        let n = self.people(v).len().max(1) as f32;
        let slot = self.people(v).iter().position(|x| *x == u).unwrap_or(0) as f32;
        let turn = (now * 0.22 + slot / n).fract();
        turn < 0.9 / n && (now * 6.0 + u as f32).sin() > -0.75
    }

    pub fn stage(&mut self, ui: &mut Ui, v: View) {
        let p = pal();
        let full = ui.max_rect();
        let here = self.call.as_ref().is_some_and(|c| c.at == v);
        let now = art::now(ui.ctx());
        art::animate(ui.ctx());
        let mut who = self.people(v);
        if here { who.insert(0, ME) }
        if !here { self.lobby(ui, v, &who); return }

        let dock_h = 78.0;
        let area = Rect::from_min_max(full.min + vec2(14.0, 14.0), full.max - vec2(14.0, dock_h));
        let all = self.sharers(v);
        let live: Vec<usize> = {
            let c = self.call.as_mut().unwrap();
            c.out.retain(|w| all.contains(w));
            let live: Vec<usize> = all.iter().copied().filter(|w| !c.out.contains(w)).collect();
            let mut show: Vec<usize> = c.watching.into_iter().chain(c.split.iter().copied()).filter(|w| live.contains(w)).collect();
            show.truncate(MOST);
            c.watching = (!show.is_empty()).then(|| show.remove(0));
            c.split = show;
            live
        };
        let show: Vec<usize> = { let c = self.call.as_ref().unwrap(); c.watching.into_iter().chain(c.split.iter().copied()).collect() };
        if !show.is_empty() {
            let shelf = self.prefs.shelf;
            let strip = if shelf && area.height() > 330.0 { 104.0 } else { 0.0 };
            let screen = Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - strip));
            let pic = screen.with_max_y(screen.bottom() - if shelf { 68.0 } else { 14.0 });
            // Without the tools in reach, a click on the picture should not draw.
            let tool = self.call.as_ref().unwrap().tool;
            if !shelf { self.call.as_mut().unwrap().tool = 0 }
            for (who, r) in show.iter().zip(tiles(pic, show.len())) { self.share(ui, r, *who, v, None); }
            if !shelf { self.call.as_mut().unwrap().tool = tool }
            self.shelf_handle(ui, pos2(pic.center().x, pic.bottom() + 8.0));
            if shelf { self.ink_bar(ui, Rect::from_min_max(pos2(screen.left(), pic.bottom() + 18.0), screen.max)) }
            if strip > 0.0 {
                let n = who.len() as f32;
                let tw = ((area.width() - (n - 1.0) * 8.0) / n).min(168.0);
                let x0 = area.center().x - (n * tw + (n - 1.0) * 8.0) * 0.5;
                for (k, u) in who.iter().enumerate() { let r = Rect::from_min_size(pos2(x0 + k as f32 * (tw + 8.0), area.bottom() - strip + 10.0), vec2(tw, strip - 10.0)); self.tile(ui, r, *u, v, now, true) }
            }
        } else {
            let mut n = who.len();
            n += live.len();
            let mut best = (1, 0.0);
            for cols in 1..=n {
                let rows = n.div_ceil(cols);
                let w = ((area.width() - (cols as f32 - 1.0) * 10.0) / cols as f32).min(((area.height() - (rows as f32 - 1.0) * 10.0) / rows as f32) * 1.6);
                if w > best.1 { best = (cols, w) }
            }
            let (cols, w) = (best.0, best.1.clamp(90.0, 560.0));
            let h = w / 1.6;
            let rows = n.div_ceil(cols);
            let y0 = area.center().y - (rows as f32 * h + (rows as f32 - 1.0) * 10.0) * 0.5;
            for k in 0..n {
                let (cx, cy) = (k % cols, k / cols);
                let in_row = if cy == rows - 1 { n - cy * cols } else { cols };
                let x0 = area.center().x - (in_row as f32 * w + (in_row as f32 - 1.0) * 10.0) * 0.5;
                let r = Rect::from_min_size(pos2(x0 + cx as f32 * (w + 10.0), y0 + cy as f32 * (h + 10.0)), vec2(w, h));
                if k < who.len() { self.tile(ui, r, who[k], v, now, false) } else {
                    let owner = live[k - who.len()];
                    let resp = named(ui.interact(r, ui.scope_id().with(("watch", owner)), Sense::click()), Role::Button, "Watch screen").on_hover_cursor(CursorIcon::PointingHand);
                    self.paint_share(ui.painter(), r, owner, 14);
                    if owner == ME || !self.real() { ui.painter().rect_filled(r, 14.0, Color32::from_black_alpha(if resp.hovered() { 90 } else { 130 })); } else if resp.hovered() { ui.painter().rect_filled(r, 14.0, p.active); }
                    ui.painter().text(r.center() - vec2(0.0, 14.0), Align2::CENTER_CENTER, i::MONITOR_PLAY, ico_fill(32.0), p.accent);
                    ui.painter().text(r.center() + vec2(0.0, 18.0), Align2::CENTER_CENTER, if owner == ME { "See what you share".to_owned() } else { format!("Watch {}'s screen", self.user(owner).name.split(' ').next().unwrap()) }, font(14.5, W::S), Color32::WHITE);
                    if resp.clicked() { self.call.as_mut().unwrap().watching = Some(owner) }
                }
            }
        }
        self.dock(ui, Rect::from_min_max(pos2(full.left(), full.bottom() - dock_h), full.max), v);
    }

    fn on_camera(&self, u: usize, v: View) -> bool { if u == ME { self.call.as_ref().is_some_and(|c| c.cam) } else if self.real() { self.shows(u).1 } else { !self.real() && (u == 13 || u == 3 && matches!(v, View::Chan(0, _))) } }

    /// The stream to show in the bar of a private call, unless it has a window of its own.
    fn bar_stream(&self, v: View) -> Option<usize> {
        let c = self.call.as_ref()?;
        let live: Vec<usize> = self.sharers(v).into_iter().filter(|w| !c.out.contains(w)).collect();
        c.watching.filter(|w| live.contains(w)).or(live.first().copied())
    }
    pub fn call_bar_height(&self, v: View) -> f32 { if self.bar_stream(v).is_some() || self.on_camera(ME, v) || self.people(v).iter().any(|u| self.on_camera(*u, v)) { 98.0 } else { 74.0 } }

    /// A private call, small: who is in it, what is being shown, and the buttons.
    pub fn call_bar(&mut self, ui: &mut Ui, v: View) {
        let p = pal();
        let all = ui.max_rect();
        let now = art::now(ui.ctx());
        art::animate(ui.ctx());
        ui.painter().hline(all.x_range(), all.top() + 0.5, Stroke::new(1.0, p.line));
        let ctl = 474.0_f32.min(all.width() - 12.0);
        let left = Rect::from_min_max(all.min + vec2(14.0, 10.0), pos2(all.right() - ctl - 4.0, all.bottom() - 10.0));
        self.dock(ui, Rect::from_min_max(pos2(all.right() - ctl, all.top() + 4.0), all.max), v);
        let mut x = left.left();
        let mut open = false;
        if let Some(who) = self.bar_stream(v) {
            let asp = self.shape_of(who);
            let r = Rect::from_min_size(pos2(x, left.top()), vec2(left.height() * asp.clamp(0.8, 2.2), left.height()));
            if r.right() <= left.right() {
                let name = if who == ME { "Your stream".to_owned() } else { format!("{}'s stream", self.user(who).name.split(' ').next().unwrap()) };
                let resp = named(ui.interact(r, ui.scope_id().with("bar_stream"), Sense::click()), Role::Button, &name).on_hover_cursor(CursorIcon::PointingHand);
                self.paint_share(ui.painter(), r, who, 10);
                if who != ME && !self.watched(who) { ui.painter().text(r.center() - vec2(0.0, 9.0), Align2::CENTER_CENTER, i::MONITOR_PLAY, ico_fill(22.0), p.accent); ui.painter().text(r.center() + vec2(0.0, 14.0), Align2::CENTER_CENTER, "Watch", font(13.0, W::S), p.text); }
                ui.painter().rect_stroke(r, 10.0, Stroke::new(if resp.hovered() { 2.0 } else { 1.0 }, if resp.hovered() { p.accent } else { p.line }), StrokeKind::Inside);
                if resp.hovered() { ui.painter().rect_filled(r, 10.0, Color32::from_black_alpha(120)); ui.painter().text(r.center(), Align2::CENTER_CENTER, i::ARROWS_OUT_SIMPLE, ico(22.0), Color32::WHITE); }
                if resp.on_hover_text(format!("{name}. Click to make it big")).clicked() { self.call.as_mut().unwrap().watching = Some(who); open = true }
                x = r.right() + 12.0;
            }
        }
        let mut who = self.people(v);
        who.insert(0, ME);
        // Still being called: there, but not in yet.
        let absent = if self.call_words() == Some("Calling") && let View::Dm(k) = v { self.d.dms[k].with.first().copied() } else { None };
        who.extend(absent);
        let mut hidden = 0;
        for (k, u) in who.iter().enumerate() {
            // A camera takes the room of three faces, so it only shows when everyone still fits.
            let rest = (who.len() - k - 1) as f32 * 52.0;
            let cam = self.on_camera(*u, v) && x + left.height() * 16.0 / 9.0 + rest <= left.right();
            let w = if cam { left.height() * 16.0 / 9.0 } else { 46.0 };
            // Leave room to say how many more there are.
            if x + w > left.right() - if k + 1 < who.len() { 34.0 } else { 0.0 } { hidden = who.len() - k; break }
            if cam { self.tile(ui, Rect::from_min_size(pos2(x, left.top()), vec2(w, left.height())), *u, v, now, true) } else {
                let c = pos2(x + 23.0, left.center().y);
                let us = self.user(*u).clone();
                let resp = named(ui.interact(Rect::from_center_size(c, Vec2::splat(46.0)), ui.scope_id().with(("bar", *u)), Sense::click()), Role::Button, &us.name).on_hover_cursor(CursorIcon::PointingHand);
                if self.talking(*u, now, v) { ui.painter().circle_filled(c, 22.0 + (now * 9.0).sin(), p.leaf); ui.painter().circle_filled(c, 19.5, p.rail); }
                avatar(ui.painter(), c, 17.0, &us, None);
                if absent == Some(*u) { let k = (now * 0.7).fract(); ui.painter().circle_filled(c, 18.0, alpha(p.rail, 0.55)); ui.painter().circle_stroke(c, 17.0 + 6.0 * k, Stroke::new(2.0, alpha(p.sub, 1.0 - k))); }
                let off = if self.deaf(*u) { Some(i::HEADPHONES_SLASH) } else if self.mic_off(*u) { Some(i::MICROPHONE_SLASH) } else { None };
                if let Some(icon) = off { let m = c + vec2(14.0, 13.0); ui.painter().circle_filled(m, 9.5, p.rail); ui.painter().circle_filled(m, 8.0, p.raised); ui.painter().text(m, Align2::CENTER_CENTER, icon, ico_fill(10.5), p.sub); }
                if resp.clicked() { self.show_profile(ui.ctx(), *u, c) }
                self.person_menu(&resp, *u, None);
                resp.on_hover_text(&us.name);
            }
            x += w + 6.0;
        }
        if hidden > 0 && x + 28.0 <= left.right() { ui.painter().text(pos2(x + 4.0, left.center().y), Align2::LEFT_CENTER, format!("+{hidden}"), font(13.5, W::S), p.sub); x += 34.0 }
        let secs = self.call.as_ref().map_or(0, |c| (ui.input(|i| i.time) - c.since) as u32);
        if left.right() - x > 76.0 {
            text_l(ui.painter(), pos2(x + 8.0, left.center().y - 9.0), self.call_words().unwrap_or("In a call"), font(14.0, W::S), p.text, left.right() - x - 8.0);
            let route = self.peer(v).and_then(|k| self.live.as_ref()?.core.path(&k)).filter(|_| self.call_words().is_none());
            let r = ui.painter().text(pos2(x + 8.0, left.center().y + 10.0), Align2::LEFT_CENTER, match route { Some((direct, ms)) => format!("{}:{:02}  {ms} ms{}", secs / 60, secs % 60, if direct { "" } else { "  relay" }), None => format!("{}:{:02}", secs / 60, secs % 60) }, mono(12.5), p.sub);
            if let Some((direct, _)) = route { ui.interact(r, ui.scope_id().with("route"), Sense::hover()).on_hover_text(if direct { "Straight from your computer to theirs" } else { "Your routers wouldn't connect directly, so this goes through a relay. It can't listen in" }); }
        }
        if open && let Some(c) = &mut self.call { c.open = true }
    }

    fn lobby(&mut self, ui: &mut Ui, v: View, who: &[usize]) {
        let p = pal();
        let (_, name) = self.title(v);
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.5 - 130.0).max(20.0));
            let n = who.len().max(1);
            let (r, _) = ui.allocate_exact_size(vec2(n as f32 * 52.0 + 16.0, 72.0), Sense::hover());
            if who.is_empty() { art::paint_mark(ui.painter(), Rect::from_center_size(r.center(), vec2(56.0, 63.0)), false) }
            for (k, u) in who.iter().enumerate() {
                let c = pos2(r.left() + 34.0 + k as f32 * 52.0, r.center().y);
                ui.painter().circle_filled(c, 33.0, p.rail);
                avatar(ui.painter(), c, 29.0, self.user(*u), None);
            }
            ui.add_space(10.0);
            label(ui, &name, 28.0, W::D, p.text);
            let s = match who.len() { 0 => "Nobody is here yet. Go first and leave the light on.".to_owned(), 1 => format!("{} is here", self.user(who[0]).name), 2 => format!("{} and {} are here", self.user(who[0]).name, self.user(who[1]).name), n => format!("{}, {} and {} more are here", self.user(who[0]).name, self.user(who[1]).name, n - 2) };
            label(ui, s, 15.0, W::R, p.sub);
            ui.add_space(10.0);
            if btn_ex(ui, Kind::Primary, Some(i::SPEAKER_HIGH), "Join voice", 150.0, 42.0, true).clicked() { self.join(ui.ctx(), v) }
        });
    }

    fn tile(&mut self, ui: &mut Ui, r: Rect, u: usize, v: View, now: f32, small: bool) {
        let p = pal();
        let us = self.user(u).clone();
        let resp = named(ui.interact(r, ui.scope_id().with(("tile", u, small)), Sense::click()), Role::Button, &us.name);
        let talk = self.talking(u, now, v);
        let (muted, cam, sharing) = (self.mic_off(u), self.on_camera(u, v), self.sharers(v).contains(&u));
        let cr = 14.0;
        let real = cam && (u == ME || self.real()) && (if u == ME { self.my_camera(ui.painter(), r, cr) } else { self.their_camera(ui.painter(), r, u, cr) } || { self.camera_wait(ui.painter(), r); true });
        if real {} else if cam {
            art::paint_scene(ui.painter(), r, us.look.banner, cr);
            ui.painter().rect_filled(r, cr, Color32::from_black_alpha(50));
        } else {
            ui.painter().rect_filled(r, cr, mix(p.side, us.look.c1, if p.dark { 0.16 } else { 0.24 }));
        }
        let rad = (r.height() * if cam { 0.36 } else { 0.25 }).clamp(18.0, 86.0);
        let c = if cam { pos2(r.center().x, r.bottom() - rad * 0.82 - if small { 6.0 } else { 14.0 }) } else { r.center() - vec2(0.0, if small { 8.0 } else { 4.0 }) };
        if talk && !cam { for k in 0..2 { let g = 1.12 + 0.10 * k as f32 + 0.05 * (now * 9.0).sin(); ui.painter().circle_filled(c, rad * g, alpha(p.leaf, 0.22)); } }
        let q = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        if !real { avatar(&q, c, rad, &us, None) }
        if talk { ui.painter().rect_stroke(r, cr, Stroke::new(2.5, p.leaf), StrokeKind::Inside); } else if resp.hovered() { ui.painter().rect_stroke(r, cr, Stroke::new(1.0, p.faint), StrokeKind::Inside); }
        let fs = if small { 12.0 } else { 13.5 };
        let marks = [muted, self.deaf(u), self.quiet.contains(&u)].iter().filter(|x| **x).count() as f32 * (fs + 5.0);
        let g = line(ui.painter(), &us.name, font(fs, W::S), Color32::WHITE, r.width() - 30.0 - marks);
        let tag = Rect::from_min_size(pos2(r.left() + 8.0, r.bottom() - fs - 18.0), vec2(g.size().x + 16.0 + marks, fs + 10.0));
        ui.painter().rect_filled(tag, 8.0, Color32::from_black_alpha(140));
        self.voice_marks(ui.painter(), pos2(tag.left() + marks - 1.0, tag.center().y), u, fs + 1.0);
        ui.painter().galley(pos2(tag.left() + marks + 8.0, tag.center().y - g.size().y * 0.5), g, Color32::WHITE);
        if sharing && !small { let b = Rect::from_min_size(r.right_top() + vec2(-86.0, 10.0), vec2(76.0, 24.0)); ui.painter().rect_filled(b, 8.0, p.rose); ui.painter().text(b.center(), Align2::CENTER_CENTER, "Sharing", font(12.5, W::B), ink_on(p.rose)); }
        if small && sharing { ui.painter().text(r.right_top() + vec2(-15.0, 14.0), Align2::CENTER_CENTER, i::MONITOR_PLAY, ico_fill(17.0), p.rose); }
        if resp.clicked() { if sharing { self.pick_stream(ui.ctx(), u) } else { self.show_profile(ui.ctx(), u, r.center()) } }
        self.person_menu(&resp, u, Self::comm_of(v));
    }

    /// Someone's stream was picked from the row of people. In split view it joins the others, or leaves them.
    fn pick_stream(&mut self, ctx: &Context, u: usize) {
        let c = self.call.as_mut().unwrap();
        if c.out.contains(&u) { return ctx.send_viewport_cmd_to(stream_id(u), ViewportCommand::Focus) }
        if c.split.is_empty() || c.watching.is_none() { c.watching = Some(u); return }
        if c.watching == Some(u) { c.watching = Some(c.split.remove(0)) }
        else if let Some(k) = c.split.iter().position(|w| *w == u) { c.split.remove(k); }
        else { c.split.truncate(MOST - 2); c.split.push(u) }
    }

    /// A small tab that folds the tools and people away, and brings them back.
    fn shelf_handle(&mut self, ui: &mut Ui, at: Pos2) {
        let p = pal();
        let up = !self.prefs.shelf;
        let tip = if up { "Show tools and people" } else { "Hide tools and people" };
        let hit = named(ui.interact(Rect::from_center_size(at, vec2(96.0, 18.0)), ui.scope_id().with("shelf"), Sense::click_and_drag()), Role::Button, tip).on_hover_cursor(CursorIcon::PointingHand);
        let r = Rect::from_center_size(at, vec2(52.0, 14.0));
        ui.painter().rect_filled(r, 7.0, if hit.hovered() || hit.dragged() { p.active } else { p.raised });
        ui.painter().text(r.center(), Align2::CENTER_CENTER, if up { i::CARET_UP } else { i::CARET_DOWN }, ico(12.0), if hit.hovered() { p.text } else { p.sub });
        // Pulling it the right way does the same as a click.
        let pull = if hit.dragged() { hit.interact_pointer_pos().map_or(0.0, |q| q.y - at.y) } else { 0.0 };
        if hit.clicked() || pull > 22.0 && !up || pull < -22.0 && up { self.prefs.shelf = up }
        hit.on_hover_text(tip);
    }

    /// Streams that were moved out, each in a window that can be any size and on any screen.
    pub fn stream_windows(&mut self, ctx: &Context) {
        let Some((v, out)) = self.call.as_ref().map(|c| (c.at, c.out.clone())) else { return };
        let live = self.sharers(v);
        for who in out {
            if !live.contains(&who) { if let Some(c) = &mut self.call { c.out.retain(|w| *w != who) } continue }
            let name = if who == ME { "Your stream".to_owned() } else { format!("{}'s stream", self.user(who).name.split(' ').next().unwrap()) };
            let mut back = false;
            ctx.show_viewport_immediate(stream_id(who), ViewportBuilder::default().with_title(format!("{name} · Porchlight")).with_inner_size([1120.0, 630.0]).with_min_inner_size([360.0, 220.0]), |ui, _| {
                let all = ui.max_rect();
                ui.painter().rect_filled(all, 0.0, Color32::BLACK);
                let (still, busy, full, esc, f11, shut) = ui.input(|i| (i.pointer.time_since_last_movement(), i.pointer.any_down(), i.viewport().fullscreen.unwrap_or(false), i.key_pressed(Key::Escape), i.key_pressed(Key::F11), i.viewport().close_requested()));
                art::animate(ui.ctx());
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(400));
                // Everything on top of the picture goes away while the mouse rests.
                let show = ui.ctx().pointer_hover_pos().is_some() && (still < 2.2 || busy);
                let act = self.share(ui, all, who, v, Some(show));
                let drawing = self.call.as_ref().is_some_and(|c| c.live);
                if show && !drawing && all.height() > 260.0 { self.ink_bar(ui, Rect::from_min_max(pos2(all.left() + 10.0, all.bottom() - 60.0), all.max - vec2(10.0, 10.0))) }
                if act == Some(5) || f11 || esc && full { ui.ctx().send_viewport_cmd(ViewportCommand::Fullscreen(!full)) }
                back = act == Some(6) || shut;
            });
            if back && let Some(c) = &mut self.call {
                c.out.retain(|w| *w != who);
                // It goes back to where it came from, next to whatever is being watched now.
                if c.watching.is_none() { c.watching = Some(who) } else if c.split.len() + 1 < MOST { c.split.push(who) }
                ctx.request_repaint();
            }
        }
    }

    /// A shared screen with ink, pings and floating reactions on top. In a window of its own, `alone` says whether to
    /// show the buttons, and the button that was pressed comes back.
    fn share(&mut self, ui: &mut Ui, area: Rect, who: usize, v: View, alone: Option<bool>) -> Option<u8> {
        let p = pal();
        let asp = self.shape_of(who);
        let w = area.width().min(area.height() * asp);
        let r = Rect::from_center_size(area.center(), vec2(w, w / asp));
        let now = art::now(ui.ctx());
        let scene = self.stream_scene(who);
        self.paint_share(ui.painter(), r, who, if alone.is_some() { 0 } else { 14 });
        if scene == 7 && who != ME { game_hud(ui.painter(), r, now, self) }
        let resp = ui.interact(r, ui.scope_id().with(("ink", who)), Sense::click_and_drag());
        let names: Vec<(usize, String, Color32)> = self.people(self.call.as_ref().unwrap().at).iter().chain(&[ME]).map(|u| (*u, self.user(*u).name.split(' ').next().unwrap().to_owned(), self.user(*u).look.c1)).collect();
        let c = self.call.as_mut().unwrap();
        let to_n = |q: Pos2| pos2(((q.x - r.left()) / r.width()).clamp(0.0, 1.0), ((q.y - r.top()) / r.height()).clamp(0.0, 1.0));
        let to_s = |q: Pos2| pos2(r.left() + q.x * r.width(), r.top() + q.y * r.height());
        let k = r.width() / 900.0;
        // Every pointer sample since the last frame, so quick strokes stay round.
        let (pressed, down, now_at, samples) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.interact_pos(), i.events.iter().filter_map(|e| if let egui::Event::PointerMoved(q) = e { Some(*q) } else { None }).collect::<Vec<_>>()));
        let mut ping = None;
        let start = pressed && resp.is_pointer_button_down_on();
        if start && c.tool > 0 && let Some(q) = now_at {
            c.live = true;
            c.live_on = who;
            if c.tool <= 5 {
                let soft = c.tool == 2;
                c.undone.clear();
                c.strokes.push(Stroke_ { color: alpha(hex(INKS[c.ink]), if soft { 0.42 } else { 1.0 }), w: if soft { c.thick * 3.6 } else { c.thick }, pts: vec![to_n(q)], who: ME, on: who, hard: matches!(c.tool, 3 | 4) });
            } else if c.tool == 7 { c.pings.push(Ping { at: to_n(q), born: now, who: ME, on: who }); ping = Some(to_n(q)) }
        }
        if c.live && c.live_on == who {
            for q in samples.iter().copied().chain(now_at) {
                match c.tool {
                    1 | 2 => if let Some(s) = c.strokes.last_mut() && (to_s(*s.pts.last().unwrap()) - q).length() > 2.0 { s.pts.push(to_n(q)) },
                    3..=5 => if let Some(s) = c.strokes.last_mut() {
                        let a = to_s(s.pts[0]);
                        let b = to_s(to_n(q));
                        let pts: Vec<Pos2> = match c.tool {
                            3 => { let d = (a - b).normalized() * (10.0 + c.thick * 2.6) * k.max(0.5); vec![a, b, b + Rot2::from_angle(0.5) * d, b, b + Rot2::from_angle(-0.5) * d] }
                            4 => vec![a, pos2(b.x, a.y), b, pos2(a.x, b.y), a, a + (pos2(b.x, a.y) - a).normalized() * 2.0],
                            // The first point stays the corner that was pressed.
                            _ => std::iter::once(a).chain((0..=40).map(|n| { let t = n as f32 / 40.0 * std::f32::consts::TAU; a.lerp(b, 0.5) + vec2((b.x - a.x) * 0.5 * t.cos(), (b.y - a.y) * 0.5 * t.sin()) })).collect(),
                        };
                        s.pts = pts.into_iter().map(to_n).collect();
                    },
                    6 => { let hit = |s: &Stroke_| s.pts.len() == 1 && (to_s(s.pts[0]) - q).length() < 14.0 || s.pts.windows(2).any(|w| near(q, to_s(w[0]), to_s(w[1])) < 9.0 + s.w * k * 0.5); c.strokes.retain(|s| s.on != who || !hit(s)) }
                    _ => {}
                }
            }
            if !down { c.live = false }
            ui.ctx().request_repaint();
        }
        let q = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        for s in c.strokes.iter().filter(|s| s.on == who) {
            let pts: Vec<Pos2> = s.pts.iter().map(|x| to_s(*x)).collect();
            if pts.len() == 1 { q.circle_filled(pts[0], s.w * k * 0.6, s.color); } else {
                // Circles keep their pressed corner as a hidden first point.
                let round = !s.hard && pts.len() == 42;
                let pts: Vec<Pos2> = if round { pts[1..].to_vec() } else { pts.clone() };
                q.add(Shape::line(if s.hard { pts.clone() } else { smooth(&pts) }, Stroke::new((s.w * k).max(1.5), s.color)));
                if s.hard { for x in &pts { q.circle_filled(*x, (s.w * k).max(1.5) * 0.5, s.color); } }
                let pts = &pts;
                if s.color.a() == 255 { q.circle_filled(pts[0], s.w * k * 0.5, s.color); q.circle_filled(*pts.last().unwrap(), s.w * k * 0.5, s.color); }
            }
            if s.who != ME && !s.hard && let Some((_, n, col)) = names.iter().find(|n| n.0 == s.who) { tag(&q, *pts.last().unwrap() + vec2(10.0, 8.0), n, *col) }
        }
        // other people's pings, so the overlay feels alive
        if who == 10 && p.motion && c.pings.iter().all(|x| x.who == ME) && (now * 0.2).fract() < 0.01 { c.pings.push(Ping { at: pos2(0.71, 0.37), born: now, who: 1, on: 10 }) }
        c.pings.retain(|x| now - x.born < 2.6);
        for x in c.pings.iter().filter(|x| x.on == who) {
            let t = (now - x.born) / 2.6;
            let col = names.iter().find(|n| n.0 == x.who).map(|n| n.2).unwrap_or(p.accent);
            for j in 0..3 { let u = (t * 2.2 - j as f32 * 0.22).clamp(0.0, 1.0); q.circle_stroke(to_s(x.at), 8.0 + 46.0 * u, Stroke::new(3.0, alpha(col, (1.0 - u) * (1.0 - t)))); }
            q.circle_filled(to_s(x.at), 6.0, alpha(col, 1.0 - t));
            if let Some((_, n, col)) = names.iter().find(|n| n.0 == x.who) && t < 0.8 { tag(&q, to_s(x.at) + vec2(12.0, -28.0), n, *col) }
        }
        c.floaters.retain(|f| now - f.born < 2.8);
        for f in c.floaters.iter().filter(|_| c.watching == Some(who)) {
            let t = (now - f.born) / 2.8;
            let pop = (t * 9.0).min(1.0);
            let s = 44.0 * (pop + 0.25 * (pop * std::f32::consts::PI).sin()) * (1.0 - (t - 0.8).max(0.0) * 5.0).max(0.0);
            let at = pos2(r.left() + r.width() * f.x + (t * 7.0 + f.x * 9.0).sin() * 14.0, r.bottom() - 60.0 - t * r.height() * 0.62);
            art::paint_emoji(&q, Rect::from_center_size(at, Vec2::splat(s)), f.name);
        }
        if c.tool > 0 && resp.contains_pointer() { ui.ctx().set_cursor_icon(if c.tool == 6 { CursorIcon::Cell } else { CursorIcon::Crosshair }) }

        if let Some(q) = ping { self.pass(crate::live::Passing::Ping(if who == ME { None } else { self.key_of(who) }, q.x, q.y)) }
        if alone == Some(false) { return None }
        // top bar
        let first = names.iter().find(|n| n.0 == who).map(|n| n.1.clone()).unwrap_or_default();
        let mine = if who == ME { self.my_share() } else { self.their_share(who) };
        let short = |s: &str, n: usize| if s.chars().count() > n { s.chars().take(n - 1).collect::<String>() + "…" } else { s.to_owned() };
        let s = if let Some((n, ..)) = mine.as_ref().filter(|_| who == ME) { format!("You are sharing {}", short(n, 22)) } else if who == ME { "You are sharing".to_owned() } else { format!("{first}'s screen") };
        let c = self.call.as_ref().unwrap();
        let split = !c.split.is_empty();
        let others: Vec<usize> = self.sharers(v).into_iter().filter(|w| *w != who && !c.out.contains(w)).collect();
        let all = self.sharers(v);
        let at = all.iter().position(|w| *w == who).unwrap_or(0);
        let after = (1..all.len()).map(|k| all[(at + k) % all.len()]).find(|w| others.contains(w));
        // From the right edge inward.
        let mut btns: Vec<(u8, &str, &str)> = vec![];
        if alone.is_some() {
            let full = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
            btns.push((6, i::ARROWS_IN, "Put back"));
            btns.push((5, i::FRAME_CORNERS, if full { "Leave full screen" } else { "Full screen" }));
        } else if split {
            btns.push((7, i::X, "Take out"));
            btns.push((8, i::ARROW_SQUARE_OUT, "Own window"));
            btns.push((0, i::FRAME_CORNERS, "Only this one"));
        } else {
            btns.push((1, i::X, "Back to everyone"));
            btns.push((8, i::ARROW_SQUARE_OUT, "Own window"));
            if !others.is_empty() { btns.push((2, i::SQUARES_FOUR, "Split view")); btns.push((3, i::ARROW_RIGHT, "Next stream")) }
        }
        if who == ME && alone.is_none() { btns.push((4, i::SLIDERS_HORIZONTAL, "Change")) }
        let word = |t: &str| ui.painter().layout_no_wrap(t.to_owned(), font(13.0, W::S), Color32::WHITE).size().x + 46.0;
        let g = ui.painter().layout_no_wrap(s, font(13.5, W::S), Color32::WHITE);
        // Words when they all fit, only icons when they do not, and the name goes last.
        let small = 24.0 + g.size().x + 114.0 + btns.iter().map(|b| word(b.2)).sum::<f32>() > r.width();
        let bare = 24.0 + g.size().x + 44.0 + btns.len() as f32 * 38.0 > r.width();
        let b = Rect::from_min_size(r.min + vec2(12.0, 12.0), if bare { Vec2::ZERO } else { vec2(g.size().x + if small { 38.0 } else { 108.0 }, 30.0) });
        if !bare {
            ui.painter().rect_filled(b, 10.0, Color32::from_black_alpha(165));
            ui.painter().circle_filled(b.left_center() + vec2(15.0, 0.0), 4.0, p.rose);
            ui.painter().galley(pos2(b.left() + 26.0, b.center().y - g.size().y * 0.5), g, Color32::WHITE);
            if !small { ui.painter().text(b.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, mine.as_ref().map_or("1080p 60", |m| &m.1), font(12.5, W::M), Color32::from_gray(200)); }
            if let Some((_, _, real)) = &mine { ui.interact(b, ui.scope_id().with("sending"), Sense::hover()).on_hover_text(real); }
        }
        // The sound that goes along, moving when there is any.
        if who == ME && let Some((name, level)) = self.my_sound() {
            let s = Rect::from_min_size(pos2(r.left() + 12.0, r.top() + 48.0), vec2(82.0, 26.0));
            ui.painter().rect_filled(s, 10.0, Color32::from_black_alpha(165));
            ui.painter().text(s.left_center() + vec2(15.0, 0.0), Align2::CENTER_CENTER, i::SPEAKER_HIGH, ico(14.0), Color32::WHITE);
            for k in 0..7 { ui.painter().rect_filled(Rect::from_min_size(pos2(s.left() + 28.0 + k as f32 * 7.0, s.center().y - 5.0), vec2(4.5, 10.0)), 2.0, if (k as f32) < level * 7.0 { p.leaf } else { Color32::from_white_alpha(45) }); }
            ui.interact(s, ui.scope_id().with("sending_sound"), Sense::hover()).on_hover_text(format!("Sound: {name}"));
        }
        let mut x = r.right() - 12.0;
        for (k, icon, text) in btns {
            let g = ui.painter().layout_no_wrap(text.to_owned(), font(13.0, W::S), Color32::WHITE);
            let w = if small { 32.0 } else { g.size().x + 40.0 };
            let xr = Rect::from_min_size(pos2(x - w, r.top() + 12.0), vec2(w, 30.0));
            x -= w + 6.0;
            let xb = named(ui.interact(xr, ui.scope_id().with(("st", who, k)), Sense::click()), Role::Button, text).on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().rect_filled(xr, 10.0, Color32::from_black_alpha(if xb.hovered() { 225 } else { 165 }));
            ui.painter().text(pos2(xr.left() + 16.0, xr.center().y), Align2::CENTER_CENTER, icon, ico(16.0), Color32::WHITE);
            if !small { ui.painter().galley(pos2(xr.left() + 29.0, xr.center().y - g.size().y * 0.5), g, Color32::WHITE); }
            if xb.on_hover_text(text).clicked() {
                let c = self.call.as_mut().unwrap();
                match k {
                    0 => { c.watching = Some(who); c.split.clear() }
                    1 => { c.last = Some((who, vec![])); c.watching = None }
                    // Everyone who is sharing, as many as fit.
                    2 => c.split = others.iter().copied().take(MOST - 1).collect(),
                    3 => c.watching = after,
                    4 => self.modal = Modal_::ShareScreen,
                    7 => { if c.watching == Some(who) { c.watching = Some(c.split.remove(0)) } else { c.split.retain(|w| *w != who) } }
                    8 => { c.out.push(who); if c.watching == Some(who) { c.watching = if c.split.is_empty() { None } else { Some(c.split.remove(0)) } } else { c.split.retain(|w| *w != who) } }
                    _ => return Some(k),
                }
            }
        }
        None
    }

    fn ink_bar(&mut self, ui: &mut Ui, area: Rect) {
        let p = pal();
        let typing = ui.ctx().memory(|m| m.focused().is_some());
        let (undo, redo) = if typing { (false, false) } else { ui.input_mut(|i| { let r = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z); (i.consume_key(Modifiers::COMMAND, Key::Z), r) }) };
        let room = area.width();
        let shapes = room > 590.0;
        let tools: Vec<(usize, &str, &str)> = [(0, i::CURSOR, "Just watch"), (1, i::PENCIL_SIMPLE, "Draw"), (2, i::HIGHLIGHTER, "Highlight"), (3, i::ARROW_UP_RIGHT, "Arrow"), (4, i::SQUARE, "Box"), (5, i::CIRCLE, "Circle"), (6, i::ERASER, "Erase"), (7, i::MAP_PIN, "Ping a spot")].into_iter().filter(|t| shapes || !(3..=5).contains(&t.0)).collect();
        let sizes = room > 696.0;
        let w = tools.len() as f32 * 36.0 + 6.0 * 24.0 + if sizes { 104.0 } else { 0.0 } + 3.0 * 36.0 + 42.0;
        let mut wipe = false;
        let bar = Rect::from_center_size(area.center(), vec2(w.min(room), 44.0));
        ui.painter().rect_filled(bar, 14.0, p.raised);
        ui.painter().rect_stroke(bar, 14.0, Stroke::new(1.0, p.line), StrokeKind::Inside);
        at(ui, UiBuilder::new().id_salt("ink_bar").max_rect(bar.shrink2(vec2(7.0, 5.0))).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let c = self.call.as_mut().unwrap();
            for (k, icon, tip) in tools { if icon_btn_ex(ui, icon, 34.0, tip, c.tool == k, None).clicked() { c.tool = k } }
            ui.add_space(8.0);
            for (k, ink) in INKS.iter().enumerate() {
                let (ir, b) = ui.allocate_exact_size(vec2(22.0, 30.0), Sense::click());
                let b = named(b, Role::RadioButton, "Ink color").on_hover_cursor(CursorIcon::PointingHand);
                if c.ink == k { ui.painter().circle_stroke(ir.center(), 10.5, Stroke::new(2.0, p.text)); }
                ui.painter().circle_filled(ir.center(), 7.0, hex(*ink));
                if k > 3 { ui.painter().circle_stroke(ir.center(), 7.0, Stroke::new(1.0, p.faint)); }
                if b.clicked() { c.ink = k; if c.tool == 0 || c.tool > 5 { c.tool = 1 } }
            }
            ui.add_space(8.0);
            if sizes { slider(ui, &mut c.thick, 1.5..=14.0, 92.0, "Line thickness").on_hover_text("Line thickness"); ui.add_space(4.0); }
            let mine = c.strokes.iter().rposition(|s| s.who == ME);
            if (icon_btn_ex(ui, i::ARROW_COUNTER_CLOCKWISE, 34.0, "Undo (Ctrl Z)", false, if mine.is_none() { Some(p.line) } else { None }).clicked() || undo) && !c.live && let Some(k) = mine { let s = c.strokes.remove(k); c.undone.push(s) }
            if (icon_btn_ex(ui, i::ARROW_CLOCKWISE, 34.0, "Redo (Ctrl Shift Z)", false, if c.undone.is_empty() { Some(p.line) } else { None }).clicked() || redo) && let Some(s) = c.undone.pop() { c.strokes.push(s) }
            if icon_btn_ex(ui, i::TRASH, 34.0, "Clear everything", false, None).clicked() { c.strokes.clear(); c.undone.clear(); wipe = true }
        });
        if wipe { self.pass(crate::live::Passing::Wipe) }
    }

    /// The call in a corner while the rest of the app is in use.
    pub fn pip(&mut self, ctx: &Context) {
        let Some(c) = &self.call else { return };
        let v = c.at;
        if self.page == Page::Welcome || (self.page == Page::App && self.view() == v) || self.popped.iter().any(|x| x.1 == v) { return }
        let p = pal();
        let now = art::now(ctx);
        art::animate(ctx);
        if let Some(u) = self.people(v).into_iter().find(|u| self.talking(*u, now, v)) { self.call.as_mut().unwrap().focus = u }
        let stream = self.call.as_ref().unwrap().watching.filter(|w| self.sharers(v).contains(w));
        let who = stream.unwrap_or(self.call.as_ref().unwrap().focus);
        let size = vec2(268.0, 151.0 + 42.0);
        let lim = Rect::from_min_max(pos2(12.0, 58.0), ctx.content_rect().max - vec2(12.0, 12.0));
        let home = pos2(lim.right() - size.x, lim.bottom() - size.y - 78.0);
        let at0 = self.pip.unwrap_or(home);
        let pos = pos2(at0.x.clamp(lim.left(), (lim.right() - size.x).max(lim.left())), at0.y.clamp(lim.top(), (lim.bottom() - size.y).max(lim.top())));
        let mut go = false;
        let mut leave = false;
        Area::new(Id::unique("pip")).order(Order::Middle).movable(false).current_pos(pos).show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
            let resp = named(resp, Role::Button, "Return to call").on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().add(Shadow { offset: [0, 10], blur: 34, spread: 0, color: Color32::from_black_alpha(if p.dark { 140 } else { 70 }) }.as_shape(r, 14));
            ui.painter().rect_filled(r, 14.0, p.raised);
            let top = Rect::from_min_size(r.min, vec2(size.x, 151.0));
            let cr = CornerRadius { nw: 14, ne: 14, sw: 0, se: 0 };
            let us = self.user(who).clone();
            let talk = self.talking(who, now, v);
            if stream.is_some() {
                self.paint_share(ui.painter(), top, who, cr);
                if self.stream_scene(who) == 7 && who != ME { game_hud(ui.painter(), top, now, self) }
            } else {
                ui.painter().rect_filled(top, cr, mix(p.side, us.look.c1, if p.dark { 0.18 } else { 0.26 }));
                if talk { ui.painter().circle_filled(top.center(), 47.0 + 2.0 * (now * 9.0).sin(), alpha(p.leaf, 0.3)); }
                avatar(ui.painter(), top.center(), 40.0, &us, None);
            }
            let name = us.name.split(' ').next().unwrap_or("").to_owned();
            tag(ui.painter(), top.left_bottom() + vec2(8.0, -25.0), &if stream.is_some() { format!("{name}'s screen") } else { name }, if talk { p.leaf } else { Color32::from_rgb(38, 30, 44) });
            if resp.hovered() && !resp.dragged() {
                ui.painter().rect_filled(top, cr, Color32::from_black_alpha(110));
                ui.painter().text(top.center(), Align2::CENTER_CENTER, "Return to call", font(15.0, W::B), Color32::WHITE);
            }
            ui.painter().rect_stroke(r, 14.0, Stroke::new(if talk { 2.0 } else { 1.0 }, if talk { p.leaf } else { p.line }), StrokeKind::Inside);
            let foot = Rect::from_min_max(pos2(r.left() + 12.0, top.bottom()), r.max - vec2(5.0, 0.0));
            text_l(ui.painter(), foot.left_center(), &self.title(v).1, font(13.5, W::S), p.text, 110.0);
            at(ui, UiBuilder::new().max_rect(foot).layout(Layout::right_to_left(Align::Center)), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                leave = icon_btn_ex(ui, i::PHONE_DISCONNECT, 32.0, "Leave call", false, Some(p.rose)).clicked();
                let (mut mute, mut deafen) = (false, false);
                let c = self.call.as_ref().unwrap();
                if icon_btn_ex(ui, if c.deaf { i::HEADPHONES_SLASH } else { i::HEADPHONES }, 32.0, if c.deaf { "Undeafen" } else { "Deafen" }, false, None).clicked() { deafen = true }
                if icon_btn_ex(ui, if c.muted { i::MICROPHONE_SLASH } else { i::MICROPHONE }, 32.0, if c.muted { "Unmute" } else { "Mute" }, false, None).clicked() { mute = true }
                if mute { self.toggle_mute() }
                if deafen { self.toggle_deaf() }
            });
            if resp.dragged() { self.pip = Some(pos + resp.drag_delta()) }
            // Let go and it settles into the nearest corner.
            if resp.drag_stopped() { let m = r.center(); self.pip = Some(pos2(if m.x < lim.center().x { lim.left() } else { lim.right() - size.x }, if m.y < lim.center().y { lim.top() } else { home.y })) }
            go = resp.clicked();
        });
        if leave { self.leave_call(); self.say(ctx, "You left the call") } else if go { self.go(v) }
    }

    fn dock(&mut self, ui: &mut Ui, area: Rect, v: View) {
        let p = pal();
        let now = art::now(ui.ctx());
        let t = ui.input(|i| i.time);
        // Private calls can be a bar or take the page, so they have one more button.
        let private = matches!(v, View::Dm(_)) && !self.call.as_ref().is_some_and(|c| c.full);
        let w = if private { 462.0_f32 } else { 420.0 }.min(area.width() - 12.0);
        let count = if private { 8.0 } else { 7.0 };
        let first = self.bar_stream(v);
        let bar = Rect::from_center_size(area.center() - vec2(0.0, 4.0), vec2(w, 56.0));
        ui.painter().rect_filled(bar, 18.0, p.raised);
        ui.painter().rect_stroke(bar, 18.0, Stroke::new(1.0, p.line), StrokeKind::Inside);
        let secs = self.call.as_ref().map(|c| (t - c.since) as u32).unwrap_or(0);
        if area.width() > 640.0 { ui.painter().text(pos2(area.left() + 20.0, bar.center().y), Align2::LEFT_CENTER, format!("{}:{:02}", secs / 60, secs % 60), mono(13.0), p.sub); }
        let mut leave = false;
        at(ui, UiBuilder::new().max_rect(bar.shrink2(vec2(10.0, 7.0))).layout(Layout::left_to_right(Align::Center)), |ui| {
            let gap = ((bar.width() - 20.0 - count * 42.0 - 56.0) / count).max(0.0);
            ui.spacing_mut().item_spacing.x = gap;
            let c = self.call.as_mut().unwrap();
            let (mut mute, mut deafen, mut cam) = (false, false, false);
            if icon_btn_ex(ui, if c.muted { i::MICROPHONE_SLASH } else { i::MICROPHONE }, 42.0, if c.muted { "Unmute" } else { "Mute" }, false, Some(p.text)).clicked() { mute = true }
            if icon_btn_ex(ui, if c.deaf { i::HEADPHONES_SLASH } else { i::HEADPHONES }, 42.0, if c.deaf { "Undeafen" } else { "Deafen" }, false, Some(p.text)).clicked() { deafen = true }
            if mute { self.toggle_mute() }
            if deafen { self.toggle_deaf() }
            let c = self.call.as_mut().unwrap();
            if icon_btn_ex(ui, if c.cam { i::VIDEO_CAMERA } else { i::VIDEO_CAMERA_SLASH }, 42.0, if c.cam { "Turn camera off" } else { "Turn camera on" }, c.cam, None).clicked() { cam = true }
            if cam { self.cam_button(ui.ctx()) }
            let c = self.call.as_mut().unwrap();
            if icon_btn_ex(ui, i::MONITOR_ARROW_UP, 42.0, if c.sharing.is_some() { "Stop sharing" } else { "Share your screen" }, c.sharing.is_some(), None).clicked() { self.share_button() }
            let b = icon_btn_ex(ui, i::SMILEY, 42.0, "Send a reaction", false, None);
            Popup::menu(&b).align(RectAlign::TOP).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for n in REACTS {
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::click());
                    let resp = named(resp, Role::Button, n).on_hover_cursor(CursorIcon::PointingHand);
                    if resp.hovered() { ui.painter().rect_filled(r, 10.0, p.active); }
                    art::paint_emoji(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(if resp.hovered() { 30.0 } else { 26.0 })), n);
                    if resp.clicked() && Self::comm_of(v).is_some_and(|c| !self.can(c, "React during shares")) { self.say(ui.ctx(), "Your role can't send reactions here") }
                    else if resp.clicked() { let c = self.call.as_mut().unwrap(); let k = c.floaters.len() as f32; c.floaters.push(Floater { name: n, x: 0.62 + 0.3 * (k * 1.7 + now).sin().abs(), born: now }); self.pass(crate::live::Passing::React(n.into())) }
                }
            }));
            let b = icon_btn_ex(ui, i::DOTS_THREE, 42.0, "Call options", false, None);
            Popup::menu(&b).align(RectAlign::TOP).width(236.0).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                ui.horizontal(|ui| { label(ui, "Remove background noise", 14.0, W::M, p.text); ui.with_layout(Layout::right_to_left(Align::Center), |ui| { let mut on = self.prefs.noise > 0; if toggle(ui, &mut on, "Remove background noise").clicked() { self.prefs.noise = if on { 2 } else { 0 } } }) });
                label(ui, "Your microphone", 12.5, W::S, p.sub);
                slider(ui, &mut self.prefs.input, 0.0..=1.0, 220.0, "Microphone volume");
                label(ui, "Everyone else", 12.5, W::S, p.sub);
                slider(ui, &mut self.prefs.output, 0.0..=1.0, 220.0, "Output volume");
                menu_sep(ui);
                if menu_item(ui, i::LINK, "Copy call link", "", false).clicked() { ui.ctx().copy_text("https://porchlight.example/call/night-owls".into()); self.say(ui.ctx(), "Link copied") }
                if menu_item(ui, i::SLIDERS_HORIZONTAL, "Voice and video settings", "", false).clicked() { *self.i("set") = 3; self.page = Page::Settings }
            });
            let c = self.call.as_mut().unwrap();
            if private && icon_btn_ex(ui, if c.open { i::CARET_DOWN } else { i::CARET_UP }, 42.0, if c.open { "Make the call small" } else { "Open the call" }, false, None).clicked() { c.open = !c.open }
            if icon_btn_ex(ui, if c.full { i::ARROWS_IN } else { i::ARROWS_OUT }, 42.0, if c.full { "Exit full screen" } else { "Full screen" }, false, None).clicked() { c.full = !c.full; if c.full && private && !c.open && c.watching.is_none() { c.watching = first } }
            let (r, resp) = ui.allocate_exact_size(vec2(56.0, 42.0), Sense::click());
            let resp = named(resp, Role::Button, "Leave call").on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().rect_filled(r, 13.0, if resp.hovered() { mix(p.rose, Color32::WHITE, 0.15) } else { p.rose });
            ui.painter().text(r.center(), Align2::CENTER_CENTER, i::PHONE_DISCONNECT, ico_fill(23.0), ink_on(p.rose));
            leave = resp.on_hover_text("Leave").clicked();
        });
        if leave { self.leave_call(); self.say(ui.ctx(), "You left the call") }
    }
}

fn tag(p: &Painter, at: Pos2, n: &str, col: Color32) {
    let ink = ink_on(col);
    let g = p.layout_no_wrap(n.to_owned(), font(11.5, W::B), ink);
    p.rect_filled(Rect::from_min_size(at, g.size() + vec2(12.0, 5.0)), 6.0, col);
    p.galley(at + vec2(6.0, 2.5), g, ink);
}

/// Distance from a point to a line segment.
fn near(q: Pos2, a: Pos2, b: Pos2) -> f32 {
    let d = b - a;
    let t = if d.length_sq() < 0.01 { 0.0 } else { ((q - a).dot(d) / d.length_sq()).clamp(0.0, 1.0) };
    (a + d * t - q).length()
}

fn smooth(pts: &[Pos2]) -> Vec<Pos2> {
    if pts.len() < 3 { return pts.to_vec() }
    let mut out = vec![pts[0]];
    for w in pts.windows(3) {
        let (a, b) = (w[0].lerp(w[1], 0.5), w[1].lerp(w[2], 0.5));
        for k in 1..=4 { let t = k as f32 / 4.0; out.push(a.lerp(w[1], t).lerp(w[1].lerp(b, t), t)) }
    }
    out.push(*pts.last().unwrap());
    out
}

fn demo_ink() -> Vec<Stroke_> {
    let ring: Vec<Pos2> = (0..34).map(|k| { let a = k as f32 / 32.0 * std::f32::consts::TAU; pos2(0.43 + 0.052 * a.cos() + 0.002 * (a * 3.0).sin(), 0.60 + 0.088 * a.sin()) }).collect();
    let path: Vec<Pos2> = (0..26).map(|k| { let t = k as f32 / 25.0; pos2(0.48 + 0.2 * t, 0.56 - 0.17 * t + 0.045 * (t * 7.0).sin()) }).collect();
    let end = *path.last().unwrap();
    let c = hex(0xFFC145);
    vec![Stroke_ { color: hex(0xF2808E), w: 5.0, pts: ring, who: 1, on: 10, hard: false }, Stroke_ { color: c, w: 5.0, pts: path, who: 8, on: 10, hard: false }, Stroke_ { color: c, w: 5.0, pts: vec![end + vec2(-0.028, 0.004), end, end + vec2(-0.004, 0.05)], who: 8, on: 10, hard: true }]
}

/// Heads-up display for the made-up co-op game being shared.
fn game_hud(p: &Painter, r: Rect, now: f32, app: &App) {
    let k = r.width() / 900.0;
    let dark = Color32::from_rgba_unmultiplied(20, 16, 24, 200);
    for (n, (u, hp, x, y)) in [(1, 0.82, 0.47, 0.58), (8, 0.55, 0.50, 0.63), (10, 0.34, 0.44, 0.65)].into_iter().enumerate() {
        let b = Rect::from_min_size(pos2(r.right() - 176.0 * k, r.top() + (66.0 + n as f32 * 44.0) * k), vec2(162.0, 36.0) * k);
        p.rect_filled(b, 8.0 * k, dark);
        let us = app.user(u);
        art::paint_avatar(p, b.left_center() + vec2(19.0, 0.0) * k, 12.0 * k, us.seed, 0, false);
        p.text(b.left_top() + vec2(38.0, 12.0) * k, Align2::LEFT_CENTER, us.name.split(' ').next().unwrap(), font(12.0 * k, W::S), Color32::WHITE);
        let bar = Rect::from_min_size(b.left_top() + vec2(38.0, 22.0) * k, vec2(112.0, 6.0) * k);
        p.rect_filled(bar, 3.0 * k, Color32::from_white_alpha(40));
        p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * hp, bar.height())), 3.0 * k, if hp < 0.4 { hex(0xF2808E) } else { hex(0x92CE92) });
        let at = pos2(r.left() + r.width() * (x + 0.006 * (now * 0.7 + n as f32 * 2.0).sin()), r.top() + r.height() * (y + 0.008 * (now * 0.9 + n as f32).cos()));
        p.circle_filled(at, 11.0 * k, Color32::from_black_alpha(90));
        p.circle_filled(at, 9.0 * k, us.look.c1);
        p.circle_stroke(at, 9.0 * k, Stroke::new(2.0 * k, Color32::WHITE));
    }
    for (x, y, n) in [(0.70, 0.36, "Belfry"), (0.33, 0.30, "Reed Gate"), (0.40, 0.78, "East Sluice")] {
        let at = pos2(r.left() + r.width() * x, r.top() + r.height() * y);
        let g = p.layout_no_wrap(n.into(), font(12.5 * k, W::B), Color32::WHITE);
        p.rect_filled(Rect::from_center_size(at, g.size() + vec2(14.0, 6.0) * k), 6.0 * k, dark);
        p.galley(at - g.size() * 0.5, g, Color32::WHITE);
    }
    let q = Rect::from_center_size(pos2(r.center().x, r.bottom() - 34.0 * k), vec2(232.0, 46.0) * k);
    p.rect_filled(q, 11.0 * k, dark);
    for (n, ic) in [i::SWORD, i::SHIELD, i::FIRST_AID, i::LAMP, i::KEY].into_iter().enumerate() {
        let s = Rect::from_min_size(q.min + vec2(6.0 + n as f32 * 44.8, 5.0) * k, vec2(40.0, 36.0) * k);
        p.rect_filled(s, 8.0 * k, if n == 3 { hex(0xFFC145) } else { Color32::from_white_alpha(28) });
        p.text(s.center(), Align2::CENTER_CENTER, ic, ico_fill(20.0 * k), if n == 3 { hex(0x2B1C06) } else { Color32::from_gray(225) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn four_streams_make_a_square() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(1010.0, 610.0));
        for n in 1..=4 {
            let t = tiles(area, n);
            assert_eq!(t.len(), n);
            assert!(t.iter().all(|r| area.expand(0.1).contains_rect(*r)));
            for a in 0..n { for b in 0..a { assert!(!t[a].shrink(1.0).intersects(t[b])) } }
        }
        let t = tiles(area, 4);
        assert_eq!((t[0].size(), t[3].min), (vec2(500.0, 300.0), pos2(510.0, 310.0)));
        assert_eq!(tiles(area, 3)[2].center().x, area.center().x);
    }
}
