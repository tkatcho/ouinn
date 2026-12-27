//! Community settings and the Watch, a live view for people who moderate.
use crate::app::*;
use crate::art;
use crate::data::*;
use crate::emoji_table::EMOJI;
use crate::icons as i;
use crate::kit::*;
use crate::theme::*;
use crate::views::settings::{head, opt, settings_frame, sub_head};
use crate::views::crop::For;
use eframe::egui::*;

pub const NAV: [(&str, &str); 8] = [(i::HOUSE, "Overview"), (i::CROWN, "Roles"), (i::HASH, "Channels"), (i::USERS, "Members"), (i::SMILEY, "Emoji"), (i::PUZZLE_PIECE, "Apps"), (i::SHIELD_CHECK, "Safety"), (i::SCROLL, "Activity log")];
const ROLE_COLORS: [u32; 8] = [0xFFC145, 0xF2808E, 0x83B8EB, 0x92CE92, 0xBAA0F2, 0xF0A070, 0x7FD1C7, 0xC2B6C4];

impl App {
    pub fn community_settings(&mut self, ui: &mut Ui, c: usize) {
        if c >= self.d.comms.len() { self.page = Page::App; return }
        let mut cur = *self.i("cset");
        if !self.may_open(c, cur) { let Some(k) = (0..NAV.len()).find(|k| self.may_open(c, *k)) else { self.page = Page::App; return }; cur = k }
        let open: Vec<bool> = (0..NAV.len()).map(|k| self.may_open(c, k)).collect();
        let title = self.d.comms[c].name.clone();
        let wide = if cur == 1 || cur == 3 { 860.0 } else { 700.0 };
        if settings_frame(ui, &title, &NAV, &mut cur, wide, |k| open[k], |ui, k| self.com_page(ui, c, k)) { self.page = Page::App }
        *self.i("cset") = cur;
    }

    fn com_page(&mut self, ui: &mut Ui, c: usize, k: usize) {
        let p = pal();
        match k {
            0 => {
                head(ui, "Overview", "");
                let w = ui.available_width();
                let (r, resp) = ui.allocate_exact_size(vec2(w, 190.0), Sense::click());
                let resp = named(resp, Role::Button, "Change the banner").on_hover_cursor(CursorIcon::PointingHand);
                let cm = &mut self.d.comms[c];
                let mut pick = None;
                comm_banner(ui.painter(), r, cm, 16);
                let tl = Rect::from_min_size(r.left_bottom() + vec2(24.0, -56.0), vec2(80.0, 90.0));
                let door = named(ui.interact(tl, ui.scope_id().with("door"), Sense::click()), Role::Button, "Change the icon").on_hover_cursor(CursorIcon::PointingHand);
                if resp.hovered() { ui.painter().rect_filled(r, 16.0, Color32::from_black_alpha(100)); ui.painter().text(r.center(), Align2::CENTER_CENTER, "Use your own picture", font(15.0, W::B), Color32::WHITE); }
                ui.painter().rect_filled(tl.expand(6.0), art::arch(92.0), p.main);
                comm_icon(ui.painter(), tl, cm, 42.0, 0.0);
                if door.hovered() { ui.painter().rect_filled(tl, art::arch(80.0), Color32::from_black_alpha(130)); ui.painter().text(tl.center(), Align2::CENTER_CENTER, i::CAMERA, ico_fill(28.0), Color32::WHITE); }
                if resp.clicked() { pick = Some(false) }
                if door.clicked() { pick = Some(true) }
                ui.add_space(44.0);
                label(ui, "Name", 13.5, W::S, p.sub);
                field(ui, ("cn", cm.key), &mut cm.name, "Community name", None, w);
                label(ui, "What it is about", 13.5, W::S, p.sub);
                area_field(ui, ("ca", cm.key), &mut cm.about, "Tell people what to expect", 2, w);
                sub_head(ui, "Banner");
                let own = |ui: &mut Ui, size: Vec2, pic: &Option<std::sync::Arc<crate::media::Pic>>, name: &str| {
                    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
                    let resp = named(resp, Role::Button, name).on_hover_cursor(CursorIcon::PointingHand);
                    ui.painter().rect_filled(r, 10.0, if resp.hovered() { p.active } else { p.raised });
                    if let Some(x) = pic { art::paint_pic(ui.painter(), r, x, 10, 1.0, Vec2::ZERO); ui.painter().rect_stroke(r, 10.0, Stroke::new(3.0, p.accent), StrokeKind::Outside); }
                    if pic.is_none() || resp.hovered() { if pic.is_some() { ui.painter().rect_filled(r, 10.0, Color32::from_black_alpha(120)); } ui.painter().text(r.center(), Align2::CENTER_CENTER, i::UPLOAD_SIMPLE, ico(20.0), if pic.is_some() { Color32::WHITE } else { p.accent_text() }); }
                    resp.on_hover_text(name).clicked()
                };
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    if own(ui, vec2(((w - 41.0) / 6.0).floor(), 52.0), &cm.banner_pic, "Use your own picture") { pick = Some(false) }
                    for k in 0..art::SCENES.len() {
                        let (r, resp) = ui.allocate_exact_size(vec2(((w - 41.0) / 6.0).floor(), 52.0), Sense::click());
                        let resp = named(resp, Role::RadioButton, art::SCENES[k]).on_hover_cursor(CursorIcon::PointingHand);
                        art::paint_scene(ui.painter(), r, k as u8, 10);
                        if cm.banner as usize == k && cm.banner_pic.is_none() { ui.painter().rect_stroke(r, 10.0, Stroke::new(3.0, p.accent), StrokeKind::Outside); }
                        if resp.on_hover_text(art::SCENES[k]).clicked() { cm.banner = k as u8; cm.banner_pic = None }
                    }
                });
                sub_head(ui, "Icon");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    if own(ui, vec2(44.0, 44.0), &cm.icon_pic, "Use your own picture") { pick = Some(true) }
                    for g in [i::HAMMER, i::SWORD, i::MUSIC_NOTE, i::PLANT, i::GAME_CONTROLLER, i::BOOK_OPEN, i::PALETTE, i::COFFEE, i::CAMERA, i::FIRE, i::COMPASS, i::TROPHY] {
                        let (r, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
                        let on = cm.icon == g && cm.icon_pic.is_none();
                        ui.painter().rect_filled(r, 10.0, if on || resp.hovered() { p.active } else { p.raised });
                        if on { ui.painter().rect_stroke(r, 10.0, Stroke::new(2.0, p.accent), StrokeKind::Inside); }
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, g, ico_fill(22.0), if on { p.accent_text() } else { p.sub });
                        if named(resp, Role::RadioButton, "Icon").on_hover_cursor(CursorIcon::PointingHand).clicked() { cm.icon = g; cm.icon_pic = None }
                    }
                });
                if let Some(icon) = pick { self.choose_pic(ui.ctx(), if icon { For::Icon(c) } else { For::Banner(c) }) }
                let cm = &mut self.d.comms[c];
                sub_head(ui, "Doorway color");
                ui.horizontal(|ui| for h in [0xD9576Au32, 0x2F7F86, 0x5F4BA3, 0x5C8A4A, 0xD97757, 0x34608A, 0xC98B1D, 0x8A4A6B] {
                    let (r, resp) = ui.allocate_exact_size(vec2(36.0, 40.0), Sense::click());
                    ui.painter().rect_filled(r.shrink(2.0), art::arch(32.0), hex(h));
                    if cm.color == hex(h) { ui.painter().rect_stroke(r, art::arch(36.0), Stroke::new(2.0, p.accent), StrokeKind::Outside); }
                    if named(resp, Role::RadioButton, "Color").on_hover_cursor(CursorIcon::PointingHand).clicked() { cm.color = hex(h) }
                });
                ui.add_space(16.0);
                if self.d.comms[c].owner == ME { opt(ui, "Hand over ownership", "You own this place. Pick who takes over", |ui| if btn_s(ui, Kind::Soft, None, "Choose someone").clicked() { self.modal = Modal_::HandOver(c) }) }
                else { let n = self.user(self.d.comms[c].owner).name.clone(); opt(ui, "Owner", &n, |_| {}) }
                opt(ui, "Leave", "", |ui| if btn_s(ui, Kind::Danger, None, "Leave community").clicked() { self.modal = Modal_::Leave(c) });
            }
            1 => self.roles_page(ui, c),
            2 => {
                ui.horizontal(|ui| { label(ui, "Channels", 28.0, W::D, p.text); ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.add_space(26.0); if btn(ui, Kind::Primary, Some(i::PLUS), "Add a channel").clicked() { self.modal = Modal_::NewChannel(c) } if btn(ui, Kind::Soft, Some(i::FOLDER), "New group").clicked() { self.d.comms[c].groups.push(Group { id: 0, name: "New group".into(), open: true, chans: vec![] }) } }) });
                label(ui, "Drag channels in the sidebar to reorder them.", 15.0, W::R, p.sub);
                ui.add_space(10.0);
                let w = ui.available_width();
                let (mut del, mut open) = (None, None);
                let labels: std::collections::HashMap<usize, String> = { let cm = &self.d.comms[c]; cm.groups.iter().flat_map(|g| &g.chans).map(|x| (x.id, { let s = cm.who(&x.access); if s.chars().count() > 30 { format!("{} roles", x.access.len()) } else { s } })).collect() };
                let key = self.d.comms[c].key;
                for (gi, g) in self.d.comms[c].groups.iter_mut().enumerate() {
                    field(ui, ("gn", key, gi), &mut g.name, "Group name", Some(i::FOLDER), 260.0);
                    for ch in &mut g.chans {
                        Frame::new().fill(p.raised).corner_radius(11).inner_margin(Margin::symmetric(12, 7)).show(ui, |ui| ui.horizontal(|ui| {
                            ui.set_width(w - 24.0);
                            ui.set_height(34.0);
                            ui.label(ic(ch.icon, 19.0, p.sub));
                            ui.add(TextEdit::singleline(&mut ch.name).id(Id::unique(("cname", ch.id))).frame(Frame::NONE).font(font(15.0, W::S)).text_color(p.text).desired_width(160.0));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_btn_ex(ui, i::TRASH, 30.0, "Delete channel", false, None).clicked() { del = Some(ch.id) }
                                if btn_s(ui, Kind::Soft, Some(if ch.access.is_empty() { i::USERS } else { i::LOCK_SIMPLE }), &labels[&ch.id]).on_hover_text("Who can use this").clicked() { open = Some(ch.id) }
                            });
                        }));
                    }
                    ui.add_space(12.0);
                }
                if let Some(id) = open { self.modal = Modal_::Access(c, id) }
                if let Some(id) = del { self.ask_drop(c, id) }
            }
            3 => self.members_page(ui, c),
            4 => {
                head(ui, "Emoji", "Yours to use in every community, not only here.");
                let w = ui.available_width();
                let (r, resp) = ui.allocate_exact_size(vec2(w, 92.0), Sense::click());
                let q = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                ui.painter().rect_filled(r, 12.0, if resp.hovered() { p.hover } else { p.main });
                ui.painter().extend(Shape::dashed_line(&q, Stroke::new(1.5, p.faint), 7.0, 6.0));
                ui.painter().text(r.center() - vec2(0.0, 13.0), Align2::CENTER_CENTER, i::UPLOAD_SIMPLE, ico(24.0), p.accent_text());
                ui.painter().text(r.center() + vec2(0.0, 15.0), Align2::CENTER_CENTER, "Drop pictures here, or click to choose", font(14.5, W::M), p.sub);
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() { self.say(ui.ctx(), "Uploading needs a server, so it is just for show") }
                ui.add_space(10.0);
                for (n, by, uses) in [("tent", 0, 412), ("frog", 5, 388), ("bread", 3, 301), ("moth", 7, 190), ("candle", 13, 122), ("snail", 4, 87)] {
                    let (r, _) = ui.allocate_exact_size(vec2(w, 50.0), Sense::hover());
                    art::paint_emoji(ui.painter(), Rect::from_center_size(r.left_center() + vec2(20.0, 0.0), Vec2::splat(30.0)), n);
                    text_l(ui.painter(), r.left_center() + vec2(50.0, 0.0), &format!(":{n}:"), font(15.0, W::S), p.text, 160.0);
                    art::paint_avatar(ui.painter(), r.left_center() + vec2(w * 0.42, 0.0), 11.0, self.user(by).seed, 0, false);
                    text_l(ui.painter(), r.left_center() + vec2(w * 0.42 + 18.0, 0.0), &self.user(by).name, font(14.0, W::R), p.sub, 180.0);
                    ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, format!("used {uses} times"), font(13.5, W::R), p.sub);
                }
                ui.add_space(6.0);
                label(ui, format!("{} built-in emoji are always available.", EMOJI.len()), 13.5, W::R, p.faint);
            }
            5 => {
                ui.horizontal(|ui| { label(ui, "Apps", 28.0, W::D, p.text); ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.add_space(26.0); if btn(ui, Kind::Primary, Some(i::PLUS), "Add an app").clicked() { self.open_tab(View::Store(None)) } }) });
                ui.add_space(10.0);
                let mine: Vec<usize> = crate::apps::shelf(self.real()).into_iter().filter(|k| self.has_app(c, *k)).collect();
                if mine.is_empty() { empty(ui, i::PUZZLE_PIECE, "No apps yet", "Add boards, sign-ups, music and more from the app shelf.") }
                for k in mine {
                    let Some(a) = crate::apps::on_shelf(k) else { continue };
                    card(ui, 14, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
                            ui.painter().rect_filled(r, 13.0, a.color);
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, a.icon, ico_fill(25.0), ink_on(a.color));
                            ui.vertical(|ui| { ui.add_space(3.0); ui.spacing_mut().item_spacing.y = 1.0; label(ui, a.name, 16.0, W::B, p.text); label(ui, a.needs.join(", "), 13.5, W::R, p.sub) });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if btn_s(ui, Kind::Danger, None, "Remove").clicked() { if let Some(a) = crate::apps::APPS.get(k) { self.ask_remove(c, a.kind) } else { self.installed.remove(&(c, k)); self.say(ui.ctx(), format!("Removed {}", a.name)) } } if btn_s(ui, Kind::Soft, None, "Details").clicked() { self.go(View::Store(Some(k))) } });
                        });
                    });
                }
            }
            6 => {
                head(ui, "Safety", if self.real() { "Not available yet. Nothing on this page does anything so far." } else { "Settings that work quietly in the background." });
                card(ui, 16, |ui| { ui.set_width(ui.available_width()); ui.horizontal(|ui| { ui.label(icf(i::SHIELD_STAR, 30.0, p.accent_text())); ui.vertical(|ui| { ui.spacing_mut().item_spacing.y = 1.0; label(ui, "The watch", 16.5, W::B, p.text); label(ui, "A live view for busy or worrying moments, with a drill to practice on.", 14.0, W::R, p.sub) }); ui.with_layout(Layout::right_to_left(Align::Center), |ui| if btn(ui, Kind::Primary, None, "Open").clicked() { self.open_tab(View::Mod(c)) }) }); });
                ui.add_space(14.0);
                opt(ui, "New members must have", "Checked when they join", |ui| { let mut k = self.n.get("verify").copied().unwrap_or(1); seg(ui, "vf", &mut k, &["Nothing", "Email", "Phone"]); self.n.insert("verify", k); });
                opt(ui, "Slow the door", "Hold joins when more than ten people arrive in a minute", |ui| self.flag(ui, "throttle", 1, "Slow the door"));
                opt(ui, "Ask a welcome question", "\"What are you making at the moment?\"", |ui| self.flag(ui, "question", 1, "Ask a welcome question"));
                opt(ui, "Wait before posting", "New members can read first", |ui| { let mut k = self.n.get("wait").copied().unwrap_or(1); seg(ui, "wt", &mut k, &["No wait", "10 minutes", "A day"]); self.n.insert("wait", k); });
                opt(ui, "Links from new members", "Hidden until a keeper approves", |ui| self.flag(ui, "links", 1, "Links from new members"));
            }
            _ => {
                head(ui, "Activity log", "Who changed what, newest first.");
                let w = ui.available_width();
                field(ui, "log", self.s("log"), "Filter by person or change", Some(i::FUNNEL), w);
                ui.add_space(8.0);
                let q = self.s("log").to_lowercase();
                if self.d.comms[c].log.is_empty() { empty(ui, i::SCROLL, "Nothing yet", "Changes to roles, channels and members show up here.") }
                for (u, icon, what, when) in &self.d.comms[c].log {
                    let name = self.user(*u).name.clone();
                    if !what.to_lowercase().contains(&q) && !name.to_lowercase().contains(&q) { continue }
                    let (r, _) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
                    art::paint_avatar(ui.painter(), r.left_center() + vec2(18.0, 0.0), 14.0, self.user(*u).seed, 0, false);
                    ui.painter().circle_filled(r.left_center() + vec2(29.0, 10.0), 9.5, p.main);
                    ui.painter().text(r.left_center() + vec2(29.0, 10.0), Align2::CENTER_CENTER, *icon, ico_fill(13.0), p.accent_text());
                    at(ui, UiBuilder::new().id_salt(what).max_rect(Rect::from_min_max(r.min + vec2(50.0, 13.0), r.max - vec2(90.0, 0.0))), |ui| rich(ui, &format!("**{name}** {what}"), 14.5, p.sub, ""));
                    ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, *when, font(13.0, W::R), p.faint);
                    ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, p.line));
                }
            }
        }
    }

    fn flag(&mut self, ui: &mut Ui, k: &'static str, def: usize, name: &str) {
        let mut on = self.n.get(k).copied().unwrap_or(def) == 1;
        toggle(ui, &mut on, name);
        self.n.insert(k, on as usize);
    }

    fn roles_page(&mut self, ui: &mut Ui, c: usize) {
        let p = pal();
        head(ui, "Roles", "Higher roles win. A dash passes the question down, ending at Everyone.");
        let sel = (*self.i("role")).min(self.d.comms[c].roles.len() - 1);
        let w = ui.available_width();
        // Roles at or above my own can be looked at, not changed.
        let mine = if self.as_role.is_none() && self.d.comms[c].owner == ME { 0 } else { self.d.comms[c].height(ME) };
        let below = |k: usize| k + 1 > mine;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(210.0);
                ui.spacing_mut().item_spacing.y = 3.0;
                let mut pick = None;
                for (k, r0) in self.d.comms[c].roles.iter().enumerate() {
                    let (r, resp) = row(ui, 40.0, sel == k, &r0.name);
                    ui.painter().rect_filled(Rect::from_center_size(r.left_center() + vec2(18.0, 0.0), vec2(14.0, 16.0)), art::arch(14.0), r0.color);
                    text_l(ui.painter(), r.left_center() + vec2(36.0, 0.0), &r0.name, font(14.5, W::S), p.text, 120.0);
                    ui.painter().text(r.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, if r0.id == 0 { "all".into() } else { r0.members.len().to_string() }, font(13.0, W::M), p.faint);
                    if resp.clicked() { pick = Some(k) }
                }
                ui.add_space(6.0);
                if btn_ex(ui, Kind::Soft, Some(i::PLUS), "New role", 210.0, 36.0, true).clicked() {
                    let n = self.d.comms[c].roles.len() - 1;
                    self.d.next += 1;
                    let id = 1000 + self.d.next;
                    self.d.comms[c].roles.insert(n, Rank { id, name: "New role".into(), color: hex(ROLE_COLORS[n % 8]), perms: vec![1; default_perms(0).len()], members: vec![], separate: true, self_assign: false });
                    self.d.comms[c].note(i::CROWN, "made a new role".into());
                    pick = Some(n)
                }
                if let Some(k) = pick { *self.i("role") = k }
            });
            ui.add_space(20.0);
            ui.vertical(|ui| {
                let rw = w - 246.0;
                ui.set_width(rw);
                let everyone = self.d.comms[c].roles[sel].id == 0;
                let last = self.d.comms[c].roles.len() - 2;
                let (id, free) = (self.d.comms[c].roles[sel].id, everyone || below(sel));
                ui.horizontal(|ui| {
                    if btn_s(ui, Kind::Soft, Some(i::EYE), "See as this role").clicked() { self.as_role = Some((c, id)); self.go_comm(c); self.page = Page::App }
                    if !everyone {
                        let b = btn_s(ui, Kind::Soft, Some(i::USERS), &format!("{} with this role", self.d.comms[c].roles[sel].members.len()));
                        Popup::menu(&b).width(250.0).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| ScrollArea::vertical().max_height(300.0).show(ui, |ui| for u in self.d.comms[c].members.clone() {
                            let has = self.d.comms[c].roles[sel].members.contains(&u);
                            let us = self.user(u).clone();
                            let (r, resp) = row(ui, 36.0, false, &us.name);
                            art::paint_avatar(ui.painter(), r.left_center() + vec2(18.0, 0.0), 12.0, us.seed, 0, false);
                            text_l(ui.painter(), r.left_center() + vec2(38.0, 0.0), &us.name, font(14.0, W::M), p.text, 160.0);
                            if has { ui.painter().text(r.right_center() - vec2(16.0, 0.0), Align2::CENTER_CENTER, i::CHECK, ico(16.0), p.accent_text()); }
                            if resp.clicked() && free { self.give_role(c, id, u) }
                        }));
                        if icon_btn_if(ui, sel > 0 && free && below(sel - 1), i::ARROW_UP, 29.0, "Move higher").clicked() { self.d.comms[c].roles.swap(sel, sel - 1); *self.i("role") = sel - 1; return }
                        if icon_btn_if(ui, sel < last && free, i::ARROW_DOWN, 29.0, "Move lower").clicked() { self.d.comms[c].roles.swap(sel, sel + 1); *self.i("role") = sel + 1; return }
                    }
                });
                ui.add_space(6.0);
                if !free { label(ui, "This role is level with or above yours, so you can look but not change it.", 13.5, W::M, p.accent_text()); ui.disable() }
                let (real, key, hand) = (self.real(), self.d.comms[c].key, self.can(c, "Manage apps"));
                let role = &mut self.d.comms[c].roles[sel];
                if everyone { label(ui, "Everyone", 21.0, W::D, p.text); label(ui, "What people can do before they get a role.", 14.5, W::R, p.sub); }
                else {
                    ui.horizontal(|ui| {
                        field(ui, ("rn", key, id), &mut role.name, "Role name", None, 220.0);
                        for h in ROLE_COLORS { let (r, resp) = ui.allocate_exact_size(vec2(24.0, 30.0), Sense::click()); let resp = named(resp, Role::RadioButton, "Role color"); ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(19.0, 22.0)), art::arch(19.0), hex(h)); if role.color == hex(h) { ui.painter().rect_stroke(Rect::from_center_size(r.center(), vec2(24.0, 27.0)), art::arch(24.0), Stroke::new(2.0, p.text), StrokeKind::Inside); } if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() { role.color = hex(h) } }
                    });
                    ui.add_space(8.0);
                    opt(ui, "Show separately in the people list", "", |ui| { toggle(ui, &mut role.separate, "Show separately"); });
                    opt(ui, "Members can pick this themselves", "", |ui| { toggle(ui, &mut role.self_assign, "Self-assign"); });
                }
                let mut n = 0;
                for (g, list) in PERMS {
                    sub_head(ui, g);
                    for (a, b) in list {
                        // Whoever manages channels manages apps, because an app is there through its channel. The old number stays
                        // in the list, and follows along below as far as I may hand it out.
                        if real && *a == "Manage apps" { n += 1; continue }
                        let v = &mut role.perms[n];
                        let had = *v;
                        opt(ui, a, b, |ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            for (k, icon, tip, col) in [(2u8, i::CHECK, "Yes", p.leaf), (1, i::MINUS, "Not set, ask the role below", p.faint), (0, i::X, "No", p.rose)] {
                                let (r, resp) = ui.allocate_exact_size(vec2(36.0, 30.0), Sense::click());
                                let resp = named(resp, Role::RadioButton, &format!("{a}: {tip}")).on_hover_cursor(CursorIcon::PointingHand);
                                let on = *v == k;
                                ui.painter().rect_filled(r, 8.0, if on { col } else if resp.hovered() { p.active } else { p.raised });
                                ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, ico(16.0), if on { ink_on(col) } else { p.sub });
                                if resp.on_hover_text(tip).clicked() { *v = k }
                            }
                        });
                        let now = *v;
                        if real && *a == "Manage channels" && now != had && (hand || now != 2) { let k = perm("Manage apps"); if let Some(x) = role.perms.get_mut(k) { *x = now } }
                        n += 1;
                    }
                }
                if !everyone && btn(ui, Kind::Danger, Some(i::TRASH), "Delete role").clicked() { let nm = self.d.comms[c].roles[sel].name.clone(); self.modal = Modal_::Confirm(format!("Delete {nm}?"), "People keep their other roles.".into(), Act::DeleteRole(c, sel)) }
            });
        });
    }

    fn members_page(&mut self, ui: &mut Ui, c: usize) {
        let p = pal();
        ui.horizontal(|ui| { label(ui, "Members", 28.0, W::D, p.text); ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.add_space(26.0); if btn(ui, Kind::Primary, Some(i::USER_PLUS), "Invite").clicked() { self.modal = Modal_::Invite(c) } }) });
        ui.add_space(6.0);
        let mut tab = *self.i("mtab");
        ui.horizontal(|ui| { seg(ui, "mt", &mut tab, &["Members", "Bans"]); field(ui, "mq", self.s("mq"), "Search by name", Some(i::MAGNIFYING_GLASS), 260.0); });
        *self.i("mtab") = tab;
        ui.add_space(8.0);
        let w = ui.available_width();
        let q = self.s("mq").to_lowercase();
        if tab == 1 {
            if self.d.comms[c].banned.is_empty() { empty(ui, i::GAVEL, "Nobody is banned", "Long may it last."); }
            let mut lift = None;
            for (k, (u, why)) in self.d.comms[c].banned.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(vec2(w, 58.0), Sense::hover());
                art::paint_avatar(ui.painter(), r.left_center() + vec2(24.0, 0.0), 17.0, self.user(*u).seed, 0, false);
                text_l(ui.painter(), r.left_center() + vec2(54.0, -9.0), &self.user(*u).name, font(15.0, W::S), p.text, 200.0);
                text_l(ui.painter(), r.left_center() + vec2(54.0, 11.0), why, font(13.5, W::R), p.sub, w - 200.0);
                at(ui, UiBuilder::new().id_salt(("ub", k)).max_rect(Rect::from_min_max(pos2(r.right() - 110.0, r.top() + 14.0), r.max)), |ui| if btn_s(ui, Kind::Soft, None, "Lift ban").clicked() { lift = Some(k) });
            }
            if let Some(k) = lift { let (u, _) = self.d.comms[c].banned.remove(k); let n = self.user(u).name.clone(); self.d.comms[c].note(i::GAVEL, format!("lifted the ban on **{n}**")); self.say(ui.ctx(), "Ban lifted") }
            return;
        }
        let list: Vec<usize> = self.d.comms[c].members.iter().copied().filter(|u| self.user(*u).name.to_lowercase().contains(&q)).collect();
        for u in list {
            let (r, resp) = ui.allocate_exact_size(vec2(w, 54.0), Sense::hover());
            if resp.contains_pointer() { ui.painter().rect_filled(r, 10.0, p.hover); }
            let us = self.user(u).clone();
            avatar(ui.painter(), r.left_center() + vec2(26.0, 0.0), 17.0, &us, None);
            let nw = text_l(ui.painter(), r.left_center() + vec2(56.0, -9.0), &us.name, font(15.0, W::S), p.text, w * 0.34);
            if self.d.comms[c].owner == u { ui.painter().text(r.left_center() + vec2(68.0 + nw, -9.0), Align2::CENTER_CENTER, i::CROWN, ico_fill(14.0), p.accent_text()); }
            text_l(ui.painter(), r.left_center() + vec2(56.0, 11.0), &format!("@{}", us.handle), font(13.0, W::R), p.sub, w * 0.3);
            at(ui, UiBuilder::new().id_salt(("mr", u)).max_rect(Rect::from_min_max(pos2(r.left() + w * 0.42, r.top()), pos2(r.right() - 8.0, r.bottom()))).layout(Layout::right_to_left(Align::Center)), |ui| {
                let b = icon_btn(ui, i::DOTS_THREE_VERTICAL, "More");
                Popup::menu(&b).width(220.0).show(|ui| {
                    if menu_item(ui, i::USER_CIRCLE, "View profile", "", false).clicked() { self.show_profile(ui.ctx(), u, r.center()) }
                    if self.can(c, "Remove members") && self.outranks(c, u) { if menu_item(ui, i::BOOT, "Remove from community", "", true).clicked() { self.modal = Modal_::Confirm(format!("Remove {}?", us.name), "They can come back with a new invite.".into(), Act::Kick(c, u)) } if menu_item(ui, i::GAVEL, "Ban", "", true).clicked() { self.modal = Modal_::Confirm(format!("Ban {}?", us.name), "They will be removed and blocked from rejoining.".into(), Act::Ban(c, u)) } }
                });
                let b = btn_s(ui, Kind::Soft, Some(i::PLUS), "Role");
                let top = if self.d.comms[c].owner == ME { 0 } else { self.d.comms[c].height(ME) };
                Popup::menu(&b).width(210.0).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| for k in 0..self.d.comms[c].roles.len() {
                    let r0 = &self.d.comms[c].roles[k];
                    // Only roles below my own are mine to give.
                    if r0.id == 0 || k + 1 <= top || !self.can(c, "Manage roles") { continue }
                    let (id, has) = (r0.id, r0.members.contains(&u));
                    let (r, resp) = row(ui, 34.0, false, &r0.name);
                    ui.painter().rect_filled(Rect::from_center_size(r.left_center() + vec2(16.0, 0.0), vec2(12.0, 14.0)), art::arch(12.0), r0.color);
                    text_l(ui.painter(), r.left_center() + vec2(32.0, 0.0), &r0.name, font(14.0, W::M), p.text, 130.0);
                    if has { ui.painter().text(r.right_center() - vec2(14.0, 0.0), Align2::CENTER_CENTER, i::CHECK, ico(16.0), p.accent_text()); }
                    if resp.clicked() { self.give_role(c, id, u) }
                });
                for r0 in self.d.comms[c].roles.iter().filter(|r| r.members.contains(&u) && r.id != 0) { let col = if p.dark { mix(r0.color, Color32::WHITE, 0.2) } else { mix(r0.color, Color32::BLACK, 0.55) }; pill(ui, &r0.name, col, alpha(r0.color, 0.2)); }
            });
        }
    }

    // ---------------------------------------------------------------- the Watch
    pub fn watch(&mut self, ui: &mut Ui, c: usize) {
        let p = pal();
        let t = ui.input(|i| i.time);
        let drill = self.practice.map(|s| t - s);
        if drill.is_some_and(|d| d > 60.0) { self.practice = None; self.lockdown = false; self.say(ui.ctx(), "Drill over. Nicely handled") }
        if drill.is_some() || p.motion { ui.ctx().request_repaint_after(std::time::Duration::from_millis(120)) }
        let slow = self.n.get("throttle").copied().unwrap_or(1) == 1;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| Frame::new().inner_margin(Margin::same(22)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| { ui.spacing_mut().item_spacing.y = 2.0; label(ui, "The watch", 28.0, W::D, p.text); label(ui, if drill.is_some() { "This is a drill. None of these accounts are real." } else { "All calm. Two keepers are around." }, 15.0, W::R, if drill.is_some() { p.accent_text() } else { p.sub }) });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(d) = drill { if btn(ui, Kind::Soft, None, &format!("End drill ({:.0}s)", 60.0 - d)).clicked() { self.practice = None; self.lockdown = false } }
                    else if btn(ui, Kind::Soft, Some(i::DETECTIVE), "Run a drill").clicked() { self.practice = Some(t); self.held.retain(|h| h.1 > 0); for (k, n) in ["free_gems_01", "free_gems_02", "xx_raid_xx", "definitely.real", "bot_441", "bot_442"].iter().enumerate() { self.held.push(((*n).into(), 0, if k % 2 == 0 { "Account made today" } else { "Joined with 14 others" })) } }
                });
            });
            ui.add_space(10.0);
            let full = ui.available_width();
            // joins chart
            Frame::new().fill(p.side).corner_radius(16).inner_margin(Margin::same(18)).show(ui, |ui| {
                ui.set_width(full - 36.0);
                let n = 60usize;
                let base = |k: i64| 1.0 + 2.2 * ((k as f64 * 0.7).sin() * (k as f64 * 0.31).cos()).abs();
                let tick = t.floor() as i64;
                let vals: Vec<f32> = (0..n).map(|k| {
                    let at = tick - (n as i64 - 1 - k as i64);
                    let mut v = base(at);
                    if let Some(s) = self.practice { let d = at as f64 - s; if d > 2.0 && d < 48.0 { v += 24.0 * (1.0 - (-(d - 2.0) / 5.0).exp()) * if self.lockdown { 0.15 } else if slow { 0.7 } else { 1.0 } } }
                    v as f32
                }).collect();
                let now = *vals.last().unwrap();
                let hot = now > 10.0;
                ui.horizontal(|ui| { label(ui, "People arriving each minute", 15.0, W::B, p.text); ui.with_layout(Layout::right_to_left(Align::Center), |ui| label(ui, format!("{now:.0} now"), 15.0, W::S, if hot { p.rose } else { p.sub })) });
                let (r, _) = ui.allocate_exact_size(vec2(full - 36.0, 130.0), Sense::hover());
                let top = 30.0;
                let y = |v: f32| r.bottom() - 16.0 - (v / top).min(1.0) * (r.height() - 22.0);
                let bw = (r.width() - 34.0) / n as f32;
                for (k, v) in vals.iter().enumerate() { let x = r.left() + k as f32 * bw; ui.painter().rect_filled(Rect::from_min_max(pos2(x, y(*v)), pos2(x + bw - 2.0, y(0.0))), 2.0, if *v > 10.0 { p.rose } else { p.sky }); }
                ui.painter().extend(Shape::dashed_line(&[pos2(r.left(), y(10.0)), pos2(r.right() - 34.0, y(10.0))], Stroke::new(1.0, p.faint), 4.0, 4.0));
                ui.painter().text(pos2(r.right(), y(10.0)), Align2::RIGHT_CENTER, "10", font(12.0, W::M), p.sub);
                ui.painter().text(pos2(r.right(), y(0.0)), Align2::RIGHT_CENTER, "0", font(12.0, W::M), p.sub);
                ui.painter().text(r.left_bottom(), Align2::LEFT_BOTTOM, "An hour ago", font(12.0, W::R), p.faint);
                ui.painter().text(r.right_bottom() - vec2(34.0, 0.0), Align2::RIGHT_BOTTOM, "Now", font(12.0, W::R), p.faint);
            });
            ui.add_space(6.0);
            let two = full > 760.0;
            let lw = if two { full * 0.40 } else { full };
            let controls = |a: &mut App, ui: &mut Ui| {
                Frame::new().fill(p.side).corner_radius(16).inner_margin(Margin::same(18)).show(ui, |ui| {
                    ui.set_width(lw - 36.0);
                    ui.vertical(|ui| {
                        label(ui, "Quick actions", 17.0, W::B, p.text);
                        ui.add_space(6.0);
                        opt(ui, "Slow the door", "Hold joins above ten a minute", |ui| a.flag(ui, "throttle", 1, "Slow the door"));
                        opt(ui, "Close the door", "Nobody new gets in and posting pauses", |ui| { toggle(ui, &mut a.lockdown, "Close the door"); });
                        opt(ui, "Hold links", "From anyone here less than a day", |ui| a.flag(ui, "links", 1, "Hold links"));
                        if btn_ex(ui, Kind::Danger, Some(i::BROOM), "Clear the queue", lw - 36.0, 38.0, !a.held.is_empty()).clicked() { let n = a.held.len(); a.held.clear(); a.say(ui.ctx(), format!("Turned away {n} accounts")) }
                        if a.practice.is_some() {
                            ui.add_space(8.0);
                            label(ui, "Drill checklist", 15.0, W::B, p.text);
                            for (n, ok) in [("Close the door", a.lockdown), ("Clear the queue", a.held.is_empty()), ("Tell everyone in #bulletin", a.drafts.values().any(|d| !d.is_empty()))] { ui.horizontal(|ui| { ui.label(if ok { icf(i::CHECK_CIRCLE, 18.0, p.leaf) } else { ic(i::CIRCLE, 18.0, p.faint) }); label(ui, n, 14.5, W::R, if ok { p.sub } else { p.text }) }); }
                        }
                    });
                });
            };
            let queue = |a: &mut App, ui: &mut Ui, w: f32| {
                Frame::new().fill(p.side).corner_radius(16).inner_margin(Margin::same(18)).show(ui, |ui| {
                    ui.set_width(w - 36.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| { label(ui, "Waiting at the door", 17.0, W::B, p.text); label(ui, a.held.len().to_string(), 15.0, W::M, p.faint) });
                        if a.held.is_empty() { empty(ui, i::DOOR, "Nobody is waiting", "New arrivals that look unusual will be held here.") }
                        let mut act = None;
                        for (k, (n, days, why)) in a.held.iter().enumerate() {
                            let (r, _) = ui.allocate_exact_size(vec2(w - 36.0, 56.0), Sense::hover());
                            art::paint_avatar(ui.painter(), r.left_center() + vec2(18.0, 0.0), 15.0, 170 + n.len() as u32 * 7 + *days, 0, false);
                            text_l(ui.painter(), r.left_center() + vec2(46.0, -9.0), n, font(15.0, W::S), p.text, w - 260.0);
                            text_l(ui.painter(), r.left_center() + vec2(46.0, 11.0), why, font(13.0, W::R), if *days == 0 { p.rose } else { p.sub }, w - 250.0);
                            at(ui, UiBuilder::new().id_salt(("h", k)).max_rect(Rect::from_min_max(pos2(r.right() - 190.0, r.top()), r.max)).layout(Layout::right_to_left(Align::Center)), |ui| { if btn_s(ui, Kind::Danger, None, "Turn away").clicked() { act = Some((k, false)) } if btn_s(ui, Kind::Soft, None, "Let in").clicked() { act = Some((k, true)) } });
                            ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, p.line));
                        }
                        if let Some((k, ok)) = act { let h = a.held.remove(k); if ok { a.d.comms[c].total += 1 } a.say(ui.ctx(), if ok { format!("{} is in", h.0) } else { format!("Turned away {}", h.0) }) }
                    });
                });
            };
            if two { ui.horizontal_top(|ui| { ui.spacing_mut().item_spacing.x = 14.0; controls(self, ui); queue(self, ui, full - lw - 14.0) }); } else { controls(self, ui); queue(self, ui, full) }
        }));
    }
}
