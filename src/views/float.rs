//! Floating direct messages: a window you can move and stretch, or shrink to a bubble.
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

    pub fn float_chat(&mut self, ctx: &Context) {
        if !self.float.open { return }
        let p = pal();
        let scr = ctx.content_rect();
        if self.float.dm.is_some_and(|k| k >= self.d.dms.len()) { self.float.dm = None }
        if self.float.bubble { return self.bubble(ctx, scr) }
        let frame = Frame::new().fill(p.main).stroke(Stroke::new(1.0, p.line)).corner_radius(16).inner_margin(Margin::same(6)).shadow(Shadow { offset: [0, 12], blur: 40, spread: 0, color: Color32::from_black_alpha(if p.dark { 130 } else { 60 }) });
        Window::new("Messages").id(Id::unique("float_chat")).title_bar(false).resizable(true).frame(frame)
            .default_pos(pos2(scr.right() - 400.0, scr.top() + 56.0)).default_size(vec2(368.0, 500.0)).min_size(vec2(300.0, 330.0)).max_size(scr.size() - vec2(40.0, 60.0)).constrain_to(scr)
            .show(ctx, |ui| {
                let wide = ui.available_width() > 560.0;
                Panel::top("fl_head").exact_size(42.0).frame(Frame::new().inner_margin(Margin::symmetric(6, 0))).show_separator_line(false).show(ui, |ui| ui.horizontal_centered(|ui| {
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
                if wide {
                    Panel::left("fl_list").default_size(216.0).size_range(170.0..=300.0).resizable(true).frame(Frame::new().fill(p.side).corner_radius(11).inner_margin(Margin::same(6))).show_separator_line(false).show(ui, |ui| self.float_list(ui, p.side));
                }
                CentralPanel::no_frame().show(ui, |ui| match self.float.dm {
                    Some(k) => {
                        self.d.dms[k].unread = 0;
                        self.salt = 1;
                        self.chat_column(ui, View::Dm(k), true);
                        self.salt = 0;
                    }
                    None if wide => empty(ui, i::CHATS_CIRCLE, "Pick someone", "Your conversation opens here."),
                    None => self.float_list(ui, p.main),
                });
            });
    }

    fn float_list(&mut self, ui: &mut Ui, base: Color32) {
        ScrollArea::vertical().id_salt("fl_scroll").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let mut order: Vec<usize> = (0..self.d.dms.len()).collect();
            order.sort_by_key(|k| self.d.dms[*k].unread == 0);
            for k in order {
                if self.dm_row(ui, k, self.float.dm == Some(k), base).clicked() { self.float.dm = Some(k); self.scroll_down = true }
            }
        });
    }

    fn bubble(&mut self, ctx: &Context, scr: Rect) {
        let p = pal();
        let size = 62.0;
        let lim = scr.shrink(6.0);
        let at = self.float.at.unwrap_or(pos2(scr.right() - 86.0, scr.bottom() - 170.0));
        let at = pos2(at.x.clamp(lim.left(), lim.right() - size), at.y.clamp(lim.top(), lim.bottom() - size));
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
            if resp.clicked() { self.float.bubble = false; self.scroll_down = true }
            resp.context_menu(|ui| if menu_item(ui, i::X, "Hide bubble", "", false).clicked() { self.float.open = false });
        });
    }
}
