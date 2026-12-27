//! Dialogs, popovers, the profile card, toasts and the welcome screen.
use crate::app::*;
use crate::art;
use crate::data::*;
use crate::icons as i;
use crate::kit::*;
use crate::media::Med;
use crate::theme::*;
use eframe::egui::{self, *};

const JUKE: Sort = Sort::App(AppKind::Jukebox);
const BOARD: Sort = Sort::App(AppKind::Boards);
const PLANS: Sort = Sort::App(AppKind::Muster);
const PAGES: Sort = Sort::App(AppKind::Pages);
const STARTERS: [(&str, &str, &str, u32, u8, &[(&str, &[(&str, Sort)])]); 5] = [
    ("Hangout", "Chat, a jukebox, two voice rooms and a tea room", i::CAMPFIRE, 0xD97757, 0, &[("The porch", &[("general", Sort::Text), ("pictures", Sort::Text), ("links", Sort::Text)]), ("Together", &[("jukebox", JUKE), ("plans", PLANS)]), ("Voice", &[("Sofa", Sort::Voice), ("Kitchen", Sort::Voice), ("Tea room", Sort::Tea)])]),
    ("Game group", "Clips, runs to sign up for, and music while you play", i::GAME_CONTROLLER, 0x2F7F86, 7, &[("Camp", &[("general", Sort::Text), ("clips", Sort::Text), ("strategy", Sort::Text)]), ("Plans", &[("runs", PLANS), ("jukebox", JUKE)]), ("Voice", &[("Main room", Sort::Voice), ("Side room", Sort::Voice), ("Tea room", Sort::Tea)])]),
    ("Club or class", "News, questions, shared notes and a board", i::GRADUATION_CAP, 0x5F4BA3, 5, &[("Start here", &[("bulletin", Sort::News), ("introductions", Sort::Text)]), ("Together", &[("questions", Sort::Text), ("notes", PAGES), ("tasks", BOARD), ("jukebox", JUKE)]), ("Voice", &[("Study hall", Sort::Voice), ("Tea room", Sort::Tea)])]),
    ("Music room", "The jukebox first, and people around it", i::MUSIC_NOTE, 0x7A5BB5, 9, &[("Listen", &[("jukebox", JUKE), ("finds", Sort::Text)]), ("Talk", &[("general", Sort::Text)]), ("Voice", &[("Listening room", Sort::Voice), ("Tea room", Sort::Tea)])]),
    ("From scratch", "One channel. The rest is up to you", i::HOUSE, 0x8A4A6B, 2, &[("Start", &[("general", Sort::Text)])]),
];

/// The box near the top of the window that Ctrl K and Ctrl F open. Returns true when it should close.
pub fn quick(ctx: &Context, id: &str, w: f32, add: impl FnOnce(&mut Ui)) -> bool {
    let p = pal();
    let top = ctx.content_rect().height() * 0.13;
    Modal::new(Id::unique(id)).area(Area::new(Id::unique((id, "a"))).kind(UiKind::Modal).order(Order::Foreground).anchor(Align2::CENTER_TOP, vec2(0.0, top))).backdrop_color(Color32::from_black_alpha(130)).frame(Frame::new().fill(p.main).stroke(Stroke::new(1.0, p.line)).corner_radius(16).inner_margin(Margin::same(12))).show(ctx, |ui| { ui.set_width(w); add(ui) }).should_close()
}

impl App {
    pub fn overlays(&mut self, ctx: &Context) {
        self.profile_pop(ctx);
        self.undo_bar(ctx);
        self.ringing(ctx);
        let p = pal();
        if let Some((s, at)) = self.toast.clone() {
            let age = (ctx.input(|i| i.time) - at) as f32;
            if age > 2.8 { self.toast = None } else {
                ctx.request_repaint();
                let a = (age * 7.0).min(1.0) * ((2.8 - age) * 4.0).min(1.0);
                let q = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("toast")));
                let g = q.layout_no_wrap(s, font(14.5, W::S), p.main);
                let c = pos2(ctx.content_rect().center().x, ctx.content_rect().top() + 78.0 - (1.0 - a) * 12.0);
                let r = Rect::from_center_size(c, g.size() + vec2(34.0, 20.0));
                q.rect_filled(r, 12.0, alpha(p.text, a));
                q.galley_with_override_text_color(r.center() - g.size() * 0.5, g, alpha(p.main, a));
            }
        }
    }

    /// Somebody is calling.
    fn ringing(&mut self, ctx: &Context) {
        let Some(crate::live::Line::In(k, ..)) = self.live.as_ref().map(|l| l.line) else { return };
        if ctx.viewport_id() != ViewportId::ROOT { return }
        let p = pal();
        let Some(u) = (0..self.d.users.len()).find(|u| self.key_of(*u) == Some(k)) else { return };
        let us = self.user(u).clone();
        let now = art::now(ctx);
        art::animate(ctx);
        let mut act = 0;
        Area::new(Id::unique("ringing")).order(Order::Tooltip).anchor(Align2::CENTER_TOP, vec2(0.0, 64.0)).show(ctx, |ui| {
            Frame::new().fill(p.raised).stroke(Stroke::new(1.5, p.leaf)).corner_radius(18).shadow(Shadow { offset: [0, 12], blur: 44, spread: 0, color: Color32::from_black_alpha(150) }).inner_margin(Margin::symmetric(18, 14)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
                    for n in 0..2 { let k = (now * 0.8 + n as f32 * 0.5).fract(); ui.painter().circle_stroke(r.center(), 24.0 + 10.0 * k, Stroke::new(2.5, alpha(p.leaf, 1.0 - k))); }
                    avatar(ui.painter(), r.center(), 23.0, &us, None);
                    ui.add_space(6.0);
                    ui.vertical(|ui| { ui.add_space(8.0); ui.spacing_mut().item_spacing.y = 2.0; label(ui, &us.name, 17.0, W::B, p.text); label(ui, if self.call.is_some() { "is calling. Answering leaves your call" } else { "is calling you" }, 13.5, W::R, p.sub) });
                    ui.add_space(16.0);
                    for (k, icon, name, col) in [(2, i::PHONE_DISCONNECT, "Decline", p.rose), (1, i::PHONE, "Answer", p.leaf)] {
                        let (r, b) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::click());
                        let b = named(b, Role::Button, name).on_hover_cursor(CursorIcon::PointingHand);
                        ui.painter().rect_filled(r, 15.0, if b.hovered() { mix(col, Color32::WHITE, 0.18) } else { col });
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, ico_fill(23.0), ink_on(col));
                        if b.on_hover_text(name).clicked() { act = k }
                    }
                });
            });
        });
        match act { 1 => self.answer(ctx), 2 => self.decline(), _ => {} }
    }

    /// A few seconds to take back a removed message.
    fn undo_bar(&mut self, ctx: &Context) {
        let Some(at) = self.trash.as_ref().map(|t| t.3) else { return };
        if ctx.viewport_id() != ViewportId::ROOT { return }
        let left = 1.0 - ((ctx.input(|i| i.time) - at) / 6.0) as f32;
        if left <= 0.0 { self.trash = None; return }
        ctx.request_repaint();
        let p = pal();
        let r = Area::new(Id::unique("undo")).order(Order::Tooltip).anchor(Align2::CENTER_TOP, vec2(0.0, 58.0)).show(ctx, |ui| {
            Frame::new().fill(p.text).corner_radius(12).inner_margin(Margin { left: 16, right: 6, top: 6, bottom: 6 }).show(ui, |ui| ui.horizontal(|ui| {
                label(ui, "Message deleted", 14.5, W::S, p.main);
                btn_s(ui, Kind::Primary, None, "Undo").clicked()
            }).inner)
        }).inner;
        let b = r.response.rect;
        ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("undo"))).rect_filled(Rect::from_min_size(b.left_bottom() + vec2(12.0, -4.0), vec2((b.width() - 24.0) * left, 2.0)), 1.0, p.accent);
        if r.inner { self.undo_remove() }
    }

    fn profile_pop(&mut self, ctx: &Context) {
        let Some((u, at, vp)) = self.profile else { return };
        if vp != ctx.viewport_id() { return }
        let p = pal();
        let scr = ctx.content_rect().shrink(10.0);
        let pos = pos2(at.x.clamp(scr.left(), (scr.right() - 312.0).max(scr.left())), at.y.clamp(scr.top(), (scr.bottom() - 430.0).max(scr.top())));
        let r = Area::new(Id::unique(("profile", u))).order(Order::Foreground).fixed_pos(pos).constrain(true).show(ctx, |ui| {
            Frame::new().fill(p.side).stroke(Stroke::new(1.0, p.line)).corner_radius(16).shadow(Shadow { offset: [0, 12], blur: 40, spread: 0, color: Color32::from_black_alpha(130) }).show(ui, |ui| { ui.set_width(312.0); self.profile_card(ui, u, false) });
        });
        let id = Id::unique("profile_age");
        let age: u32 = ctx.data(|d| d.get_temp::<(usize, u32)>(id)).filter(|x| x.0 == u).map(|x| x.1).unwrap_or(0);
        ctx.data_mut(|d| d.insert_temp(id, (u, age + 1)));
        if (age > 2 && r.response.clicked_elsewhere() && !Popup::is_any_open(ctx)) || self.profile.is_none() { self.profile = None; ctx.data_mut(|d| d.insert_temp(id, (usize::MAX, 0u32))); }
    }

    pub fn profile_card(&mut self, ui: &mut Ui, u: usize, wide: bool) {
        let p = pal();
        let us = self.user(u).clone();
        let w = ui.available_width();
        let top = if wide { CornerRadius::ZERO } else { CornerRadius { nw: 16, ne: 16, sw: 0, se: 0 } };
        let (r, _) = ui.allocate_exact_size(vec2(w, 158.0), Sense::hover());
        let b = Rect::from_min_size(r.min, vec2(w, 112.0));
        art::paint_scene(ui.painter(), b, us.look.banner, top);
        let c = pos2(b.left() + 58.0, b.bottom());
        ui.painter().circle_filled(c, 44.0, p.side);
        avatar(ui.painter(), c, 38.0, &us, Some(p.side));
        if u != ME {
            at(ui, UiBuilder::new().id_salt("pc").max_rect(Rect::from_min_max(pos2(r.left() + 110.0, b.bottom() + 8.0), r.right_bottom() - vec2(10.0, 0.0))).layout(Layout::right_to_left(Align::Min)), |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if icon_btn_ex(ui, i::PHONE, 34.0, "Call", false, None).clicked() { self.dm_with(u); let v = self.view(); self.join(ui.ctx(), v) }
            });
        }
        Frame::new().inner_margin(Margin { left: 18, right: 18, top: 2, bottom: 18 }).show(ui, |ui| {
            ui.set_width(w - 36.0);
            ui.spacing_mut().item_spacing.y = 5.0;
            let (r, _) = ui.allocate_exact_size(vec2(w - 36.0, 28.0), Sense::hover());
            fancy(ui.painter(), r.left_center(), &us.name, 21.0, &us.look, p.text, w - 80.0);
            label(ui, if us.pronouns.is_empty() { format!("@{}", us.handle) } else { format!("@{}, {}", us.handle, us.pronouns) }, 14.0, W::R, p.sub);
            if !us.activity.is_empty() && self.prefs.activity { ui.horizontal(|ui| { ui.label(icf(if us.activity.starts_with("Play") { i::GAME_CONTROLLER } else if us.activity.starts_with("Listen") { i::MUSIC_NOTE } else { i::LIGHTNING }, 17.0, p.leaf)); ui.add(Label::new(t(&us.activity, 14.0, W::M, p.text)).truncate()) }); }
            if !us.bio.is_empty() { ui.add_space(3.0); ui.add(Label::new(t(&us.bio, 14.5, W::R, p.text)).wrap()); }
            let roles: Vec<(String, Color32)> = Self::comm_of(self.view()).map(|c| self.d.comms[c].roles.iter().filter(|r| r.id != 0 && r.members.contains(&u)).map(|r| (r.name.clone(), r.color)).collect()).unwrap_or_default();
            if !roles.is_empty() { ui.add_space(3.0); ui.horizontal_wrapped(|ui| for (n, c) in roles { pill(ui, &n, if p.dark { mix(c, Color32::WHITE, 0.2) } else { mix(c, Color32::BLACK, 0.55) }, alpha(c, 0.2)); }); }
            if u != ME && us.pronouns != "bot" {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let bw = (w - 36.0 - 8.0) * 0.5;
                    if self.d.friends.contains(&u) {
                        let b = btn_ex(ui, Kind::Soft, Some(i::CHECK), "Friends", bw, 34.0, true);
                        Popup::menu(&b).width(190.0).show(|ui| {
                            if menu_item(ui, i::USER_MINUS, "Remove friend", "", true).clicked() { self.d.friends.retain(|x| *x != u); self.say(ui.ctx(), format!("Removed {}", us.name)) }
                            if menu_item(ui, i::PROHIBIT, "Block", "", true).clicked() { self.d.friends.retain(|x| *x != u); self.d.blocked.push(u); self.say(ui.ctx(), format!("Blocked {}", us.name)) }
                        });
                    } else if self.d.incoming.contains(&u) {
                        if btn_ex(ui, Kind::Primary, Some(i::CHECK), "Accept", bw, 34.0, true).clicked() { self.d.incoming.retain(|x| *x != u); self.d.friends.push(u); self.say(ui.ctx(), format!("You and {} are friends", us.name)) }
                    } else if self.d.outgoing.contains(&u) {
                        if btn_ex(ui, Kind::Soft, Some(i::CLOCK), "Request sent", bw, 34.0, true).on_hover_text("Click to take it back").clicked() { self.d.outgoing.retain(|x| *x != u) }
                    } else if btn_ex(ui, Kind::Primary, Some(i::USER_PLUS), "Add friend", bw, 34.0, true).clicked() { self.d.outgoing.push(u); self.say(ui.ctx(), "Request sent") }
                    if btn_ex(ui, Kind::Soft, Some(i::CHAT_CIRCLE), "Message", bw, 34.0, true).clicked() { self.dm_with(u) }
                });
            }
            if u != ME {
                let shared: Vec<usize> = (0..self.d.comms.len()).filter(|c| self.d.comms[*c].members.contains(&u)).collect();
                if !shared.is_empty() {
                    ui.add_space(5.0);
                    label(ui, "You're both in", 13.0, W::S, p.sub);
                    ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 6.0; for c in shared { let cm = &self.d.comms[c]; let (r, resp) = ui.allocate_exact_size(vec2(30.0, 34.0), Sense::click()); comm_icon(ui.painter(), r, cm, 16.0, 0.0); let n = cm.name.clone(); if resp.on_hover_text(n).on_hover_cursor(CursorIcon::PointingHand).clicked() { self.profile = None; self.go_comm(c) } } });
                }
                if !wide && us.pronouns != "bot" {
                    ui.add_space(8.0);
                    let r = field(ui, "quick", self.s("quick"), &format!("Say something to {}", us.name.split(' ').next().unwrap()), None, w - 36.0);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.s("quick").trim().is_empty() { let s = std::mem::take(self.s("quick")); self.dm_with(u); let v = self.view(); self.post(v, s, vec![], None) }
                }
            } else if !wide && self.page == Page::App { ui.add_space(6.0); if btn_ex(ui, Kind::Soft, Some(i::PALETTE), "Edit profile", w - 36.0, 36.0, true).clicked() { self.profile = None; *self.i("set") = 1; self.page = Page::Settings } }
        });
    }

    pub fn inbox_button(&mut self, ui: &mut Ui) {
        let p = pal();
        let n = self.d.notices.iter().filter(|n| !n.read).count() as u32;
        let b = icon_btn(ui, i::BELL, "Inbox");
        if n > 0 { count_badge(ui.painter(), b.rect.right_top() + vec2(-7.0, 8.0), n, p.rail) }
        Popup::menu(&b).width(390.0).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(390.0);
            ui.horizontal(|ui| { ui.add_space(8.0); label(ui, "Inbox", 19.0, W::D, p.text); ui.with_layout(Layout::right_to_left(Align::Center), |ui| if n > 0 && btn_s(ui, Kind::Ghost, None, "Mark all as read").clicked() { for n in &mut self.d.notices { n.read = true } }) });
            ui.add_space(4.0);
            let mut go = None;
            if self.d.notices.is_empty() { empty_ask(ui, 12.0, i::BELL, "All caught up", "Nothing waits for you here. New messages show up on the left.", None); ui.add_space(26.0) }
            for k in 0..self.d.notices.len() {
                let x = &self.d.notices[k];
                let (r, resp) = row(ui, 60.0, false, &x.title);
                art::paint_avatar(ui.painter(), r.left_center() + vec2(28.0, 0.0), 17.0, self.user(x.who).seed, 0, false);
                let c = r.left_center() + vec2(41.0, 12.0);
                ui.painter().circle_filled(c, 10.0, if resp.hovered() { p.hover } else { p.raised });
                ui.painter().text(c, Align2::CENTER_CENTER, x.icon, ico_fill(13.0), p.accent_text());
                text_l(ui.painter(), r.left_center() + vec2(62.0, -10.0), &x.title, font(14.0, if x.read { W::M } else { W::B }), if x.read { p.sub } else { p.text }, r.width() - 84.0);
                text_l(ui.painter(), r.left_center() + vec2(62.0, 11.0), &format!("{}, {}", x.at, x.body), font(13.0, W::R), p.sub, r.width() - 84.0);
                if !x.read { ui.painter().circle_filled(r.right_center() - vec2(10.0, 0.0), 4.0, p.accent); }
                if resp.clicked() { go = Some(k) }
            }
            if let Some(k) = go { self.d.notices[k].read = true; if let Some((c, ch)) = self.d.notices[k].go { self.go(View::Chan(c, ch)) } else { let w = self.d.notices[k].who; self.dm_with(w) } ui.close() }
        });
    }

    pub fn act(&mut self, ctx: &Context, a: Act) {
        match a {
            Act::DeleteMsg(v, id) => self.remove_msg(ctx, v, id),
            Act::ClearChat(k) => self.clear_chat(ctx, k, false),
            Act::Kick(c, u) | Act::Ban(c, u) if self.space_of(c).is_some() => { let n = self.user(u).name.clone(); let ban = matches!(a, Act::Ban(..)); self.expel(ctx, c, u, ban); self.say(ctx, format!("{n} was {}", if ban { "banned" } else { "removed" })) }
            Act::Own(c, u) if self.space_of(c).is_some() => { let n = self.user(u).name.clone(); self.hand_to(ctx, c, u); self.say(ctx, format!("{n} is the owner now")) }
            Act::Kick(c, u) | Act::Ban(c, u) => {
                let cm = &mut self.d.comms[c];
                cm.members.retain(|x| *x != u);
                for r in &mut cm.roles { r.members.retain(|x| *x != u) }
                for ch in cm.groups.iter_mut().flat_map(|g| &mut g.chans) { ch.voice.retain(|x| *x != u) }
                let n = self.user(u).name.clone();
                let ban = matches!(a, Act::Ban(..));
                if ban { self.d.comms[c].banned.push((u, "Banned by a keeper".into())) }
                self.d.comms[c].note(if ban { i::GAVEL } else { i::BOOT }, format!("{} **{n}**", if ban { "banned" } else { "removed" }));
                self.say(ctx, format!("{n} was {}", if ban { "banned" } else { "removed" }));
            }
            Act::DeleteRole(c, k) => { let r = self.d.comms[c].roles.remove(k); self.d.comms[c].note(i::CROWN, format!("deleted the role **{}**", r.name)); *self.i("role") = 0 }
            Act::Own(c, u) => {
                let n = self.user(u).name.clone();
                let cm = &mut self.d.comms[c];
                cm.owner = u;
                if let Some(r) = cm.roles.first_mut().filter(|r| r.id != 0 && !r.members.contains(&u)) { r.members.push(u) }
                cm.note(i::CROWN, format!("handed ownership to **{n}**"));
                self.say(ctx, format!("{n} is the owner now"));
            }
            Act::DeleteChan(c, id) => { self.drop_rooms(c, &[id]); self.say(ctx, "Channel deleted") }
            Act::RemoveApp(c, a) => {
                let ids: Vec<usize> = self.d.comms[c].rooms_of(a).map(|x| x.id).collect();
                self.drop_rooms(c, &ids);
                self.say(ctx, format!("Removed {}", a.info().shelf.name));
            }
            Act::DeleteCard(s, id) => if let Some(c) = self.comm_at(s) { self.d.comms[c].stuff.cards.retain(|x| x.id != id); self.say(ctx, "Card deleted") },
            Act::DeleteDoc(s, id) => if let Some(c) = self.comm_at(s) { self.d.comms[c].stuff.docs.retain(|x| x.id != id); self.say(ctx, "Page deleted") },
            Act::SignOut => { self.leave_call(); self.page = Page::Welcome }
        }
    }

    pub fn modals(&mut self, ctx: &Context) {
        let p = pal();
        let m = self.modal.clone();
        if m != Modal_::Crop { self.crop = None }
        // What was typed for one event has no place in the dialog of another.
        if self.ev.as_ref().is_some_and(|e| e.0 != m) { self.ev = None }
        let close = match &m {
            Modal_::None => return,
            Modal_::Crop => self.crop_modal(ctx),
            Modal_::Switcher => self.switcher(ctx),
            Modal_::Find => self.find_modal(ctx),
            Modal_::Create => self.create(ctx),
            Modal_::Confirm(_, _, Act::ClearChat(k)) => {
                let k = *k;
                let name = self.dm_title(k);
                modal(ctx, "clear_chat", 440.0, &format!("Clear your chat with {name}?"), "Every message and file in it goes from this computer, and does not come back when you are both online. Messages that have not reached them yet are still delivered.", |ui| {
                    ui.add_space(6.0);
                    let mut both = *self.i("clear_both") == 1;
                    if self.real() { ui.horizontal(|ui| { toggle(ui, &mut both, "Take back what I wrote"); ui.vertical(|ui| { label(ui, "Take back what I wrote, too", 14.5, W::S, p.text); label(ui, &format!("Your messages also go from {name}'s computer. Theirs stay there."), 13.0, W::R, p.sub) }) }); }
                    *self.i("clear_both") = both as usize;
                    ui.add_space(12.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let go = btn(ui, Kind::Danger, None, "Clear").clicked();
                        if go { self.clear_chat(ctx, k, both) }
                        go | btn(ui, Kind::Ghost, None, "Cancel").clicked()
                    }).inner
                })
            }
            Modal_::Confirm(title, body, a) => {
                let (danger, word) = match a { Act::SignOut => (false, "Sign out"), Act::Ban(..) => (true, "Ban"), Act::Kick(..) | Act::RemoveApp(..) => (true, "Remove"), Act::Own(..) => (true, "Hand it over"), _ => (true, "Delete") };
                modal(ctx, "confirm", 400.0, title, body, |ui| {
                    ui.add_space(8.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let go = btn(ui, if danger { Kind::Danger } else { Kind::Primary }, None, word).clicked() || ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.key_pressed(Key::Enter));
                        if go { self.act(ctx, *a) }
                        go | btn(ui, Kind::Ghost, None, "Cancel").clicked()
                    }).inner
                })
            }
            Modal_::Invited(s) => {
                let Some((s, name, from)) = self.asked().into_iter().find(|x| x.0 == *s) else { self.modal = Modal_::None; return };
                modal(ctx, "invited", 400.0, &format!("Join {name}?"), &format!("{from} invited you. Everyone in a server keeps a copy of what is said there, and your computers connect to each other."), |ui| {
                    ui.add_space(8.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let yes = btn(ui, Kind::Primary, None, "Join").clicked();
                        let no = btn(ui, Kind::Ghost, None, "No thanks").clicked();
                        if yes || no { self.answer_invite(ctx, s, yes) }
                        yes || no || btn(ui, Kind::Ghost, None, "Later").clicked()
                    }).inner
                })
            }
            Modal_::Invite(c) if self.space_of(*c).is_some() => {
                let (c, s) = (*c, self.space_of(*c).unwrap());
                let name = self.d.comms[c].name.clone();
                modal(ctx, "invite", 460.0, "Invite friends", &format!("They get a card asking whether to join {name}."), |ui| {
                    if !self.can(c, "Invite people") { label(ui, "Your role can't invite people here.", 14.5, W::R, p.sub); return false }
                    let list = self.d.friends.clone();
                    if list.is_empty() { empty(ui, i::USERS, "No friends yet", "Add someone with a friend code first, then invite them here."); return false }
                    ScrollArea::vertical().max_height(330.0).show(ui, |ui| for u in list {
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
                        avatar(ui.painter(), r.left_center() + vec2(20.0, 0.0), 16.0, self.user(u), Some(p.main));
                        text_l(ui.painter(), r.left_center() + vec2(48.0, 0.0), &self.user(u).name, font(15.0, W::M), p.text, 250.0);
                        let Some(k) = self.key_of(u) else { continue };
                        let (let_in, here) = self.rules(c, |s| (s.members.contains_key(&k), s.here().contains(&k))).unwrap_or_default();
                        let on = self.user(u).status != Status::Offline;
                        at(ui, UiBuilder::new().id_salt(u).max_rect(Rect::from_min_max(pos2(r.right() - 116.0, r.top() + 9.0), r.max)), |ui| if here { label(ui, "In here", 13.5, W::M, p.sub); } else if btn_ex(ui, if let_in { Kind::Ghost } else { Kind::Soft }, None, if let_in { "Ask again" } else { "Invite" }, 100.0, 30.0, true).clicked() {
                            let l = self.live.as_ref().unwrap();
                            let r = l.core.invite(&s, &k);
                            self.say(ui.ctx(), match r { Ok(_) if on => "Invitation sent".into(), Ok(_) => "They get it when you are both online".into(), Err(e) => e });
                        });
                    });
                    false
                })
            }
            Modal_::Invite(c) => {
                let name = self.d.comms[*c].name.clone();
                modal(ctx, "invite", 460.0, "Invite people", &format!("Anyone with the link can join {name}."), |ui| {
                    let hide = self.prefs.streamer && self.prefs.stream_hide[1];
                    let mut link = if hide { "Hidden while streaming".to_owned() } else { format!("porchlight.example/{}", name.to_lowercase().replace(' ', "-")) };
                    let real = link.clone();
                    ui.horizontal(|ui| { field(ui, "inv", &mut link, "", Some(i::LINK), 340.0); if btn_ex(ui, Kind::Primary, None, "Copy", 104.0, 36.0, true).clicked() { ui.ctx().copy_text(real); self.say(ui.ctx(), "Link copied") } });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| { label(ui, "Works for", 14.0, W::M, p.sub); let mut k = self.n.get("exp").copied().unwrap_or(2); seg(ui, "exp", &mut k, &["1 hour", "1 day", "7 days", "Always"]); self.n.insert("exp", k); });
                    ui.add_space(10.0);
                    label(ui, "Or send it to a friend", 14.0, W::S, p.sub);
                    ScrollArea::vertical().max_height(236.0).show(ui, |ui| for u in self.d.friends.clone() {
                        if self.d.comms[*c].members.contains(&u) && self.d.comms[*c].total > 1000 { continue }
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
                        art::paint_avatar(ui.painter(), r.left_center() + vec2(18.0, 0.0), 15.0, self.user(u).seed, 0, false);
                        text_l(ui.painter(), r.left_center() + vec2(44.0, 0.0), &self.user(u).name, font(15.0, W::M), p.text, 240.0);
                        let key = Id::unique(("sent", c, u));
                        let sent = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
                        at(ui, UiBuilder::new().id_salt(u).max_rect(Rect::from_min_max(pos2(r.right() - 90.0, r.top() + 8.0), r.max)), |ui| if btn_ex(ui, if sent { Kind::Ghost } else { Kind::Soft }, None, if sent { "Sent" } else { "Send" }, 76.0, 29.0, !sent).clicked() { ui.data_mut(|d| d.insert_temp(key, true)); let k = self.d.dms.iter().position(|d| d.with == [u]).unwrap_or_else(|| { self.d.dms.push(Dm { with: vec![u], title: None, msgs: vec![], unread: 0 }); self.d.dms.len() - 1 }); self.post(View::Dm(k), String::new(), vec![Att::Invite(*c)], None) });
                    });
                    if self.d.friends.iter().all(|u| self.d.comms[*c].members.contains(u)) { label(ui, "All your friends are already here.", 14.0, W::R, p.sub); }
                    false
                })
            }
            Modal_::NewChannel(c) => {
                let groups: Vec<String> = self.d.comms[*c].groups.iter().map(|g| g.name.clone()).collect();
                modal(ctx, "newch", 480.0, "Add a channel", "", |ui| {
                    let mut k = *self.i("newch");
                    // An app that can't be added now is still shown if it is there already, so nobody looks for it.
                    let base = [(i::HASH, "Text", "Messages, pictures and files", ChanKind::Text), (i::SPEAKER_HIGH, "Voice", "Talk, video and screen sharing", ChanKind::Voice), (i::COFFEE, "Tea room", "A voice room for being away", ChanKind::Voice)];
                    let kinds: Vec<(&str, &str, &str, ChanKind)> = base.into_iter().chain(crate::apps::APPS.iter().filter(|a| a.works || !self.real()).map(|a| (a.shelf.icon, a.shelf.name, a.short, ChanKind::App(a.kind)))).collect();
                    let there = |a: &App, k: usize| if let ChanKind::App(x) = kinds[k].3 && a.real() && x.info().single && a.d.comms[*c].rooms_of(x).next().is_some() { Some(x) } else { None };
                    if k >= kinds.len() || there(self, k).is_some() { k = 0 }
                    for l in kinds.chunks(2).enumerate() { ui.horizontal(|ui| for (j, (icon, n, d, _)) in l.1.iter().enumerate() {
                        let id = l.0 * 2 + j;
                        let (r, resp) = ui.allocate_exact_size(vec2(236.0, 56.0), Sense::click());
                        let resp = named(resp, Role::RadioButton, n).on_hover_cursor(CursorIcon::PointingHand);
                        ui.painter().rect_filled(r, 11.0, if k == id || resp.hovered() { p.active } else { p.raised });
                        if k == id { ui.painter().rect_stroke(r, 11.0, Stroke::new(2.0, p.accent), StrokeKind::Inside); }
                        ui.painter().text(r.left_center() + vec2(25.0, 0.0), Align2::CENTER_CENTER, *icon, ico_fill(22.0), p.accent_text());
                        text_l(ui.painter(), r.left_center() + vec2(48.0, -9.0), n, font(14.5, W::S), p.text, 180.0);
                        text_l(ui.painter(), r.left_center() + vec2(48.0, 10.0), d, font(12.5, W::R), p.sub, 180.0);
                        if resp.clicked() { if let Some(x) = there(self, id) { self.say(ui.ctx(), format!("This server has a {} already", x.info().shelf.name.to_lowercase())) } else { k = id } }
                    }); }
                    *self.i("newch") = k;
                    ui.add_space(6.0);
                    label(ui, "Name", 13.5, W::S, p.sub);
                    first(ui, "ncn", self.s("ncn").is_empty());
                    field(ui, "ncn", self.s("ncn"), match k { 1 => "Sofa", 2 => "Tea room", _ => "new-ideas" }, Some(kinds[k].0), 480.0);
                    let mut g = (*self.i("newch_group")).min(groups.len().saturating_sub(1));
                    ui.horizontal(|ui| { label(ui, "In", 14.0, W::M, p.sub); ComboBox::from_id_salt("grp").selected_text(groups.get(g).cloned().unwrap_or_default()).show_ui(ui, |ui| for (n, x) in groups.iter().enumerate() { ui.selectable_value(&mut g, n, x); }) });
                    *self.i("newch_group") = g;
                    label(ui, "Who can see it", 13.5, W::S, p.sub);
                    let mut who = std::mem::take(&mut self.new_access);
                    role_chips(ui, &self.d.comms[*c], &mut who);
                    self.new_access = who;
                    let ok = !self.s("ncn").trim().is_empty();
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| if btn_ex(ui, Kind::Primary, None, "Add channel", 0.0, 38.0, ok).clicked() || ok && ui.input(|i| i.key_pressed(Key::Enter)) {
                        let mut n = std::mem::take(self.s("ncn")).trim().to_owned();
                        if k != 1 && k != 2 { n = n.to_lowercase().replace(' ', "-") }
                        self.d.next += 1;
                        let id = self.d.next;
                        let access = std::mem::take(&mut self.new_access);
                        self.d.comms[*c].note(i::HASH, format!("added **{n}**"));
                        if self.d.comms[*c].groups.is_empty() { self.d.comms[*c].groups.push(Group { id: 0, name: "Channels".into(), open: true, chans: vec![] }) }
                        self.d.comms[*c].groups[g].chans.push(Channel { id, name: n, icon: kinds[k].0, kind: kinds[k].3, topic: String::new(), unread: 0, mentions: 0, access, writers: vec![], away: k == 2, muted: false, msgs: vec![], voice: vec![] });
                        self.go(View::Chan(*c, id));
                        true
                    } else { false }).inner
                })
            }
            Modal_::Media(a) => {
                let scr = ctx.content_rect();
                let room = vec2((scr.width() - 100.0).min(1500.0), scr.height() - 130.0);
                let asp = match &a.what { Med::Pic(x) => x.img.width() as f32 / x.img.height() as f32, Med::Loop(_) => 1.6, _ => 16.0 / 9.0 };
                let w = room.x.min(room.y * asp).max(120.0);
                let vid = Id::unique("view_zoom");
                let copy = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)));
                let r = Modal::new(Id::unique("media")).backdrop_color(Color32::from_black_alpha(215)).frame(Frame::NONE).show(ctx, |ui| {
                    let (r, resp) = ui.allocate_exact_size(vec2(w, w / asp), Sense::click_and_drag());
                    // Scroll to zoom, drag to look around, double-click to reset.
                    let (mut zoom, mut pan): (f32, Vec2) = ui.data(|d| d.get_temp(vid)).unwrap_or((1.0, Vec2::ZERO));
                    match &a.what {
                        Med::Pic(x) => {
                            if resp.hovered() { zoom = (zoom * (ui.input(|i| i.smooth_scroll_delta().y) * 0.004).exp()).clamp(1.0, 8.0) }
                            if resp.double_clicked() { zoom = if zoom > 1.0 { 1.0 } else { 2.5 } }
                            if resp.dragged() { pan -= resp.drag_delta() / r.size() / zoom }
                            let lim = 0.5 - 0.5 / zoom;
                            pan = pan.clamp(Vec2::splat(-lim), Vec2::splat(lim));
                            let x = self.large(ui.ctx(), x);
                            art::paint_pic(ui.painter(), r, &x, 10, zoom, pan);
                            if zoom > 1.0 && resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::Grab) }
                        }
                        Med::Loop(k) => art::paint_loop(ui.painter(), r, *k),
                        Med::Scene(s) => art::paint_scene(ui.painter(), r, *s, 10),
                        Med::Video(s, len) => { let t = ui.data(|d| d.get_temp::<(bool, f32)>(Id::unique("vid"))).map_or(0.0, |x| x.1 * *len as f32); art::paint_moving(ui.painter(), r, *s, 10, t) }
                    }
                    ui.data_mut(|d| d.insert_temp(vid, (zoom, pan)));
                    let mut close = false;
                    if let Med::Video(_, len) = a.what {
                        let mut st: (bool, f32) = ui.data(|d| d.get_temp(Id::unique("vid"))).unwrap_or((true, 0.0));
                        let Med::Video(scene, _) = a.what else { unreachable!() };
                        self.clip_sound(ui, crate::views::chat::VIEWER | scene as usize, scene, len, &mut st.0, st.1 * len as f32);
                        if st.0 { st.1 = (st.1 + ui.input(|i| i.stable_dt).min(0.1) / len as f32).fract(); ui.ctx().request_repaint() }
                        let bar = Rect::from_min_max(pos2(r.left() + 14.0, r.bottom() - 58.0), r.max - vec2(14.0, 14.0));
                        ui.painter().rect_filled(bar, 12.0, Color32::from_black_alpha(175));
                        let b = named(ui.interact(Rect::from_min_size(bar.min, Vec2::splat(44.0)), Id::unique("vp"), Sense::click()), Role::Button, "Play or pause").on_hover_cursor(CursorIcon::PointingHand);
                        ui.painter().text(bar.left_center() + vec2(23.0, 0.0), Align2::CENTER_CENTER, if st.0 { i::PAUSE } else { i::PLAY }, ico_fill(20.0), Color32::WHITE);
                        if b.clicked() { st.0 = !st.0 }
                        let tr = Rect::from_min_max(pos2(bar.left() + 50.0, bar.center().y - 3.0), pos2(bar.right() - 180.0, bar.center().y + 3.0));
                        volume(ui, Rect::from_min_max(pos2(bar.right() - 112.0, bar.top()), pos2(bar.right() - 12.0, bar.bottom())), Id::unique("viewer_vol"), &mut self.prefs.media, &mut self.prefs.media_off, Color32::WHITE);
                        let s = ui.interact(tr.expand2(vec2(0.0, 10.0)), Id::unique("vs"), Sense::click_and_drag());
                        if let Some(q) = s.interact_pointer_pos() { self.audio.pause(); st.1 = ((q.x - tr.left()) / tr.width()).clamp(0.0, 0.999) }
                        ui.painter().rect_filled(tr, 3.0, Color32::from_white_alpha(60));
                        ui.painter().rect_filled(tr.with_max_x(tr.left() + tr.width() * st.1), 3.0, p.accent);
                        ui.painter().circle_filled(pos2(tr.left() + tr.width() * st.1, tr.center().y), 7.0, p.accent);
                        ui.painter().text(bar.right_center() - vec2(124.0, 0.0), Align2::RIGHT_CENTER, clock(st.1 * len as f32), font(13.0, W::S), Color32::WHITE);
                        ui.data_mut(|d| d.insert_temp(Id::unique("vid"), st));
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.set_width(w);
                        let still = matches!(a.what, Med::Pic(_) | Med::Scene(_));
                        label(ui, &a.caption, 15.0, W::M, Color32::from_gray(230));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_btn_ex(ui, i::X, 36.0, "Close", false, Some(Color32::WHITE)).clicked() { close = true }
                            if still && icon_btn_ex(ui, i::DOWNLOAD_SIMPLE, 36.0, "Save to Downloads", false, Some(Color32::WHITE)).clicked() { self.save_pic(ui.ctx(), a.what.clone()) }
                            if still && (icon_btn_ex(ui, i::COPY, 36.0, "Copy picture (Ctrl C)", false, Some(Color32::WHITE)).clicked() || copy) { self.copy_pic(ui.ctx(), a.what.clone()) }
                        });
                    });
                    close
                });
                let done = r.inner || r.should_close() || r.backdrop_response.clicked();
                if done { ctx.data_mut(|d| d.remove::<(f32, Vec2)>(vid)) }
                done
            }
            Modal_::ShareEvent(at) => self.share_event(ctx, *at),
            Modal_::EventWhere(v) => self.event_where(ctx, *v),
            Modal_::Access(c, ch) => self.access_modal(ctx, *c, *ch),
            Modal_::MyRoles(c) => self.my_roles(ctx, *c),
            Modal_::HandOver(c) => self.hand_over(ctx, *c),
            Modal_::Install(k) => {
                let Some(a) = crate::apps::on_shelf(*k) else { self.modal = Modal_::None; return };
                if self.real() && !crate::apps::shelf(true).contains(k) { self.modal = Modal_::None; return self.say(ctx, format!("{} isn't available yet", a.name)) }
                modal(ctx, "install", 440.0, &format!("Add {}", a.name), "Pick a community you help run.", |ui| {
                    let mine: Vec<usize> = (0..self.d.comms.len()).filter(|c| self.can(*c, "Manage channels")).collect();
                    let mut sel = *self.i("inst");
                    if !mine.contains(&sel) { let Some(c) = mine.first() else { label(ui, "None of your roles can add apps yet.", 14.5, W::R, p.sub); return false }; sel = *c }
                    for c in mine {
                        let has = self.has_app(c, *k);
                        let cm = &self.d.comms[c];
                        let (r, resp) = row(ui, 50.0, sel == c, &cm.name);
                        let tl = Rect::from_center_size(r.left_center() + vec2(26.0, 0.0), vec2(32.0, 36.0));
                        comm_icon(ui.painter(), tl, cm, 16.0, 0.0);
                        text_l(ui.painter(), r.left_center() + vec2(54.0, 0.0), &cm.name, font(15.0, W::S), p.text, 230.0);
                        if has { ui.painter().text(r.right_center() - vec2(14.0, 0.0), Align2::RIGHT_CENTER, "Already added", font(13.0, W::R), p.faint); }
                        if resp.clicked() { sel = c }
                    }
                    *self.i("inst") = sel;
                    ui.add_space(8.0);
                    label(ui, format!("{} will be able to", a.name), 14.0, W::S, p.sub);
                    for n in a.needs { ui.horizontal(|ui| { ui.label(icf(i::CHECK_CIRCLE, 17.0, p.leaf)); label(ui, *n, 14.5, W::R, p.text) }); }
                    ui.add_space(6.0);
                    let has = self.has_app(sel, *k);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| if btn_ex(ui, Kind::Primary, None, "Add", 90.0, 38.0, !has).clicked() {
                        self.say(ui.ctx(), format!("{} is ready", a.name));
                        if let Some(a) = crate::apps::APPS.get(*k) { let id = self.add_app(sel, a.kind); self.go(View::Chan(sel, id)) } else { self.installed.insert((sel, *k)); }
                        true
                    } else { false }).inner
                })
            }
            Modal_::ShareScreen => self.share_modal(ctx),
            Modal_::NewCard(srv, col) => {
                let (srv, col) = (*srv, *col);
                modal(ctx, "card", 420.0, "New card", "", |ui| {
                    first(ui, "nc", self.s("nc").is_empty());
                    field(ui, "nc", self.s("nc"), "What needs doing?", None, 420.0);
                    let mut tag = *self.i("nctag");
                    ui.add_space(4.0);
                    let names: Vec<&str> = TAGS.iter().map(|t| t.0).collect();
                    seg(ui, "nct", &mut tag, &names);
                    *self.i("nctag") = tag;
                    ui.add_space(8.0);
                    let ok = !self.s("nc").trim().is_empty();
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| { let go = btn_ex(ui, Kind::Primary, None, "Add card", 0.0, 38.0, ok).clicked() || ok && ui.input(|i| i.key_pressed(Key::Enter)); if go { let s = std::mem::take(self.s("nc")); if let Some(c) = self.comm_at(srv) { self.d.next += 1; let id = self.d.next; self.d.comms[c].stuff.cards.push(BoardCard { id, title: s, tag, who: vec![ME], due: String::new(), done: (0, 0), col }); self.say(ui.ctx(), "Card added") } } go }).inner
                })
            }
            Modal_::NewPoll(v) => self.poll_editor(ctx, *v),
            Modal_::NewEvent(..) | Modal_::EditEvent(_) => self.event_editor(ctx),
            Modal_::NewDm => modal(ctx, "newdm", 420.0, "New message", "Pick one person, or several for a group.", |ui| {
                field(ui, "ndm", self.s("ndm"), "Search friends", Some(i::MAGNIFYING_GLASS), 420.0);
                let q = self.s("ndm").to_lowercase();
                let key = Id::unique("dmpick");
                let mut sel: Vec<usize> = ui.data(|d| d.get_temp(key)).unwrap_or_default();
                ScrollArea::vertical().max_height(270.0).min_scrolled_height(270.0).show(ui, |ui| for u in self.d.friends.clone() {
                    if !self.user(u).name.to_lowercase().contains(&q) { continue }
                    let on = sel.contains(&u);
                    let (r, resp) = row(ui, 46.0, on, &self.user(u).name.clone());
                    art::paint_avatar(ui.painter(), r.left_center() + vec2(24.0, 0.0), 15.0, self.user(u).seed, 0, false);
                    text_l(ui.painter(), r.left_center() + vec2(50.0, 0.0), &self.user(u).name, font(15.0, W::M), p.text, 240.0);
                    ui.painter().text(r.right_center() - vec2(20.0, 0.0), Align2::CENTER_CENTER, if on { i::CHECK_CIRCLE } else { i::CIRCLE }, if on { ico_fill(20.0) } else { ico(20.0) }, if on { p.accent_text() } else { p.faint });
                    if resp.clicked() { if on { sel.retain(|x| *x != u) } else { sel.push(u) } }
                });
                ui.add_space(6.0);
                let go = ui.with_layout(Layout::right_to_left(Align::Center), |ui| btn_ex(ui, Kind::Primary, None, if sel.len() > 1 { "Start group" } else { "Open chat" }, 0.0, 38.0, !sel.is_empty()).clicked()).inner;
                if go { let s = std::mem::take(&mut sel); if s.len() == 1 { self.dm_with(s[0]) } else { self.float.dm = self.float.dm.map(|k| k + 1); self.float.kept = self.float.kept.map(|k| k + 1); for v in self.back.iter_mut().chain(&mut self.fwd) { if let View::Dm(k) = &mut v.view { *k += 1 } } self.d.dms.insert(0, Dm { with: s, title: None, msgs: vec![], unread: 0 }); self.tabs = self.tabs.iter().map(|v| if let View::Dm(k) = v { View::Dm(k + 1) } else { *v }).collect(); self.go(View::Dm(0)) } }
                ui.data_mut(|d| d.insert_temp(key, sel));
                go
            }),
            Modal_::Leave(c) => {
                let c = *c;
                let name = self.d.comms[c].name.clone();
                modal(ctx, "leave", 400.0, &format!("Leave {name}?"), "You'll need a new invite to come back.", |ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let go = btn(ui, Kind::Danger, None, "Leave").clicked();
                    if go {
                        self.leave_space(c);
                        self.page = Page::App;
                    }
                    go | btn(ui, Kind::Ghost, None, "Stay").clicked()
                }).inner)
            }
        };
        if close && self.modal == m { self.modal = Modal_::None; self.ev = None }
    }

    /// `/event` in a chat. The event itself lives in the plans of a server. In a private chat a card of it is sent there.
    pub fn plan_from(&mut self, v: View) {
        let own = Self::comm_of(v);
        let fit: Vec<usize> = (0..self.d.comms.len()).filter(|c| own.is_none_or(|o| o == *c) && self.app_room(*c, AppKind::Muster).is_some()).collect();
        self.modal = match fit[..] { [c] => Modal_::NewEvent(self.d.comms[c].key, self.win, own.is_none().then_some(v)), _ => Modal_::EventWhere(v) };
    }
    /// Which server an event is for, or how to get plans if there are none.
    fn event_where(&mut self, ctx: &Context, v: View) -> bool {
        let p = pal();
        let own = Self::comm_of(v);
        let send = own.is_none().then_some(v);
        let all = || (0..self.d.comms.len()).filter(|c| own.is_none_or(|o| o == *c));
        let ready: Vec<usize> = all().filter(|c| self.app_room(*c, AppKind::Muster).is_some()).collect();
        let could: Vec<usize> = all().filter(|c| self.can(*c, "Manage channels") && self.can(*c, "Use apps")).collect();
        let (title, sub) = if !ready.is_empty() { ("Which server is it for?", "The event goes into its plans, where everyone there can sign up. This chat gets a card of it.") }
            else if own.is_some_and(|c| self.d.comms[c].rooms_of(AppKind::Muster).next().is_some()) { ("The plans here aren't open to you", "Your role can't see or use them. Ask someone who manages roles or channels here.") }
            else if own.is_some() { ("This server has no plans yet", if could.is_empty() { "An event needs a channel for plans. Ask someone who manages channels here to add one." } else { "An event needs a channel for plans. You can add one now." }) }
            else { ("An event needs a server with plans", if could.is_empty() { "You have none so far. Start a server of your own, or ask in one you are in for a channel for plans." } else { "You have none so far. Pick one of your servers to add plans to." }) };
        let mut pick = None;
        let close = modal(ctx, "eventwhere", 440.0, title, sub, |ui| {
            ui.add_space(4.0);
            ScrollArea::vertical().max_height(320.0).show(ui, |ui| for c in if ready.is_empty() { &could } else { &ready } {
                let cm = &self.d.comms[*c];
                let (r, resp) = row(ui, 50.0, false, &cm.name);
                comm_icon(ui.painter(), Rect::from_center_size(r.left_center() + vec2(26.0, 0.0), vec2(32.0, 36.0)), cm, 16.0, 0.0);
                text_l(ui.painter(), r.left_center() + vec2(54.0, 0.0), &cm.name, font(15.0, W::S), p.text, 230.0);
                if ready.is_empty() { ui.painter().text(r.right_center() - vec2(14.0, 0.0), Align2::RIGHT_CENTER, "Add plans", font(13.0, W::S), p.accent_text()); }
                if resp.clicked() { pick = Some(*c) }
            });
            ui.add_space(6.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| btn(ui, Kind::Ghost, None, if ready.is_empty() && could.is_empty() { "Close" } else { "Cancel" }).clicked()).inner
        });
        if let Some(c) = pick {
            if ready.is_empty() { self.add_app(c, AppKind::Muster); }
            self.modal = Modal_::NewEvent(self.d.comms[c].key, 0, send);
            return false
        }
        close
    }

    /// Someone clicked a link. It opens only after they have seen the address it really leads to, every time.
    pub fn leave_question(&mut self, ctx: &Context) {
        if let Some(to) = ctx.data_mut(|d| d.remove_temp::<String>(Id::unique("leaving"))) { self.leaving = Some(to) }
        let Some(to) = self.leaving.clone() else { return };
        let p = pal();
        let Ok(u) = url::Url::parse(&to) else { self.leaving = None; return };
        let host = u.host_str().unwrap_or("").to_owned();
        let close = modal(ctx, "leaving", 500.0, "Open this link?", "It opens in your browser. This is where it really goes:", |ui| {
            ui.add_space(4.0);
            Frame::new().fill(if p.dark { p.rail } else { p.active }).corner_radius(11).inner_margin(Margin::same(14)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(Label::new(t(&host, 19.0, W::B, p.text)).wrap());
                ui.add_space(4.0);
                ScrollArea::vertical().max_height(150.0).show(ui, |ui| { ui.add(Label::new(t(&to, 13.5, W::R, p.sub)).wrap_mode(TextWrapMode::Wrap).selectable(true)); });
            });
            let mut warn = vec![];
            if host.split('.').any(|x| x.starts_with("xn--")) { warn.push("The name uses letters from another alphabet, which can be made to look like a site you know.") }
            if !u.username().is_empty() || u.password().is_some() { warn.push("What stands before the @ is not where it goes. Only the name shown large above is.") }
            if u.scheme() == "http" { warn.push("The connection is not encrypted, so others on the way can read along.") }
            for w in warn { ui.add_space(8.0); ui.horizontal(|ui| { ui.label(ic(i::WARNING, 17.0, p.rose)); ui.add(Label::new(t(w, 13.5, W::M, p.text)).wrap()) }); }
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let go = btn(ui, Kind::Primary, None, "Open").clicked();
                if go && open::that_detached(&to).is_err() { self.say(ctx, "No browser could open that") }
                let copy = btn(ui, Kind::Soft, None, "Copy address").clicked();
                if copy { ctx.copy_text(to.clone()); self.say(ctx, "Copied") }
                go | copy | btn(ui, Kind::Ghost, None, "Cancel").clicked()
            }).inner
        });
        if close { self.leaving = None }
    }

    fn switcher(&mut self, ctx: &Context) -> bool {
        let p = pal();
        let mut done = false;
        let r = quick(ctx, "switch", 560.0, |ui| {
            let mut q = std::mem::take(self.s("switch"));
            let r = field(ui, "switch", &mut q, "Search or jump to", Some(i::MAGNIFYING_GLASS), 560.0);
            if !r.has_focus() { r.request_focus() }
            let hits = self.places(&q);
            let n = hits.len().min(8);
            let mut sel = *self.i("sw");
            if r.changed() { sel = 0 }
            let (d, u, e) = ui.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp), i.key_pressed(Key::Enter)));
            if n > 0 { if d { sel = (sel + 1) % n } if u { sel = (sel + n - 1) % n } sel = sel.min(n - 1) }
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            let mut found_at = None;
            let mut go = if e { hits.get(sel).map(|h| h.0) } else { None };
            for (k, (v, a, b)) in hits.iter().take(8).enumerate() { if self.place_row(ui, *v, a, b, k == sel).clicked() { go = Some(*v) } }
            if q.len() > 1 {
                let ql = q.to_lowercase();
                let mut found = vec![];
                if self.real() { for h in self.look_for(ctx, &q, 2).0 { if h.thread.is_none() && let View::Chan(c, ch) = h.v && let Some(n) = self.d.comms[c].chan(ch).map(|x| x.name.clone()) { found.push((h.v, h.id, self.user(h.by).seed, h.text.replace('*', ""), n)) } } }
                else { for (c, cm) in self.d.comms.iter().enumerate() { for ch in cm.groups.iter().flat_map(|g| &g.chans).filter(|x| self.sees(c, x.id)) { for m in ch.msgs.iter().filter(|m| m.text.to_lowercase().contains(&ql)) { found.push((View::Chan(c, ch.id), m.id, self.user(m.by).seed, m.text.replace('*', ""), ch.name.clone())) } } } }
                if !found.is_empty() { ui.horizontal(|ui| { ui.set_height(28.0); ui.add_space(8.0); label(ui, "Messages", 13.0, W::S, p.sub) }); }
                for (v, id, seed, text, ch) in found.into_iter().take(4) {
                    let (r, resp) = row(ui, 42.0, false, &text);
                    art::paint_avatar(ui.painter(), r.left_center() + vec2(24.0, 0.0), 12.0, seed, 0, false);
                    text_l(ui.painter(), r.left_center() + vec2(48.0, 0.0), &text, font(14.0, W::R), p.text, r.width() - 200.0);
                    let g = line(ui.painter(), &format!("#{ch}"), font(13.0, W::R), p.sub, 130.0);
                    ui.painter().galley(pos2(r.right() - 14.0 - g.size().x, r.center().y - g.size().y * 0.5), g, p.sub);
                    if resp.clicked() { found_at = Some((v, id)) }
                }
            }
            if n == 0 { empty(ui, i::MAGNIFYING_GLASS, "Nothing by that name", "Try part of a channel, a person or a community.") }
            *self.i("sw") = sel;
            *self.s("switch") = q;
            if let Some((v, id)) = found_at { self.jump(ctx, v, id, None); done = true } else if let Some(v) = go { self.go(v); done = true }
        });
        done || r
    }

    fn create(&mut self, ctx: &Context) -> bool {
        let p = pal();
        let step = *self.i("create");
        let (title, sub) = match step { 0 => ("Start a community", "You can change everything later."), 1 => ("Bring a server with you", "Paste a server template link. Channels, categories and roles come along. Messages and members do not."), _ => ("Give it a name", "") };
        modal(ctx, "create", 500.0, title, sub, |ui| match step {
            0 => {
                for (k, s) in STARTERS.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(500.0, 66.0), Sense::click());
                    let resp = named(resp, Role::Button, s.0).on_hover_cursor(CursorIcon::PointingHand);
                    ui.painter().rect_filled(r, 13.0, if resp.hovered() { p.active } else { p.raised });
                    let t0 = Rect::from_center_size(r.left_center() + vec2(36.0, 0.0), vec2(40.0, 45.0));
                    ui.painter().rect_filled(t0, art::arch(40.0), hex(s.3));
                    ui.painter().text(t0.center() + vec2(0.0, 1.0), Align2::CENTER_CENTER, s.2, ico_fill(21.0), Color32::WHITE);
                    text_l(ui.painter(), r.left_center() + vec2(70.0, -10.0), s.0, font(16.0, W::B), p.text, 380.0);
                    text_l(ui.painter(), r.left_center() + vec2(70.0, 12.0), s.1, font(14.0, W::R), p.sub, 390.0);
                    ui.painter().text(r.right_center() - vec2(22.0, 0.0), Align2::CENTER_CENTER, i::CARET_RIGHT, ico(16.0), p.faint);
                    if resp.clicked() { *self.i("tmpl") = k; *self.i("create") = 2; self.s("cname").clear() }
                }
                ui.add_space(8.0);
                if !self.real() && btn_ex(ui, Kind::Soft, Some(i::DOWNLOAD_SIMPLE), "Import from a server template", 500.0, 40.0, true).clicked() { *self.i("create") = 1; self.s("import").clear() }
                false
            }
            1 => {
                field(ui, "import", self.s("import"), "Template link", Some(i::LINK), 500.0);
                let ok = self.s("import").trim().len() > 12 && self.s("import").contains('/');
                ui.add_space(6.0);
                if ok {
                    label(ui, "What will be set up", 14.0, W::S, p.sub);
                    Frame::new().fill(p.raised).corner_radius(12).inner_margin(Margin::same(14)).show(ui, |ui| { ui.set_width(472.0); ui.horizontal_top(|ui| for (g, cs) in [("Information", ["rules", "news"]), ("Chat", ["general", "off-topic"]), ("Voice", ["Lounge", "Gaming"])] { ui.vertical(|ui| { ui.set_width(146.0); ui.spacing_mut().item_spacing.y = 5.0; label(ui, g, 13.5, W::S, p.sub); for c in cs { ui.horizontal(|ui| { ui.label(ic(if g == "Voice" { i::SPEAKER_HIGH } else { i::HASH }, 16.0, p.faint)); label(ui, c, 14.5, W::M, p.text) }); } }); }) });
                    label(ui, "This is a sample layout. Reading the real template needs a server.", 13.5, W::R, p.sub);
                } else { label(ui, "You'll find the link in your server settings, under Server Template.", 14.0, W::R, p.sub); }
                ui.add_space(8.0);
                ui.horizontal(|ui| { if btn(ui, Kind::Ghost, Some(i::ARROW_LEFT), "Back").clicked() { *self.i("create") = 0 } ui.with_layout(Layout::right_to_left(Align::Center), |ui| if btn_ex(ui, Kind::Primary, None, "Import", 100.0, 38.0, ok).clicked() { *self.i("tmpl") = 9; *self.s("cname") = "My imported server".into(); *self.i("create") = 2 }) });
                false
            }
            _ => {
                let k = *self.i("tmpl");
                let s = STARTERS.get(k).copied().unwrap_or(("Imported", "", i::DOOR_OPEN, 0x34608A, 1, &[("Information", &[("rules", Sort::Text), ("news", Sort::Text)]), ("Chat", &[("general", Sort::Text), ("off-topic", Sort::Text)]), ("Voice", &[("Lounge", Sort::Voice), ("Gaming", Sort::Voice)])]));
                let (r, _) = ui.allocate_exact_size(vec2(500.0, 120.0), Sense::hover());
                art::paint_scene(ui.painter(), r, s.4, 14);
                let t0 = Rect::from_center_size(r.center(), vec2(66.0, 74.0));
                ui.painter().rect_filled(t0.expand(4.0), art::arch(74.0), p.main);
                ui.painter().rect_filled(t0, art::arch(66.0), hex(s.3));
                ui.painter().text(t0.center() + vec2(0.0, 3.0), Align2::CENTER_CENTER, s.2, ico_fill(34.0), Color32::WHITE);
                ui.add_space(6.0);
                field(ui, "cname", self.s("cname"), "The Sunday Table", None, 500.0);
                ui.add_space(8.0);
                let ok = !self.s("cname").trim().is_empty();
                ui.horizontal(|ui| {
                    if btn(ui, Kind::Ghost, Some(i::ARROW_LEFT), "Back").clicked() { *self.i("create") = if k == 9 { 1 } else { 0 } }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let go = btn_ex(ui, Kind::Primary, None, "Create", 100.0, 38.0, ok).clicked() || ok && ui.input(|i| i.key_pressed(Key::Enter));
                        if go { let n = std::mem::take(self.s("cname")); let c = starter(n.trim(), s.2, hex(s.3), s.4, s.5, &mut self.d.next); self.d.comms.push(c); let k = self.d.comms.len() - 1; self.go_comm(k); self.modal = Modal_::Invite(k) }
                    });
                });
                false
            }
        })
    }

    pub fn welcome(&mut self, ui: &mut Ui) {
        let p = pal();
        CentralPanel::no_frame().show(ui, |ui| {
            let r = ui.max_rect();
            art::paint_scene(ui.painter(), r, 0, 0);
            art::animate(ui.ctx());
            let now = if p.motion { art::now(ui.ctx()) } else { 0.0 };
            for k in 0..26 { // fireflies
                let f = k as f32;
                let q = pos2(r.left() + r.width() * ((f * 0.618).fract() + 0.02 * (now * 0.35 + f).sin()), r.top() + r.height() * (0.55 + 0.4 * (f * 0.377).fract() + 0.03 * (now * 0.5 + f * 2.0).cos()));
                let a = (0.5 + 0.5 * (now * 1.3 + f * 1.9).sin()).powi(2);
                ui.painter().circle_filled(q, 7.0, alpha(DUSK.accent, 0.10 * a));
                ui.painter().circle_filled(q, 2.2, alpha(DUSK.accent, 0.85 * a));
            }
            let wide = r.width() > 1000.0;
            if wide {
                let x = r.left() + r.width() * 0.07;
                let y = r.center().y - 110.0;
                art::paint_mark(ui.painter(), Rect::from_min_size(pos2(x, y - 92.0), vec2(60.0, 67.0)), true);
                for (k, s) in ["Come sit", "with your people"].iter().enumerate() { ui.painter().text(pos2(x, y + 28.0 + k as f32 * 66.0), Align2::LEFT_CENTER, *s, font(62.0, W::D), Color32::WHITE); }
                for (k, s) in ["Text, voice and shared tools in one window,", "for groups that make things, play things or just talk."].iter().enumerate() { ui.painter().text(pos2(x, y + 148.0 + k as f32 * 27.0), Align2::LEFT_CENTER, *s, font(19.0, W::M), Color32::from_rgb(255, 240, 226)); }
            }
            let w = 384.0;
            let cr = Rect::from_center_size(if wide { pos2(r.right() - r.width() * 0.07 - w * 0.5, r.center().y) } else { r.center() }, vec2(w, if *self.i("auth") == 0 { 376.0 } else { 440.0 }));
            ui.painter().add(Shadow { offset: [0, 18], blur: 60, spread: 0, color: Color32::from_black_alpha(130) }.as_shape(cr, 22));
            ui.painter().rect_filled(cr, 22.0, p.main);
            at(ui, UiBuilder::new().max_rect(cr.shrink(30.0)), |ui| {
                let iw = w - 60.0;
                let mode = *self.i("auth");
                if !wide { art::paint_mark(ui.painter(), Rect::from_min_size(ui.cursor().min, vec2(34.0, 38.0)), true); ui.add_space(46.0) }
                label(ui, if mode == 0 { "Come in" } else { "Welcome back" }, 28.0, W::D, p.text);
                ui.add_space(6.0);
                let enter = ui.input(|i| i.key_pressed(Key::Enter));
                let ctx = ui.ctx().clone();
                if mode == 0 {
                    label(ui, "What should people call you?", 13.5, W::S, p.sub);
                    field(ui, "a_n", self.s("a_n"), "Wren", None, iw);
                    ui.add_space(8.0);
                    let ok = !self.s("a_n").trim().is_empty();
                    if btn_ex(ui, Kind::Primary, None, "Start", iw, 44.0, ok).clicked() || ok && enter { let n = std::mem::take(self.s("a_n")); if let Err(e) = self.move_in(&ctx, &n, None) { self.say(&ctx, e) } }
                    ui.add_space(4.0);
                    ui.add(Label::new(t("No email, no password. Your app makes a key that stays on this computer.", 13.5, W::R, p.sub)).wrap());
                } else {
                    label(ui, "Your recovery text", 13.5, W::S, p.sub);
                    field(ui, "a_r", self.s("a_r"), "porch-secret-", None, iw);
                    label(ui, "What should people call you?", 13.5, W::S, p.sub);
                    field(ui, "a_n", self.s("a_n"), "Wren", None, iw);
                    ui.add_space(8.0);
                    let ok = !self.s("a_n").trim().is_empty() && !self.s("a_r").trim().is_empty();
                    if btn_ex(ui, Kind::Primary, None, "Bring me back", iw, 44.0, ok).clicked() || ok && enter {
                        let (n, r) = (self.s("a_n").clone(), self.s("a_r").clone());
                        if !porchlight_core::is_recovery(&r) { self.say(&ctx, "That isn't a recovery text") }
                        else { match self.move_in(&ctx, &n, Some(&r)) { Ok(()) => { self.s("a_r").clear(); self.say(&ctx, "Add your friends again and your messages come back") } Err(e) => self.say(&ctx, e) } }
                    }
                }
                ui.add_space(14.0);
                if btn_ex(ui, Kind::Soft, None, if mode == 0 { "I have a recovery text" } else { "I'm new here" }, iw, 38.0, true).clicked() { *self.i("auth") = 1 - mode }
                if btn_ex(ui, Kind::Ghost, None, "Look around with made-up people", iw, 38.0, true).clicked() { self.page = Page::App; let v = self.view(); self.to_end(v) }
            });
        });
    }
}

