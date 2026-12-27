//! Direct messages docked on the right: stretch the panel sideways, or shrink it to a bubble.
use crate::app::*;
use crate::art;
use crate::icons as i;
use crate::kit::*;
use crate::theme::*;
use eframe::egui::*;

impl App {
    fn dm_unread(&self) -> u32 { self.d.dms.iter().map(|d| d.unread).sum() }

    pub fn messages_button(&mut self, ui: &mut Ui) {
        let b = icon_btn_ex(ui, i::CHATS_CIRCLE, 32.0, "Messages", self.float.open, None);
        let n = self.dm_unread();
        if n > 0 { count_badge(ui.painter(), b.rect.right_top() + vec2(-7.0, 8.0), n, pal().rail) }
        if b.clicked() {
            if self.float.open && !self.float.bubble { self.float.open = false } else { self.float.open = true; self.float.bubble = false }
        }
    }

    /// Up to three conversations with something new, newest first.
    pub fn rail_dms(&self) -> Vec<usize> {
        let kept = self.float.kept.filter(|k| self.view() == View::Dm(*k));
        let mut v: Vec<usize> = (0..self.d.dms.len()).filter(|k| self.d.dms[*k].unread > 0 || kept == Some(*k)).collect();
        v.sort_by_key(|k| std::cmp::Reverse(self.last_in(*k).map(|m| (m.day == "Today", crate::views::chat::mins(&m.at))).unwrap_or_default()));
        // The open one must not be pushed out from under the pointer.
        if let Some(k) = kept && v.iter().position(|x| *x == k).is_some_and(|p| p > 2) { v.retain(|x| *x != k); v.insert(2, k) }
        v.truncate(3);
        v
    }

    pub fn message_bubble(&mut self, ctx: &Context) {
        if self.float.dm.is_some_and(|k| k >= self.d.dms.len()) { self.float.dm = None }
        if self.float.open && self.float.bubble { self.bubble(ctx, ctx.content_rect()) }
    }

    /// The panel's drag edge, laid over its neighbors so nothing else catches the pointer.
    pub fn messages_handle(&mut self, ui: &mut Ui) {
        if !self.float.open || self.float.bubble { return }
        let full = ui.ctx().content_rect();
        let max = (full.width() - self.rail_w - 254.0 - 400.0).max(340.0);
        let x = full.right() - self.msg_w.clamp(340.0, max);
        let r = Rect::from_min_max(pos2(x - 5.0, full.top() + 46.0), pos2(x + 5.0, full.bottom()));
        let h = named(ui.interact(r, Id::unique("msg_edge"), Sense::click_and_drag()), Role::Splitter, "Resize messages").on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
        if h.hovered() || h.dragged() { ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(3.0, r.height())), 1.5, pal().accent); }
        if h.dragged() && let Some(q) = h.interact_pointer_pos() { self.msg_w = (full.right() - q.x).clamp(340.0, max) }
        if h.double_clicked() { self.msg_w = if self.msg_w > 500.0 { 340.0 } else { max } }
    }

    /// Part of the window layout, so nothing is covered. Drag its left edge to resize.
    pub fn messages_panel(&mut self, ui: &mut Ui) {
        if !self.float.open || self.float.bubble { return }
        if self.float.dm.is_some_and(|k| k >= self.d.dms.len()) { self.float.dm = None }
        let p = pal();
        let max = (ui.available_width() - self.rail_w - 254.0 - 400.0).max(340.0);
        let w = self.msg_w.clamp(340.0, max);
        Panel::right("messages").exact_size(w).frame(Frame::new().fill(p.main).inner_margin(Margin { left: 0, right: 0, top: 6, bottom: 0 }))
            .show(ui, |ui| {
                let wide = ui.available_width() > 560.0;
                Panel::top("fl_head").exact_size(42.0).frame(Frame::new().inner_margin(Margin::symmetric(12, 0))).show_separator_line(false).show(ui, |ui| ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if self.float.dm.is_some() && !wide && icon_btn_ex(ui, i::ARROW_LEFT, 30.0, "All messages", false, None).clicked() { self.float.dm = None }
                    let title = self.float.dm.map(|k| self.dm_title(k)).unwrap_or("Messages".into());
                    let (r, _) = ui.allocate_exact_size(vec2((ui.available_width() - 104.0).max(40.0), 36.0), Sense::hover());
                    let mut x = r.left() + 5.0;
                    if let Some(k) = self.float.dm { art::paint_avatar(ui.painter(), pos2(x + 12.0, r.center().y), 12.0, self.user(self.d.dms[k].with[0]).seed, 0, false); x += 32.0 }
                    text_l(ui.painter(), pos2(x, r.center().y), &title, font(16.5, W::D), p.text, r.right() - x);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_btn_ex(ui, i::X, 30.0, "Close", false, None).clicked() { self.float.open = false }
                        if icon_btn_ex(ui, i::MINUS, 30.0, "Shrink to a bubble", false, None).clicked() { self.float.bubble = true }
                        if let Some(k) = self.float.dm { if icon_btn_ex(ui, i::ARROWS_OUT_SIMPLE, 30.0, "Open in the main window", false, None).clicked() { self.go(View::Dm(k)); self.float.open = false } }
                        else if icon_btn_ex(ui, i::PLUS, 30.0, "New message", false, None).clicked() { self.modal = Modal_::NewDm }
                    });
                }));
                let some = !self.d.dms.is_empty();
                if wide && some {
                    Panel::left("fl_list").default_size(216.0).size_range(170.0..=300.0).resizable(true).frame(Frame::new().fill(p.side).corner_radius(11).inner_margin(Margin::same(6))).show_separator_line(false).show(ui, |ui| self.float_list(ui, p.side));
                }
                CentralPanel::no_frame().show(ui, |ui| match self.float.dm {
                    Some(k) => {
                        if self.d.dms[k].unread > 0 { self.seen(View::Dm(k)) }
                        self.salt = 1;
                        self.chat_column(ui, View::Dm(k), true);
                        self.salt = 0;
                    }
                    None if wide && some => empty(ui, i::CHATS_CIRCLE, "Pick someone", "Your conversation opens here."),
                    None => self.float_list(ui, p.main),
                });
            });
    }

    /// Where conversations would be. The way to the first one starts with a friend.
    pub fn no_messages(&mut self, ui: &mut Ui, top: f32) {
        let alone = self.d.friends.is_empty();
        let (body, ask) = if alone { ("Add a friend, and what you write to each other shows up here.", (i::USER_PLUS, "Add a friend")) } else { ("Start with a friend or a group.", (i::PLUS, "New message")) };
        if empty_ask(ui, top, i::CHATS_CIRCLE, "No messages yet", body, Some(ask)) { if alone { *self.i("friends") = 2; self.go(View::Friends); ui.memory_mut(|m| m.request_focus(Id::unique("fq"))) } else { self.modal = Modal_::NewDm } }
    }

    fn float_list(&mut self, ui: &mut Ui, base: Color32) {
        if self.d.dms.is_empty() { return self.no_messages(ui, 46.0) }
        ScrollArea::vertical().id_salt("fl_scroll").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let mut order: Vec<usize> = (0..self.d.dms.len()).collect();
            order.sort_by_key(|k| self.d.dms[*k].unread == 0);
            for k in order {
                let r = self.dm_row(ui, k, self.float.dm == Some(k), base);
                r.context_menu(|ui| self.dm_menu(ui, k));
                if r.clicked() { self.float.dm = Some(k); self.to_end(View::Dm(k)) }
            }
        });
    }

    fn bubble(&mut self, ctx: &Context, scr: Rect) {
        let p = pal();
        let size = 62.0;
        let lim = scr.shrink(6.0);
        let at = self.float.at.unwrap_or(pos2(scr.right() - 86.0, scr.bottom() - 170.0));
        let at = pos2(at.x.clamp(lim.left(), lim.right() - size), at.y.clamp(lim.top(), lim.bottom() - size));
        let at = self.beside_juke(Rect::from_min_size(at, Vec2::splat(size)), lim);
        Area::new(Id::unique("chat_bubble")).order(Order::Foreground).movable(false).current_pos(at).show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click_and_drag());
            let resp = named(resp, Role::Button, "Open messages").on_hover_and_drag_cursor(CursorIcon::Grab);
            ui.painter().circle_filled(r.center() + vec2(0.0, 3.0), 31.0, Color32::from_black_alpha(60));
            ui.painter().circle_filled(r.center(), 29.0, if resp.hovered() { p.accent } else { p.raised });
            match self.float.dm {
                Some(k) => art::paint_avatar(ui.painter(), r.center(), 26.0, self.user(self.d.dms[k].with[0]).seed, 0, false),
                None => { ui.painter().text(r.center(), Align2::CENTER_CENTER, i::CHATS_CIRCLE, ico_fill(28.0), if resp.hovered() { p.accent_ink } else { p.accent_text() }); }
            }
            let n = self.dm_unread();
            if n > 0 { count_badge(ui.painter(), r.right_top() + vec2(-9.0, 9.0), n, p.main) }
            if resp.dragged() { self.float.at = Some(at + resp.drag_delta()) }
            if resp.clicked() { self.float.bubble = false; if let Some(k) = self.float.dm { self.to_end(View::Dm(k)) } }
            resp.context_menu(|ui| if menu_item(ui, i::X, "Hide bubble", "", false).clicked() { self.float.open = false });
        });
    }
}
