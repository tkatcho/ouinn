//! Voice and video calls, screen shares, drawing, pings and reactions.
use crate::app::*;
use crate::art;
use crate::data::*;
use crate::icons as i;
use crate::kit::*;
use crate::theme::*;
use eframe::egui::*;

pub const INKS: [u32; 6] = [0xFFC145, 0xF2808E, 0x83B8EB, 0x92CE92, 0xFFFFFF, 0x1B161D];
const REACTS: [&str; 6] = ["clap", "joy", "heart", "scream", "fire", "eyes"];

impl App {
    pub fn join(&mut self, ctx: &Context, v: View) {
        self.leave_call();
        self.side = if matches!(v, View::Chan(..)) { Side::Chat } else { self.side };
        let watch = self.people(v).contains(&10).then_some(10);
        self.call = Some(Call { at: v, since: ctx.input(|i| i.time), muted: false, deaf: false, cam: false, sharing: None, watching: watch, full: false, tool: 0, ink: 0, thick: 4.0, strokes: if watch.is_some() { demo_ink() } else { vec![] }, pings: vec![], floaters: vec![], noise: true });
        self.say(ctx, "You're in");
    }
    pub fn leave_call(&mut self) { self.call = None }

    pub fn people(&self, v: View) -> Vec<usize> {
        match v { View::Chan(c, ch) => self.d.comms[c].chan(ch).map(|c| c.voice.clone()).unwrap_or_default(), View::Dm(k) => self.d.dms[k].with.clone(), _ => vec![] }
    }

    /// Simulated speech so tiles and rows light up.
    pub fn talking(&self, u: usize, now: f32, v: View) -> bool {
        if !pal().motion { return u == 1 || u == 3 }
        if u == 8 { return false }
        if u == ME { return self.call.as_ref().is_some_and(|c| c.at == v && !c.muted && (now * 0.31).sin() > 0.86) }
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
        let watching = self.call.as_ref().and_then(|c| c.watching);
        if let Some(w) = watching {
            let strip = if area.height() > 330.0 { 104.0 } else { 0.0 };
            let screen = Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - strip));
            self.share(ui, screen, w);
            if strip > 0.0 {
                let n = who.len() as f32;
                let tw = ((area.width() - (n - 1.0) * 8.0) / n).min(168.0);
                let x0 = area.center().x - (n * tw + (n - 1.0) * 8.0) * 0.5;
                for (k, u) in who.iter().enumerate() { let r = Rect::from_min_size(pos2(x0 + k as f32 * (tw + 8.0), area.bottom() - strip + 10.0), vec2(tw, strip - 10.0)); self.tile(ui, r, *u, v, now, true) }
            }
        } else {
            let mut n = who.len();
            let sharer = who.iter().any(|u| *u == 10 || (*u == ME && self.call.as_ref().is_some_and(|c| c.sharing.is_some())));
            if sharer { n += 1 }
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
                    let owner = if who.contains(&10) { 10 } else { ME };
                    let resp = named(ui.interact(r, ui.scope_id().with("watch"), Sense::click()), Role::Button, "Watch screen").on_hover_cursor(CursorIcon::PointingHand);
                    art::paint_scene(ui.painter(), r, 7, 14);
                    ui.painter().rect_filled(r, 14.0, Color32::from_black_alpha(if resp.hovered() { 90 } else { 130 }));
                    ui.painter().text(r.center() - vec2(0.0, 14.0), Align2::CENTER_CENTER, i::MONITOR_PLAY, ico_fill(32.0), p.accent);
                    ui.painter().text(r.center() + vec2(0.0, 18.0), Align2::CENTER_CENTER, format!("Watch {}'s screen", self.user(owner).name.split(' ').next().unwrap()), font(14.5, W::S), Color32::WHITE);
                    if resp.clicked() { self.call.as_mut().unwrap().watching = Some(owner) }
                }
            }
        }
        self.dock(ui, Rect::from_min_max(pos2(full.left(), full.bottom() - dock_h), full.max), v);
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
        let (muted, cam, sharing) = if u == ME { let c = self.call.as_ref().unwrap(); (c.muted, c.cam, c.sharing.is_some()) } else { (u == 8, u == 13 || u == 3 && matches!(v, View::Chan(0, _)), u == 10) };
        let cr = 14.0;
        if cam {
            art::paint_scene(ui.painter(), r, us.look.banner, cr);
            ui.painter().rect_filled(r, cr, Color32::from_black_alpha(50));
        } else {
            ui.painter().rect_filled(r, cr, mix(p.side, us.look.c1, if p.dark { 0.16 } else { 0.24 }));
        }
        let rad = (r.height() * if cam { 0.36 } else { 0.25 }).clamp(18.0, 86.0);
        let c = if cam { pos2(r.center().x, r.bottom() - rad * 0.82 - if small { 6.0 } else { 14.0 }) } else { r.center() - vec2(0.0, if small { 8.0 } else { 4.0 }) };
        if talk && !cam { for k in 0..2 { let g = 1.12 + 0.10 * k as f32 + 0.05 * (now * 9.0).sin(); ui.painter().circle_filled(c, rad * g, alpha(p.leaf, 0.22)); } }
        let q = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        avatar(&q, c, rad, &us, None);
        if talk { ui.painter().rect_stroke(r, cr, Stroke::new(2.5, p.leaf), StrokeKind::Inside); } else if resp.hovered() { ui.painter().rect_stroke(r, cr, Stroke::new(1.0, p.faint), StrokeKind::Inside); }
        let fs = if small { 12.0 } else { 13.5 };
        let g = line(ui.painter(), &us.name, font(fs, W::S), Color32::WHITE, r.width() - 50.0);
        let tag = Rect::from_min_size(pos2(r.left() + 8.0, r.bottom() - fs - 18.0), vec2(g.size().x + if muted { 34.0 } else { 16.0 }, fs + 10.0));
        ui.painter().rect_filled(tag, 8.0, Color32::from_black_alpha(140));
        if muted { ui.painter().text(tag.left_center() + vec2(12.0, 0.0), Align2::CENTER_CENTER, i::MICROPHONE_SLASH, ico_fill(fs + 1.0), Color32::from_rgb(255, 150, 160)); }
        ui.painter().galley(pos2(tag.left() + if muted { 25.0 } else { 8.0 }, tag.center().y - g.size().y * 0.5), g, Color32::WHITE);
        if sharing && !small { let b = Rect::from_min_size(r.right_top() + vec2(-86.0, 10.0), vec2(76.0, 24.0)); ui.painter().rect_filled(b, 8.0, p.rose); ui.painter().text(b.center(), Align2::CENTER_CENTER, "Sharing", font(12.5, W::B), ink_on(p.rose)); }
        if resp.clicked() { if sharing { self.call.as_mut().unwrap().watching = Some(u) } else { self.show_profile(ui.ctx(), u, r.center()) } }
        self.person_menu(&resp, u, Self::comm_of(v));
    }

    /// A shared screen with ink, pings and floating reactions on top.
    fn share(&mut self, ui: &mut Ui, area: Rect, who: usize) {
        let p = pal();
        let asp = 16.0 / 9.0;
        let w = area.width().min(area.height() * asp);
        let r = Rect::from_center_size(area.center(), vec2(w, w / asp));
        let now = art::now(ui.ctx());
        let scene = if who == ME { self.call.as_ref().unwrap().sharing.unwrap_or(2) } else { 7 };
        art::paint_scene(ui.painter(), r, scene, 14);
        if scene == 7 { game_hud(ui.painter(), r, now, self) }
        let resp = ui.interact(r, ui.scope_id().with("ink"), Sense::click_and_drag());
        let names: Vec<(usize, String, Color32)> = self.people(self.call.as_ref().unwrap().at).iter().chain(&[ME]).map(|u| (*u, self.user(*u).name.split(' ').next().unwrap().to_owned(), self.user(*u).look.c1)).collect();
        let c = self.call.as_mut().unwrap();
        let to_n = |q: Pos2| pos2(((q.x - r.left()) / r.width()).clamp(0.0, 1.0), ((q.y - r.top()) / r.height()).clamp(0.0, 1.0));
        let to_s = |q: Pos2| pos2(r.left() + q.x * r.width(), r.top() + q.y * r.height());
        let k = r.width() / 900.0;
        if c.tool > 0 && let Some(q) = resp.interact_pointer_pos() {
            let n = to_n(q);
            match c.tool {
                1 | 2 => {
                    if resp.drag_started() || resp.clicked() { let a = if c.tool == 2 { 0.4 } else { 1.0 }; c.strokes.push(Stroke_ { color: alpha(hex(INKS[c.ink]), a), w: if c.tool == 2 { c.thick * 3.6 } else { c.thick }, pts: vec![n], who: ME }) }
                    else if let Some(s) = c.strokes.last_mut() && s.who == ME && s.pts.last().is_some_and(|l| (*l - n).length() > 0.0025) { s.pts.push(n) }
                }
                3 => c.strokes.retain(|s| !s.pts.iter().any(|x| (to_s(*x) - q).length() < 14.0)),
                4 if resp.clicked() || resp.drag_started() => c.pings.push(Ping { at: n, born: now, who: ME }),
                _ => {}
            }
        }
        let q = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        for s in &c.strokes {
            let pts: Vec<Pos2> = s.pts.iter().map(|x| to_s(*x)).collect();
            if pts.len() == 1 { q.circle_filled(pts[0], s.w * k * 0.6, s.color); } else {
                q.add(Shape::line(smooth(&pts), Stroke::new(s.w * k, s.color)));
                if s.color.a() == 255 { q.circle_filled(pts[0], s.w * k * 0.5, s.color); q.circle_filled(*pts.last().unwrap(), s.w * k * 0.5, s.color); }
            }
            if s.who != ME && let Some((_, n, col)) = names.iter().find(|n| n.0 == s.who) { tag(&q, *pts.last().unwrap() + vec2(10.0, 8.0), n, *col) }
        }
        // other people's pings, so the overlay feels alive
        if who == 10 && p.motion && c.pings.iter().all(|x| x.who == ME) && (now * 0.2).fract() < 0.01 { c.pings.push(Ping { at: pos2(0.71, 0.37), born: now, who: 1 }) }
        c.pings.retain(|x| now - x.born < 2.6);
        for x in &c.pings {
            let t = (now - x.born) / 2.6;
            let col = names.iter().find(|n| n.0 == x.who).map(|n| n.2).unwrap_or(p.accent);
            for j in 0..3 { let u = (t * 2.2 - j as f32 * 0.22).clamp(0.0, 1.0); q.circle_stroke(to_s(x.at), 8.0 + 46.0 * u, Stroke::new(3.0, alpha(col, (1.0 - u) * (1.0 - t)))); }
            q.circle_filled(to_s(x.at), 6.0, alpha(col, 1.0 - t));
            if let Some((_, n, col)) = names.iter().find(|n| n.0 == x.who) && t < 0.8 { tag(&q, to_s(x.at) + vec2(12.0, -28.0), n, *col) }
        }
        c.floaters.retain(|f| now - f.born < 2.8);
        for f in &c.floaters {
            let t = (now - f.born) / 2.8;
            let pop = (t * 9.0).min(1.0);
            let s = 44.0 * (pop + 0.25 * (pop * std::f32::consts::PI).sin()) * (1.0 - (t - 0.8).max(0.0) * 5.0).max(0.0);
            let at = pos2(r.left() + r.width() * f.x + (t * 7.0 + f.x * 9.0).sin() * 14.0, r.bottom() - 60.0 - t * r.height() * 0.62);
            art::paint_emoji(&q, Rect::from_center_size(at, Vec2::splat(s)), f.name);
        }
        if c.tool > 0 && resp.hovered() { ui.ctx().set_cursor_icon(if c.tool == 3 { CursorIcon::Cell } else { CursorIcon::Crosshair }) }

        // top bar
        let first = names.iter().find(|n| n.0 == who).map(|n| n.1.clone()).unwrap_or_default();
        let s = if who == ME { "You are sharing".to_owned() } else { format!("{first}'s screen") };
        let g = ui.painter().layout_no_wrap(s, font(13.5, W::S), Color32::WHITE);
        let b = Rect::from_min_size(r.min + vec2(12.0, 12.0), vec2(g.size().x + 108.0, 30.0));
        ui.painter().rect_filled(b, 10.0, Color32::from_black_alpha(165));
        ui.painter().circle_filled(b.left_center() + vec2(15.0, 0.0), 4.0, p.rose);
        ui.painter().galley(pos2(b.left() + 26.0, b.center().y - g.size().y * 0.5), g, Color32::WHITE);
        ui.painter().text(b.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, ["720p 30", "1080p 60", "1440p 60"][self.prefs.quality], font(12.5, W::M), Color32::from_gray(200));
        let c = self.call.as_mut().unwrap();
        let xr = Rect::from_min_size(r.right_top() + vec2(-154.0, 12.0), vec2(142.0, 30.0));
        let xb = named(ui.interact(xr, ui.scope_id().with("stopw"), Sense::click()), Role::Button, "Back to everyone").on_hover_cursor(CursorIcon::PointingHand);
        ui.painter().rect_filled(xr, 10.0, Color32::from_black_alpha(if xb.hovered() { 215 } else { 165 }));
        ui.painter().text(xr.center(), Align2::CENTER_CENTER, "Back to everyone", font(13.0, W::S), Color32::WHITE);
        if xb.clicked() { c.watching = None }

        // drawing tools, with ink colors in a second strip beside them
        if r.height() > 240.0 {
            let th: f32 = 5.0 * 38.0 + 12.0 + 40.0;
            let glass = Color32::from_rgba_unmultiplied(20, 15, 24, 225);
            let tr = Rect::from_center_size(pos2(r.left() + 36.0, r.center().y + if r.height() < 340.0 { 20.0 } else { 0.0 }), vec2(48.0, th.min(r.height() - 56.0)));
            ui.painter().rect_filled(tr, 14.0, glass);
            let step = (tr.height() - 52.0) / 5.0;
            for (k, (icon, tip)) in [(i::CURSOR, "Just watch"), (i::PENCIL_SIMPLE, "Draw"), (i::HIGHLIGHTER, "Highlight"), (i::ERASER, "Erase"), (i::MAP_PIN, "Ping a spot")].into_iter().enumerate() {
                let br = Rect::from_center_size(pos2(tr.center().x, tr.top() + 6.0 + step * (k as f32 + 0.5)), vec2(36.0, (step - 2.0).min(36.0)));
                let b = named(ui.interact(br, ui.scope_id().with(("tool", k)), Sense::click()), Role::Button, tip).on_hover_cursor(CursorIcon::PointingHand);
                let on = c.tool == k;
                if on || b.hovered() { ui.painter().rect_filled(br, 10.0, if on { p.accent } else { Color32::from_white_alpha(28) }); }
                ui.painter().text(br.center(), Align2::CENTER_CENTER, icon, if on { ico_fill(20.0) } else { ico(20.0) }, if on { p.accent_ink } else { Color32::from_gray(225) });
                if b.on_hover_text(tip).clicked() { c.tool = k }
            }
            if c.tool == 1 || c.tool == 2 {
                let ir = Rect::from_min_size(pos2(tr.right() + 7.0, tr.center().y - 81.0), vec2(34.0, 162.0));
                ui.painter().rect_filled(ir, 12.0, glass);
                for (k, ink) in INKS.iter().enumerate() {
                    let ce = pos2(ir.center().x, ir.top() + 18.5 + k as f32 * 25.0);
                    let b = named(ui.interact(Rect::from_center_size(ce, Vec2::splat(24.0)), ui.scope_id().with(("inkc", k)), Sense::click()), Role::RadioButton, "Ink color").on_hover_cursor(CursorIcon::PointingHand);
                    if c.ink == k { ui.painter().circle_stroke(ce, 11.0, Stroke::new(2.0, Color32::WHITE)); }
                    ui.painter().circle_filled(ce, 7.5, hex(*ink));
                    if k == 5 { ui.painter().circle_stroke(ce, 7.5, Stroke::new(1.0, Color32::from_gray(130))); }
                    if b.clicked() { c.ink = k }
                }
            }
            let br = Rect::from_center_size(pos2(tr.center().x, tr.bottom() - 22.0), Vec2::splat(34.0));
            let b = named(ui.interact(br, ui.scope_id().with("clear"), Sense::click()), Role::Button, "Clear my ink").on_hover_cursor(CursorIcon::PointingHand);
            if b.hovered() { ui.painter().rect_filled(br, 10.0, Color32::from_white_alpha(28)); }
            ui.painter().text(br.center(), Align2::CENTER_CENTER, i::TRASH, ico(18.0), Color32::from_gray(210));
            if b.on_hover_text("Clear my ink").clicked() { c.strokes.retain(|s| s.who != ME) }
        }
    }

    fn dock(&mut self, ui: &mut Ui, area: Rect, v: View) {
        let p = pal();
        let now = art::now(ui.ctx());
        let t = ui.input(|i| i.time);
        let w = 420.0_f32.min(area.width() - 16.0);
        let bar = Rect::from_center_size(area.center() - vec2(0.0, 4.0), vec2(w, 56.0));
        ui.painter().rect_filled(bar, 18.0, p.raised);
        ui.painter().rect_stroke(bar, 18.0, Stroke::new(1.0, p.line), StrokeKind::Inside);
        let secs = self.call.as_ref().map(|c| (t - c.since) as u32).unwrap_or(0);
        if area.width() > 640.0 { ui.painter().text(pos2(area.left() + 20.0, bar.center().y), Align2::LEFT_CENTER, format!("{}:{:02}", secs / 60, secs % 60), mono(13.0), p.sub); }
        let mut leave = false;
        at(ui, UiBuilder::new().max_rect(bar.shrink2(vec2(10.0, 7.0))).layout(Layout::left_to_right(Align::Center)), |ui| {
            let gap = ((bar.width() - 20.0 - 7.0 * 42.0 - 56.0) / 7.0).max(0.0);
            ui.spacing_mut().item_spacing.x = gap;
            let c = self.call.as_mut().unwrap();
            let off = Some(p.rose);
            if icon_btn_ex(ui, if c.muted { i::MICROPHONE_SLASH } else { i::MICROPHONE }, 42.0, if c.muted { "Unmute" } else { "Mute" }, false, if c.muted { off } else { Some(p.text) }).clicked() { c.muted = !c.muted }
            if icon_btn_ex(ui, if c.deaf { i::SPEAKER_SLASH } else { i::HEADPHONES }, 42.0, if c.deaf { "Undeafen" } else { "Deafen" }, false, if c.deaf { off } else { Some(p.text) }).clicked() { c.deaf = !c.deaf; if c.deaf { c.muted = true } }
            if icon_btn_ex(ui, if c.cam { i::VIDEO_CAMERA } else { i::VIDEO_CAMERA_SLASH }, 42.0, if c.cam { "Turn camera off" } else { "Turn camera on" }, c.cam, None).clicked() { c.cam = !c.cam }
            if icon_btn_ex(ui, i::MONITOR_ARROW_UP, 42.0, if c.sharing.is_some() { "Stop sharing" } else { "Share your screen" }, c.sharing.is_some(), None).clicked() { if c.sharing.is_some() { c.sharing = None; if c.watching == Some(ME) { c.watching = None } } else { self.modal = Modal_::ShareScreen } }
            let b = icon_btn_ex(ui, i::SMILEY, 42.0, "Send a reaction", false, None);
            Popup::menu(&b).align(RectAlign::TOP).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for n in REACTS {
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::click());
                    let resp = named(resp, Role::Button, n).on_hover_cursor(CursorIcon::PointingHand);
                    if resp.hovered() { ui.painter().rect_filled(r, 10.0, p.active); }
                    art::paint_emoji(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(if resp.hovered() { 30.0 } else { 26.0 })), n);
                    if resp.clicked() { let c = self.call.as_mut().unwrap(); let k = c.floaters.len() as f32; c.floaters.push(Floater { name: n, x: 0.62 + 0.3 * (k * 1.7 + now).sin().abs(), born: now }) }
                }
            }));
            let b = icon_btn_ex(ui, i::DOTS_THREE, 42.0, "Call options", false, None);
            Popup::menu(&b).align(RectAlign::TOP).width(236.0).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                ui.horizontal(|ui| { let c = self.call.as_mut().unwrap(); label(ui, "Remove background noise", 14.0, W::M, p.text); ui.with_layout(Layout::right_to_left(Align::Center), |ui| toggle(ui, &mut c.noise, "Remove background noise")) });
                label(ui, "Your microphone", 12.5, W::S, p.sub);
                slider(ui, &mut self.prefs.input, 0.0..=1.0, 220.0, "Microphone volume");
                label(ui, "Everyone else", 12.5, W::S, p.sub);
                slider(ui, &mut self.prefs.output, 0.0..=1.0, 220.0, "Output volume");
                menu_sep(ui);
                if menu_item(ui, i::LINK, "Copy call link", "", false).clicked() { ui.ctx().copy_text("https://porchlight.example/call/night-owls".into()); self.say(ui.ctx(), "Link copied") }
                if menu_item(ui, i::SLIDERS_HORIZONTAL, "Voice and video settings", "", false).clicked() { *self.i("set") = 3; self.page = Page::Settings }
            });
            let c = self.call.as_mut().unwrap();
            if icon_btn_ex(ui, if c.full { i::ARROWS_IN } else { i::ARROWS_OUT }, 42.0, if c.full { "Exit full screen" } else { "Full screen" }, false, None).clicked() { c.full = !c.full }
            let (r, resp) = ui.allocate_exact_size(vec2(56.0, 42.0), Sense::click());
            let resp = named(resp, Role::Button, "Leave call").on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().rect_filled(r, 13.0, if resp.hovered() { mix(p.rose, Color32::WHITE, 0.15) } else { p.rose });
            ui.painter().text(r.center(), Align2::CENTER_CENTER, i::PHONE_DISCONNECT, ico_fill(23.0), ink_on(p.rose));
            leave = resp.on_hover_text("Leave").clicked();
        });
        let _ = v;
        if leave { self.leave_call(); self.say(ui.ctx(), "You left the call") }
    }
}

fn tag(p: &Painter, at: Pos2, n: &str, col: Color32) {
    let ink = ink_on(col);
    let g = p.layout_no_wrap(n.to_owned(), font(11.5, W::B), ink);
    p.rect_filled(Rect::from_min_size(at, g.size() + vec2(12.0, 5.0)), 6.0, col);
    p.galley(at + vec2(6.0, 2.5), g, ink);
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
    vec![Stroke_ { color: hex(0xF2808E), w: 5.0, pts: ring, who: 1 }, Stroke_ { color: c, w: 5.0, pts: path, who: 8 }, Stroke_ { color: c, w: 5.0, pts: vec![end + vec2(-0.028, 0.004), end, end + vec2(-0.004, 0.05)], who: ME }]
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
