//! Friends, the app shelf and the empty tab.
use crate::app::*;
use crate::apps::{on_shelf, shelf};
use crate::art;
use crate::data::*;
use crate::icons as i;
use crate::kit::*;
use crate::theme::*;
use eframe::egui::*;

pub fn short(n: u32) -> String { if n >= 10_000 { format!("{}k", n / 1000) } else if n >= 1000 { format!("{:.1}k", n as f32 / 1000.0) } else { n.to_string() } }

fn page<R>(ui: &mut Ui, max: f32, add: impl FnOnce(&mut Ui) -> R) {
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let w = ui.available_width();
        let side = ((w - max) * 0.5).max(24.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(side);
            ui.vertical(|ui| { ui.set_width(w - side * 2.0); ui.spacing_mut().item_spacing.x = 8.0; ui.add_space(24.0); add(ui); ui.add_space(40.0) });
        });
    });
}

fn chips(ui: &mut Ui, id: &str, cur: &mut usize, names: &[&str]) {
    let p = pal();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (k, n) in names.iter().enumerate() {
            let on = *cur == k;
            let g = ui.painter().layout_no_wrap((*n).into(), font(13.5, W::S), if on { p.accent_ink } else { p.sub });
            let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 26.0, 32.0), Sense::click());
            let resp = named(resp, Role::Tab, n).on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().rect_filled(r, 10.0, if on { p.accent } else if resp.hovered() { p.active } else { p.raised });
            ui.painter().galley(r.center() - g.size() * 0.5, g, p.text);
            if resp.clicked() { *cur = k }
            let _ = id;
        }
    });
}

impl App {
    pub fn friends(&mut self, ui: &mut Ui) {
        let p = pal();
        Panel::top("fr_head").exact_size(54.0).frame(Frame::new().fill(p.main).inner_margin(Margin::symmetric(18, 0))).show_separator_line(false).show(ui, |ui| {
            ui.painter().hline(ui.max_rect().expand(18.0).x_range(), ui.max_rect().bottom() - 0.5, Stroke::new(1.0, p.line));
            ui.horizontal_centered(|ui| {
                label(ui, "Friends", 19.0, W::D, p.text);
                ui.add_space(10.0);
                let n = self.d.incoming.len() + self.asked().len();
                let req = if n > 0 { format!("Requests ({n})") } else { "Requests".into() };
                let mut tab = *self.i("friends");
                seg(ui, "fr", &mut tab, &["Online", "Everyone", &req, "Blocked"]);
                *self.i("friends") = tab;
                if self.real() { self.my_code(ui) }
            });
        });
        if !self.real() && ui.available_width() > 760.0 {
            Panel::right("fr_now").exact_size(286.0).frame(Frame::new().fill(p.main).inner_margin(Margin::same(16))).show_separator_line(true).show(ui, |ui| {
                label(ui, "Happening now", 17.0, W::D, p.text);
                ui.add_space(4.0);
                let den = self.d.comms[1].groups.iter().flat_map(|g| &g.chans).find(|c| c.kind == ChanKind::Voice && !c.voice.is_empty()).map(|c| c.id);
                let work = self.d.comms[0].groups.iter().flat_map(|g| &g.chans).find(|c| c.kind == ChanKind::Voice && !c.voice.is_empty()).map(|c| c.id);
                for (c, ch, title, sub, scene) in [(1, den, "Saltmarsh Keep", "Calla is sharing her screen", 7u8), (0, work, "Workroom", "Quiet company, three people", 0)] {
                    let Some(ch) = ch else { continue };
                    let who = self.d.comms[c].chan(ch).unwrap().voice.clone();
                    let r = Frame::new().fill(p.raised).corner_radius(14).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
                        art::paint_scene(ui.painter(), r, scene, CornerRadius { nw: 14, ne: 14, sw: 0, se: 0 });
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 104.0), Sense::hover());
                        text_l(ui.painter(), r.min + vec2(14.0, 20.0), title, font(15.5, W::B), p.text, r.width() - 28.0);
                        text_l(ui.painter(), r.min + vec2(14.0, 41.0), sub, font(13.0, W::R), p.sub, r.width() - 28.0);
                        for (k, u) in who.iter().enumerate() { let c = r.min + vec2(28.0 + k as f32 * 22.0, 75.0); ui.painter().circle_filled(c, 15.5, p.raised); art::paint_avatar(ui.painter(), c, 13.5, self.user(*u).seed, 0, false); }
                        at(ui, UiBuilder::new().max_rect(Rect::from_min_size(pos2(r.right() - 74.0, r.top() + 60.0), vec2(62.0, 30.0))), |ui| btn_s(ui, Kind::Primary, None, "Join").clicked()).inner
                    });
                    if r.inner { self.go(View::Chan(c, ch)); self.join(ui.ctx(), View::Chan(c, ch)) }
                    ui.add_space(8.0);
                }
            });
        }
        let tab = *self.i("friends");
        Frame::new().inner_margin(Margin { left: 18, right: 18, top: 14, bottom: 0 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                let w = ui.available_width() - 128.0;
                let real = self.real();
                let r = field(ui, "fq", self.s("fq"), if tab == 2 && real { "Paste a friend code, like porch-abcd" } else if tab == 2 { "Add someone by their name, like teo" } else { "Search friends" }, Some(i::MAGNIFYING_GLASS), w);
                if btn(ui, Kind::Primary, Some(i::USER_PLUS), "Add").clicked() || (tab == 2 && r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
                    let q = std::mem::take(self.s("fq")).trim().trim_start_matches('@').to_lowercase();
                    if let Some(l) = self.live.as_ref().filter(|_| !q.is_empty()) {
                        let r = l.core.ask(&q);
                        *self.i("friends") = 2;
                        let s = match r { Ok(_) => "Request sent. It arrives when you are both online".into(), Err(e) => { *self.s("fq") = q; e } };
                        return self.say(ui.ctx(), s)
                    }
                    match self.d.users.iter().position(|u| u.handle == q) {
                        _ if q.is_empty() => { *self.i("friends") = 2; ui.memory_mut(|m| m.request_focus(Id::unique("fq"))) }
                        Some(u) if self.d.friends.contains(&u) || u == ME => self.say(ui.ctx(), "You already know each other"),
                        Some(u) => { if !self.d.outgoing.contains(&u) { self.d.outgoing.push(u) } *self.i("friends") = 2; self.say(ui.ctx(), "Request sent") }
                        None => self.say(ui.ctx(), format!("Nobody goes by {q}. Check the spelling?")),
                    }
                }
            });
            ui.add_space(8.0);
            let q = if tab == 2 { String::new() } else { self.s("fq").to_lowercase() };
            let ok = |a: &App, u: usize| q.is_empty() || a.user(u).name.to_lowercase().contains(&q) || a.user(u).handle.contains(&q);
            let sections: Vec<(&str, Vec<usize>, u8)> = match tab {
                0 => vec![("Online", self.d.friends.iter().copied().filter(|u| self.user(*u).status != Status::Offline && ok(self, *u)).collect(), 0)],
                1 => vec![("Everyone", self.d.friends.iter().copied().filter(|u| ok(self, *u)).collect(), 0)],
                2 => { self.server_invites(ui); vec![("Waiting for you", self.d.incoming.clone(), 1), ("Sent", self.d.outgoing.clone(), 2)] }
                _ => vec![("Blocked", self.d.blocked.clone(), 3)],
            };
            if sections.iter().all(|s| s.1.is_empty()) && !(tab == 2 && !self.asked().is_empty()) {
                let (a, b, c) = match tab { 2 => (i::USER_PLUS, "No requests", if self.real() { "Send someone your code from Settings, or paste theirs above." } else { "Add someone by the name they go by." }), 3 => (i::PROHIBIT, "Nobody is blocked", "People you block cannot message or call you."), _ if self.real() && self.d.friends.is_empty() => (i::USERS, "No friends yet", "Swap codes with someone to get started. Yours is in Settings."), 0 if self.real() && q.is_empty() => (i::USERS, "Nobody is online", "Messages you write wait here until they are."), _ => (i::USERS, "Nobody here", "Try another name.") };
                empty(ui, a, b, c);
                return;
            }
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (name, list, kind) in sections {
                    if list.is_empty() { continue }
                    ui.horizontal(|ui| { ui.set_height(28.0); ui.add_space(4.0); label(ui, name, 13.5, W::S, p.sub); label(ui, list.len().to_string(), 13.5, W::M, p.faint) });
                    for u in list {
                        let us = self.user(u).clone();
                        let (r, resp) = row(ui, 62.0, false, &us.name);
                        let bg = if resp.hovered() { p.hover } else { p.main };
                        avatar(ui.painter(), r.left_center() + vec2(32.0, 0.0), 20.0, &us, Some(bg));
                        fancy(ui.painter(), r.left_center() + vec2(66.0, -10.0), &us.name, 15.5, &us.look, p.text, r.width() - 220.0);
                        let s = if self.real() && kind == 1 { "Wants to be friends".to_owned() } else if self.real() && kind == 2 { "Waiting for an answer".to_owned() } else if us.activity.is_empty() { STATUSES.iter().find(|s| s.0 == us.status).map(|s| if s.0 == Status::Offline { "Offline" } else { s.1 }).unwrap().to_owned() } else { us.activity.clone() };
                        text_l(ui.painter(), r.left_center() + vec2(66.0, 11.0), &s, font(13.5, W::R), p.sub, r.width() - 220.0);
                        let mut act = 0;
                        at(ui, UiBuilder::new().id_salt(("fa", u)).max_rect(Rect::from_min_max(pos2(r.right() - 200.0, r.top()), pos2(r.right() - 10.0, r.bottom()))).layout(Layout::right_to_left(Align::Center)), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            match kind {
                                0 => {
                                    let b = icon_btn_ex(ui, i::DOTS_THREE_VERTICAL, 36.0, "More", false, None);
                                    Popup::menu(&b).width(210.0).show(|ui| {
                                        if menu_item(ui, i::USER_CIRCLE, "View profile", "", false).clicked() { act = 5 }
                                        if menu_item(ui, i::VIDEO_CAMERA, "Video call", "", false).clicked() { act = 2 }
                                        menu_sep(ui);
                                        if menu_item(ui, i::USER_MINUS, "Remove friend", "", true).clicked() { act = 3 }
                                        if menu_item(ui, i::PROHIBIT, "Block", "", true).clicked() { act = 4 }
                                    });
                                    if icon_btn_ex(ui, i::PHONE, 36.0, "Call", false, None).clicked() { act = 2 }
                                    if icon_btn_ex(ui, i::CHAT_CIRCLE, 36.0, "Message", false, None).clicked() { act = 1 }
                                }
                                1 => { if btn_s(ui, Kind::Primary, None, "Accept").clicked() { act = 6 } if btn_s(ui, Kind::Ghost, None, "Decline").clicked() { act = 7 } }
                                2 => if btn_s(ui, Kind::Soft, None, "Take back").clicked() { act = 8 },
                                _ => if btn_s(ui, Kind::Soft, None, "Unblock").clicked() { act = 9 },
                            }
                        });
                        match act {
                            1 => self.dm_with(u),
                            2 => { self.dm_with(u); let v = self.view(); self.join(ui.ctx(), v) }
                            3 => { self.d.friends.retain(|x| *x != u); self.say(ui.ctx(), format!("Removed {}", us.name)) }
                            4 => { self.d.friends.retain(|x| *x != u); self.d.blocked.push(u); self.say(ui.ctx(), format!("Blocked {}", us.name)) }
                            5 => self.show_profile(ui.ctx(), u, r.center()),
                            6 => { self.d.incoming.retain(|x| *x != u); self.d.friends.push(u); self.say(ui.ctx(), format!("You and {} are friends", us.name)) }
                            7 => self.d.incoming.retain(|x| *x != u),
                            8 => self.d.outgoing.retain(|x| *x != u),
                            9 => self.d.blocked.retain(|x| *x != u),
                            _ => if resp.clicked() && kind == 0 { self.dm_with(u) },
                        }
                        self.person_menu(&resp, u, None);
                    }
                    ui.add_space(8.0);
                }
            });
        });
    }

    fn server_invites(&mut self, ui: &mut Ui) {
        let p = pal();
        let list = self.asked();
        if list.is_empty() { return }
        label(ui, "Servers you are invited to", 13.5, W::S, p.sub);
        for (s, name, from) in list {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::hover());
            ui.painter().rect_filled(r, 12.0, p.raised);
            let t = Rect::from_center_size(r.left_center() + vec2(30.0, 0.0), vec2(34.0, 38.0));
            ui.painter().rect_filled(t, art::arch(34.0), p.accent);
            ui.painter().text(t.center(), Align2::CENTER_CENTER, i::DOOR_OPEN, ico_fill(19.0), p.accent_ink);
            text_l(ui.painter(), r.left_center() + vec2(60.0, -9.0), &name, font(15.0, W::S), p.text, r.width() - 260.0);
            text_l(ui.painter(), r.left_center() + vec2(60.0, 11.0), &format!("{from} invited you"), font(13.0, W::R), p.sub, r.width() - 260.0);
            at(ui, UiBuilder::new().id_salt(s).max_rect(r.shrink2(vec2(12.0, 14.0))).layout(Layout::right_to_left(Align::Center)), |ui| {
                let ctx = ui.ctx().clone();
                if btn_s(ui, Kind::Primary, None, "Join").clicked() { self.answer_invite(&ctx, s, true) }
                if btn_s(ui, Kind::Ghost, None, "No thanks").clicked() { self.answer_invite(&ctx, s, false) }
            });
        }
        ui.add_space(12.0);
    }

    /// Whether friends can reach me, and the way to my code.
    fn my_code(&mut self, ui: &mut Ui) {
        let p = pal();
        let Some(reach) = self.live.as_ref().map(|l| l.reach) else { return };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(2.0);
            if btn_s(ui, Kind::Soft, Some(i::USER_CIRCLE), "My friend code").clicked() { *self.i("set") = 0; self.page = Page::Settings }
            let (col, s, note) = match reach { Some(true) => (p.leaf, "Connected", "Friends can reach you"), Some(false) => (p.rose, "No connection", "Trying again by itself"), None => (p.accent, "Connecting", "This can take a few seconds") };
            ui.add_space(8.0);
            if ui.available_width() > 110.0 { label(ui, s, 13.5, W::M, p.sub).on_hover_text(note); }
            let (r, x) = ui.allocate_exact_size(vec2(12.0, 20.0), Sense::hover());
            x.on_hover_text(note);
            ui.painter().circle_filled(r.center(), 4.5, col);
        });
    }

    pub fn store(&mut self, ui: &mut Ui, sel: Option<usize>) {
        if let Some(k) = sel { return self.store_app(ui, k) }
        let p = pal();
        page(ui, 1080.0, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| { label(ui, "App shelf", 32.0, W::D, p.text); label(ui, "Things that live inside your channels.", 15.5, W::R, p.sub) });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| field(ui, "store", self.s("store"), "Search apps", Some(i::MAGNIFYING_GLASS), 260.0));
            });
            ui.add_space(10.0);
            // Only the kinds that something is there of.
            let real = self.real();
            let cats: Vec<usize> = (0..APP_CATS.len()).filter(|c| *c == 0 || shelf(real).iter().any(|k| on_shelf(*k).is_some_and(|a| a.cat == *c))).collect();
            let mut at_ = (*self.i("store")).min(cats.len() - 1);
            chips(ui, "store", &mut at_, &cats.iter().map(|c| APP_CATS[*c]).collect::<Vec<_>>());
            *self.i("store") = at_;
            let cat = cats[at_];
            ui.add_space(14.0);
            let q = self.s("store").to_lowercase();
            let mut open = None;
            if cat == 0 && q.is_empty() {
                // one large feature and two smaller ones
                let w = ui.available_width();
                let (r, _) = ui.allocate_exact_size(vec2(w, 268.0), Sense::hover());
                let big = Rect::from_min_size(r.min, vec2(w * 0.62 - 7.0, 268.0));
                let s1 = Rect::from_min_size(pos2(big.right() + 14.0, r.top()), vec2(w * 0.38 - 7.0, 127.0));
                for (k, rc, line2) in [(0, big, "Plan the whole thing where you already talk about it"), (4, s1, "Votes decide what plays next"), if real { (1, s1.translate(vec2(0.0, 141.0)), "Plans with places to take") } else { (3, s1.translate(vec2(0.0, 141.0)), "Your game server in a channel") }] {
                    let Some(a) = on_shelf(k) else { continue };
                    let resp = named(ui.interact(rc, ui.scope_id().with(("feat", k)), Sense::click()), Role::Button, a.name).on_hover_cursor(CursorIcon::PointingHand);
                    art::paint_scene(ui.painter(), rc, a.scene, 18);
                    ui.painter().rect_filled(rc, 18.0, Color32::from_black_alpha(if resp.hovered() { 90 } else { 115 }));
                    let huge = k == 0;
                    let ts = if huge { 62.0 } else { 40.0 };
                    let t0 = Rect::from_min_size(pos2(rc.left() + 20.0, if huge { rc.top() + 24.0 } else { rc.center().y - ts * 0.5 }), Vec2::splat(ts));
                    ui.painter().rect_filled(t0, ts * 0.28, a.color);
                    ui.painter().text(t0.center(), Align2::CENTER_CENTER, a.icon, ico_fill(ts * 0.56), ink_on(a.color));
                    let (x, y) = if huge { (rc.left() + 20.0, rc.bottom() - 58.0) } else { (t0.right() + 14.0, rc.center().y - 11.0) };
                    text_l(ui.painter(), pos2(x, y), a.name, font(if huge { 34.0 } else { 19.0 }, W::D), Color32::WHITE, rc.right() - x - 14.0);
                    text_l(ui.painter(), pos2(x, y + if huge { 32.0 } else { 23.0 }), line2, font(if huge { 16.0 } else { 13.5 }, W::R), Color32::from_gray(238), rc.right() - x - 14.0);
                    if resp.clicked() { open = Some(k) }
                }
                ui.add_space(20.0);
            }
            let hit = |a: &StoreApp| (cat == 0 || a.cat == cat) && (a.name.to_lowercase().contains(&q) || a.tag.to_lowercase().contains(&q));
            let mut top: Vec<usize> = shelf(self.real()).into_iter().filter(|k| on_shelf(*k).is_some_and(hit)).collect();
            if top.is_empty() { empty(ui, i::STOREFRONT, "No apps by that name", "Try what it does instead, like \"poll\" or \"music\".") }
            let shelves: Vec<(&str, Vec<usize>)> = if !self.real() && cat == 0 && q.is_empty() {
                top.sort_by_key(|k| std::cmp::Reverse(on_shelf(*k).map(|a| a.homes)));
                vec![("Most used", top[..6].to_vec()), ("Rising this week", vec![9, 8, 1]), ("New arrivals", vec![11, 10, 7])]
            } else { vec![("", top)] };
            for (name, list) in shelves {
                if !name.is_empty() { label(ui, name, 20.0, W::D, p.text); ui.add_space(2.0) }
                let cols = (ui.available_width() / 300.0).floor().clamp(1.0, 3.0) as usize;
                let w = (ui.available_width() - (cols as f32 - 1.0) * 10.0) / cols as f32;
                for l in list.chunks(cols) { ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for &k in l {
                        let Some(a) = on_shelf(k) else { continue };
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 82.0), Sense::click());
                        let resp = named(resp, Role::Button, a.name).on_hover_cursor(CursorIcon::PointingHand);
                        ui.painter().rect_filled(r, 14.0, if resp.hovered() { p.active } else { p.raised });
                        let t0 = Rect::from_min_size(r.min + vec2(14.0, 15.0), Vec2::splat(52.0));
                        ui.painter().rect_filled(t0, 15.0, a.color);
                        ui.painter().text(t0.center(), Align2::CENTER_CENTER, a.icon, ico_fill(28.0), ink_on(a.color));
                        text_l(ui.painter(), r.min + vec2(80.0, 22.0), a.name, font(15.5, W::B), p.text, w - 100.0);
                        text_l(ui.painter(), r.min + vec2(80.0, 42.0), a.tag, font(13.0, W::R), p.sub, w - 94.0);
                        if self.real() {
                            // Where I have it already, which is all that is known about who uses it.
                            let names: Vec<&str> = (0..self.d.comms.len()).filter(|c| self.has_app(*c, k)).map(|c| self.d.comms[c].name.as_str()).collect();
                            text_l(ui.painter(), r.min + vec2(80.0, 61.0), &if names.is_empty() { "Not in your servers yet".into() } else { format!("In {}", names.join(", ")) }, font(12.5, W::M), if names.is_empty() { p.faint } else { p.leaf }, w - 94.0);
                        } else {
                            ui.painter().text(r.min + vec2(86.0, 61.0), Align2::CENTER_CENTER, i::STAR, ico_fill(12.0), p.accent_text());
                            text_l(ui.painter(), r.min + vec2(96.0, 61.0), &format!("{:.1} in {} communities", a.stars, short(a.homes)), font(12.5, W::M), p.faint, w - 110.0);
                        }
                        if resp.clicked() { open = Some(k) }
                    }
                }); ui.add_space(4.0); }
                ui.add_space(14.0);
            }
            if let Some(k) = open { self.go(View::Store(Some(k))) }
        });
    }

    fn store_app(&mut self, ui: &mut Ui, k: usize) {
        let p = pal();
        // Something from the shelf that isn't there any more, or in real use never was.
        let Some(a) = on_shelf(k).filter(|_| shelf(self.real()).contains(&k)) else { return self.store(ui, None) };
        page(ui, 860.0, |ui| {
            if btn_s(ui, Kind::Ghost, Some(i::ARROW_LEFT), "App shelf").clicked() { self.go(View::Store(None)) }
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 230.0), Sense::hover());
            art::paint_scene(ui.painter(), r, a.scene, 20);
            let t0 = Rect::from_min_size(r.left_bottom() + vec2(28.0, -52.0), Vec2::splat(92.0));
            ui.painter().rect_filled(t0.expand(6.0), 32.0, p.main);
            ui.painter().rect_filled(t0, 27.0, a.color);
            ui.painter().text(t0.center(), Align2::CENTER_CENTER, a.icon, ico_fill(50.0), ink_on(a.color));
            ui.horizontal(|ui| {
                ui.add_space(142.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    label(ui, a.name, 28.0, W::D, p.text);
                    label(ui, format!("{} by {}", if a.bot { "Bot" } else { "App" }, a.by), 14.0, W::R, p.sub);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| if btn(ui, Kind::Primary, Some(i::PLUS), "Add to a community").clicked() { self.modal = Modal_::Install(k) });
            });
            ui.add_space(18.0);
            label(ui, a.tag, 20.0, W::B, p.text);
            ui.add(Label::new(t(a.desc, 16.0, W::R, p.sub)).wrap());
            ui.add_space(8.0);
            if !self.real() { ui.horizontal(|ui| {
                for (v, n) in [(format!("{:.1}", a.stars), "Rating"), (short(a.homes), "Communities"), (APP_CATS[a.cat].to_owned(), "Kind")] {
                    ui.vertical(|ui| { ui.set_width(130.0); ui.spacing_mut().item_spacing.y = 0.0; label(ui, v, 21.0, W::D, p.text); label(ui, n, 13.0, W::R, p.sub) });
                }
            }); }
            ui.add_space(12.0);
            label(ui, "What it can do", 17.0, W::B, p.text);
            for n in a.needs { ui.horizontal(|ui| { ui.label(icf(i::CHECK_CIRCLE, 18.0, p.leaf)); label(ui, *n, 15.0, W::R, p.text) }); }
            if !self.real() {
                ui.add_space(12.0);
                label(ui, "What people say", 17.0, W::B, p.text);
                label(ui, "Nobody has written about this one yet. Reviews from your friends will show up here.", 14.5, W::R, p.sub);
            }
        });
    }

    pub fn blank(&mut self, ui: &mut Ui) {
        let p = pal();
        page(ui, 620.0, |ui| {
            ui.add_space((ui.ctx().content_rect().height() * 0.5 - 330.0).max(0.0));
            label(ui, "Where to?", 34.0, W::D, p.text);
            ui.add_space(6.0);
            let mut q = std::mem::take(self.s("blank"));
            let w = ui.available_width();
            let r = field(ui, "blank", &mut q, "Type a channel, person or community", Some(i::MAGNIFYING_GLASS), w);
            ui.add_space(8.0);
            let hits = self.places(&q);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let mut go = if enter { hits.first().map(|h| h.0) } else { None };
            for (v, title, sub) in hits.iter().take(9) { if self.place_row(ui, *v, title, sub, false).clicked() { go = Some(*v) } }
            if hits.is_empty() { empty(ui, i::MAGNIFYING_GLASS, "Nothing by that name", "Check the spelling or try part of the word.") }
            *self.s("blank") = q;
            if let Some(v) = go { self.s("blank").clear(); self.go(v) }
        });
    }

    /// Everywhere you can jump to, filtered by `q`.
    pub fn places(&self, q: &str) -> Vec<(View, String, String)> {
        let q = q.to_lowercase();
        let mut out = vec![];
        for (k, _) in self.d.dms.iter().enumerate() { out.push((View::Dm(k), self.dm_title(k), "Message".to_owned())) }
        for u in &self.d.friends { if !self.d.dms.iter().any(|d| d.with == [*u]) { out.push((View::Person(*u), self.user(*u).name.clone(), "Friend".to_owned())) } }
        for (c, cm) in self.d.comms.iter().enumerate() { for ch in cm.groups.iter().flat_map(|g| &g.chans).filter(|x| self.sees(c, x.id)) { out.push((View::Chan(c, ch.id), ch.name.clone(), cm.name.clone())) } }
        for (v, n) in [(View::Friends, "Friends"), (View::Store(None), "App shelf")] { out.push((v, n.into(), "Home".into())) }
        out.retain(|x| x.1.to_lowercase().contains(&q) || (q.len() > 2 && x.2.to_lowercase().contains(&q)));
        out.sort_by_key(|x| (!x.1.to_lowercase().starts_with(&q), !self.unread(x.0)));
        out
    }

    pub fn place_row(&mut self, ui: &mut Ui, v: View, title: &str, sub: &str, on: bool) -> Response {
        let p = pal();
        let (r, resp) = row(ui, 42.0, on, title);
        let c = r.left_center() + vec2(24.0, 0.0);
        match v {
            View::Dm(k) => art::paint_avatar(ui.painter(), c, 13.0, self.user(self.d.dms[k].with[0]).seed, 0, false),
            View::Person(u) => art::paint_avatar(ui.painter(), c, 13.0, self.user(u).seed, 0, false),
            _ => { ui.painter().text(c, Align2::CENTER_CENTER, self.title(v).0, ico(20.0), if on { p.accent_text() } else { p.sub }); }
        }
        let w = text_l(ui.painter(), r.left_center() + vec2(48.0, 0.0), title, font(15.0, W::S), p.text, r.width() * 0.55);
        if self.unread(v) { ui.painter().circle_filled(r.left_center() + vec2(60.0 + w, 0.0), 3.5, p.accent); }
        let g = line(ui.painter(), sub, font(13.0, W::R), p.sub, r.width() * 0.3);
        ui.painter().galley(pos2(r.right() - 14.0 - g.size().x, r.center().y - g.size().y * 0.5), g, p.sub);
        resp
    }
}
