//! Small widget kit shared by every screen.
use crate::art;
use crate::data::{Community, Cosmetics, Status, User};
use crate::icons as i;
use crate::theme::*;
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::*;
use std::sync::Arc;

pub fn label(ui: &mut Ui, s: impl Into<String>, size: f32, w: W, col: Color32) -> Response {
    ui.add(Label::new(t(s, size, w, col)))
}

/// One line of text, ellipsized to `max_w`.
pub fn line(p: &Painter, s: &str, f: FontId, col: Color32, max_w: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(s.replace('\n', " "), TextFormat::simple(f, col));
    job.wrap = TextWrapping { max_width: max_w.max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    p.layout_job(job)
}

/// Paint ellipsized text, vertically centered on `at`. Returns its width.
/// One line around a point.
pub fn text_c(p: &Painter, at: Pos2, s: &str, f: FontId, col: Color32, max_w: f32) { let g = line(p, s, f, col, max_w); p.galley(at - g.size() * 0.5, g, col); }
pub fn text_l(p: &Painter, at: Pos2, s: &str, f: FontId, col: Color32, max_w: f32) -> f32 {
    let g = line(p, s, f, col, max_w);
    let w = g.size().x;
    p.galley(pos2(at.x, at.y - g.size().y * 0.5), g, col);
    w
}

pub fn named(r: Response, role: Role, name: &str) -> Response { named_if(r, true, role, name) }
fn named_if(r: Response, can: bool, role: Role, name: &str) -> Response {
    r.widget_info(|| WidgetInfo::labeled(role, can, name));
    crate::shots::drawn(name, r.rect);
    r
}

fn focus_ring(ui: &Ui, r: &Response, cr: impl Into<CornerRadius>) {
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect.expand(2.0), cr, Stroke::new(2.0, pal().accent), StrokeKind::Outside);
    }
}

pub fn icon_btn_ex(ui: &mut Ui, icon: &str, size: f32, tip: &str, on: bool, tint: Option<Color32>) -> Response { icon_btn_any(ui, true, icon, size, tip, on, tint) }

/// One that may have nothing to do right now. Then it is dim, does not light up under the pointer and takes no clicks.
pub fn icon_btn_if(ui: &mut Ui, can: bool, icon: &str, size: f32, tip: &str) -> Response { icon_btn_any(ui, can, icon, size, tip, false, if can { None } else { Some(alpha(pal().sub, 0.4)) }) }

fn icon_btn_any(ui: &mut Ui, can: bool, icon: &str, size: f32, tip: &str, on: bool, tint: Option<Color32>) -> Response {
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), if can { Sense::click() } else { Sense::hover() });
    let r = named_if(r, can, Role::Button, tip);
    let r = if can { r.on_hover_cursor(CursorIcon::PointingHand) } else { r };
    let h = ui.ctx().animate_bool_with_time(r.id, r.hovered() && can, 0.10);
    if h > 0.0 || on {
        ui.painter().rect_filled(rect, size * 0.28, if on { p.active } else { alpha(p.active, h) });
    }
    focus_ring(ui, &r, 10);
    let col = tint.unwrap_or(if on { p.accent_text() } else { mix(p.sub, p.text, h) });
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, if on { ico_fill(size * 0.6) } else { ico(size * 0.6) }, col);
    if tip.is_empty() { r } else { r.on_hover_text(tip) }
}

/// An icon on a button as wide as its place. `off` is for something that is switched off and should be noticed.
pub fn slab(ui: &mut Ui, size: Vec2, icon: &str, tip: &str, on: bool, off: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = named(resp, Role::Button, tip).on_hover_cursor(CursorIcon::PointingHand);
    slab_part(ui, r, &resp, (size.y * 0.28) as u8, icon, size.y * 0.56, on, off, true);
    resp.on_hover_text(tip)
}
/// The same with an arrow at its right, which is a button of its own and leads to the choices. Without `solid` the
/// button only shows under the pointer, and without room there is no arrow. Returns where all of it is, the button, and the arrow.
pub fn split_slab(ui: &mut Ui, size: Vec2, arrow: f32, icon: &str, tips: (&str, &str), off: bool, solid: bool) -> (Rect, Response, Response) {
    let (all, _) = ui.allocate_exact_size(size, Sense::hover());
    let (a, b) = all.split_left_right_at_x(all.right() - arrow);
    let id = ui.scope_id().with(("split", tips.1));
    let one = |r: Rect, id: Id, tip: &str| named(ui.interact(r, id, Sense::click()), Role::Button, tip).on_hover_cursor(CursorIcon::PointingHand);
    let (main, more) = (one(a, id, tips.0), one(b, id.with("more"), tips.1));
    let k = (size.y * 0.28) as u8;
    let end = if arrow > 0.0 { 0 } else { k };
    slab_part(ui, a, &main, CornerRadius { nw: k, sw: k, ne: end, se: end }, icon, size.y * 0.56, false, off, solid);
    if arrow > 0.0 { slab_part(ui, b, &more, CornerRadius { nw: 0, sw: 0, ne: k, se: k }, i::CARET_DOWN, 11.0, false, false, solid) }
    if solid && arrow > 0.0 { ui.painter().vline(b.left(), b.y_range().shrink(size.y * 0.25), Stroke::new(1.0, pal().line)); }
    (all, main.on_hover_text(tips.0), more.on_hover_text(tips.1))
}
fn slab_part(ui: &Ui, r: Rect, resp: &Response, cr: impl Into<CornerRadius>, icon: &str, size: f32, on: bool, off: bool, solid: bool) {
    let p = pal();
    let cr = cr.into();
    let h = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.10);
    let rest = if on { p.active } else if off { mix(p.raised, p.rose, 0.16) } else { mix(p.raised, p.active, 0.7) };
    let hot = if off { mix(p.raised, p.rose, 0.26) } else { p.active };
    ui.painter().rect_filled(r, cr, if solid { mix(rest, hot, h) } else { alpha(hot, h) });
    focus_ring(ui, resp, cr);
    let col = if off { p.rose } else if on { p.accent_text() } else { mix(p.sub, p.text, if solid { h } else { 1.0 }) };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, if on || off { ico_fill(size) } else { ico(size) }, col);
}

pub fn icon_btn(ui: &mut Ui, icon: &str, tip: &str) -> Response {
    icon_btn_ex(ui, icon, 32.0, tip, false, None)
}

impl Palette {
    /// Accent that stays readable as text on the current surfaces.
    pub fn accent_text(&self) -> Color32 {
        if self.dark {
            if luma(self.accent) < 0.4 { mix(self.accent, Color32::WHITE, 0.45) } else { self.accent }
        } else {
            mix(self.accent, Color32::from_rgb(54, 22, 0), 0.55)
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Soft,
    Ghost,
    Danger,
}

pub fn btn_ex(ui: &mut Ui, kind: Kind, icon: Option<&str>, text: &str, min_w: f32, h: f32, enabled: bool) -> Response {
    let p = pal();
    let g = ui.painter().layout_no_wrap(text.to_owned(), font(if h < 32.0 { 13.0 } else { 14.0 }, W::S), Color32::PLACEHOLDER);
    let iw = if icon.is_some() { 22.0 } else { 0.0 };
    let pad = if h < 32.0 { 11.0 } else { 15.0 };
    let w = (g.size().x + iw + pad * 2.0).max(min_w);
    let (rect, r) = ui.allocate_exact_size(vec2(w, h), if enabled { Sense::click() } else { Sense::hover() });
    let r = named(r, Role::Button, text);
    let r = if enabled { r.on_hover_cursor(CursorIcon::PointingHand) } else { r };
    let hov = ui.ctx().animate_bool_with_time(r.id, r.hovered() && enabled, 0.10);
    let (bg, fg) = match kind {
        Kind::Primary => (mix(p.accent, Color32::WHITE, 0.14 * hov), p.accent_ink),
        Kind::Soft => (mix(p.raised, p.active, if p.dark { hov } else { 0.35 + 0.65 * hov }), p.text),
        Kind::Ghost => (alpha(p.active, hov), mix(p.sub, p.text, hov)),
        Kind::Danger => (mix(alpha(p.rose, 0.18), p.rose, hov), mix(p.rose, ink_on(p.rose), hov)),
    };
    let a = if enabled { 1.0 } else { 0.45 };
    let nudge = if r.is_pointer_button_down_on() { 1.0 } else { 0.0 };
    let rect2 = rect.translate(vec2(0.0, nudge));
    ui.painter().rect_filled(rect2, 9.0, alpha(bg, a));
    focus_ring(ui, &r, 11);
    let x0 = rect2.center().x - (g.size().x + iw) * 0.5;
    if let Some(ic) = icon {
        ui.painter().text(pos2(x0 + 8.0, rect2.center().y), Align2::CENTER_CENTER, ic, ico(17.0), alpha(fg, a));
    }
    let y = rect2.center().y - g.size().y * 0.5;
    ui.painter().galley_with_override_text_color(pos2(x0 + iw, y), g, alpha(fg, a));
    r
}

pub fn btn(ui: &mut Ui, kind: Kind, icon: Option<&str>, text: &str) -> Response {
    btn_ex(ui, kind, icon, text, 0.0, 36.0, true)
}

pub fn btn_s(ui: &mut Ui, kind: Kind, icon: Option<&str>, text: &str) -> Response {
    btn_ex(ui, kind, icon, text, 0.0, 29.0, true)
}

pub fn toggle(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    let p = pal();
    let (rect, mut r) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r.widget_info(|| WidgetInfo::selected(Role::Switch, true, *on, name));
    let k = ui.ctx().animate_bool_with_time(r.id, *on, 0.14);
    ui.painter().rect_filled(rect, 12.0, mix(p.active, p.accent, k));
    ui.painter().rect_stroke(rect, 12.0, Stroke::new(1.0, mix(p.faint, p.accent, k)), StrokeKind::Inside);
    let cx = rect.left() + 12.0 + 18.0 * k;
    ui.painter().circle_filled(pos2(cx, rect.center().y), 8.0, mix(p.sub, p.accent_ink, k));
    focus_ring(ui, &r, 14);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn seg(ui: &mut Ui, id: &str, cur: &mut usize, opts: &[&str]) -> bool {
    let p = pal();
    let mut changed = false;
    let ws: Vec<f32> = opts.iter().map(|o| ui.painter().layout_no_wrap((*o).into(), font(13.5, W::S), p.text).size().x + 26.0).collect();
    let (rect, _) = ui.allocate_exact_size(vec2(ws.iter().sum::<f32>() + 6.0, 34.0), Sense::hover());
    ui.painter().rect_filled(rect, 10.0, if p.dark { p.rail } else { p.active });
    let mut x = rect.left() + 3.0;
    for (k, o) in opts.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(ws[k], 28.0));
        x += ws[k];
        let resp = ui.interact(r, ui.scope_id().with((id, k)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, *cur == k, *o));
        if resp.clicked() && *cur != k {
            *cur = k;
            changed = true;
        }
        let on = *cur == k;
        if on {
            ui.painter().rect_filled(r, 8.0, if p.dark { p.active } else { p.raised });
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, *o, font(13.5, W::S), if on || resp.hovered() { p.text } else { p.sub });
    }
    changed
}

pub fn slider(ui: &mut Ui, v: &mut f32, range: std::ops::RangeInclusive<f32>, width: f32, name: &str) -> Response {
    let p = pal();
    let (rect, mut r) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click_and_drag());
    let (a, b) = (*range.start(), *range.end());
    if let Some(q) = r.interact_pointer_pos() {
        *v = a + ((q.x - rect.left() - 8.0) / (rect.width() - 16.0)).clamp(0.0, 1.0) * (b - a);
        r.mark_changed();
    }
    if r.has_focus() {
        let d = ui.input(|s| s.num_presses(Key::ArrowRight) as f32 - s.num_presses(Key::ArrowLeft) as f32);
        if d != 0.0 {
            *v = (*v + d * (b - a) / 20.0).clamp(a, b);
            r.mark_changed();
        }
    }
    r.widget_info(|| WidgetInfo::slider(true, *v as f64, name));
    let k = ((*v - a) / (b - a)).clamp(0.0, 1.0);
    let y = rect.center().y;
    let x = rect.left() + 8.0 + k * (rect.width() - 16.0);
    let bar = |x0: f32, x1: f32| Rect::from_min_max(pos2(x0, y - 3.0), pos2(x1, y + 3.0));
    ui.painter().rect_filled(bar(rect.left(), rect.right()), 3.0, p.active);
    ui.painter().rect_filled(bar(rect.left(), x), 3.0, p.accent);
    ui.painter().circle_filled(pos2(x, y), if r.hovered() || r.dragged() { 9.0 } else { 8.0 }, p.accent);
    ui.painter().circle_filled(pos2(x, y), 3.5, p.accent_ink);
    focus_ring(ui, &r, 8);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// Put the cursor in an empty box when a dialog opens and nothing else has it.
pub fn first(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug, empty: bool) { ui.memory_mut(|m| if empty && m.focused().is_none() { m.request_focus(Id::unique(id)) }) }

pub fn field(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, v: &mut String, hint: &str, icon: Option<&str>, w: f32) -> Response {
    let p = pal();
    let id = Id::unique(id);
    let focus = ui.memory(|m| m.has_focus(id));
    let inner = Frame::new()
        .fill(if p.dark { p.rail } else { p.raised })
        .stroke(Stroke::new(1.0, if focus { p.accent } else { p.line }))
        .corner_radius(9)
        .inner_margin(Margin::symmetric(10, 0))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(vec2(w - 20.0, 34.0), Layout::left_to_right(Align::Center), |ui| {
                ui.set_height(34.0);
                ui.spacing_mut().item_spacing.x = 7.0;
                let mut rest = w - 20.0;
                if let Some(ic) = icon {
                    ui.label(crate::theme::ic(ic, 16.0, p.faint));
                    rest -= 24.0;
                }
                ui.add(TextEdit::singleline(v).id(id).frame(Frame::NONE).desired_width(rest).font(font(14.0, W::R)).text_color(p.text).hint_text(t(hint, 14.0, W::R, p.faint)))
            })
            .inner
        });
    inner.inner
}

pub fn area_field(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, v: &mut String, hint: &str, rows: usize, w: f32) -> Response {
    let p = pal();
    Frame::new()
        .fill(if p.dark { p.rail } else { p.raised })
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(9)
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| ui.add(TextEdit::multiline(v).id(Id::unique(id)).frame(Frame::NONE).desired_rows(rows).desired_width(w - 20.0).font(font(14.0, W::R)).text_color(p.text).hint_text(t(hint, 14.0, W::R, p.faint))))
        .inner
}

pub fn pill(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) -> Response {
    let g = ui.painter().layout_no_wrap(text.to_owned(), font(11.5, W::S), fg);
    let (rect, r) = ui.allocate_exact_size(g.size() + vec2(14.0, 6.0), Sense::hover());
    ui.painter().rect_filled(rect, 7.0, bg);
    ui.painter().galley(rect.center() - g.size() * 0.5, g, fg);
    r
}

pub fn count_badge(p: &Painter, center: Pos2, n: u32, ring: Color32) {
    let pl = pal();
    let s = if n > 99 { "99+".into() } else { n.to_string() };
    let g = p.layout_no_wrap(s, font(11.0, W::B), ink_on(pl.rose));
    let r = Rect::from_center_size(center, vec2((g.size().x + 10.0).max(17.0), 17.0));
    p.rect_filled(r.expand(2.5), 11.0, ring);
    p.rect_filled(r, 8.5, pl.rose);
    p.galley(r.center() - g.size() * 0.5, g, pl.text);
}

/// Widest a menu gets. Context menus would otherwise fill their default area.
pub const MENU_W: f32 = 208.0;

pub fn menu_item(ui: &mut Ui, icon: &str, text: &str, hint: &str, danger: bool) -> Response { menu_item_w(ui, MENU_W, icon, text, hint, danger) }
pub fn menu_item_w(ui: &mut Ui, widest: f32, icon: &str, text: &str, hint: &str, danger: bool) -> Response {
    let p = pal();
    let w = ui.available_width().clamp(150.0, widest);
    let (rect, r) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
    let r = named(r, Role::MenuItem, text).on_hover_cursor(CursorIcon::PointingHand);
    let col = if danger { p.rose } else if r.hovered() { p.text } else { p.sub };
    if r.hovered() || r.has_focus() {
        ui.painter().rect_filled(rect, 7.0, if danger { alpha(p.rose, 0.16) } else { p.active });
    }
    ui.painter().text(pos2(rect.left() + 18.0, rect.center().y), Align2::CENTER_CENTER, icon, ico(17.0), col);
    text_l(ui.painter(), pos2(rect.left() + 36.0, rect.center().y), text, font(13.5, W::M), if danger { p.rose } else { p.text }, w - 42.0 - if hint.is_empty() { 0.0 } else { 50.0 });
    if !hint.is_empty() {
        ui.painter().text(pos2(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, hint, font(12.0, W::M), p.faint);
    }
    if r.clicked() {
        ui.close();
    }
    r
}

pub fn menu_sep(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().clamp(150.0, MENU_W), 7.0), Sense::hover());
    ui.painter().hline(r.x_range().shrink(6.0), r.center().y, Stroke::new(1.0, pal().line));
}

/// Full width clickable row. Paint into the returned rect.
pub fn row(ui: &mut Ui, h: f32, selected: bool, name: &str) -> (Rect, Response) {
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let r = named(r, Role::Button, name).on_hover_cursor(CursorIcon::PointingHand);
    let k = ui.ctx().animate_bool_with_time(r.id.with("h"), r.hovered(), 0.08);
    if selected {
        ui.painter().rect_filled(rect, 8.0, p.active);
    } else if k > 0.0 {
        ui.painter().rect_filled(rect, 8.0, alpha(p.hover, k));
    }
    focus_ring(ui, &r, 9);
    (rect, r)
}

pub fn card(ui: &mut Ui, pad: i8, add: impl FnOnce(&mut Ui)) -> Response {
    let p = pal();
    Frame::new().fill(p.raised).stroke(Stroke::new(1.0, p.line)).corner_radius(12).inner_margin(Margin::same(pad)).show(ui, add).response
}

pub fn hline(ui: &mut Ui, gap: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), gap), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, pal().line));
}

pub fn empty(ui: &mut Ui, icon: &str, title: &str, body: &str) { empty_ask(ui, 46.0, icon, title, body, None); }
/// The same, this far down, and with a button for what would fill it. True when that was clicked.
pub fn empty_ask(ui: &mut Ui, top: f32, icon: &str, title: &str, body: &str, ask: Option<(&str, &str)>) -> bool {
    let p = pal();
    ui.vertical_centered(|ui| {
        ui.add_space(top);
        let (r, _) = ui.allocate_exact_size(vec2(64.0, 74.0), Sense::hover());
        ui.painter().rect_filled(r, art::arch(64.0), p.active);
        ui.painter().text(r.center() + vec2(0.0, 4.0), Align2::CENTER_CENTER, icon, ico_fill(28.0), p.accent_text());
        ui.add_space(8.0);
        label(ui, title, 17.0, W::B, p.text);
        ui.allocate_ui(vec2(300.0_f32.min(ui.available_width()), 0.0), |ui| {
            ui.vertical_centered(|ui| label(ui, body, 14.0, W::R, p.sub));
        });
        ask.is_some_and(|(icon, text)| { ui.add_space(10.0); btn(ui, Kind::Soft, Some(icon), text).clicked() })
    }).inner
}

pub fn status_color(s: Status) -> Color32 {
    let p = pal();
    match s {
        Status::Online => p.leaf,
        Status::Idle => p.accent,
        Status::Busy => p.rose,
        Status::Offline => p.faint,
    }
}

/// Each status has its own shape as well as its own color.
pub fn status_dot(p: &Painter, c: Pos2, r: f32, s: Status, ring: Color32) {
    let col = status_color(s);
    p.circle_filled(c, r + 2.0, ring);
    match s {
        Status::Online => { p.circle_filled(c, r, col); }
        Status::Idle => { p.circle_filled(c, r, col); p.circle_filled(c - Vec2::splat(r * 0.45), r * 0.72, ring); }
        Status::Busy => { p.circle_filled(c, r, col); p.rect_filled(Rect::from_center_size(c, vec2(r * 1.2, r * 0.44)), 1.0, ring); }
        Status::Offline => { p.circle_stroke(c, r - 1.0, Stroke::new(2.0, col)); }
    }
}

pub fn avatar(p: &Painter, c: Pos2, r: f32, u: &User, ring: Option<Color32>) {
    art::paint_avatar(p, c, r, u.seed, u.look.frame, u.look.animated);
    if let Some(bg) = ring {
        status_dot(p, c + Vec2::splat(r * 0.72), (r * 0.24).max(4.0), u.status, bg);
    }
}

pub const EFFECTS: [&str; 6] = ["None", "Gradient", "Lamp glow", "Wave", "Shimmer", "Flicker"];

/// The lettering someone picked for their name.
pub fn name_font(size: f32, l: &Cosmetics) -> FontId {
    let (_, family) = NAME_FONTS[l.font as usize % NAME_FONTS.len()];
    FontId::new(match l.font { 2 => size * 0.95, 3 => size * 0.82, 4 => size * 1.18, 5 => size * 0.80, _ => size }, fam(family))
}

/// Display name with the person's own font, colors and effect. Returns the width used.
pub fn fancy(p: &Painter, at: Pos2, s: &str, size: f32, l: &Cosmetics, base: Color32, max_w: f32) -> f32 {
    let pl = pal();
    let f = name_font(size, l);
    let size = f.size;
    if l.effect == 0 {
        return text_l(p, at, s, f, base, max_w);
    }
    let readable = |c: Color32| if pl.dark { if luma(c) < 0.45 { mix(c, Color32::WHITE, 0.4) } else { c } } else if luma(c) > 0.45 { mix(c, Color32::BLACK, 0.45) } else { c };
    let (a, b) = (readable(l.c1), readable(l.c2));
    // In lists and chats a name moves while the pointer is on it, and on a profile always.
    let near = || p.ctx().input(|i| i.pointer.hover_pos()).is_some_and(|q| Rect::from_min_size(at - vec2(4.0, size * 0.8), vec2(max_w.min(size * 0.62 * s.chars().count() as f32 + 8.0), size * 1.6)).contains(q));
    let moves = l.effect > 1 && pl.motion && art::awake(p.ctx()) && (size >= 20.0 || near());
    let tm = if moves { art::now(p.ctx()) } else { 0.0 };
    if moves { art::animate(p.ctx()); }
    if l.effect == 2 {
        let g = 0.28 + 0.16 * (tm * 2.0).sin();
        let gal = line(p, s, f.clone(), alpha(a, g), max_w);
        for k in 0..8 {
            let d = Vec2::angled(k as f32 * 0.785) * 1.9;
            p.galley(pos2(at.x, at.y - gal.size().y * 0.5) + d, gal.clone(), a);
        }
        return text_l(p, at, s, f, mix(a, if pl.dark { Color32::WHITE } else { a }, 0.35), max_w);
    }
    let n = s.chars().count().max(2) as f32 - 1.0;
    let mut x = at.x;
    for (k, ch) in s.chars().enumerate() {
        let u = k as f32 / n;
        let (col, dy) = match l.effect {
            1 => (mix(a, b, u), 0.0),
            3 => (mix(a, b, u), (tm * 4.0 + k as f32 * 0.6).sin() * size * 0.09),
            4 => { let d = (u - (tm * 0.5).fract() * 1.6 + 0.3).abs(); (mix(mix(a, b, u), if pl.dark { Color32::WHITE } else { Color32::BLACK }, (1.0 - d * 5.0).clamp(0.0, 0.85)), 0.0) }
            _ => { let q = ((tm * 9.0 + k as f32 * 1.7).sin() * (tm * 5.3 + k as f32).cos()).abs(); (mix(a, b, u).gamma_multiply(0.62 + 0.38 * (1.0 - q * q)), 0.0) }
        };
        let g = p.layout_no_wrap(ch.to_string(), f.clone(), col);
        if x + g.size().x > at.x + max_w { break; }
        let w = g.size().x;
        p.galley(pos2(x, at.y - g.size().y * 0.5 + dy), g, col);
        x += w;
    }
    x - at.x
}

/// As much of a name as there is room for, and whether that is all of it.
pub fn fitting(p: &Painter, s: &str, f: &FontId, max_w: f32) -> (String, bool) {
    let wide = |c: char| p.layout_no_wrap(c.to_string(), f.clone(), Color32::PLACEHOLDER).size().x;
    if s.chars().map(wide).sum::<f32>() <= max_w { return (s.to_owned(), true) }
    let mut left = max_w - wide('…');
    let some: String = s.chars().take_while(|c| { left -= wide(*c); left >= 0.0 }).collect();
    (some.trim_end().to_owned() + "…", false)
}

thread_local! { static PEOPLE: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(vec![]) }; }
/// Everyone who can be mentioned, so real mentions can be told from stray @ signs.
pub fn set_people(list: impl ExactSizeIterator<Item = String>) { PEOPLE.with(|p| if p.borrow().len() != list.len() { *p.borrow_mut() = list.collect() }) }
pub fn is_person(at: &str) -> bool { at.strip_prefix('@').is_some_and(|h| h == "everyone" || PEOPLE.with(|p| p.borrow().iter().any(|x| x.eq_ignore_ascii_case(h)))) }

/// Emoji sit in the text as blank characters from here on, one per emoji.
const EMO: u32 = 0xF0000;
/// Selected text with those characters turned back into names.
pub fn plain(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '\u{2009}')).fold(String::with_capacity(s.len()), |mut o, c| {
        match (c as u32).checked_sub(EMO).and_then(|k| crate::emoji_table::EMOJI.get(k as usize)) { Some(e) => { o.push(':'); o += e.0; o.push(':') } None => o.push(c) }
        o
    })
}

/// Paint text that can be selected by dragging, across messages too. The pointer stays an arrow.
pub fn pickable(ui: &Ui, r: &Response, at: Pos2, g: Arc<Galley>, col: Color32) {
    let mut r = r.clone();
    // Only the main button selects, so a right-click keeps what is already selected.
    if ui.input(|i| [PointerButton::Secondary, PointerButton::Middle, PointerButton::Extra1, PointerButton::Extra2].iter().any(|b| i.pointer.button_down(*b) || i.pointer.button_released(*b))) {
        use eframe::egui::response::Flags as F;
        if r.contains_pointer() { r.flags |= F::HOVERED }
        r.flags -= F::CONTAINS_POINTER | F::IS_POINTER_BUTTON_DOWN_ON | F::CLICKED | F::DRAGGED | F::DRAG_STARTED;
    }
    // A press on something lying over the text, like a button, is not the start of a selection.
    if ui.input(|i| i.pointer.primary_pressed()) {
        if r.is_pointer_button_down_on() { let t = ui.input(|i| i.time); ui.data_mut(|d| d.insert_temp(Id::unique("picking"), t)); }
        else { r.flags -= eframe::egui::response::Flags::CONTAINS_POINTER }
    }
    eframe::egui::text_selection::LabelSelectionState::label_text_selection(ui, &r, at, g, col, Stroke::NONE);
    if r.hovered() { ui.ctx().set_cursor_icon(CursorIcon::Default) }
}

/// Where the first word of a text ends. Its first letter always belongs to it.
fn word_end(s: &str) -> usize { let n = s.chars().next().map_or(0, |c| c.len_utf8()); s[n..].find([' ', '\n', '*', '~', '`']).map_or(s.len(), |e| e + n) }

/// A whole message: quoted lines, numbered lines and plain ones. `quotes` says which message each
/// quoted passage came from. Clicking one returns "jump:" and that message's number.
pub fn body(ui: &mut Ui, s: &str, size: f32, col: Color32, me: &str, quotes: &[(String, usize)]) -> Option<String> {
    let p = pal();
    let mut hit = None;
    let lines: Vec<&str> = s.trim_end().split('\n').collect();
    let gap = std::mem::take(&mut ui.spacing_mut().item_spacing.y);
    let mut k = 0;
    while k < lines.len() {
        let ln = lines[k];
        if ln.starts_with("> ") {
            // A new name starts a new quote.
            let mut e = k + 1;
            while e < lines.len() && lines[e].starts_with("> ") && !(lines[e].starts_with("> **") && lines[e].ends_with("**")) { e += 1 }
            let text = lines[k..e].join("\n");
            let to = quotes.iter().find(|q| q.0 == text).map(|q| q.1);
            let back = ui.painter().add(Shape::Noop);
            let mut clicked = false;
            let r = ui.horizontal_top(|ui| { ui.spacing_mut().item_spacing.x = 0.0; ui.add_space(14.0); ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for l in &lines[k..e] { let (h, r) = rich_r(ui, &l[2..], size - 0.5, mix(col, p.sub, 0.55), me); clicked |= r.clicked() && h.is_none(); hit = h.or(hit.take()) }
            }) }).response.rect;
            let over = to.is_some() && ui.rect_contains_pointer(r);
            ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(4.0, r.height())), 2.0, if over { p.accent } else { p.faint });
            if let Some(id) = to && over {
                ui.painter().set(back, Shape::rect_filled(r.expand2(vec2(6.0, 2.0)).with_min_x(r.left()), 5.0, alpha(p.active, 0.7)));
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                if clicked { hit = Some(format!("jump:{id}")) }
            }
            ui.add_space(4.0);
            k = e;
            continue;
        }
        if ln.trim().is_empty() { ui.add_space(size * 0.6); k += 1; continue }
        // Lists: every marker has the same column, so the words line up.
        if marker(ln).is_some() {
            let e = lines[k..].iter().position(|l| marker(l).is_none()).map_or(lines.len(), |n| k + n);
            let fmt = TextFormat { line_height: Some((size * 1.45).round()), valign: Align::Center, ..TextFormat::simple(font(size, W::M), p.sub) };
            let marks: Vec<_> = lines[k..e].iter().map(|l| ui.painter().layout_job(LayoutJob::single_section(marker(l).unwrap().0, fmt.clone()))).collect();
            let col_w = marks.iter().fold(0.0f32, |a, g| a.max(g.size().x));
            for (l, g) in lines[k..e].iter().zip(marks) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let (r, _) = ui.allocate_exact_size(vec2(col_w + 8.0, g.size().y), Sense::hover());
                    ui.painter().galley(pos2(r.left() + col_w - g.size().x, r.top()), g, p.sub);
                    let h = ui.vertical(|ui| rich(ui, marker(l).unwrap().1, size, col, me)).inner;
                    hit = h.or(hit.take());
                });
            }
            k = e;
            continue;
        }
        // Plain lines stay together as one piece of text, with even spacing.
        let e = lines[k + 1..].iter().position(|l| l.trim().is_empty() || l.starts_with("> ") || marker(l).is_some()).map_or(lines.len(), |n| k + 1 + n);
        let h = rich(ui, &lines[k..e].join("\n"), size, col, me);
        hit = h.or(hit);
        k = e;
    }
    ui.spacing_mut().item_spacing.y = gap;
    hit
}

/// "1. " or "- " at the start of a line, as it should be shown, and the rest of the line.
fn marker(l: &str) -> Option<(String, &str)> {
    if let Some(x) = l.strip_prefix("- ").or(l.strip_prefix("* ")) { return Some(("•".into(), x)) }
    let (n, x) = l.split_once(". ")?;
    (!n.is_empty() && n.len() < 3 && n.chars().all(|c| c.is_ascii_digit())).then(|| (format!("{n}."), x))
}


/// Text with *italic*, **bold**, ~~strike~~, `code`, @mentions, #channels, links and :emoji:.
/// Returns the mention or channel that was clicked.
pub fn rich(ui: &mut Ui, s: &str, size: f32, col: Color32, me: &str) -> Option<String> { rich_r(ui, s, size, col, me).0 }
fn rich_r(ui: &mut Ui, s: &str, size: f32, col: Color32, me: &str) -> (Option<String>, Response) {
    let p = pal();
    let only_emoji = s.split_whitespace().count() <= 4 && !s.is_empty() && s.split_whitespace().all(|w| emoji_name(w).is_some());
    let size = if only_emoji { size * 2.4 } else { size };
    let mut job = LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    let mut links: Vec<(usize, usize, String)> = vec![];
    let (mut bold, mut ital, mut strike, mut chars) = (false, false, false, 0usize);
    let lh = Some((size * 1.45).round());
    let push = |job: &mut LayoutJob, chars: &mut usize, x: &str, b: bool, it: bool, st: bool| {
        if x.is_empty() { return; }
        job.append(x, 0.0, TextFormat { font_id: font(size, if b { W::B } else { W::R }), color: if b { p.text } else { col }, italics: it, strikethrough: if st { Stroke::new(1.0, col) } else { Stroke::NONE }, line_height: lh, valign: Align::Center, ..Default::default() });
        *chars += x.chars().count();
    };
    let mut rest = s;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("**") { bold = !bold; rest = r; continue; }
        if let Some(r) = rest.strip_prefix("~~") { strike = !strike; rest = r; continue; }
        if let Some(r) = rest.strip_prefix('*') { ital = !ital; rest = r; continue; }
        if let Some(r) = rest.strip_prefix('`') && let Some(e) = r.find('`') {
            let x = format!("\u{2009}{}\u{2009}", &r[..e]);
            job.append(&x, 2.0, TextFormat { font_id: mono(size * 0.9), color: p.text, background: if p.dark { p.rail } else { p.active }, expand_bg: 2.0, line_height: lh, valign: Align::Center, ..Default::default() });
            chars += x.chars().count();
            rest = &r[e + 1..];
            continue;
        }
        let first = rest.chars().next().unwrap();
        // Letters can be up to four bytes long.
        let end = word_end(rest);
        if first.is_whitespace() {
            push(&mut job, &mut chars, &rest[..first.len_utf8()], bold, ital, strike);
            rest = &rest[first.len_utf8()..];
            continue;
        }
        let word = &rest[..end];
        let core = word.trim_end_matches([',', '.', '!', '?', ')']);
        if let Some(n) = emoji_name(core) {
            let k = crate::emoji_table::EMOJI.iter().position(|e| e.0 == n).unwrap_or(0) as u32;
            job.append(&char::from_u32(EMO + k).unwrap_or(' ').to_string(), 1.0, TextFormat { font_id: ico(size * 1.25), color: Color32::TRANSPARENT, line_height: lh, valign: Align::Center, ..Default::default() });
            chars += 1;
            rest = &rest[core.len()..];
            continue;
        }
        let special = core.len() > 1 && (first == '@' && is_person(core) || first == '#' || link_of(core).is_some());
        if special {
            let web = !matches!(first, '@' | '#');
            let mine = core.is_char_boundary(1) && core[1..].eq_ignore_ascii_case(me) || core == "@everyone";
            let c = if first == '@' { if mine { p.accent_text() } else { p.sky } } else { p.sky };
            links.push((chars, chars + core.chars().count(), core.to_owned()));
            job.append(core, 0.0, TextFormat { font_id: font(size, W::S), color: c, background: if web { Color32::TRANSPARENT } else { alpha(c, 0.15) }, expand_bg: 1.5, line_height: lh, valign: Align::Center, underline: if web { Stroke::new(1.0, alpha(c, 0.6)) } else { Stroke::NONE }, ..Default::default() });
            chars += core.chars().count();
            rest = &rest[core.len()..];
            continue;
        }
        push(&mut job, &mut chars, word, bold, ital, strike);
        rest = &rest[end..];
    }
    let g = ui.painter().layout_job(job);
    let (rect, r) = ui.allocate_exact_size(g.size(), Sense::click_and_drag());
    let origin = rect.min;
    pickable(ui, &r, origin, g.clone(), col);
    for pr in &g.rows {
        for gl in &pr.row.glyphs {
            if let Some(e) = (gl.chr as u32).checked_sub(EMO).and_then(|k| crate::emoji_table::EMOJI.get(k as usize)) {
                let cy = origin.y + pr.pos.y + pr.row.size.y * 0.5;
                art::paint_emoji(ui.painter(), Rect::from_center_size(pos2(origin.x + pr.pos.x + gl.pos.x + gl.advance_width * 0.5, cy), Vec2::splat(size * 1.32)), e.0);
            }
        }
    }
    let hit = r.hover_pos().and_then(|q| {
        let ch = g.cursor_from_pos(q - origin).index.0;
        links.iter().find(|l| ch >= l.0 && ch <= l.1).map(|l| l.2.clone())
    });
    if hit.is_some() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let hit = if r.clicked() { hit } else { None };
    // Links never open by themselves. Wherever text is shown, the question where it really goes comes first.
    if let Some(to) = hit.as_deref().filter(|h| !h.starts_with(['@', '#'])).and_then(link_of) { ui.data_mut(|d| d.insert_temp(Id::unique("leaving"), to)); }
    (hit, r)
}

/// The true address behind something that looks like one, the way a browser reads it. Only web pages count: other kinds
/// of address can start programs. Letters from other alphabets that imitate Latin ones come out as xn--.
pub fn link_of(s: &str) -> Option<String> {
    let low = s.get(..8.min(s.len())).unwrap_or("").to_ascii_lowercase();
    let full = if low.starts_with("http://") || low.starts_with("https://") { s.to_owned() } else if low.starts_with("www.") && s.len() > 6 { format!("https://{s}") } else { return None };
    let u = url::Url::parse(&full).ok()?;
    (matches!(u.scheme(), "http" | "https") && u.host_str().is_some_and(|h| h.contains('.') || h.contains(':') || h == "localhost") && u.as_str().len() < 4000).then(|| u.to_string())
}

fn emoji_name(w: &str) -> Option<&str> {
    let n = w.strip_prefix(':')?.strip_suffix(':')?;
    crate::emoji_table::EMOJI.iter().find(|e| e.0 == n).map(|e| e.0)
}

/// Put the text cursor of a field after its `n`th character.
pub fn caret(ctx: &Context, id: Id, n: usize) {
    use eframe::egui::text::{CCursor, CharIndex};
    let mut s = TextEdit::load_state(ctx, id).unwrap_or_default();
    s.cursor.set_char_range(Some(eframe::egui::text_selection::CCursorRange::one(CCursor::new(CharIndex(n)))));
    s.store(ctx, id);
}

/// Seconds as 1:07.
pub fn clock(s: f32) -> String { format!("{}:{:02}", s as u32 / 60, s as u32 % 60) }

/// A community's banner: its own picture, or one of the built-in scenes.
pub fn comm_banner(p: &Painter, r: Rect, c: &Community, cr: impl Into<CornerRadius>) {
    match &c.banner_pic { Some(x) => art::paint_pic(p, r, x, cr, 1.0, Vec2::ZERO), None => art::paint_scene(p, r, c.banner, cr) }
}
/// A community's doorway, with its own picture or its icon. `dim` is 0 at full strength.
pub fn comm_icon(p: &Painter, r: Rect, c: &Community, size: f32, dim: f32) {
    let bg = mix(c.color, pal().rail, dim);
    match &c.icon_pic {
        Some(x) => { art::paint_pic(p, r, x, art::arch(r.width()), 1.0, Vec2::ZERO); if dim > 0.0 { p.rect_filled(r, art::arch(r.width()), alpha(pal().rail, dim)); } }
        None => { p.rect_filled(r, art::arch(r.width()), bg); p.text(r.center() + vec2(0.0, r.width() * 0.04), Align2::CENTER_CENTER, c.icon, ico_fill(size), alpha(ink_on(c.color), 1.0 - dim * 0.6)); }
    }
}

/// Speaker button with a slider beside it. The rect needs about 90 points.
pub fn volume(ui: &mut Ui, r: Rect, id: Id, v: &mut f32, off: &mut bool, ink: Color32) {
    let b = named(ui.interact(Rect::from_min_size(r.min, vec2(26.0, r.height())), id.with("mute"), Sense::click()), Role::Button, if *off { "Sound on" } else { "Sound off" }).on_hover_cursor(CursorIcon::PointingHand);
    let quiet = *off || *v <= 0.0;
    ui.painter().text(b.rect.center(), Align2::CENTER_CENTER, if quiet { i::SPEAKER_SLASH } else if *v < 0.5 { i::SPEAKER_LOW } else { i::SPEAKER_HIGH }, ico(16.0), if b.hovered() { pal().accent } else { ink });
    if b.clicked() { *off = !*off; if !*off && *v <= 0.0 { *v = 0.5 } }
    let tr = Rect::from_min_max(pos2(r.left() + 30.0, r.center().y - 2.0), pos2(r.right() - 4.0, r.center().y + 2.0));
    let s = ui.interact(tr.expand2(vec2(5.0, 10.0)), id.with("vol"), Sense::click_and_drag()).on_hover_cursor(CursorIcon::PointingHand);
    s.widget_info(|| WidgetInfo::slider(true, *v as f64, "Volume"));
    if let Some(q) = s.interact_pointer_pos() { *v = ((q.x - tr.left()) / tr.width()).clamp(0.0, 1.0); *off = false }
    let x = tr.left() + tr.width() * if *off { 0.0 } else { *v };
    ui.painter().rect_filled(tr, 2.0, alpha(ink, 0.3));
    ui.painter().rect_filled(tr.with_max_x(x), 2.0, pal().accent);
    ui.painter().circle_filled(pos2(x, tr.center().y), if s.hovered() || s.dragged() { 6.0 } else { 4.5 }, pal().accent);
}

/// Roles to choose from, as chips. An empty list means everyone.
pub fn role_chips(ui: &mut Ui, c: &Community, list: &mut Vec<usize>) {
    let p = pal();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let chip = |ui: &mut Ui, name: &str, col: Color32, on: bool| {
            let g = ui.painter().layout_no_wrap(name.to_owned(), font(13.5, W::S), if on { p.text } else { p.sub });
            let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 40.0, 32.0), Sense::click());
            let resp = named(resp, Role::CheckBox, name).on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().rect_filled(r, 9.0, if on { alpha(p.accent, 0.18) } else if resp.hovered() { p.active } else { p.raised });
            if on { ui.painter().rect_stroke(r, 9.0, Stroke::new(1.0, p.accent), StrokeKind::Inside); }
            ui.painter().rect_filled(Rect::from_center_size(r.left_center() + vec2(17.0, 0.0), vec2(12.0, 14.0)), art::arch(12.0), col);
            ui.painter().galley(pos2(r.left() + 30.0, r.center().y - g.size().y * 0.5), g, p.text);
            resp.clicked()
        };
        if chip(ui, "Everyone", p.faint, list.is_empty()) { list.clear() }
        for r in c.roles.iter().filter(|r| r.id != 0) {
            let on = list.contains(&r.id);
            if chip(ui, &r.name, r.color, on) {
                list.retain(|x| *x != crate::data::NOBODY);
                if on { list.retain(|x| *x != r.id); if list.is_empty() { list.push(crate::data::NOBODY) } } else { list.push(r.id) }
            }
        }
    });
}

/// Modal shell with a title row. Returns true when it should close.
pub fn modal(ctx: &Context, id: &str, w: f32, title: &str, sub: &str, add: impl FnOnce(&mut Ui) -> bool) -> bool {
    let p = pal();
    let r = Modal::new(Id::unique(id))
        .backdrop_color(Color32::from_black_alpha(if p.dark { 150 } else { 90 }))
        .frame(Frame::new().fill(p.main).stroke(Stroke::new(1.0, p.line)).corner_radius(16).inner_margin(Margin::same(22)).shadow(Shadow { offset: [0, 16], blur: 48, spread: 0, color: Color32::from_black_alpha(120) }))
        .show(ctx, |ui| {
            ui.set_width(w);
            let mut close = false;
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(w - 42.0);
                    ui.spacing_mut().item_spacing.y = 3.0;
                    label(ui, title, 23.0, W::D, p.text);
                    if !sub.is_empty() { label(ui, sub, 14.0, W::R, p.sub); }
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| close = icon_btn(ui, i::X, "Close").clicked());
            });
            ui.add_space(10.0);
            add(ui) || close
        });
    r.inner || r.should_close()
}

/// Lay out widgets at a fixed place without moving the parent's cursor.
pub fn at<R>(ui: &mut Ui, b: UiBuilder, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let mut c = ui.new_child(b);
    let inner = add(&mut c);
    InnerResponse { inner, response: c.response() }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// What anybody may write must never end the app. Some of these did.
    #[test]
    fn any_text_can_be_drawn() {
        let texts = ["über cool", "hello über", "é", "\u{1F642} hi", "hi \u{1F642}", "**é** ~~ü~~ *ñ*", "> é", "- ñ\n- 你好 世界", "1. ß", "`ü` `", "\u{202E}abc", "\u{200B}", "—", "“quoted”", "@ü #é httpé", "", "**", "*`~~", "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467} family", "\u{A0}x", "e\u{301}"];
        let ctx = Context::default();
        crate::theme::install_fonts(&ctx);
        for _ in 0..2 { let _ = ctx.run_ui(Default::default(), |ui| for t in texts { body(ui, t, 15.0, Color32::WHITE, "me", &[("quote".into(), 3)]); }); }
        for t in texts { let mut r = t; while !r.is_empty() { let e = word_end(r); assert!(e > 0 && r.is_char_boundary(e)); r = &r[e..] } }
    }
}
