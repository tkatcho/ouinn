//! Moving and zooming a picture inside the frame it will have, before it becomes a profile picture, an icon or a banner.
use crate::app::*;
use crate::art;
use crate::icons as i;
use crate::kit::*;
use crate::media::{self, Back, Raw};
use crate::theme::*;
use eframe::egui::*;

/// How far one can zoom in.
const MOST: f32 = 5.0;

/// Which part of a picture shows. At the start it is the middle, as large as it goes, which is also what a picture gets
/// that nobody moved.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cut { pub zoom: f32, /// The middle of the frame, where 0 and 1 are the edges of the picture.
    pub at: Vec2 }
impl Cut {
    pub const START: Self = Self { zoom: 1.0, at: Vec2::splat(0.5) };
    /// How much of the picture is in the frame, as a share of its sides. `aspect` is width by height.
    fn shows(&self, size: Vec2, aspect: f32) -> Vec2 {
        let a = size.x / size.y;
        (if a > aspect { vec2(aspect / a, 1.0) } else { vec2(1.0, a / aspect) }) / self.zoom
    }
    /// No edge of the picture may come into the frame.
    fn held(self, size: Vec2, aspect: f32) -> Self {
        let c = Self { zoom: self.zoom.clamp(1.0, MOST), ..self };
        let half = c.shows(size, aspect) * 0.5;
        Self { at: vec2(c.at.x.clamp(half.x, 1.0 - half.x), c.at.y.clamp(half.y, 1.0 - half.y)), ..c }
    }
    /// The picture follows the pointer. `by` is in widths and heights of the frame.
    pub fn moved(self, by: Vec2, size: Vec2, aspect: f32) -> Self { Self { at: self.at - by * self.shows(size, aspect), ..self }.held(size, aspect) }
    /// What is under `on` stays there. It counts from the middle of the frame, in widths and heights of it.
    pub fn zoomed(self, zoom: f32, on: Vec2, size: Vec2, aspect: f32) -> Self {
        let new = Self { zoom: zoom.clamp(1.0, MOST), ..self };
        Self { at: self.at + on * (self.shows(size, aspect) - new.shows(size, aspect)), ..new }.held(size, aspect)
    }
    /// The same part in whole pixels: left, top, width and height.
    pub fn pixels(self, w: u32, h: u32, aspect: f32) -> [u32; 4] {
        let c = self.held(vec2(w.max(1) as f32, h.max(1) as f32), aspect);
        let side = |all: u32, other: u32, k: f64| ((all as f64).min((other as f64 * k).round()) / c.zoom as f64).round().max(1.0);
        let (cw, ch) = (side(w, h, aspect as f64), side(h, w, 1.0 / aspect as f64));
        let from = |at: f32, all: u32, part: f64| (at as f64 * all as f64 - part * 0.5).floor().clamp(0.0, (all as f64 - part).max(0.0)) as u32;
        [from(c.at.x, w, cw), from(c.at.y, h, ch), cw as u32, ch as u32]
    }
    pub fn of(self, im: &image::DynamicImage, aspect: f32) -> image::DynamicImage { let [x, y, w, h] = self.pixels(im.width(), im.height(), aspect); im.crop_imm(x, y, w, h) }
}

/// What the picture is for. Servers go by their place in the list.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum For { Face, Icon(usize), Banner(usize) }
impl For {
    /// Width by height, as in the places where it is seen.
    pub fn aspect(self) -> f32 { match self { For::Face => 1.0, For::Icon(_) => 1.0 / 1.12, For::Banner(_) => 700.0 / 190.0 } }
}
/// Above the channels a banner is not as wide as in the settings, and loses its sides.
const CHANNELS: f32 = 254.0 / 96.0;

pub struct Crop { pub what: For, pub raw: Raw, pub cut: Cut }

impl App {
    /// Ask for a picture, look at it on a thread of its own, and let it be put in its frame.
    pub fn choose_pic(&self, ctx: &Context, what: For) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let title = if what == For::Face { "Your picture" } else { "Choose a picture" };
            let ready = if what == For::Face { std::env::var_os("PORCHLIGHT_TEST_FACE").map(Into::into) } else { None };
            let Some(f) = ready.or_else(|| rfd::FileDialog::new().set_title(title).add_filter("Pictures", &["png", "jpg", "jpeg", "gif", "webp", "bmp"]).pick_file()) else { return };
            let _ = tx.send(Back::Chosen(what, media::look_over(f, what == For::Face)));
            ctx.request_repaint();
        });
    }
    pub fn chosen(&mut self, ctx: &Context, what: For, r: Result<Raw, String>) {
        match r { Ok(raw) => { self.crop = Some(Crop { what, raw, cut: Cut::START }); self.modal = Modal_::Crop } Err(e) => self.say(ctx, e) }
    }

    /// The picture is cut from the file itself, not from the copy on the screen.
    fn cut_out(&self, ctx: &Context, c: Crop) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(match c.what { For::Face => Back::MyFace(media::make_face(&c.raw.path, c.cut)), w => Back::Look(w, media::make_look(&c.raw.path, c.cut, w.aspect())) });
            ctx.request_repaint();
        });
    }

    pub fn crop_modal(&mut self, ctx: &Context) -> bool {
        let Some(mut c) = self.crop.take() else { return true };
        let p = pal();
        let aspect = c.what.aspect();
        let size = vec2(c.raw.size[0].max(1) as f32, c.raw.size[1].max(1) as f32);
        let (id, title, sub, all, frame) = match c.what {
            For::Face => ("crop_face", "Your picture", "Drag to move it, scroll to zoom.", vec2(440.0, 300.0), vec2(260.0, 260.0)),
            For::Icon(_) => ("crop_icon", "Community icon", "Drag to move it, scroll to zoom.", vec2(440.0, 300.0), vec2(260.0 * aspect, 260.0)),
            For::Banner(_) => ("crop_banner", "Community banner", "Drag to move it, scroll to zoom. The part between the lines shows above the channels.", vec2(620.0, 270.0), vec2(560.0, 560.0 / aspect)),
        };
        let mut save = false;
        let close = modal(ctx, id, all.x, title, sub, |ui| {
            let (r, resp) = ui.allocate_exact_size(all, Sense::click_and_drag());
            let resp = named(resp, Role::Image, "Move the picture").on_hover_and_drag_cursor(if ui.input(|i| i.pointer.primary_down()) { CursorIcon::Grabbing } else { CursorIcon::Grab });
            let f = Rect::from_center_size(r.center(), frame);
            if resp.dragged() { c.cut = c.cut.moved(resp.drag_delta() / frame, size, aspect) }
            if resp.contains_pointer() {
                let (roll, pinch, at) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta(), i.pointer.hover_pos()));
                let k = (roll * 0.004).exp() * pinch;
                if k != 1.0 && let Some(q) = at { c.cut = c.cut.zoomed(c.cut.zoom * k, (q - f.center()) / frame, size, aspect) }
            }
            if resp.double_clicked() { c.cut = Cut::START }
            // The arrow keys are for the picture, until something else is chosen with Tab.
            ui.memory_mut(|m| { if m.focused().is_none() { m.request_focus(resp.id) } m.set_focus_lock_filter(resp.id, EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }) });
            if resp.has_focus() {
                let by = ui.input(|i| { let n = |a, b| i.num_presses(a) as f32 - i.num_presses(b) as f32; vec2(n(Key::ArrowRight, Key::ArrowLeft), n(Key::ArrowDown, Key::ArrowUp)) * if i.modifiers.shift { 20.0 } else { 2.0 } });
                if by != Vec2::ZERO { c.cut = c.cut.moved(by / frame, size, aspect) }
            }

            // All of it, dimmed, and the part that stays on top.
            let shows = c.cut.shows(size, aspect);
            let whole = Rect::from_min_size(f.center() - c.cut.at * frame / shows, frame / shows);
            let seen = whole.intersect(r);
            let uv = |r: Rect| Rect::from_min_max(((r.min - whole.min) / whole.size()).to_pos2(), ((r.max - whole.min) / whole.size()).to_pos2());
            let q = ui.painter().with_clip_rect(r);
            q.rect_filled(r, 12.0, p.rail);
            let round = |x: f32, y: f32| if (x - r.center().x).abs() > all.x * 0.5 - 1.0 && (y - r.center().y).abs() > all.y * 0.5 - 1.0 { 12 } else { 0 };
            art::paint_part(&q, seen, &c.raw.pic, CornerRadius { nw: round(seen.left(), seen.top()), ne: round(seen.right(), seen.top()), sw: round(seen.left(), seen.bottom()), se: round(seen.right(), seen.bottom()) }, uv(seen), Color32::from_white_alpha(70));
            let shape = match c.what { For::Face => CornerRadius::same((frame.x * 0.5) as u8), For::Icon(_) => art::arch(frame.x), For::Banner(_) => CornerRadius::same(13) };
            // What can be seen through a picture is what will be behind it.
            q.rect_filled(f, shape, p.rail);
            art::paint_part(&q, f, &c.raw.pic, shape, uv(f), Color32::WHITE);
            q.rect_stroke(f, shape, Stroke::new(1.0, Color32::from_black_alpha(110)), StrokeKind::Inside);
            q.rect_stroke(f, shape, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
            if matches!(c.what, For::Banner(_)) { for x in [-0.5, 0.5].map(|k| f.center().x + k * frame.y * CHANNELS) {
                for (off, ink) in [(1.0, Color32::from_black_alpha(90)), (0.0, Color32::from_white_alpha(200))] { q.add(Shape::dashed_line(&[pos2(x + off, f.top()), pos2(x + off, f.bottom())], Stroke::new(1.5, ink), 5.0, 5.0)); }
            } }

            ui.add_space(8.0);
            let line = ui.allocate_ui_with_layout(vec2(all.x, 30.0), Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(ic(i::IMAGE, 15.0, p.sub));
                // Every step feels alike when it goes by how many times larger it gets.
                let mut k = c.cut.zoom.ln();
                let s = slider(ui, &mut k, 0.0..=MOST.ln(), all.x - 164.0, "Zoom");
                if s.changed() { c.cut = c.cut.zoomed(k.exp(), Vec2::ZERO, size, aspect) }
                ui.label(ic(i::IMAGE, 23.0, p.sub));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| if btn_ex(ui, Kind::Ghost, None, "Reset", 0.0, 30.0, c.cut != Cut::START).clicked() { c.cut = Cut::START });
                s.id
            }).inner;
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // On a button, Enter is for that button.
                let enter = ui.memory(|m| m.focused().is_none_or(|f| f == resp.id || f == line)) && ui.input(|i| i.key_pressed(Key::Enter));
                save = btn(ui, Kind::Primary, None, "Save").clicked() || enter;
                save | btn(ui, Kind::Ghost, None, "Cancel").clicked()
            }).inner
        });
        if save { self.cut_out(ctx, c) } else if !close { self.crop = Some(c) }
        close
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const WIDE: Vec2 = vec2(900.0, 500.0);
    fn inside(c: Cut, size: Vec2, aspect: f32) -> bool { let h = c.shows(size, aspect) * 0.5; c.at.x >= h.x - 1e-4 && c.at.y >= h.y - 1e-4 && c.at.x <= 1.0 - h.x + 1e-4 && c.at.y <= 1.0 - h.y + 1e-4 }

    #[test]
    fn nobody_moved_it_so_it_is_the_middle() {
        // The same squares as before there was anything to move.
        for (w, h) in [(900, 500), (901, 500), (500, 901), (33, 33), (1, 7), (12_000, 3), (4000, 3001)] {
            let s = w.min(h);
            assert_eq!(Cut::START.pixels(w, h, 1.0), [(w - s) / 2, (h - s) / 2, s, s], "{w} by {h}");
        }
        // And as large as it goes for the others.
        for what in [For::Icon(0), For::Banner(0)] { for (w, h) in [(1600u32, 900u32), (900, 1600), (5000, 100)] {
            let [x, y, cw, ch] = Cut::START.pixels(w, h, what.aspect());
            assert!(cw == w || ch == h, "{what:?} {cw} {ch}");
            assert!((cw as f32 / ch as f32 / what.aspect() - 1.0).abs() < 0.02 && (w - cw) / 2 == x && (h - ch) / 2 == y);
        } }
    }

    #[test]
    fn the_frame_is_never_empty() {
        for size in [WIDE, vec2(500.0, 900.0), vec2(8000.0, 20.0), vec2(1.0, 1.0)] { for aspect in [1.0, For::Icon(0).aspect(), For::Banner(0).aspect()] {
            let mut c = Cut::START;
            for (k, by) in [vec2(9.0, 0.0), vec2(-30.0, 4.0), vec2(0.3, -9.0), vec2(0.01, 0.02)].into_iter().cycle().take(40).enumerate() {
                c = if k % 3 == 0 { c.zoomed(c.zoom * [0.2, 1.7, 40.0][k % 9 / 3], by * 0.05, size, aspect) } else { c.moved(by, size, aspect) };
                assert!(inside(c, size, aspect) && (1.0..=MOST).contains(&c.zoom), "{c:?}");
                let (w, h) = (size.x as u32, size.y as u32);
                let [x, y, cw, ch] = c.pixels(w, h, aspect);
                assert!(cw > 0 && ch > 0 && x + cw <= w && y + ch <= h, "{c:?} {x} {y} {cw} {ch}");
            }
        } }
    }

    #[test]
    fn it_grows_around_the_pointer() {
        let on = vec2(0.3, -0.2);
        let under = |c: Cut| c.at + on * c.shows(WIDE, 1.0);
        let a = Cut { zoom: 2.0, ..Cut::START };
        let b = a.zoomed(3.0, on, WIDE, 1.0);
        assert!((under(a) - under(b)).length() < 1e-5 && b.at != a.at);
        // To the right with the pointer means that more of the left side shows.
        assert!(a.moved(vec2(0.1, 0.0), WIDE, 1.0).at.x < a.at.x);
        // All the way out there is only one place left on the short side.
        assert_eq!(b.zoomed(0.1, on, WIDE, 1.0).at.y, 0.5);
    }
}
