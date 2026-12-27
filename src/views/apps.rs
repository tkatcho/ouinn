//! Apps that live inside channels: Boards, Muster, Pages, Keepside and Jukebox.
use crate::app::*;
use crate::art;
use crate::data::{Event, *};
use crate::icons as i;
use crate::kit::*;
use crate::theme::*;
use eframe::egui::*;

/// This week, from Monday on.
pub fn week() -> [chrono::NaiveDate; 7] {
    use chrono::Datelike;
    let t = chrono::Local::now().date_naive();
    let m = t - chrono::Days::new(t.weekday().num_days_from_monday() as u64);
    std::array::from_fn(|k| m + chrono::Days::new(k as u64))
}

impl App {
    pub fn app_channel(&mut self, ui: &mut Ui, a: AppKind, c: usize, ch: usize) {
        self.load_stuff(Some(c));
        CentralPanel::no_frame().frame(Frame::new().fill(pal().main)).show(ui, |ui| match a {
            AppKind::Boards => self.boards(ui),
            AppKind::Muster => self.muster(ui),
            AppKind::Pages => self.pages(ui),
            AppKind::Console if self.real() => { ui.add_space(ui.available_height() * 0.3); empty(ui, i::TERMINAL_WINDOW, "Keepside isn't available yet", "Watching a game server from here comes later.") }
            AppKind::Console => self.keepside(ui),
            AppKind::Jukebox if self.real() => self.real_jukebox(ui, c, ch),
            AppKind::Jukebox => self.jukebox(ui),
        });
        let _ = (c, ch);
    }

    fn faces(&self, p: &Painter, right: Pos2, who: &[usize], r: f32, bg: Color32) {
        for (k, u) in who.iter().enumerate() {
            let c = right - vec2(r + k as f32 * r * 1.45, 0.0);
            p.circle_filled(c, r + 2.0, bg);
            art::paint_avatar(p, c, r, self.user(*u).seed, 0, false);
        }
    }

    // ---------------------------------------------------------------- Boards
    fn boards(&mut self, ui: &mut Ui) {
        let p = pal();
        let mut filt = *self.i("board_tag");
        Frame::new().inner_margin(Margin { left: 18, right: 18, top: 14, bottom: 0 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                let done = self.d.cards.iter().filter(|c| c.col == 3).count();
                label(ui, format!("{done} of {} finished", self.d.cards.len()), 14.0, W::M, p.sub);
                let (r, _) = ui.allocate_exact_size(vec2(120.0, 8.0), Sense::hover());
                ui.painter().rect_filled(r, 4.0, p.active);
                ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * done as f32 / self.d.cards.len().max(1) as f32, 8.0)), 4.0, p.leaf);
                ui.add_space(10.0);
                for (k, tag) in TAGS.iter().enumerate() {
                    let on = filt == k + 1;
                    let c = hex(tag.1);
                    let g = ui.painter().layout_no_wrap(tag.0.into(), font(13.0, W::S), if on { ink_on(c) } else { p.sub });
                    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + if on { 20.0 } else { 32.0 }, 28.0), Sense::click());
                    let resp = named(resp, Role::Button, tag.0).on_hover_cursor(CursorIcon::PointingHand);
                    ui.painter().rect_filled(r, 9.0, if on { c } else if resp.hovered() { p.active } else { p.raised });
                    if !on { ui.painter().circle_filled(r.left_center() + vec2(13.0, 0.0), 4.0, c); }
                    ui.painter().galley(pos2(r.right() - 10.0 - g.size().x, r.center().y - g.size().y * 0.5), g, p.text);
                    if resp.clicked() { filt = if on { 0 } else { k + 1 } }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| if btn_s(ui, Kind::Primary, Some(i::PLUS), "New card").clicked() { self.modal = Modal_::NewCard(1) });
            });
        });
        *self.i("board_tag") = filt;
        ui.add_space(8.0);
        let mut mv = None;
        ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| Frame::new().inner_margin(Margin { left: 18, right: 18, top: 0, bottom: 14 }).show(ui, |ui| {
            let h = ui.available_height();
            let w = ((ui.available_width() - 36.0) / 4.0).clamp(212.0, 330.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for col in 0..4 {
                    let ids: Vec<usize> = (0..self.d.cards.len()).filter(|k| self.d.cards[*k].col == col && (filt == 0 || self.d.cards[*k].tag == filt - 1)).collect();
                    let over = DragAndDrop::has_payload_of_type::<usize>(ui.ctx()) && ui.rect_contains_pointer(Rect::from_min_size(ui.cursor().min, vec2(w, h)));
                    let r = Frame::new().fill(if over { mix(p.side, p.accent, 0.10) } else { p.side }).corner_radius(14).inner_margin(Margin::same(9)).show(ui, |ui| {
                        ui.set_width(w - 18.0);
                        ui.set_height(h - 18.0);
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.add_space(5.0);
                                label(ui, BOARD_COLS[col], 14.5, W::B, p.text);
                                label(ui, ids.len().to_string(), 13.0, W::M, p.faint);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| if icon_btn_ex(ui, i::PLUS, 26.0, "Add a card here", false, None).clicked() { self.modal = Modal_::NewCard(col) });
                            });
                            ScrollArea::vertical().id_salt(("col", col)).auto_shrink([false, false]).show(ui, |ui| for k in ids { self.board_card(ui, k) });
                        });
                    }).response;
                    if let Some(k) = r.dnd_release_payload::<usize>() { mv = Some((*k, col)) }
                }
            });
        }));
        if let Some((k, col)) = mv { self.d.cards[k].col = col }
    }

    fn board_card(&mut self, ui: &mut Ui, k: usize) {
        let p = pal();
        let id = Id::unique(("card", k));
        let r = ui.dnd_drag_source(id, k, |ui| {
            let c = &self.d.cards[k];
            let tag = TAGS[c.tag];
            Frame::new().fill(p.raised).stroke(Stroke::new(1.0, p.line)).corner_radius(11).inner_margin(Margin::same(11)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 7.0;
                let col = hex(tag.1);
                pill(ui, tag.0, if p.dark { mix(col, Color32::WHITE, 0.2) } else { mix(col, Color32::BLACK, 0.55) }, alpha(col, 0.22));
                ui.add(Label::new(t(&c.title, 14.5, W::S, if c.col == 3 { p.sub } else { p.text })).wrap());
                if c.done.1 > 0 {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 38.0, 6.0), Sense::hover());
                        ui.painter().rect_filled(r, 3.0, p.active);
                        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * c.done.0 as f32 / c.done.1 as f32, 6.0)), 3.0, if c.done.0 == c.done.1 { p.leaf } else { p.accent });
                        label(ui, format!("{}/{}", c.done.0, c.done.1), 12.0, W::M, p.sub);
                    });
                }
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
                if !c.due.is_empty() {
                    let late = c.due == "Today" && c.col < 3;
                    let col = if late { p.rose } else { p.sub };
                    ui.painter().text(r.left_center() + vec2(8.0, 0.0), Align2::CENTER_CENTER, if c.col == 3 { i::CHECK_CIRCLE } else { i::CALENDAR_BLANK }, ico(15.0), if c.col == 3 { p.leaf } else { col });
                    ui.painter().text(r.left_center() + vec2(21.0, 0.0), Align2::LEFT_CENTER, &c.due, font(12.5, W::M), col);
                }
                self.faces(ui.painter(), r.right_center(), &c.who, 11.0, p.raised);
            });
        }).response;
        r.on_hover_cursor(CursorIcon::Grab).context_menu(|ui| {
            for (n, name) in BOARD_COLS.iter().enumerate() { if n != self.d.cards[k].col && menu_item(ui, i::ARROW_RIGHT, &format!("Move to {name}"), "", false).clicked() { self.d.cards[k].col = n } }
            menu_sep(ui);
            let c = &mut self.d.cards[k];
            if c.done.0 < c.done.1 && menu_item(ui, i::CHECK, "Tick off a step", "", false).clicked() { c.done.0 += 1 }
            let me = c.who.contains(&ME);
            if menu_item(ui, if me { i::USER_MINUS } else { i::USER_PLUS }, if me { "Unassign me" } else { "Assign to me" }, "", false).clicked() { if me { c.who.retain(|u| *u != ME) } else { c.who.push(ME) } }
        });
    }

    // ---------------------------------------------------------------- Muster
    fn muster(&mut self, ui: &mut Ui) {
        let p = pal();
        let sel = (*self.i("event")).min(self.d.events.len().saturating_sub(1));
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| Frame::new().inner_margin(Margin::same(20)).show(ui, |ui| {
            ui.horizontal(|ui| {
                { let w = week(); label(ui, format!("{} to {}", w[0].format("%B %-d"), w[6].format(if w[0].format("%m").to_string() == w[6].format("%m").to_string() { "%-d" } else { "%B %-d" })), 22.0, W::D, p.text); }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| if btn(ui, Kind::Primary, Some(i::PLUS), "New event").clicked() { self.ev = None; self.modal = Modal_::NewEvent });
            });
            ui.add_space(6.0);
            let w = (ui.available_width() - 6.0 * 8.0) / 7.0;
            let mut pick = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (d, day) in week().iter().enumerate() {
                    let (n, num) = (day.format("%a").to_string(), day.format("%-d").to_string());
                    let (r, _) = ui.allocate_exact_size(vec2(w, 128.0), Sense::hover());
                    let today = *day == chrono::Local::now().date_naive();
                    ui.painter().rect_filled(r, 12.0, if today { alpha(p.accent, 0.13) } else { p.side });
                    if today { ui.painter().rect_stroke(r, 12.0, Stroke::new(1.0, alpha(p.accent, 0.6)), StrokeKind::Inside); }
                    ui.painter().text(r.min + vec2(11.0, 17.0), Align2::LEFT_CENTER, n, font(13.0, W::S), if today { p.accent_text() } else { p.sub });
                    ui.painter().text(pos2(r.right() - 11.0, r.top() + 17.0), Align2::RIGHT_CENTER, num.to_string(), font(15.0, W::D), if today { p.accent_text() } else { p.sub });
                    let mut y = r.top() + 34.0;
                    for (k, e) in self.d.events.clone().iter().enumerate().filter(|e| e.1.day == d) {
                        let b = Rect::from_min_size(pos2(r.left() + 6.0, y), vec2(w - 12.0, 42.0));
                        let resp = named(ui.interact(b, ui.scope_id().with(("ev", k)), Sense::click()), Role::Button, &e.title).on_hover_cursor(CursorIcon::PointingHand);
                        let on = k == sel;
                        ui.painter().rect_filled(b, 8.0, if on { p.accent } else if resp.hovered() { p.active } else { p.raised });
                        text_l(ui.painter(), b.min + vec2(8.0, 14.0), &e.title, font(12.5, W::S), if on { p.accent_ink } else { p.text }, b.width() - 14.0);
                        text_l(ui.painter(), b.min + vec2(8.0, 30.0), &e.time, font(11.5, W::M), if on { alpha(p.accent_ink, 0.8) } else { p.sub }, b.width() - 14.0);
                        if resp.clicked() { pick = Some(k) }
                        resp.context_menu(|ui| self.event_menu(ui, k));
                        y += 47.0;
                    }
                }
            });
            if let Some(k) = pick { *self.i("event") = k }
            ui.add_space(14.0);
            let Some(e) = self.d.events.get(sel).cloned() else { empty(ui, i::CALENDAR_CHECK, "Nothing planned", "Create an event and choose the roles you need."); return };
            let when = e.when();
            let (filled, total) = e.filled();
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 118.0), Sense::click());
            resp.context_menu(|ui| self.event_menu(ui, sel));
            art::paint_scene(ui.painter(), r, e.banner, 14);
            ui.painter().rect_filled(r, 14.0, Color32::from_black_alpha(120));
            text_l(ui.painter(), r.min + vec2(20.0, 38.0), &e.title, font(27.0, W::D), Color32::WHITE, r.width() - 480.0);
            text_l(ui.painter(), r.min + vec2(20.0, 66.0), &when, font(14.5, W::M), Color32::from_gray(235), r.width() - 480.0);
            text_l(ui.painter(), r.min + vec2(20.0, 90.0), &e.note, font(14.0, W::R), Color32::from_gray(215), r.width() - 480.0);
            ui.painter().text(pos2(r.right() - 20.0, r.top() + 40.0), Align2::RIGHT_CENTER, format!("{filled} of {total}"), font(27.0, W::D), Color32::WHITE);
            ui.painter().text(pos2(r.right() - 20.0, r.top() + 66.0), Align2::RIGHT_CENTER, "places filled", font(13.5, W::M), Color32::from_gray(225));
            at(ui, UiBuilder::new().max_rect(Rect::from_min_size(pos2(r.right() - 440.0, r.top() + 40.0), vec2(300.0, 38.0))).layout(Layout::right_to_left(Align::Center)), |ui| {
                if btn(ui, Kind::Soft, Some(i::SLIDERS_HORIZONTAL), "Customize").clicked() { self.ev = Some(e.clone()); self.modal = Modal_::EditEvent(sel) }
                if btn(ui, Kind::Soft, Some(i::PAPER_PLANE_RIGHT), "Share").clicked() { self.modal = Modal_::ShareEvent(e.id) }
            });
            ui.add_space(10.0);
            let n = ((ui.available_width() / 225.0).floor() as usize).clamp(1, 4).min(e.slots.len().max(1));
            let cw = (ui.available_width() - (n as f32 - 1.0) * 12.0) / n as f32;
            let iw = cw - 26.0;
            // (role, 0 = join, 1 = leave, 2 = one place more, 3 = one place fewer)
            let mut act: Option<(usize, u8)> = None;
            for chunk in (0..e.slots.len()).collect::<Vec<_>>().chunks(n) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    for &s in chunk {
                        let sl = &e.slots[s];
                        let who: Vec<usize> = e.signed.iter().filter(|x| x.1 == s).map(|x| x.0).collect();
                        let max = sl.max as usize;
                        let full = who.len() >= max;
                        Frame::new().fill(p.side).corner_radius(14).inner_margin(Margin::same(13)).show(ui, |ui| {
                            ui.set_width(iw);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 6.0;
                                let (r, _) = ui.allocate_exact_size(vec2(iw, 28.0), Sense::hover());
                                ui.painter().text(r.left_center() + vec2(11.0, 0.0), Align2::CENTER_CENTER, sl.icon, ico_fill(20.0), p.accent_text());
                                text_l(ui.painter(), r.left_center() + vec2(30.0, 0.0), &sl.name, font(15.5, W::B), p.text, iw - 136.0);
                                at(ui, UiBuilder::new().id_salt(("cnt", s)).max_rect(r).layout(Layout::right_to_left(Align::Center)), |ui| {
                                    ui.spacing_mut().item_spacing.x = 3.0;
                                    if icon_btn_ex(ui, i::PLUS, 26.0, "One place more", false, None).clicked() { act = Some((s, 2)) }
                                    label(ui, format!("{}/{max}", who.len().min(max)), 13.5, W::S, if full { p.leaf } else { p.sub });
                                    if icon_btn_if(ui, max > 1, i::MINUS, 26.0, "One place fewer").clicked() { act = Some((s, 3)) }
                                });
                                let person = |ui: &mut Ui, u: usize, faded: bool| {
                                    let (r, _) = ui.allocate_exact_size(vec2(iw, 32.0), Sense::hover());
                                    ui.painter().rect_filled(r, 9.0, if faded { p.main } else { p.raised });
                                    art::paint_avatar(ui.painter(), r.left_center() + vec2(18.0, 0.0), 11.0, self.user(u).seed, 0, false);
                                    text_l(ui.painter(), r.left_center() + vec2(36.0, 0.0), if u == ME { "You" } else { &self.user(u).name }, font(13.5, W::M), if faded { p.sub } else { p.text }, r.width() - 44.0);
                                };
                                for u in who.iter().take(max) { person(ui, *u, false) }
                                let open = max.saturating_sub(who.len());
                                for _ in 0..open.min(4) {
                                    let (r, _) = ui.allocate_exact_size(vec2(iw, 32.0), Sense::hover());
                                    let q = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()].map(|x| x + (r.center() - x).normalized() * 1.5);
                                    ui.painter().extend(Shape::dashed_line(&q, Stroke::new(1.0, p.faint), 4.0, 4.0));
                                    text_l(ui.painter(), r.left_center() + vec2(12.0, 0.0), "Open place", font(13.0, W::R), p.faint, r.width() - 20.0);
                                }
                                if open > 4 { label(ui, format!("and {} more open", open - 4), 13.0, W::R, p.sub); }
                                if who.len() > max { label(ui, "Reserve", 12.5, W::S, p.sub); for u in &who[max..] { person(ui, *u, true) } }
                                let on = who.contains(&ME);
                                let (kind, text) = if on { (Kind::Danger, "Give up my place") } else if !full { (Kind::Soft, "Take a place") } else if e.reserve { (Kind::Soft, "Join the reserve") } else { (Kind::Soft, "Full") };
                                if btn_ex(ui, kind, None, text, iw, 34.0, on || !full || e.reserve).clicked() { act = Some((s, on as u8)) }
                            });
                        });
                    }
                });
                ui.add_space(6.0);
            }
            if let Some((s, a)) = act {
                match a {
                    0 | 1 => self.sign(ui.ctx(), sel, s, a == 0),
                    2 => { let x = &mut self.d.events[sel].slots[s].max; *x = (*x + 1).min(99) }
                    _ => self.d.events[sel].slots[s].max -= 1,
                }
            }
        }));
    }

    /// Take or give up a place in event `k`.
    pub fn sign(&mut self, ctx: &Context, k: usize, slot: usize, join: bool) {
        let ev = &mut self.d.events[k];
        crate::plans::change(ev, slot, join);
        self.say(ctx, if join { "You're signed up" } else { "Your place is open again" });
    }

    fn event_menu(&mut self, ui: &mut Ui, k: usize) {
        let Some(e) = self.d.events.get(k) else { return };
        let id = e.id;
        if menu_item(ui, i::PAPER_PLANE_RIGHT, "Send to a chat", "", false).clicked() { self.modal = Modal_::ShareEvent(id) }
        if menu_item(ui, i::COPY, "Copy event", "", false).clicked() { ui.ctx().copy_text(format!("{}\nporchlight://event/{id}", e.status())); self.say(ui.ctx(), "Copied. Paste it into any chat") }
        if menu_item(ui, i::SLIDERS_HORIZONTAL, "Customize", "", false).clicked() { self.ev = Some(self.d.events[k].clone()); self.modal = Modal_::EditEvent(k) }
    }

    /// Choose where an event goes, with a line about what is still needed.
    pub fn share_event(&mut self, ctx: &Context, id: usize) -> bool {
        let p = pal();
        let Some(e) = self.d.events.iter().find(|e| e.id == id).cloned() else { return true };
        let w = 460.0;
        let fresh = Id::unique("share_for");
        if ctx.data(|d| d.get_temp::<usize>(fresh)) != Some(id) { self.s("share_t").clear(); self.s("share_q").clear(); ctx.data_mut(|d| { d.insert_temp(fresh, id); d.remove::<View>(fresh) }) }
        let mut to: Option<View> = ctx.data(|d| d.get_temp(fresh));
        let mut post = false;
        let close = modal(ctx, "share", w, "Send to a chat", "It goes as a card, and people can sign up right on it.", |ui| {
            field(ui, "share_q", self.s("share_q"), "Find a channel or person", Some(i::MAGNIFYING_GLASS), w);
            let q = self.s("share_q").to_lowercase();
            let mut list: Vec<(View, &'static str, String, String)> = vec![];
            for (c, cm) in self.d.comms.iter().enumerate() { for ch in cm.groups.iter().flat_map(|g| &g.chans).filter(|x| matches!(x.kind, ChanKind::Text | ChanKind::News) && self.sees(c, x.id) && self.no_post(View::Chan(c, x.id)).is_none()) { list.push((View::Chan(c, ch.id), ch.icon, ch.name.clone(), cm.name.clone())) } }
            for k in 0..self.d.dms.len() { list.push((View::Dm(k), i::CHAT_CIRCLE, self.dm_title(k), "Message".into())) }
            list.retain(|x| x.2.to_lowercase().contains(&q) || x.3.to_lowercase().contains(&q));
            ScrollArea::vertical().id_salt("share_l").max_height(158.0).min_scrolled_height(158.0).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (v, icon, name, place) in &list {
                    let (r, resp) = row(ui, 38.0, to == Some(*v), name);
                    ui.painter().text(r.left_center() + vec2(20.0, 0.0), Align2::CENTER_CENTER, *icon, ico(18.0), p.sub);
                    let x = text_l(ui.painter(), r.left_center() + vec2(40.0, 0.0), name, font(14.5, W::S), p.text, 220.0);
                    text_l(ui.painter(), r.left_center() + vec2(50.0 + x, 0.0), place, font(13.0, W::R), p.sub, r.width() - x - 90.0);
                    if to == Some(*v) { ui.painter().text(r.right_center() - vec2(20.0, 0.0), Align2::CENTER_CENTER, i::CHECK_CIRCLE, ico_fill(18.0), p.accent_text()); }
                    if resp.clicked() { to = Some(*v) }
                }
                if list.is_empty() { label(ui, "Nothing by that name.", 14.0, W::R, p.sub); }
            });
            ui.add_space(6.0);
            field(ui, "share_t", self.s("share_t"), "Add a message, if you like", None, w);
            ui.add_space(8.0);
            // The card as they will see it. It does nothing here.
            ui.scope(|ui| { ui.set_width(w); let _ = self.event_face(ui, Some(&e), w, false, false); });
            ui.add_space(12.0);
            ui.allocate_ui_with_layout(vec2(w, 38.0), Layout::right_to_left(Align::Center), |ui| post = btn_ex(ui, Kind::Primary, Some(i::PAPER_PLANE_RIGHT), "Send", 100.0, 38.0, to.is_some()).clicked());
            post
        });
        if let Some(v) = to { ctx.data_mut(|d| d.insert_temp(fresh, v)); }
        if post && let Some(v) = to {
            let t = std::mem::take(self.s("share_t"));
            self.post(v, t.trim().into(), vec![Att::Event(id)], None);
            let n = self.title(v).1;
            self.say(ctx, format!("Sent to {n}"));
        }
        if close { ctx.data_mut(|d| { d.remove::<View>(fresh); d.remove::<usize>(fresh) }) }
        close
    }

    /// An event inside a message. It is the event itself, so it is never out of date.
    pub fn event_card(&mut self, ui: &mut Ui, id: usize, full: f32) {
        let k = self.d.events.iter().position(|e| e.id == id);
        let e = k.map(|k| self.d.events[k].clone());
        match (k, self.event_face(ui, e.as_ref(), full, true, true)) {
            (Some(k), Some(Ok((j, on)))) => self.sign(ui.ctx(), k, j, on),
            (Some(k), Some(Err(()))) => {
                *self.i("event") = k;
                let at = self.d.comms.iter().enumerate().find_map(|(c, cm)| cm.groups.iter().flat_map(|g| &g.chans).find(|x| x.kind == ChanKind::App(AppKind::Muster)).map(|x| View::Chan(c, x.id)));
                if let Some(v) = at { self.go(v) }
            }
            _ => {}
        }
    }
    /// Draws the card. Gives the place that was clicked and whether to take it, or an error for the top part, which opens
    /// the event if `opens`. Only a picture unless it is `live`.
    pub fn event_face(&self, ui: &mut Ui, e: Option<&Event>, full: f32, opens: bool, live: bool) -> Option<Result<(usize, bool), ()>> {
        let p = pal();
        let w = full.min(430.0);
        let Some(e) = e else {
            let (r, _) = ui.allocate_exact_size(vec2(w, 46.0), Sense::hover());
            ui.painter().rect_filled(r, 11.0, p.raised);
            text_l(ui.painter(), r.left_center() + vec2(14.0, 0.0), "This event was removed", font(14.0, W::M), p.sub, w - 28.0);
            return None;
        };
        let (filled, total) = e.filled();
        let mut out = None;
        Frame::new().fill(p.raised).corner_radius(12).show(ui, |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 0.0;
            let (r, resp) = ui.allocate_exact_size(vec2(w, 92.0), if opens { Sense::click() } else { Sense::hover() });
            let cr = CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 };
            art::paint_scene(ui.painter(), r, e.banner, cr);
            ui.painter().rect_filled(r, cr, Color32::from_black_alpha(if opens && resp.hovered() { 95 } else { 125 }));
            ui.painter().text(r.min + vec2(15.0, 21.0), Align2::LEFT_CENTER, i::CALENDAR_CHECK, ico_fill(15.0), Color32::WHITE);
            text_l(ui.painter(), r.min + vec2(36.0, 21.0), "Event", font(12.5, W::S), Color32::from_gray(232), 100.0);
            text_l(ui.painter(), r.min + vec2(14.0, 47.0), &e.title, font(20.0, W::D), Color32::WHITE, w - 120.0);
            text_l(ui.painter(), r.min + vec2(14.0, 71.0), &e.when(), font(13.0, W::M), Color32::from_gray(232), w - 120.0);
            ui.painter().text(pos2(r.right() - 14.0, r.top() + 47.0), Align2::RIGHT_CENTER, format!("{filled} of {total}"), font(18.0, W::D), Color32::WHITE);
            ui.painter().text(pos2(r.right() - 14.0, r.top() + 71.0), Align2::RIGHT_CENTER, "places filled", font(12.0, W::M), Color32::from_gray(225));
            if opens && named(resp, Role::Button, "Open sign-ups").on_hover_cursor(CursorIcon::PointingHand).clicked() { out = Some(Err(())) }
            // How full it is.
            let (r, _) = ui.allocate_exact_size(vec2(w, 3.0), Sense::hover());
            ui.painter().rect_filled(r, 0.0, p.main);
            ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(w * filled as f32 / total.max(1) as f32, 3.0)), 0.0, p.accent);
            Frame::new().inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.set_width(w - 20.0);
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                if !e.note.trim().is_empty() {
                    let mut job = egui::text::LayoutJob::simple(e.note.trim().replace('\n', " "), font(14.0, W::R), p.sub, w - 28.0);
                    job.wrap.max_rows = 2;
                    let g = ui.painter().layout_job(job);
                    let (r, _) = ui.allocate_exact_size(vec2(w - 20.0, g.size().y + 4.0), Sense::hover());
                    ui.painter().galley(r.min + vec2(4.0, 0.0), g, p.sub);
                }
                let cw = if e.slots.len() == 1 { w - 20.0 } else { ((w - 26.0) / 2.0).floor() };
                for l in (0..e.slots.len()).collect::<Vec<_>>().chunks(2) { ui.horizontal(|ui| for &j in l {
                    let sl = &e.slots[j];
                    let (n, mine) = (e.count(j), e.signed.contains(&(ME, j)));
                    let can = live && (mine || n < sl.max || e.reserve);
                    let (r, resp) = ui.allocate_exact_size(vec2(cw, 40.0), if can { Sense::click() } else { Sense::hover() });
                    let resp = named(resp, Role::Button, &format!("{} {}", if mine { "Give up" } else { "Take" }, sl.name));
                    let resp = if can { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
                    ui.painter().rect_filled(r, 9.0, if mine { alpha(p.accent, 0.2) } else if resp.hovered() && can { p.active } else { p.main });
                    if mine { ui.painter().rect_stroke(r, 9.0, Stroke::new(1.0, p.accent), StrokeKind::Inside); }
                    ui.painter().text(r.left_center() + vec2(19.0, 0.0), Align2::CENTER_CENTER, sl.icon, ico_fill(18.0), p.accent_text());
                    text_l(ui.painter(), r.left_center() + vec2(36.0, 0.0), &sl.name, font(14.0, W::S), p.text, cw - 116.0);
                    let word = if mine { if resp.hovered() { "Leave".into() } else { "You're in".into() } } else if n >= sl.max { if e.reserve { "Reserve".into() } else { "Full".into() } } else if resp.hovered() { "Join".into() } else { format!("Join  {n}/{}", sl.max) };
                    ui.painter().text(r.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, word, font(13.0, W::S), if mine || n < sl.max { p.accent_text() } else { p.sub });
                    if can && resp.clicked() { out = Some(Ok((j, !mine))) }
                }); }
                // Who is in, as far as their names are known here.
                let mut who: Vec<usize> = vec![];
                for x in &e.signed { if !who.contains(&x.0) { who.push(x.0) } }
                who.sort_by_key(|u| *u != ME);
                let more: u32 = e.more.iter().sum();
                if !who.is_empty() || more > 0 {
                    let (r, resp) = ui.allocate_exact_size(vec2(w - 20.0, 26.0), Sense::hover());
                    let mut x = r.left() + 15.0;
                    for u in who.iter().take(6) { ui.painter().circle_filled(pos2(x, r.center().y), 12.5, p.raised); art::paint_avatar(ui.painter(), pos2(x, r.center().y), 11.0, self.user(*u).seed, 0, false); x += 17.0 }
                    let first = |u: &usize| if *u == ME { "You".to_owned() } else { self.user(*u).name.split(' ').next().unwrap_or_default().to_owned() };
                    let rest = who.len().saturating_sub(2) as u32 + more;
                    let names: Vec<String> = who.iter().take(2).map(first).collect();
                    let one = who.len() == 1 && rest == 0 && who[0] != ME;
                    let s = match (names.len(), rest) { (0, 1) => "1 person is in".into(), (0, n) => format!("{n} people are in"), (_, 0) => format!("{} {} in", names.join(" and "), if one { "is" } else { "are" }), (_, n) => format!("{} and {n} more are in", names.join(", ")) };
                    text_l(ui.painter(), pos2(if who.is_empty() { r.left() + 4.0 } else { x + 2.0 }, r.center().y), &s, font(13.0, W::M), p.sub, r.right() - x);
                    if who.len() > 2 { resp.on_hover_text(who.iter().map(first).collect::<Vec<_>>().join(", ")); }
                }
            });
        });
        out
    }

    pub fn event_editor(&mut self, ctx: &Context, edit: Option<usize>) -> bool {
        let p = pal();
        let mut e = self.ev.take().unwrap_or_else(|| Event { id: 0, title: String::new(), day: chrono::Datelike::weekday(&chrono::Local::now()).num_days_from_monday() as usize, time: String::new(), slots: vec![slot("Going", i::HAND_WAVING, 8)], signed: vec![], note: String::new(), banner: 1, reserve: true, multi: false, guests: vec![], more: vec![] });
        let w = 560.0;
        let mut done = false;
        let close = modal(ctx, "event", w, if edit.is_some() { "Customize event" } else { "New event" }, "", |ui| {
            ScrollArea::vertical().id_salt("ev_s").max_height((ctx.content_rect().height() - 230.0).max(220.0)).show(ui, |ui| {
                ui.set_width(w - 10.0);
                let w = w - 10.0;
                first(ui, "ev_t", edit.is_none() && e.title.is_empty());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| { label(ui, "What", 13.5, W::S, p.sub); field(ui, "ev_t", &mut e.title, "Name it", None, w - 168.0) });
                    ui.vertical(|ui| { label(ui, "When", 13.5, W::S, p.sub); field(ui, "ev_w", &mut e.time, "7:00 PM", Some(i::CLOCK), 160.0) });
                });
                seg(ui, "ev_d", &mut e.day, &["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]);
                label(ui, "Anything people should know", 13.5, W::S, p.sub);
                area_field(ui, "ev_n", &mut e.note, "Bring a lamp", 2, w);
                ui.add_space(8.0);
                let total: u32 = e.slots.iter().map(|s| s.max).sum();
                ui.horizontal(|ui| { label(ui, "Who you need", 17.0, W::B, p.text); label(ui, format!("{total} places"), 14.0, W::M, p.sub) });
                ui.horizontal_wrapped(|ui| {
                    label(ui, "Start from", 13.5, W::R, p.sub);
                    let sets: [(&str, Vec<Slot>); 4] = [("Headcount", vec![slot("Going", i::HAND_WAVING, 8)]), ("Raid", vec![slot("Shield", i::SHIELD, 2), slot("Mender", i::FIRST_AID, 2), slot("Blade", i::SWORD, 4), slot("Scout", i::COMPASS, 2)]), ("Two teams", vec![slot("Team one", i::FLAG, 5), slot("Team two", i::TROPHY, 5), slot("Referee", i::EYE, 1)]), ("Helpers", vec![slot("Set up", i::HAMMER, 3), slot("Food", i::COFFEE, 2), slot("Tidy up", i::BROOM, 3)])];
                    for (n, set) in sets { if btn_s(ui, Kind::Soft, None, n).clicked() { e.slots = set; let k = e.slots.len(); e.signed.retain(|x| x.1 < k) } }
                });
                ui.add_space(4.0);
                let mut del = None;
                let many = e.slots.len() > 1;
                for (k, s) in e.slots.iter_mut().enumerate() {
                    Frame::new().fill(p.raised).corner_radius(11).inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| ui.horizontal(|ui| {
                        ui.set_width(w - 16.0);
                        let b = icon_btn_ex(ui, s.icon, 34.0, "Change icon", false, Some(p.accent_text()));
                        Popup::menu(&b).id(Id::unique(("ev_i", k))).show(|ui| for l in [[i::SHIELD, i::SWORD, i::FIRST_AID, i::COMPASS, i::FLAG, i::CROWN], [i::HAND_WAVING, i::MICROPHONE, i::MUSIC_NOTE, i::CAMERA, i::PALETTE, i::GAME_CONTROLLER], [i::HAMMER, i::WRENCH, i::COFFEE, i::BROOM, i::BOOK_OPEN, i::TROPHY]] { ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 2.0; for x in l { if icon_btn_ex(ui, x, 34.0, "", s.icon == x, None).clicked() { s.icon = x; ui.close() } } }); });
                        field(ui, ("ev_r", k), &mut s.name, "Role name", None, w - 262.0);
                        if icon_btn_ex(ui, i::MINUS, 32.0, "Fewer", false, None).clicked() && s.max > 1 { s.max -= 1 }
                        ui.add(DragValue::new(&mut s.max).range(1..=99).speed(0.1)).on_hover_text("Type a number or drag");
                        if icon_btn_ex(ui, i::PLUS, 32.0, "More", false, None).clicked() && s.max < 99 { s.max += 1 }
                        if many && icon_btn_ex(ui, i::TRASH, 32.0, "Remove role", false, None).clicked() { del = Some(k) }
                    }));
                }
                if let Some(k) = del { e.slots.remove(k); e.signed.retain(|x| x.1 != k); for x in &mut e.signed { if x.1 > k { x.1 -= 1 } } }
                if e.slots.len() < 12 && btn_s(ui, Kind::Ghost, Some(i::PLUS), "Add a role").clicked() { e.slots.push(slot("", i::FLAG, 2)); let k = e.slots.len() - 1; ui.memory_mut(|m| m.request_focus(Id::unique(("ev_r", k)))) }
                ui.add_space(8.0);
                crate::views::settings::opt(ui, "Keep a reserve list", "People can queue once a role is full", |ui| { toggle(ui, &mut e.reserve, "Keep a reserve list"); });
                crate::views::settings::opt(ui, "Allow more than one role each", "", |ui| { toggle(ui, &mut e.multi, "Allow more than one role each"); });
                label(ui, "Picture", 13.5, W::S, p.sub);
                ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(7.0, 7.0); for k in 0..art::SCENES.len() {
                    let (r, resp) = ui.allocate_exact_size(vec2(((w - 30.0) / 5.0).floor(), 42.0), Sense::click());
                    art::paint_scene(ui.painter(), r, k as u8, 9);
                    if e.banner as usize == k { ui.painter().rect_stroke(r, 9.0, Stroke::new(3.0, p.accent), StrokeKind::Inside); }
                    if named(resp, Role::RadioButton, art::SCENES[k]).on_hover_cursor(CursorIcon::PointingHand).clicked() { e.banner = k as u8 }
                } });
            });
            ui.add_space(8.0);
            let ok = !e.title.trim().is_empty();
            ui.horizontal(|ui| {
                if let Some(k) = edit && btn(ui, Kind::Danger, Some(i::TRASH), "Delete").clicked() { self.d.events.remove(k); *self.i("event") = 0; self.say(ui.ctx(), "Event deleted"); done = true }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| if btn_ex(ui, Kind::Primary, None, if edit.is_some() { "Save" } else { "Create event" }, 100.0, 38.0, ok).clicked() {
                    let mut x = e.clone();
                    if x.time.trim().is_empty() { x.time = "7:00 PM".into() }
                    for s in &mut x.slots { if s.name.trim().is_empty() { s.name = "Anyone".into() } }
                    match edit { Some(k) => self.d.events[k] = x, None => { self.d.next += 1; x.id = self.d.next; self.d.events.push(x); let k = self.d.events.len() - 1; *self.i("event") = k } }
                    self.say(ui.ctx(), if edit.is_some() { "Event saved" } else { "Event created" });
                    done = true;
                });
            });
            done
        });
        if !close { self.ev = Some(e) }
        close
    }

    // ---------------------------------------------------------------- Pages
    fn pages(&mut self, ui: &mut Ui) {
        let p = pal();
        let mut sel = (*self.i("doc")).min(self.d.docs.len().saturating_sub(1));
        Panel::left("pages_l").exact_size(196.0).frame(Frame::new().fill(p.main).inner_margin(Margin::same(10))).show_separator_line(true).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for k in 0..self.d.docs.len() {
                let d = &self.d.docs[k];
                let (r, resp) = row(ui, 36.0, sel == k, &d.title);
                ui.painter().text(r.left_center() + vec2(18.0, 0.0), Align2::CENTER_CENTER, d.icon, ico(17.0), if sel == k { p.accent_text() } else { p.sub });
                text_l(ui.painter(), r.left_center() + vec2(36.0, 0.0), &d.title, font(14.0, W::M), if sel == k { p.text } else { p.sub }, r.width() - 44.0);
                if resp.clicked() { sel = k }
            }
            let (r, resp) = row(ui, 36.0, false, "New page");
            ui.painter().text(r.left_center() + vec2(18.0, 0.0), Align2::CENTER_CENTER, i::PLUS, ico(16.0), p.sub);
            text_l(ui.painter(), r.left_center() + vec2(36.0, 0.0), "New page", font(14.0, W::M), p.sub, 100.0);
            if resp.clicked() { self.d.docs.push(Doc { id: 0, title: "Untitled page".into(), icon: i::NOTE, body: String::new(), by: ME, checks: vec![] }); sel = self.d.docs.len() - 1 }
        });
        *self.i("doc") = sel;
        if sel >= self.d.docs.len() { ui.add_space(ui.available_height() * 0.3); return empty(ui, i::BOOK_OPEN, "No pages yet", "Rules, plans, recipes. Add the first one on the left.") }
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| Frame::new().inner_margin(Margin::symmetric(36, 28)).show(ui, |ui| {
            let w = ui.available_width().min(680.0);
            ui.set_max_width(w);
            let by = self.d.docs[sel].by;
            let (seed, name) = (self.user(by).seed, self.user(by).name.clone());
            let d = &mut self.d.docs[sel];
            ui.add(TextEdit::singleline(&mut d.title).frame(Frame::NONE).margin(Margin::ZERO).font(font(32.0, W::D)).text_color(p.text).desired_width(w));
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                art::paint_avatar(ui.painter(), r.center(), 10.0, seed, 0, false);
                label(ui, format!("Kept by {name}"), 13.5, W::R, p.sub);
            });
            ui.add_space(10.0);
            ui.add(TextEdit::multiline(&mut d.body).id(Id::unique(("doc", sel))).frame(Frame::NONE).margin(Margin::ZERO).font(font(16.0, W::R)).text_color(mix(p.text, p.sub, 0.2)).desired_width(w).desired_rows(3).hint_text(t("Start writing", 16.0, W::R, p.faint)));
            ui.add_space(12.0);
            label(ui, "Checklist", 16.0, W::B, p.text);
            let mut del = None;
            for (k, (s, on)) in d.checks.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    let (r, resp) = ui.allocate_exact_size(vec2(26.0, 30.0), Sense::click());
                    let resp = named(resp, Role::CheckBox, s).on_hover_cursor(CursorIcon::PointingHand);
                    let b = Rect::from_center_size(r.center(), Vec2::splat(20.0));
                    ui.painter().rect_filled(b, 6.0, if *on { p.leaf } else { p.raised });
                    ui.painter().rect_stroke(b, 6.0, Stroke::new(1.5, if *on { p.leaf } else { p.faint }), StrokeKind::Inside);
                    if *on { ui.painter().text(b.center(), Align2::CENTER_CENTER, i::CHECK, ico(14.0), ink_on(p.leaf)); }
                    if resp.clicked() { *on = !*on }
                    ui.add(TextEdit::singleline(s).id(Id::unique(("chk", sel, k))).frame(Frame::NONE).font(font(15.0, W::R)).text_color(if *on { p.faint } else { p.text }).desired_width(w - 80.0));
                    if icon_btn_ex(ui, i::X, 24.0, "Remove", false, Some(p.faint)).clicked() { del = Some(k) }
                });
            }
            if let Some(k) = del { d.checks.remove(k); }
            if btn_s(ui, Kind::Ghost, Some(i::PLUS), "Add an item").clicked() { d.checks.push((String::new(), false)); let k = d.checks.len() - 1; ui.memory_mut(|m| m.request_focus(Id::unique(("chk", sel, k)))) }
        }));
    }

    // ---------------------------------------------------------------- Keepside
    fn keepside(&mut self, ui: &mut Ui) {
        let p = pal();
        let now = art::now(ui.ctx());
        art::animate(ui.ctx());
        Panel::right("ks_r").exact_size(286.0).frame(Frame::new().fill(p.main).inner_margin(Margin { left: 0, right: 16, top: 16, bottom: 16 })).show_separator_line(false).show(ui, |ui| {
            Frame::new().fill(p.side).corner_radius(14).inner_margin(Margin::same(14)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| { let (r, _) = ui.allocate_exact_size(vec2(12.0, 18.0), Sense::hover()); ui.painter().circle_filled(r.center(), 4.5, p.leaf); label(ui, "Running for 3 days", 14.5, W::S, p.text) });
                ui.spacing_mut().item_spacing.y = 8.0;
                for (n, val, k, icon) in [("Players", "3 of 10".to_owned(), 0.3, i::USERS), ("Memory", "5.1 of 8 GB".into(), 0.64, i::HARD_DRIVES), ("Processor", format!("{:.0}%", 41.0 + 9.0 * (now * 0.6).sin()), 0.41 + 0.09 * (now * 0.6).sin(), i::CPU)] {
                    ui.horizontal(|ui| { ui.label(ic(icon, 16.0, p.sub)); label(ui, n, 13.5, W::M, p.sub); ui.with_layout(Layout::right_to_left(Align::Center), |ui| label(ui, val, 13.5, W::S, p.text)) });
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.0), Sense::hover());
                    ui.painter().rect_filled(r, 3.5, p.active);
                    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * k, 7.0)), 3.5, if k > 0.6 { p.accent } else { p.leaf });
                }
            });
            ui.add_space(4.0);
            Frame::new().fill(p.side).corner_radius(14).inner_margin(Margin::same(8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 2.0;
                for (u, place, hp) in [(1, "East Sluice", 0.82), (8, "East Sluice", 0.55), (10, "Reed Gate", 0.34)] {
                    let nm = self.user(u).name.clone();
                    let (r, resp) = row(ui, 46.0, false, &nm);
                    art::paint_avatar(ui.painter(), r.left_center() + vec2(22.0, 0.0), 14.0, self.user(u).seed, 0, false);
                    text_l(ui.painter(), r.left_center() + vec2(44.0, -8.0), &nm, font(14.0, W::S), p.text, 130.0);
                    text_l(ui.painter(), r.left_center() + vec2(44.0, 10.0), place, font(12.5, W::R), p.sub, 130.0);
                    let b = Rect::from_center_size(pos2(r.right() - 34.0, r.center().y), vec2(48.0, 6.0));
                    ui.painter().rect_filled(b, 3.0, p.active);
                    ui.painter().rect_filled(Rect::from_min_size(b.min, vec2(48.0 * hp, 6.0)), 3.0, if hp < 0.4 { p.rose } else { p.leaf });
                    if resp.clicked() { self.show_profile(ui.ctx(), u, r.left_top() - vec2(330.0, 0.0)) }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if btn_s(ui, Kind::Soft, Some(i::ARCHIVE), "Save world").clicked() { self.console.push(("World saved by Wren".into(), 0)) }
                if btn_s(ui, Kind::Danger, Some(i::ARROW_CLOCKWISE), "Restart").clicked() { self.console.push(("Restart scheduled in 5 minutes, players warned".into(), 2)) }
            });
        });
        Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| {
            let h = ui.available_height();
            let mh = (h * 0.6).max(180.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), mh), Sense::hover());
            art::paint_scene(ui.painter(), r, 7, 14);
            for (n, (u, x, y)) in [(1, 0.47, 0.58), (8, 0.52, 0.63), (10, 0.36, 0.36)].into_iter().enumerate() {
                let c = pos2(r.left() + r.width() * (x + 0.012 * (now * 0.4 + n as f32 * 2.0).sin()), r.top() + r.height() * (y + 0.018 * (now * 0.5 + n as f32).cos()));
                ui.painter().circle_filled(c, 18.0, Color32::from_black_alpha(80));
                ui.painter().circle_filled(c, 16.0, Color32::WHITE);
                art::paint_avatar(ui.painter(), c, 14.0, self.user(u).seed, 0, false);
            }
            for (x, y, n) in [(0.70, 0.36, "Belfry"), (0.30, 0.28, "Reed Gate"), (0.42, 0.78, "East Sluice")] {
                let g = ui.painter().layout_no_wrap(n.into(), font(12.5, W::B), Color32::WHITE);
                let c = pos2(r.left() + r.width() * x, r.top() + r.height() * y);
                ui.painter().rect_filled(Rect::from_center_size(c, g.size() + vec2(14.0, 7.0)), 7.0, Color32::from_rgba_unmultiplied(20, 16, 24, 205));
                ui.painter().galley(c - g.size() * 0.5, g, Color32::WHITE);
            }
            ui.add_space(4.0);
            let lh = ui.available_height();
            Frame::new().fill(p.rail).corner_radius(14).inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(lh - 24.0);
                Panel::bottom("ks_in").frame(Frame::NONE).show_separator_line(false).show(ui, |ui| {
                    let w = ui.available_width();
                    let r = field(ui, "ks", self.s("ks"), "Type a server command", Some(i::CARET_RIGHT), w);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        let s = std::mem::take(self.s("ks"));
                        if !s.trim().is_empty() {
                            self.console.push((format!("> {s}"), 3));
                            let out = match s.split_whitespace().next().unwrap() { "help" => "Commands: help, list, time, say, save", "list" => "3 online: Teodor, Ezra, Calla", "time" => "Dusk, day 41", "save" => "World saved", "say" => "Message sent to everyone in the world", _ => "Unknown command. Type help to see the list." };
                            self.console.push((out.into(), if out.starts_with("Unknown") { 2 } else { 0 }));
                        }
                        r.request_focus();
                    }
                });
                ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    for (s, k) in &self.console { ui.label(RichText::new(s).font(mono(13.0)).color([p.sub, p.leaf, p.accent_text(), p.text][*k as usize])); }
                });
            });
        });
    }

    // ---------------------------------------------------------------- Jukebox
    fn jukebox(&mut self, ui: &mut Ui) {
        let p = pal();
        if self.playing.0 { self.playing.1 += ui.input(|i| i.stable_dt).min(0.1) as f64; art::animate(ui.ctx()) }
        let now = art::now(ui.ctx());
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| Frame::new().inner_margin(Margin::same(24)).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(860.0));
            let mut skip = false;
            {
                let tr = &self.d.tracks[0];
                if self.playing.1 >= tr.len as f64 { skip = true }
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 216.0), Sense::hover());
                ui.painter().rect_filled(r, 18.0, p.side);
                let a = Rect::from_min_size(r.min + vec2(18.0, 18.0), Vec2::splat(180.0));
                art::paint_scene(ui.painter(), a, tr.art, 14);
                let x = a.right() + 24.0;
                let w = r.right() - x - 24.0;
                text_l(ui.painter(), pos2(x, r.top() + 42.0), &tr.title, font(28.0, W::D), p.text, w);
                text_l(ui.painter(), pos2(x, r.top() + 72.0), &format!("{}, added by {}", tr.by, self.user(tr.from).name.split(' ').next().unwrap()), font(14.5, W::R), p.sub, w);
                let n = (w / 7.0) as usize;
                let f = (self.playing.1 / tr.len as f64) as f32;
                for k in 0..n {
                    let live = if self.playing.0 && p.motion { 0.35 + 0.65 * ((now * 3.0 + k as f32 * 0.7).sin() * (now * 1.7 + k as f32 * 0.31).cos()).abs() } else { 0.5 };
                    let h = 6.0 + 34.0 * live * (0.4 + 0.6 * (k as f32 * 0.53).sin().abs());
                    ui.painter().rect_filled(Rect::from_center_size(pos2(x + 2.0 + k as f32 * 7.0, r.top() + 114.0), vec2(3.5, h)), 1.7, if (k as f32 / n as f32) < f { p.accent } else { p.active });
                }
                let fmt = |s: u32| format!("{}:{:02}", s / 60, s % 60);
                ui.painter().text(pos2(x, r.top() + 150.0), Align2::LEFT_CENTER, fmt(self.playing.1 as u32), font(12.5, W::M), p.sub);
                ui.painter().text(pos2(x + w, r.top() + 150.0), Align2::RIGHT_CENTER, fmt(tr.len), font(12.5, W::M), p.sub);
                at(ui, UiBuilder::new().max_rect(Rect::from_min_size(pos2(x, r.top() + 164.0), vec2(w, 38.0))).layout(Layout::left_to_right(Align::Center)), |ui| {
                    if btn_ex(ui, Kind::Primary, Some(if self.playing.0 { i::PAUSE } else { i::PLAY }), if self.playing.0 { "Pause" } else { "Play" }, 0.0, 36.0, true).clicked() { self.playing.0 = !self.playing.0 }
                    if btn_ex(ui, Kind::Soft, None, "Skip", 0.0, 36.0, self.d.tracks.len() > 1).clicked() { skip = true }
                    ui.label(ic(i::SPEAKER_HIGH, 18.0, p.sub));
                    slider(ui, &mut self.prefs.output, 0.0..=1.0, 110.0, "Volume");
                });
            }
            if skip && self.d.tracks.len() > 1 { let t = self.d.tracks.remove(0); self.d.tracks.push(Track { votes: 0, mine: false, ..t }); self.playing.1 = 0.0 }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                label(ui, "Up next", 19.0, W::D, p.text);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(ui, Kind::Soft, Some(i::PLUS), "Add").clicked() && !self.s("juke").trim().is_empty() { let s = std::mem::take(self.s("juke")); self.d.tracks.push(Track { title: s, by: "Pasted link".into(), len: 240, votes: 1, from: ME, art: (self.d.tracks.len() % 10) as u8, mine: true, id: 0, vid: String::new(), at: 0, fans: vec![ME] }) }
                    field(ui, "juke", self.s("juke"), "Paste a link or type a title", None, 250.0);
                });
            });
            ui.add_space(4.0);
            let mut order: Vec<usize> = (1..self.d.tracks.len()).collect();
            order.sort_by_key(|k| -self.d.tracks[*k].votes);
            let next = order.first().copied();
            for k in order {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::hover());
                let tr = &self.d.tracks[k];
                ui.painter().rect_filled(r, 12.0, if resp.hovered() { p.hover } else { p.main });
                art::paint_scene(ui.painter(), Rect::from_min_size(r.min + vec2(8.0, 8.0), Vec2::splat(46.0)), tr.art, 9);
                text_l(ui.painter(), r.left_center() + vec2(68.0, -9.0), &tr.title, font(15.0, W::S), p.text, r.width() - 230.0);
                text_l(ui.painter(), r.left_center() + vec2(68.0, 11.0), &format!("{} · {}:{:02}", tr.by, tr.len / 60, tr.len % 60), font(13.0, W::R), p.sub, r.width() - 230.0);
                self.faces(ui.painter(), pos2(r.right() - 92.0, r.center().y), &[tr.from], 12.0, if resp.hovered() { p.hover } else { p.main });
                let b = Rect::from_center_size(pos2(r.right() - 42.0, r.center().y), vec2(66.0, 36.0));
                let v = named(ui.interact(b, ui.scope_id().with(("vote", k)), Sense::click()), Role::Button, "Vote").on_hover_cursor(CursorIcon::PointingHand);
                ui.painter().rect_filled(b, 10.0, if tr.mine { p.accent } else if v.hovered() { p.active } else { p.raised });
                let col = if tr.mine { p.accent_ink } else { p.text };
                ui.painter().text(b.left_center() + vec2(20.0, 0.0), Align2::CENTER_CENTER, i::CARET_UP, ico(16.0), col);
                ui.painter().text(b.left_center() + vec2(43.0, 0.0), Align2::CENTER_CENTER, tr.votes.to_string(), font(15.0, W::B), col);
                if v.clicked() { let tr = &mut self.d.tracks[k]; tr.votes += if tr.mine { -1 } else { 1 }; tr.mine = !tr.mine }
            }
            // the most wanted song moves to the front of the queue
            if let Some(k) = next && k != 1 { self.d.tracks.swap(1, k) }
        }));
    }

    /// The jukebox of a real server.
    fn real_jukebox(&mut self, ui: &mut Ui, c: usize, ch: usize) {
        let p = pal();
        let Some(conv) = self.space_of(c) else { return };
        // They all share the one queue, so a second one would only play the same.
        if let Some(first) = self.juke_room(c).filter(|x| *x != ch) {
            ui.add_space(60.0);
            empty(ui, i::MUSIC_NOTE, "This server has a jukebox already", "There is one queue for everybody. You can delete this channel.");
            ui.vertical_centered(|ui| if btn(ui, Kind::Primary, None, "Open the jukebox").clicked() { self.go(View::Chan(c, first)) });
            return
        }
        // The player lives in the main window, so only there it has a picture. It can be heard from anywhere.
        let home = ui.ctx().viewport_id() == ViewportId::ROOT;
        let now = art::now(ui.ctx());
        let on = self.juke.on == Some(conv);
        let may = self.can(c, "Use apps");
        let who = self.listeners(&conv);
        let fmt = |s: i64| format!("{}:{:02}", s / 60, s % 60);
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| Frame::new().inner_margin(Margin::same(24)).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(900.0));
            let cur = self.d.tracks.iter().position(|t| t.id as u64 == self.d.now.song);
            let least = self.juke_side().max(210.0);
            let tall = least + 36.0;
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), tall), Sense::hover());
            ui.painter().rect_filled(r, 18.0, p.side);
            // YouTube asks for its picture to stay in sight and at least this large while it plays.
            let a = Rect::from_min_size(r.min + vec2(18.0, 18.0), vec2((r.width() * 0.44).clamp(least, 373.0), tall - 36.0));
            match cur { Some(k) => art::paint_scene(ui.painter(), a, self.d.tracks[k].art, 14), None => { ui.painter().rect_filled(a, 14.0, p.main); } }
            if on && cur.is_some() { if home && self.juke_shows() {
                // Scrolled away it is not in sight, so then it goes where it is on other pages.
                let gone = !ui.clip_rect().expand(1.0).contains_rect(a);
                if gone != self.juke.gone { self.juke.gone = gone; ui.ctx().request_repaint() }
                if !gone { self.juke.spot = Some(a) }
            } } else { ui.painter().text(a.center(), Align2::CENTER_CENTER, i::MUSIC_NOTE, ico_fill(54.0), if cur.is_some() { Color32::from_white_alpha(200) } else { p.faint }); }
            let x = a.right() + 24.0;
            let w = r.right() - x - 22.0;
            let (mut toggle, mut hold, mut skip) = (false, false, false);
            if let Some(k) = cur {
                let t = &self.d.tracks[k];
                text_l(ui.painter(), pos2(x, r.top() + 38.0), &t.title, font(23.0, W::D), p.text, w);
                text_l(ui.painter(), pos2(x, r.top() + 65.0), &format!("{}, added by {}", if t.by.is_empty() { "YouTube" } else { &t.by }, self.user(t.from).name.split(' ').next().unwrap_or("")), font(14.0, W::R), p.sub, w);
                let held = self.d.now.held.is_some();
                let pos = (crate::juke::at(&self.d.now) / 1000).min(if t.len > 0 { t.len as i64 } else { i64::MAX });
                let f = if t.len > 0 { pos as f32 / t.len as f32 } else { 0.0 };
                let n = (w / 7.0).max(1.0) as usize;
                for k in 0..n {
                    let live = if !held && p.motion { 0.35 + 0.65 * ((now * 3.0 + k as f32 * 0.7).sin() * (now * 1.7 + k as f32 * 0.31).cos()).abs() } else { 0.4 };
                    let h = 5.0 + 30.0 * live * (0.4 + 0.6 * (k as f32 * 0.53).sin().abs());
                    ui.painter().rect_filled(Rect::from_center_size(pos2(x + 2.0 + k as f32 * 7.0, r.top() + 104.0), vec2(3.5, h)), 1.7, if (k as f32 / n as f32) < f { p.accent } else { p.active });
                }
                if !held { art::animate(ui.ctx()) }
                ui.painter().text(pos2(x, r.top() + 138.0), Align2::LEFT_CENTER, fmt(pos), font(12.5, W::M), p.sub);
                if t.len > 0 { ui.painter().text(pos2(x + w, r.top() + 138.0), Align2::RIGHT_CENTER, fmt(t.len as i64), font(12.5, W::M), p.sub); }
                at(ui, UiBuilder::new().max_rect(Rect::from_min_size(pos2(x, r.top() + 152.0), vec2(w, 38.0))).layout(Layout::left_to_right(Align::Center)), |ui| {
                    toggle = btn_ex(ui, if on { Kind::Soft } else { Kind::Primary }, Some(if on { i::SIGN_OUT } else { i::HEADPHONES }), if on { "Leave" } else { "Listen" }, 0.0, 36.0, true).clicked();
                    if may { hold = icon_btn_ex(ui, if held { i::PLAY } else { i::PAUSE }, 36.0, if held { "Play for everyone" } else { "Pause for everyone" }, false, None).clicked(); skip = icon_btn_ex(ui, i::ARROW_RIGHT, 36.0, "Skip for everyone", false, None).clicked(); }
                });
            } else {
                text_l(ui.painter(), pos2(x, r.top() + 60.0), "Nothing on yet", font(23.0, W::D), p.text, w);
                let g = ui.painter().layout("Paste a link from YouTube or YouTube Music below and it starts by itself.".into(), font(14.5, W::R), p.sub, w);
                ui.painter().galley(pos2(x, r.top() + 82.0), g, p.sub);
                at(ui, UiBuilder::new().max_rect(Rect::from_min_size(pos2(x, r.top() + 152.0), vec2(w, 38.0))).layout(Layout::left_to_right(Align::Center)), |ui| toggle = btn_ex(ui, if on { Kind::Soft } else { Kind::Primary }, Some(if on { i::SIGN_OUT } else { i::HEADPHONES }), if on { "Leave" } else { "Listen" }, 0.0, 36.0, true).clicked());
            }
            // Who hears this right now.
            let y = r.bottom() - 30.0;
            for (k, u) in who.iter().take(6).enumerate() { let c = pos2(x + 12.0 + k as f32 * 19.0, y); ui.painter().circle_filled(c, 13.5, p.side); art::paint_avatar(ui.painter(), c, 11.5, self.user(*u).seed, 0, false); }
            let words = match who.len() { 0 => "Nobody is listening".to_owned(), 1 if on => "Only you so far".into(), 1 => format!("{} is listening", self.user(who[0]).name.split(' ').next().unwrap_or("")), n => format!("{n} listening") };
            text_l(ui.painter(), pos2(x + if who.is_empty() { 0.0 } else { 20.0 + who.len().min(6) as f32 * 19.0 }, y), &words, font(13.0, W::M), p.sub, w - 130.0);
            if toggle { let ctx = ui.ctx().clone(); self.tune(&ctx, if on { None } else { Some(conv) }) }
            if hold { let n = self.d.now; self.d.now = if n.held.is_some() { crate::world::Now { since: porchlight_core::now() - crate::juke::at(&n), held: None, ..n } } else { crate::world::Now { held: Some(crate::juke::at(&n)), ..n } } }
            if skip { self.next_song() }
            let bad = self.juke.trouble().map(str::to_owned);
            if on && let Some(e) = bad { ui.add_space(6.0); label(ui, if e.starts_with("YouTube") { e } else { format!("The player didn't start. It needs Microsoft Edge WebView2, which most Windows computers have. ({e})") }, 13.5, W::R, p.rose); }
            if on && !App::juke_works() { ui.add_space(6.0); label(ui, "The queue works here, but the player itself is only on Windows so far.", 13.5, W::R, p.sub); }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                label(ui, "Up next", 19.0, W::D, p.text);
                if may { ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut go = btn_ex(ui, Kind::Soft, Some(i::PLUS), if self.juke.busy { "Looking" } else { "Add" }, 0.0, 36.0, !self.juke.busy).clicked();
                    let w = (ui.available_width() - 8.0).clamp(140.0, 330.0);
                    let f = field(ui, "juke", self.s("juke"), "Paste a YouTube or YouTube Music link", Some(i::LINK), w);
                    go |= f.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if go && !self.juke.busy && !self.s("juke").trim().is_empty() { let ctx = ui.ctx().clone(); self.add_song(&ctx, conv) }
                }); }
            });
            ui.add_space(4.0);
            let mut order: Vec<usize> = (0..self.d.tracks.len()).filter(|k| Some(*k) != cur).collect();
            order.sort_by_key(|k| (-self.d.tracks[*k].votes, self.d.tracks[*k].at, self.d.tracks[*k].id));
            if order.is_empty() { ui.add_space(20.0); empty(ui, i::MUSIC_NOTE, "The queue is empty", "Add a few, then vote for the ones you want sooner.") }
            let (mut vote, mut del, mut again) = (None, None, None);
            let tidy = self.can(c, "Manage apps");
            for (n, k) in order.into_iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::hover());
                let t = &self.d.tracks[k];
                let bad = self.juke.bad.get(&t.vid);
                let bg = if resp.contains_pointer() { p.hover } else { p.main };
                ui.painter().rect_filled(r, 12.0, bg);
                art::paint_scene(ui.painter(), Rect::from_min_size(r.min + vec2(8.0, 8.0), Vec2::splat(46.0)), t.art, 9);
                if n == 0 && bad.is_none() { let b = Rect::from_center_size(r.min + vec2(31.0, 47.0), vec2(36.0, 15.0)); ui.painter().rect_filled(b, 5.0, p.accent); ui.painter().text(b.center(), Align2::CENTER_CENTER, "Next", font(10.5, W::B), p.accent_ink); }
                text_l(ui.painter(), r.left_center() + vec2(68.0, -9.0), &t.title, font(15.0, W::S), p.text, r.width() - 250.0);
                text_l(ui.painter(), r.left_center() + vec2(68.0, 11.0), &if let Some(w) = bad { w.clone() } else if t.len > 0 { format!("{} · {}", t.by, fmt(t.len as i64)) } else { t.by.clone() }, font(13.0, W::R), if bad.is_some() { p.rose } else { p.sub }, r.width() - if bad.is_some() { 330.0 } else { 250.0 });
                self.faces(ui.painter(), pos2(r.right() - 92.0, r.center().y), &[t.from], 12.0, bg);
                if (t.from == ME || tidy) && resp.contains_pointer() { at(ui, UiBuilder::new().id_salt(("jx", t.id)).max_rect(Rect::from_center_size(pos2(r.right() - 142.0, r.center().y), Vec2::splat(30.0))), |ui| if icon_btn_ex(ui, i::X, 30.0, "Take out", false, None).clicked() { del = Some(k) }); }
                if bad.is_some() { at(ui, UiBuilder::new().id_salt(("jb", t.id)).max_rect(Rect::from_center_size(pos2(r.right() - 206.0, r.center().y), vec2(66.0, 30.0))).layout(Layout::left_to_right(Align::Center)), |ui| { ui.spacing_mut().item_spacing.x = 4.0; if icon_btn_ex(ui, i::ARROW_CLOCKWISE, 30.0, "Try again", false, None).clicked() { again = Some(t.vid.clone()) } if icon_btn_ex(ui, i::ARROW_SQUARE_OUT, 30.0, "Open on YouTube", false, None).clicked() { let _ = open::that_detached(format!("https://www.youtube.com/watch?v={}", t.vid)); } }); }
                let b = Rect::from_center_size(pos2(r.right() - 42.0, r.center().y), vec2(66.0, 36.0));
                let v = named(ui.interact(b, ui.scope_id().with(("jv", t.id)), Sense::click()), Role::Button, "Vote").on_hover_cursor(CursorIcon::PointingHand);
                ui.painter().rect_filled(b, 10.0, if t.mine { p.accent } else if v.hovered() { p.active } else { p.raised });
                let col = if t.mine { p.accent_ink } else { p.text };
                ui.painter().text(b.left_center() + vec2(20.0, 0.0), Align2::CENTER_CENTER, i::CARET_UP, ico(16.0), col);
                ui.painter().text(b.left_center() + vec2(43.0, 0.0), Align2::CENTER_CENTER, t.votes.to_string(), font(15.0, W::B), col);
                let names: Vec<&str> = t.fans.iter().map(|u| self.user(*u).name.split(' ').next().unwrap_or("")).collect();
                if v.on_hover_text(if names.is_empty() { "Vote to hear it sooner".into() } else { format!("Wanted by {}", names.join(", ")) }).clicked() && may { vote = Some(k) }
            }
            if let Some(k) = vote { let t = &mut self.d.tracks[k]; t.mine = !t.mine; if t.mine { t.fans.push(ME); t.votes += 1 } else { t.fans.retain(|u| *u != ME); t.votes -= 1 } }
            if let Some(v) = again { self.juke.bad.remove(&v); }
            if let Some(k) = del { self.d.tracks.remove(k); }
        }));
    }
}
