//! Text channels and direct messages: header, message list, composer and side panel.
use crate::app::*;
use crate::art;
use crate::data::*;
use crate::emoji_table::EMOJI;
use crate::icons as i;
use crate::kit::*;
use crate::media::{FileRef, Med};
use crate::theme::*;
use eframe::egui::layers::ShapeIdx;
use eframe::egui::text::LayoutJob;
use eframe::egui::{Event, *};

enum Do { Reply(usize), Edit(usize, String), Delete(usize), Pin(usize), React(usize, &'static str), Thread(usize), Profile(usize, Pos2), Vote(usize, usize), Sign(usize, usize, bool), Plan([u8; 32], usize), Media(Att0), Copy(String), Save(FileRef), SavePic(Med), CopyPic(Med), Play(FileRef), Zap(usize), Quote(usize, usize, String), Jump(usize), Chan(String), Invite(usize), Fetch(FileRef, usize), Hold([u8; 32], bool), Drop([u8; 32]), Folder(std::path::PathBuf), /// An attachment came into view that is not open yet.
    Look(FileRef), /// Play a voice message once it is here, from this second on.
    Hear(FileRef, usize, f32) }

/// How tall messages are, for one place where a conversation is shown.
#[derive(Default)]
pub struct Rows { tall: std::collections::HashMap<usize, (f32, u64)>, wide: f32, look: (bool, u32, bool), /// Which loaded part this belongs to, the first message in view, and how far down it is.
    hold: Option<(u64, usize, f32)>, /// Where to scroll to in the next pass.
    put: Option<f32>, /// How many were drawn in the last frame.
    pub drawn: usize }
#[cfg(test)]
impl Rows { pub fn first(&self) -> Option<usize> { self.hold.map(|h| h.1) } }
/// Changes whenever a message may have become taller or shorter.
fn shape_of(m: &Msg, grouped: bool) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    (grouped, m.text.len(), m.react.len(), m.edited, m.pinned, m.thread.is_empty(), m.reply.is_some()).hash(&mut h);
    for a in &m.att { (std::mem::discriminant(a), matches!(a, Att::Poll(q) if q.mine.is_some())).hash(&mut h) }
    h.finish()
}

/// What the height of an event depends on.
fn tall_as(e: Option<&crate::data::Event>) -> u64 { e.map_or(1, |e| 2 + e.slots.len() as u64 * 8 + (e.note.trim().is_empty() as u64) * 2 + ((e.note.len() as u64) << 20) + (e.signed.is_empty() && e.more.iter().all(|m| *m == 0)) as u64) }

/// Sounds from here up belong to clips, which stop when they are out of sight.
pub const CLIP: usize = 1 << 40;
pub const VIEWER: usize = 1 << 41;

pub const SLASH: [(&str, &str, &str); 6] = [("/poll", "Ask everyone a question", i::CHART_BAR_HORIZONTAL), ("/event", "Plan something with sign-ups", i::CALENDAR_CHECK), ("/card", "Add a card to a board", i::KANBAN), ("/remind", "Ferry will nudge you later", i::BELL), ("/roll", "Roll a die", i::DICE_FIVE), ("/shrug", "You know the one", i::HAND_WAVING)];

use crate::pages::{Hunt, Then};
use porchlight_core::FileKind;
impl App {
    pub fn msgs(&self, v: View) -> &Vec<Msg> {
        match v { View::Dm(k) => &self.d.dms[k].msgs, View::Chan(c, ch) => &self.d.comms[c].chan(ch).unwrap().msgs, _ => unreachable!() }
    }
    pub fn msgs_mut(&mut self, v: View) -> &mut Vec<Msg> {
        match v { View::Dm(k) => &mut self.d.dms[k].msgs, View::Chan(c, ch) => &mut self.d.comms[c].chan_mut(ch).unwrap().msgs, _ => unreachable!() }
    }
    pub fn post(&mut self, v: View, mut text: String, mut att: Vec<Att>, reply: Option<usize>) {
        // A pasted event link becomes the event itself.
        const LINK: &str = "porchlight://event/";
        while let Some(at) = text.find(LINK) {
            let n: String = text[at + LINK.len()..].chars().take_while(|c| c.is_ascii_digit()).collect();
            text.replace_range(at..at + LINK.len() + n.len(), "");
            if let Ok(id) = n.parse() && let Some(e) = self.find_event(id, Self::comm_of(v)) { att.push(Att::Event(e)) }
        }
        let text = text.trim().to_owned();
        let mut quotes = self.quoted.remove(&self.key(v)).unwrap_or_default();
        quotes.retain(|q| text.contains(&q.0));
        self.fresh.remove(&v);
        if let Some(k) = self.to(v) { let ctx = self.ctx.clone(); self.post_live(&ctx, k, text, att, reply, quotes); return self.to_end(v) }
        self.d.next += 1;
        let m = Msg { id: self.d.next, by: ME, text, at: "Now".into(), day: "Today", reply, react: vec![], att, edited: false, pinned: false, kind: MsgKind::Normal, thread: vec![], quotes };
        self.msgs_mut(v).push(m);
        self.to_end(v);
    }

    pub fn channel(&mut self, ui: &mut Ui, v: View, popped: bool) -> bool {
        let kind = match v { View::Chan(c, ch) => self.d.comms[c].chan(ch).unwrap().kind, _ => ChanKind::Text };
        let dock = self.chan_header(ui, v, kind, popped);
        if kind != ChanKind::Voice && self.call.as_ref().is_some_and(|c| c.at == v) {
            if self.call.as_ref().is_some_and(|c| c.open) {
                // Pins and threads take the place of the chat until they are closed.
                if matches!(self.side, Side::Pins | Side::Thread(_)) && ui.available_width() > 640.0 { self.side_panel(ui, v) }
                else if ui.available_width() > 720.0 { Panel::right(("dmchat", popped)).default_size(360.0).size_range(326.0..=(ui.available_width() - 380.0).max(327.0)).resizable(true).frame(Frame::new().fill(pal().main)).show(ui, |ui| self.chat_column(ui, v, true)); }
                CentralPanel::no_frame().frame(Frame::new().fill(pal().rail)).show(ui, |ui| self.stage(ui, v));
                return dock;
            }
            let h = self.call_bar_height(v);
            Panel::bottom(("dmcall", self.key(v), popped)).exact_size(h).frame(Frame::new().fill(pal().rail)).show_separator_line(false).show(ui, |ui| self.call_bar(ui, v));
        }
        match kind {
            ChanKind::Voice => {
                let chat = popped || self.side == Side::Chat;
                if (popped && ui.available_width() > 680.0) || (!popped && self.side != Side::None) {
                    Panel::right(("vside", popped, chat)).default_size(if chat { 336.0 } else { 268.0 }).size_range(if chat { 326.0 } else { 220.0 }..=720.0).resizable(true).frame(Frame::new().fill(if chat { pal().main } else { pal().side })).show(ui, |ui| if chat { self.chat_column(ui, v, true) } else { self.member_list(ui, v) });
                }
                CentralPanel::no_frame().frame(Frame::new().fill(pal().rail)).show(ui, |ui| self.stage(ui, v));
            }
            ChanKind::App(_) if Self::comm_of(v).is_some_and(|c| !self.can(c, "Use apps")) => { ui.add_space(60.0); empty(ui, i::PUZZLE_PIECE, "Apps are off for your role", "Ask someone who manages roles here to turn on Use apps.") }
            ChanKind::Unknown(_) => { ui.add_space(60.0); empty(ui, i::PUZZLE_PIECE, "This needs a newer version of Porchlight", "Settings, Account, Updates looks for one.") }
            ChanKind::App(a) => { let View::Chan(c, ch) = v else { return dock }; self.app_channel(ui, a, c, ch) }
            _ => {
                if !popped && self.side != Side::None && ui.available_width() > 560.0 { self.side_panel(ui, v) }
                CentralPanel::no_frame().show(ui, |ui| self.chat_column(ui, v, false));
            }
        }
        dock
    }

    fn chan_header(&mut self, ui: &mut Ui, v: View, kind: ChanKind, popped: bool) -> bool {
        let p = pal();
        let big = self.call.as_ref().is_some_and(|c| c.at == v && c.open);
        let mut dock = false;
        Panel::top(("head", self.key(v), popped)).exact_size(54.0).frame(Frame::new().fill(p.main).inner_margin(Margin::symmetric(16, 0))).show_separator_line(false).show(ui, |ui| {
            ui.painter().hline(ui.max_rect().expand2(vec2(16.0, 0.0)).x_range(), ui.max_rect().bottom() - 0.5, Stroke::new(1.0, p.line));
            ui.horizontal_centered(|ui| {
                let (icon, name) = self.title(v);
                let topic = match v { View::Chan(c, ch) => self.d.comms[c].chan(ch).unwrap().topic.clone(), View::Dm(k) => { let d = &self.d.dms[k]; if d.with.len() > 1 { format!("{} people", d.with.len() + 1) } else { let u = self.user(d.with[0]); if u.activity.is_empty() { format!("@{}", u.handle) } else { u.activity.clone() } } } _ => String::new() };
                let right = if popped { 120.0 } else { 236.0 };
                let (r, resp) = ui.allocate_exact_size(vec2((ui.available_width() - right).max(80.0), 40.0), Sense::click());
                let mut x = r.left();
                if let View::Dm(k) = v {
                    let u = self.d.dms[k].with[0];
                    avatar(ui.painter(), pos2(x + 14.0, r.center().y), 14.0, self.user(u), Some(p.main));
                    if resp.clicked() { self.show_profile(ui.ctx(), u, r.left_bottom()) }
                    x += 40.0;
                } else {
                    ui.painter().text(pos2(x + 11.0, r.center().y), Align2::CENTER_CENTER, icon, ico_fill(21.0), p.accent_text());
                    x += 30.0;
                }
                let w = text_l(ui.painter(), pos2(x, r.center().y), &name, font(17.5, W::D), p.text, r.right() - x);
                x += w + 14.0;
                if !topic.is_empty() && r.right() - x > 60.0 {
                    ui.painter().vline(x, Rangef::new(r.center().y - 9.0, r.center().y + 9.0), Stroke::new(1.0, p.line));
                    text_l(ui.painter(), pos2(x + 14.0, r.center().y), &topic, font(13.5, W::R), p.sub, r.right() - x - 18.0);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if popped { if icon_btn(ui, i::ARROWS_IN, "Dock as a tab").clicked() { dock = true } }
                    else if icon_btn(ui, i::ARROW_SQUARE_OUT, "Open in a new window (Ctrl Shift O)").clicked() { self.pop_out(v) }
                    let mut side = |ui: &mut Ui, icon, tip, s: Side| { if icon_btn_ex(ui, icon, 32.0, tip, self.side == s, None).clicked() { self.side = if self.side == s { Side::None } else { s } } };
                    if kind == ChanKind::Voice { if !popped { side(ui, i::USERS, "People", Side::Members); side(ui, i::CHAT_CIRCLE, "Channel chat", Side::Chat) } }
                    else if kind.talks() && !popped {
                        // An open call shows its people already.
                        if !big { side(ui, i::USERS, "People", Side::Members) }
                        side(ui, i::PUSH_PIN, "Pinned messages", Side::Pins);
                        if icon_btn_ex(ui, i::MAGNIFYING_GLASS, 32.0, "Search (Ctrl F)", false, None).clicked() { self.open_find() }
                    }
                    match v {
                        View::Chan(c, ch) if kind != ChanKind::Voice => { let x = self.d.comms[c].chan_mut(ch).unwrap(); if icon_btn(ui, if x.muted { i::BELL_SLASH } else { i::BELL }, if x.muted { "Unmute channel" } else { "Mute channel" }).clicked() { x.muted = !x.muted } }
                        View::Dm(_) if self.call.as_ref().is_none_or(|c| c.at != v) => {
                            if icon_btn(ui, i::VIDEO_CAMERA, "Start a video call").clicked() { self.join(ui.ctx(), v); if self.peer(v).is_some() { let ctx = ui.ctx().clone(); self.cam_button(&ctx) } else if let Some(c) = &mut self.call { c.cam = true; c.open = true } }
                            if icon_btn(ui, i::PHONE, "Start a call").clicked() { self.join(ui.ctx(), v) }
                        }
                        _ => {}
                    }
                });
            });
        });
        dock
    }

    pub fn chat_column(&mut self, ui: &mut Ui, v: View, narrow: bool) {
        Panel::bottom(("comp", self.key(v), narrow)).frame(Frame::new().fill(pal().main).inner_margin(Margin { left: 14, right: 14, top: 4, bottom: 12 })).show_separator_line(false).show(ui, |ui| self.composer(ui, v, narrow));
        CentralPanel::no_frame().show(ui, |ui| self.message_list(ui, v, narrow));
    }

    fn message_list(&mut self, ui: &mut Ui, v: View, narrow: bool) {
        let p = pal();
        // Enough to fill the window, and the newest part again if that is where this is going.
        self.widen(v, 0);
        if self.bottom.is_some_and(|b| b.0 == v) { self.back_to_end(v) }
        let msgs = std::mem::take(self.msgs_mut(v));
        let (turn, more_up, more_down) = self.win(v).map_or((0, false, false), |w| (w.turn, w.span.first.is_some(), w.span.last.is_some()));
        let far = self.win_mut(v).map(|w| std::mem::take(&mut w.far)).unwrap_or_default();
        let comm = Self::comm_of(v);
        let mut acts = vec![];
        // Row heights settle over the first few frames, so keep following the end for a moment.
        let settle = Id::unique(("settle", self.key(v), narrow, ui.ctx().viewport_id()));
        let left: u8 = if self.bottom.is_some_and(|b| b.0 == v) { 8 } else { ui.data(|d| d.get_temp(settle)).unwrap_or(0) };
        let down = left > 0;
        ui.data_mut(|d| d.insert_temp(settle, left.saturating_sub(1)));
        if down { ui.ctx().request_repaint() }
        let mut rows = self.rows.remove(&settle).unwrap_or_default();
        rows.drawn = 0;
        if rows.tall.len() > 3000 { rows.tall.clear() }
        // The loaded part moved: what was being read goes back to where it was.
        let hold = rows.hold.filter(|h| h.0 != turn && !down).map(|h| (h.0, h.1, h.2));
        let (mut hold_new, mut held_at) = (None, None);
        let jump = self.jump_to.map(|j| j.0);
        let fresh = self.fresh.get(&v).copied();
        // Jumping to the end glides there, so it is clear which way the messages went.
        let glide = settle.with("glide");
        let now = ui.input(|i| i.time);
        let going: Option<(f32, f32, f64)> = ui.data(|d| d.get_temp(glide));
        let mut area = ScrollArea::vertical().id_salt(("msgs", self.key(v), narrow)).auto_shrink([false, false]).stick_to_bottom(!more_down);
        if let Some((from, to, t0)) = going {
            let k = if p.motion { ((now - t0) / 0.26).min(1.0) as f32 } else { 1.0 };
            area = area.vertical_scroll_offset(from + (to - from) * (1.0 - (1.0 - k).powi(3)));
            if k >= 1.0 { ui.data_mut(|d| { d.remove::<(f32, f32, f64)>(glide); d.insert_temp(settle, 4u8) }); }
            ui.ctx().request_repaint();
        }
        if let Some(y) = rows.put.take() && going.is_none() { area = area.vertical_scroll_offset(y) }
        let out = area.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if more_up { ui.add_space(40.0) } else if !narrow || msgs.is_empty() { self.chan_intro(ui, v, narrow) }
            let mut prev: Option<&Msg> = None;
            // Only what is in view is drawn. The rest leaves a gap of the height it had when it was.
            let near = ui.clip_rect().expand(240.0);
            let wide = ui.available_width();
            if (rows.wide - wide).abs() > 0.5 || rows.look != (self.prefs.compact, self.prefs.gap.to_bits(), p.dark) { rows.tall.clear(); rows.wide = wide; rows.look = (self.prefs.compact, self.prefs.gap.to_bits(), p.dark) }
            for m in &msgs {
                if prev.is_none_or(|q| q.day != m.day) {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                    if near.intersects(r) {
                        let g = ui.painter().layout_no_wrap(m.day.into(), font(12.5, W::S), p.sub);
                        let w = g.size().x + 20.0;
                        ui.painter().hline(Rangef::new(r.left() + 16.0, r.center().x - w * 0.5), r.center().y, Stroke::new(1.0, p.line));
                        ui.painter().hline(Rangef::new(r.center().x + w * 0.5, r.right() - 16.0), r.center().y, Stroke::new(1.0, p.line));
                        ui.painter().galley(r.center() - g.size() * 0.5, g, p.sub);
                    }
                    prev = None;
                }
                if fresh.is_some_and(|f| f.0 == m.id) {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
                    ui.painter().hline(Rangef::new(r.left() + 16.0, r.right() - 62.0), r.center().y, Stroke::new(1.5, p.rose));
                    let b = Rect::from_center_size(pos2(r.right() - 38.0, r.center().y), vec2(44.0, 18.0));
                    ui.painter().rect_filled(b, 6.0, p.rose);
                    ui.painter().text(b.center(), Align2::CENTER_CENTER, "New", font(11.5, W::B), ink_on(p.rose));
                    prev = None;
                }
                let grouped = prev.is_some_and(|q| q.by == m.by && q.kind == m.kind && m.reply.is_none() && q.day == m.day && m.kind == MsgKind::Normal && mins(&m.at) - mins(&q.at) < 7);
                prev = Some(m);
                let top = ui.cursor().top();
                let mark = shape_of(m, grouped) ^ m.att.iter().map(|a| if let Att::Plan(x) = a { tall_as(self.event_in(&x.from, x.id).or(x.ev.as_ref())) } else { 0 }).sum::<u64>();
                let known = rows.tall.get(&m.id).filter(|r| r.1 == mark).map(|r| r.0);
                let busy = self.editing.as_ref().is_some_and(|e| e.0 == m.id);
                let r = match known {
                    Some(h) if !busy && !near.y_range().intersects(Rangef::new(top, top + h)) => ui.allocate_exact_size(vec2(wide, h), Sense::hover()).1,
                    _ => {
                        rows.drawn += 1;
                        let quoted = m.reply.and_then(|id| msgs.iter().chain(&far).find(|x| x.id == id));
                        // Numbered by the message, so that what is under the pointer stays the same thing while others come and go.
                        let r = ui.push_id(m.id, |ui| self.message(ui, m, grouped, quoted, comm, narrow, &mut acts)).inner;
                        rows.tall.insert(m.id, (ui.cursor().top() - top, mark));
                        if ui.input(|i| i.pointer.primary_pressed()) && ui.rect_contains_pointer(r.rect) && ui.data(|d| d.get_temp::<f64>(Id::unique("picking"))) == Some(now) { self.sel_from = Some((v, self.salt, m.id, m.by)) }
                        r
                    }
                };
                // Where the reader is, by the first message that can be seen.
                if hold_new.is_none() && ui.cursor().top() > ui.clip_rect().top() { hold_new = Some((m.id, top - ui.clip_rect().top())) }
                if hold.is_some_and(|h| h.1 == m.id) { held_at = Some(top - ui.clip_rect().top()) }
                if jump == Some(m.id) { r.scroll_to_me_animation(Some(Align::Center), style::ScrollAnimation::none()) }
            }
            ui.add_space(14.0);
            if down { ui.scroll_to_cursor_animation(Some(Align::BOTTOM), style::ScrollAnimation::none()) }
        });
        *self.msgs_mut(v) = msgs;
        let low = out.content_size.y - out.inner_rect.height() - out.state.clamped_offset().y;
        if let Some(w) = self.win_mut(v) { w.far = far; w.seen = now; w.low = !more_down && low < 40.0 }
        if let (Some(h), Some(at), None) = (hold, held_at, jump) && (at - h.2).abs() > 0.5 {
            rows.put = Some((out.state.clamped_offset().y + at - h.2).max(0.0));
            ui.ctx().request_discard("more messages");
            rows.hold = Some((turn, h.1, h.2));
        } else {
            rows.hold = hold_new.map(|h| (turn, h.0, h.1));
            // Close to an end of what is loaded, so the next part is fetched before it is missed.
            if jump.is_none() && self.jump_to.is_none() && going.is_none() && !down {
                let up = more_up && out.state.clamped_offset().y < 1200.0;
                if up || more_down && low < 1200.0 { if self.turn_page(v, up) { ui.ctx().request_repaint() } }
            }
        }
        self.rows.insert(settle, rows);
        // What is new here, until it is marked as read
        if let Some((id, n)) = fresh {
            let g = ui.painter().layout_no_wrap(if n == 1 { "1 new message".to_owned() } else { format!("{n} new messages") }, font(13.0, W::S), ink_on(p.rose));
            let w = g.size().x + 142.0;
            let r = Rect::from_min_size(pos2(out.inner_rect.center().x - w * 0.5, out.inner_rect.top() + 8.0), vec2(w, 30.0));
            let b = named(ui.interact(r.with_max_x(r.right() - 112.0), ui.scope_id().with("to_new"), Sense::click()), Role::Button, "Go to the first new message").on_hover_cursor(CursorIcon::PointingHand);
            let x = named(ui.interact(r.with_min_x(r.right() - 112.0), ui.scope_id().with("read"), Sense::click()), Role::Button, "Mark as read").on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().rect_filled(r, 10.0, if b.hovered() || x.hovered() { mix(p.rose, Color32::WHITE, 0.12) } else { p.rose });
            ui.painter().galley(pos2(r.left() + 13.0, r.center().y - g.size().y * 0.5), g, p.text);
            ui.painter().vline(r.right() - 112.0, r.y_range().shrink(8.0), Stroke::new(1.0, alpha(ink_on(p.rose), 0.35)));
            ui.painter().text(pos2(r.right() - 57.0, r.center().y), Align2::CENTER_CENTER, "Mark as read", font(13.0, W::S), ink_on(p.rose));
            if b.clicked() { acts.push(Do::Jump(id)) }
            if x.on_hover_text("Esc").clicked() { self.fresh.remove(&v); }
        }
        // jump-to-latest button
        let away = if more_down { f32::MAX } else { low };
        if away > 260.0 && going.is_none() {
            let r = Rect::from_center_size(pos2(out.inner_rect.center().x, out.inner_rect.bottom() - 22.0), vec2(150.0, 32.0));
            let b = named(ui.interact(r, ui.scope_id().with("latest"), Sense::click()), Role::Button, "Jump to latest").on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().rect_filled(r, 16.0, if b.hovered() { mix(p.accent, Color32::WHITE, 0.15) } else { p.accent });
            ui.painter().text(r.center() - vec2(8.0, 0.0), Align2::CENTER_CENTER, "Jump to latest", font(13.0, W::S), p.accent_ink);
            ui.painter().text(pos2(r.right() - 18.0, r.center().y), Align2::CENTER_CENTER, i::ARROW_DOWN, ico(14.0), p.accent_ink);
            if b.clicked() && more_down { self.to_end(v); ui.ctx().request_repaint() } else if b.clicked() { let y = out.state.clamped_offset().y; ui.data_mut(|d| d.insert_temp(glide, (y, y + away, now))); ui.ctx().request_repaint() }
        }
        self.quote_pill(ui, v, out.inner_rect);
        for a in acts { self.apply_act(ui.ctx(), v, a) }
    }

    /// Offered next to text that was just selected.
    fn quote_pill(&mut self, ui: &mut Ui, v: View, area: Rect) {
        let salt = self.salt;
        let Some(k) = self.picked.as_ref().filter(|k| k.v == v && k.salt == salt) else { return };
        let p = pal();
        let (at, by, msg, text) = (k.at, k.by, k.msg, k.text.clone());
        if Popup::is_any_open(ui.ctx()) { return }
        let mut done = 0;
        let pos = pos2((at.x - 82.0).clamp(area.left() + 6.0, (area.right() - 176.0).max(area.left() + 6.0)), if at.y - 50.0 < area.top() { at.y + 18.0 } else { at.y - 50.0 });
        let r = Area::new(Id::unique(("pill", salt))).order(Order::Foreground).fixed_pos(pos).show(ui.ctx(), |ui| {
            Frame::new().fill(p.raised).stroke(Stroke::new(1.0, p.line)).corner_radius(11).inner_margin(Margin::same(3)).shadow(Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(90) }).show(ui, |ui| ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if btn_s(ui, Kind::Ghost, Some(i::QUOTES), "Quote").clicked() { done = 1 }
                if btn_s(ui, Kind::Ghost, Some(i::COPY), "Copy").clicked() { done = 2 }
            }));
        }).response.rect;
        match done {
            1 => self.quote(ui.ctx(), v, msg, by, &text),
            2 => { ui.ctx().copy_text(text); self.say(ui.ctx(), "Copied"); self.picked = None }
            _ => if ui.input(|i| i.pointer.primary_pressed() && !i.pointer.latest_pos().is_some_and(|q| r.contains(q)) || i.smooth_scroll_delta().y.abs() > 0.5) { self.picked = None }
        }
    }

    fn apply_act(&mut self, ctx: &Context, v: View, a: Do) {
        let key = self.key(v);
        if let Some(k) = self.to(v) {
            let m = |id: usize| self.msg_of(v, id);
            match &a {
                Do::Edit(id, s) => { if m(*id).is_some_and(|m| m.text != *s) { self.edit_live(ctx, k, *id, s.clone()) } return }
                Do::Pin(id) => { let on = m(*id).is_some_and(|m| !m.pinned); self.pin_live(ctx, k, *id, on); return self.say(ctx, if on { "Pinned" } else { "Unpinned" }) }
                Do::React(id, n) => { let on = !m(*id).is_some_and(|m| m.react.iter().any(|r| r.name == *n && r.mine)); self.fx = Some((*id, n, ctx.input(|i| i.time))); return self.react_live(ctx, k, *id, n, on) }
                Do::Vote(id, o) => {
                    let Some(q) = m(*id).and_then(|m| m.att.iter().find_map(|a| if let Att::Poll(q) = a { Some(q.clone()) } else { None })) else { return };
                    if q.until == "closed" { return self.say(ctx, "This poll is closed") }
                    return self.vote_live(ctx, k, *id, (q.mine != Some(*o)).then_some(*o));
                }
                Do::Sign(id, k, on) => return self.plan_sign(ctx, v, *id, *k, *on),
                Do::Plan(s, id) => return self.plan_open(s, *id),
                Do::Fetch(f, by) => { if let Some(k) = self.key_of(*by) { self.fetch_big(ctx, k, f) } return }
                _ => {}
            }
        }
        match a {
            Do::Reply(id) => { self.reply.insert(key.clone(), id); ctx.memory_mut(|m| m.request_focus(Id::unique(("draft", key, self.salt)))) }
            Do::Edit(id, s) => if let Some(m) = self.msgs_mut(v).iter_mut().find(|m| m.id == id) && m.text != s { m.text = s; m.edited = true },
            Do::Delete(id) => self.modal = Modal_::Confirm("Delete this message?".into(), "It disappears for everyone in the conversation.".into(), Act::DeleteMsg(v, id)),
            Do::Zap(id) => self.remove_msg(ctx, v, id),
            Do::Quote(id, by, s) => self.quote(ctx, v, id, by, &s),
            Do::Pin(id) => { let mut on = false; if let Some(m) = self.msgs_mut(v).iter_mut().find(|m| m.id == id) { m.pinned = !m.pinned; on = m.pinned } self.say(ctx, if on { "Pinned" } else { "Unpinned" }) }
            Do::React(id, n) => { self.fx = Some((id, n, ctx.input(|i| i.time))); if let Some(m) = self.msgs_mut(v).iter_mut().find(|m| m.id == id) { react(m, n) } }
            Do::Thread(id) => self.side = Side::Thread(id),
            Do::Profile(u, at) => self.show_profile(ctx, u, at),
            Do::Vote(id, o) => if let Some(m) = self.msgs_mut(v).iter_mut().find(|m| m.id == id) { for a in &mut m.att { if let Att::Poll(q) = a { if let Some(b) = q.mine { q.opts[b].1 -= 1 } if q.mine == Some(o) { q.mine = None } else { q.opts[o].1 += 1; q.mine = Some(o) } } } },
            Do::Sign(..) | Do::Plan(..) => {}
            Do::Media(m) => self.modal = Modal_::Media(m),
            Do::Copy(s) => { ctx.copy_text(s); self.say(ctx, "Copied") }
            Do::Save(f) => self.with_file(ctx, &f.clone(), Then::Save(f)),
            Do::Look(f) => { let now = ctx.input(|i| i.time); self.look(ctx, &f, now) }
            Do::Hear(f, id, at) => self.with_file(ctx, &f.clone(), Then::Hear(f, id, at)),
            Do::SavePic(m) => self.save_pic(ctx, m),
            Do::CopyPic(m) => self.copy_pic(ctx, m),
            Do::Play(f) => self.with_file(ctx, &f.clone(), Then::Play(f)),
            Do::Jump(id) => if self.reach(v, id) { self.bottom = None; self.flash = Some((id, ctx.input(|i| i.time))); self.jump_to = Some((id, 4)); ctx.request_repaint() } else { self.say(ctx, "That message was deleted") },
            Do::Chan(n) => if let View::Chan(c, _) = v && let Some(id) = self.d.comms[c].groups.iter().flat_map(|g| &g.chans).find(|x| x.name == n && self.sees(c, x.id)).map(|x| x.id) { self.go(View::Chan(c, id)) },
            Do::Invite(k) => self.go_comm(k),
            Do::Fetch(..) => {}
            Do::Hold(h, on) => self.big_do(&h, Some(on)),
            Do::Drop(h) => self.big_do(&h, None),
            Do::Folder(p) => self.show_in_folder(&p),
        }
    }

    fn chan_intro(&mut self, ui: &mut Ui, v: View, narrow: bool) {
        let p = pal();
        let (icon, name) = self.title(v);
        Frame::new().inner_margin(Margin { left: 18, right: 18, top: if narrow { 18 } else { 30 }, bottom: 10 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 5.0;
            if let View::Dm(k) = v {
                let (r, _) = ui.allocate_exact_size(vec2(78.0, 78.0), Sense::hover());
                avatar(ui.painter(), r.center(), 32.0, self.user(self.d.dms[k].with[0]), None);
                label(ui, &name, 26.0, W::D, p.text);
                label(ui, "This is where your conversation begins.", 14.5, W::R, p.sub);
            } else if let View::Chan(c, ch) = v {
                let (r, _) = ui.allocate_exact_size(vec2(50.0, 56.0), Sense::hover());
                ui.painter().rect_filled(r, art::arch(50.0), p.raised);
                ui.painter().text(r.center() + vec2(0.0, 3.0), Align2::CENTER_CENTER, icon, ico_fill(25.0), p.accent_text());
                label(ui, if narrow { "Channel chat".to_owned() } else { name.clone() }, if narrow { 19.0 } else { 28.0 }, W::D, p.text);
                let t = self.d.comms[c].chan(ch).unwrap().topic.clone();
                let s = if narrow { "Links and notes for people in this call.".to_owned() } else if t.is_empty() { format!("The first message in {name} starts here.") } else { t };
                label(ui, s, 14.5, W::R, p.sub);
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn message(&mut self, ui: &mut Ui, m: &Msg, grouped: bool, quoted: Option<&Msg>, comm: Option<usize>, narrow: bool, acts: &mut Vec<Do>) -> Response {
        let p = pal();
        let compact = self.prefs.compact;
        let me_handle = self.user(ME).handle.clone();
        let bg = ui.painter().add(Shape::Noop);
        let gutter = if compact { 16.0 } else { 66.0 };
        let salt = self.salt;
        let pops = ["mm", "rx_bar", "rx_row"].map(|k| Id::unique((k, m.id, salt)));
        let menu_open = pops.iter().any(|x| Popup::is_id_open(ui.ctx(), *x));
        // The row listens for right-clicks underneath its contents, so buttons inside still get theirs.
        let row_id = Id::unique(("msg", m.id, narrow, salt));
        let row_h: f32 = ui.data(|d| d.get_temp(row_id)).unwrap_or(0.0);
        let row_r = Rect::from_min_size(pos2(ui.max_rect().left(), ui.cursor().top()), vec2(ui.max_rect().width(), row_h));
        let row_resp = ui.interact(row_r, row_id, Sense::click());
        let mut on_person = false;
        let now = ui.input(|i| i.time);
        let hot = m.text.contains(&format!("@{me_handle}")) || m.text.contains("@everyone");
        let res = Frame::new().inner_margin(Margin { left: 0, right: 16, top: if grouped { 2 } else { (9.0 * self.prefs.gap) as i8 }, bottom: 3 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let left = ui.min_rect().left();
            if let Some(q) = quoted {
                ui.horizontal(|ui| {
                    ui.add_space(gutter);
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                    if !compact {
                        let x0 = left + 38.0;
                        ui.painter().line(vec![pos2(x0, r.bottom() + 2.0), pos2(x0, r.center().y + 3.0), pos2(x0 + 4.0, r.center().y), pos2(r.left() - 5.0, r.center().y)], Stroke::new(2.0, p.line));
                    }
                    let u = self.user(q.by);
                    avatar(ui.painter(), pos2(r.left() + 8.0, r.center().y), 8.0, &User { look: Cosmetics { frame: 0, animated: false, ..u.look.clone() }, ..u.clone() }, None);
                    let w = text_l(ui.painter(), pos2(r.left() + 22.0, r.center().y), &u.name, font(13.0, W::S), self.name_color(comm, q.by), 200.0);
                    let s = if q.text.is_empty() { "Attachment".to_owned() } else { q.text.replace('*', "") };
                    text_l(ui.painter(), pos2(r.left() + 29.0 + w, r.center().y), &s, font(13.0, W::R), if resp.hovered() { p.text } else { p.sub }, (r.width() - w - 40.0).max(10.0));
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() { acts.push(Do::Jump(q.id)) }
                });
            }
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if compact { ui.add_space(gutter) } else {
                    let (r, resp) = ui.allocate_exact_size(vec2(gutter, if grouped { 20.0 } else { 42.0 }), if grouped { Sense::hover() } else { Sense::click() });
                    if !grouped {
                        let u = self.user(m.by);
                        let c = pos2(r.left() + 38.0, r.top() + 20.0);
                        avatar(ui.painter(), c, 19.0, u, None);
                        on_person |= resp.contains_pointer();
                        self.person_menu(&resp, m.by, comm);
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() { acts.push(Do::Profile(m.by, c + vec2(28.0, -10.0))) }
                    } else if ui.rect_contains_pointer(Rect::from_min_size(pos2(left, r.top()), vec2(ui.available_width() + gutter, 22.0))) {
                        ui.painter().text(pos2(r.left() + 38.0, r.top() + 11.0), Align2::CENTER_CENTER, m.at.replace(" AM", "").replace(" PM", ""), font(11.0, W::R), p.faint);
                    }
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if !grouped {
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
                        let u = self.user(m.by).clone();
                        let col = self.name_color(comm, m.by);
                        // Names have their own lettering, so an unseen copy underneath carries the selection.
                        let under = ui.painter().add(Shape::Noop);
                        let mut x = r.left() + fancy(ui.painter(), r.left_center(), &u.name, 15.0, &u.look, col, r.width() * 0.6) + 7.0;
                        let name_r = Rect::from_min_max(r.min, pos2(x, r.bottom()));
                        if let MsgKind::Bot(_) = m.kind {
                            let g = ui.painter().layout_no_wrap("Helper".into(), font(11.0, W::S), p.sky);
                            let b = Rect::from_min_size(pos2(x, r.center().y - 8.5), vec2(g.size().x + 12.0, 17.0));
                            ui.painter().rect_filled(b, 6.0, alpha(p.sky, 0.18));
                            ui.painter().galley(b.center() - g.size() * 0.5, g, p.sky);
                            x += b.width() + 7.0;
                        }
                        let w = text_l(ui.painter(), pos2(x + 1.0, r.center().y + 1.0), &m.at, font(12.0, W::R), p.faint, 80.0);
                        if m.pinned { ui.painter().text(pos2(x + w + 14.0, r.center().y), Align2::CENTER_CENTER, i::PUSH_PIN, ico_fill(13.0), p.faint); }
                        let nb = named(ui.interact(name_r, row_id.with("name"), Sense::click_and_drag()), Role::Button, &u.name);
                        if nb.hovered() { ui.painter().hline(Rangef::new(name_r.left(), name_r.right() - 7.0), r.bottom() - 1.0, Stroke::new(1.0, col)); }
                        on_person |= nb.contains_pointer();
                        {
                            let g = line(ui.painter(), &u.name, name_font(15.0, &u.look), Color32::TRANSPARENT, r.width() * 0.6);
                            let at = pos2(name_r.left(), name_r.center().y - g.size().y * 0.5);
                            let keep = ui.visuals().selection.stroke.color;
                            ui.visuals_mut().selection.stroke.color = Color32::TRANSPARENT;
                            let q = ui.painter().add(Shape::Noop);
                            pickable(ui, &nb, at, g, Color32::TRANSPARENT);
                            ui.visuals_mut().selection.stroke.color = keep;
                            // Slide the highlight below the lettering that is already painted.
                            ui.ctx().graphics_mut(|l| if let Some(l) = l.get_mut(ui.layer_id()) { let s = ShapeIdx(q.0 + 1); let mut top = Shape::Noop; l.mutate_shape(s, |c| top = std::mem::replace(&mut c.shape, Shape::Noop)); l.mutate_shape(under, |c| c.shape = top) });
                        }
                        if nb.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand) }
                        self.person_menu(&nb, m.by, comm);
                        if nb.clicked() { acts.push(Do::Profile(m.by, r.left_bottom())) }
                    }
                    let maxw = ui.available_width().min(760.0);
                    ui.allocate_ui_with_layout(vec2(maxw, 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_max_width(maxw);
                        if let Some((id, buf)) = &mut self.editing && *id == m.id {
                            let enter = self.prefs.send_enter == 0;
                            let done = ui.memory(|m| m.has_focus(Id::unique(("edit", *id, self.salt)))) && enter_with(ui, |m| if enter { !m.shift } else { m.command });
                            let r = area_field(ui, ("edit", *id, self.salt), buf, "Edit your message", 1, maxw);
                            let (mut save, mut cancel) = (done, false);
                            ui.horizontal(|ui| { save |= btn_s(ui, Kind::Primary, None, "Save").clicked(); cancel = btn_s(ui, Kind::Ghost, None, "Cancel").clicked() });
                            if !r.has_focus() && !r.lost_focus() && !save { r.request_focus() }
                            if ui.input(|i| i.key_pressed(Key::Escape)) { cancel = true }
                            if save { let (id, s) = self.editing.take().unwrap(); acts.push(Do::Edit(id, s)) } else if cancel { self.editing = None }
                        } else if m.kind == MsgKind::Join {
                            label(ui, &m.text, 14.5, W::R, p.sub);
                        } else {
                            if let Some(hit) = body(ui, &m.text, 15.0, mix(p.text, p.sub, 0.25), &me_handle, &m.quotes) {
                                if let Some(id) = hit.strip_prefix("jump:") { acts.push(Do::Jump(id.parse().unwrap_or(0))) } else
                                if let Some(h) = hit.strip_prefix('@') && let Some(u) = self.d.users.iter().position(|u| u.handle == h) { acts.push(Do::Profile(u, ui.input(|i| i.pointer.interact_pos()).unwrap_or(ui.min_rect().max))) }
                                else if let Some(h) = hit.strip_prefix('#') { acts.push(Do::Chan(h.into())) }
                            }
                        }
                        if m.edited { label(ui, "edited", 11.5, W::R, p.faint); }
                        self.attachments(ui, m, narrow, comm, acts);
                        if !m.react.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                                for r in &m.react {
                                    let g = ui.painter().layout_no_wrap(r.n.to_string(), font(13.0, W::S), if r.mine { p.accent_text() } else { p.sub });
                                    let (rc, resp) = ui.allocate_exact_size(vec2(g.size().x + 38.0, 27.0), Sense::click());
                                    let resp = named(resp, Role::Button, &format!("{} {}", r.name, r.n)).on_hover_cursor(CursorIcon::PointingHand);
                                    ui.painter().rect_filled(rc, 9.0, if r.mine { alpha(p.accent, 0.17) } else if resp.hovered() { p.active } else { p.raised });
                                    if r.mine { ui.painter().rect_stroke(rc, 9.0, Stroke::new(1.0, alpha(p.accent, 0.7)), StrokeKind::Inside); }
                                    // The one just picked pops, so it is easy to see where it landed.
                                    let t = self.fx.filter(|f| f.0 == m.id && f.1 == r.name && p.motion).map(|f| ((now - f.2) / 0.5) as f32).filter(|t| *t < 1.0);
                                    let at = pos2(rc.left() + 17.0, rc.center().y);
                                    let pop = t.map(|t| (t * std::f32::consts::PI).sin() * (1.0 - t)).unwrap_or(0.0);
                                    if let Some(t) = t { ui.painter().circle_stroke(at, 10.0 + 18.0 * t, Stroke::new(2.5, alpha(p.accent, 1.0 - t))); ui.ctx().request_repaint() }
                                    art::paint_emoji(ui.painter(), Rect::from_center_size(at, Vec2::splat(18.0 * (1.0 + 1.1 * pop))), r.name);
                                    ui.painter().galley(pos2(rc.left() + 29.0, rc.center().y - g.size().y * 0.5), g, p.text);
                                    if resp.on_hover_text(format!(":{}:", r.name)).clicked() { acts.push(Do::React(m.id, r.name)) }
                                }
                                let b = icon_btn_ex(ui, i::SMILEY, 27.0, "Add a reaction", false, None);
                                self.react_popup(&b, pops[2], m.id, acts);
                            });
                        }
                        if !m.thread.is_empty() {
                            let (r, resp) = ui.allocate_exact_size(vec2(300.0_f32.min(maxw), 34.0), Sense::click());
                            let resp = named(resp, Role::Button, "Open thread").on_hover_cursor(CursorIcon::PointingHand);
                            ui.painter().rect_filled(r, 9.0, if resp.hovered() { p.active } else { p.raised });
                            let mut who: Vec<usize> = m.thread.iter().map(|t| t.by).collect();
                            who.dedup();
                            for (k, u) in who.iter().take(3).enumerate() { let c = pos2(r.left() + 18.0 + k as f32 * 15.0, r.center().y); ui.painter().circle_filled(c, 11.0, p.raised); art::paint_avatar(ui.painter(), c, 9.5, self.user(*u).seed, 0, false); }
                            let x = r.left() + 34.0 + who.len().min(3) as f32 * 14.0;
                            let w = text_l(ui.painter(), pos2(x, r.center().y), &if m.thread.len() == 1 { "1 reply".to_owned() } else { format!("{} replies", m.thread.len()) }, font(13.5, W::S), p.sky, 100.0);
                            text_l(ui.painter(), pos2(x + w + 8.0, r.center().y), &format!("last at {}", m.thread.last().unwrap().at), font(12.5, W::R), p.faint, 120.0);
                            if resp.clicked() { acts.push(Do::Thread(m.id)) }
                        }
                    });
                });
            });
        });
        let r = res.response.rect;
        let r = Rect::from_min_max(pos2(ui.max_rect().left(), r.top()), pos2(ui.max_rect().right(), r.bottom()));
        ui.data_mut(|d| d.insert_temp(row_id, r.height()));
        // The toolbar pokes out above its row, so remember whose toolbar the pointer is on.
        let held: Option<(usize, Rect)> = ui.data(|d| d.get_temp(Id::unique(("bar_at", salt, narrow))));
        let on_bar = held.filter(|h| ui.rect_contains_pointer(h.1));
        let over = !Popup::is_any_open(ui.ctx()) && on_bar.map_or(ui.rect_contains_pointer(r), |h| h.0 == m.id) || menu_open;
        let flash = self.flash.filter(|f| f.0 == m.id).map(|f| (1.0 - (now - f.1) as f32 / 1.6).max(0.0)).unwrap_or(0.0);
        if flash > 0.0 { ui.ctx().request_repaint() }
        let fill = if flash > 0.0 { alpha(p.accent, 0.3 * flash) } else if hot { alpha(p.accent, if over { 0.13 } else { 0.09 }) } else if over { alpha(p.hover, 0.7) } else { Color32::TRANSPARENT };
        ui.painter().set(bg, Shape::rect_filled(r, 0.0, fill));
        if hot { ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(3.0, r.height())), 0.0, p.accent); }
        if over && m.kind != MsgKind::Join { self.hover_bar(ui, m, r, narrow, comm, acts) }
        // Right-clicking the person opens their menu instead.
        if !(on_person && ui.input(|i| i.pointer.secondary_released() || i.pointer.secondary_pressed())) { row_resp.container_context_menu(|ui| self.msg_menu(ui, m, comm, acts)); }
        row_resp.with_new_rect(r)
    }

    fn react_popup(&mut self, b: &Response, pid: Id, id: usize, acts: &mut Vec<Do>) {
        Popup::menu(b).id(pid).width(300.0).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| if let Some(n) = self.emoji_grid(ui, 300.0, 220.0) { acts.push(Do::React(id, n)); ui.close() });
    }

    fn msg_menu(&mut self, ui: &mut Ui, m: &Msg, comm: Option<usize>, acts: &mut Vec<Do>) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for n in ["thumbsup", "joy", "heart", "tada", "eyes"] {
                let (r, resp) = ui.allocate_exact_size(vec2(38.0, 34.0), Sense::click());
                if resp.hovered() { ui.painter().rect_filled(r, 8.0, pal().active); }
                art::paint_emoji(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(22.0)), n);
                if named(resp, Role::Button, n).clicked() { acts.push(Do::React(m.id, n)); ui.close() }
            }
        });
        menu_sep(ui);
        if menu_item(ui, i::ARROW_BEND_UP_LEFT, "Reply", "", false).clicked() { acts.push(Do::Reply(m.id)) }
        let sel = self.picked.as_ref().filter(|k| k.msg == m.id && k.salt == self.salt).map(|k| k.text.clone());
        if (sel.is_some() || !m.text.is_empty()) && menu_item(ui, i::QUOTES, if sel.is_some() { "Quote selection" } else { "Quote" }, "", false).clicked() { acts.push(Do::Quote(m.id, m.by, sel.clone().unwrap_or(m.text.clone()))) }
        if menu_item(ui, i::CHATS_CIRCLE, "Start a thread", "", false).clicked() { acts.push(Do::Thread(m.id)) }
        let pic = m.att.iter().find_map(|a| match a { Att::Image(s, _) => Some(Med::Scene(*s)), Att::Photo(x) => Some(Med::Pic(x.clone())), _ => None });
        if let Some(x) = pic {
            if menu_item(ui, i::IMAGE, "Copy picture", "", false).clicked() { acts.push(Do::CopyPic(x.clone())) }
            if menu_item(ui, i::DOWNLOAD_SIMPLE, "Save picture", "", false).clicked() { acts.push(Do::SavePic(x)) }
        }
        if let Some(f) = m.att.iter().find_map(|a| match a { Att::File(f) | Att::Clip(f) if f.big.is_none() => Some(f.clone()), _ => None }) && menu_item(ui, i::DOWNLOAD_SIMPLE, "Download file", "", false).clicked() { acts.push(Do::Save(f)) }
        if (sel.is_some() || !m.text.is_empty()) && menu_item(ui, i::COPY, if sel.is_some() { "Copy selection" } else { "Copy text" }, "", false).clicked() { acts.push(Do::Copy(sel.unwrap_or(m.text.clone()))) }
        if menu_item(ui, i::LINK, "Copy link", "", false).clicked() { acts.push(Do::Copy(format!("porchlight://message/{}", m.id))) }
        if comm.is_none_or(|c| self.can(c, "Pin and remove messages")) && menu_item(ui, i::PUSH_PIN, if m.pinned { "Unpin" } else { "Pin" }, "", false).clicked() { acts.push(Do::Pin(m.id)) }
        let gone = self.may_remove(comm, m);
        if gone { menu_sep(ui) }
        if m.by == ME && menu_item(ui, i::PENCIL_SIMPLE, "Edit", "", false).clicked() { self.editing = Some((m.id, m.text.clone())) }
        if gone && menu_item(ui, i::TRASH, "Delete", "", true).clicked() { acts.push(Do::Delete(m.id)) }
    }

    fn hover_bar(&mut self, ui: &mut Ui, m: &Msg, r: Rect, narrow: bool, comm: Option<usize>, acts: &mut Vec<Do>) {
        let p = pal();
        // Holding Shift brings up deleting, right away and without a question. Undo covers slips.
        let quick = ui.input(|i| i.modifiers.shift) && self.may_remove(comm, m);
        let n = 4.0 + (m.by == ME) as u8 as f32 + quick as u8 as f32;
        let bar = Rect::from_min_size(pos2(r.right() - 24.0 - n * 31.0, r.top() - 14.0), vec2(n * 31.0 + 6.0, 34.0));
        let bar = if bar.top() < ui.clip_rect().top() { bar.translate(vec2(0.0, ui.clip_rect().top() - bar.top() + 2.0)) } else { bar };
        ui.data_mut(|d| d.insert_temp(Id::unique(("bar_at", self.salt, narrow)), (m.id, bar)));
        ui.painter().rect_filled(bar, 10.0, p.raised);
        ui.painter().rect_stroke(bar, 10.0, Stroke::new(1.0, p.line), StrokeKind::Inside);
        at(ui, UiBuilder::new().id_salt(("bar", m.id)).max_rect(bar.shrink(3.0)).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let b = icon_btn_ex(ui, i::SMILEY, 28.0, "React", false, None);
            self.react_popup(&b, Id::unique(("rx_bar", m.id, self.salt)), m.id, acts);
            if icon_btn_ex(ui, i::ARROW_BEND_UP_LEFT, 28.0, "Reply", false, None).clicked() { acts.push(Do::Reply(m.id)) }
            if icon_btn_ex(ui, i::CHATS_CIRCLE, 28.0, "Thread", false, None).clicked() { acts.push(Do::Thread(m.id)) }
            if m.by == ME && icon_btn_ex(ui, i::PENCIL_SIMPLE, 28.0, "Edit", false, None).clicked() { self.editing = Some((m.id, m.text.clone())) }
            if quick && icon_btn_ex(ui, i::TRASH, 28.0, "Delete now", false, Some(p.rose)).clicked() { acts.push(Do::Zap(m.id)) }
            let b = icon_btn_ex(ui, i::DOTS_THREE, 28.0, "More", false, None);
            Popup::menu(&b).id(Id::unique(("mm", m.id, self.salt))).width(214.0).show(|ui| self.msg_menu(ui, m, comm, acts));
        });
    }

    /// A word on a file that was asked for and is not here yet.
    fn hunting(&self, f: &FileRef) -> &'static str { if f.far.as_ref().is_some_and(|x| self.live.as_ref().is_some_and(|l| l.shelf.hunt.get(&x.hash) == Some(&Hunt::On))) { ". Getting it" } else { "" } }
    /// The place of a picture or voice message that is not open: it may be on its way, or with someone who is offline.
    fn absent(&mut self, ui: &mut Ui, m: &Msg, f: &FileRef, x: &crate::media::Far, ai: usize, full: f32, acts: &mut Vec<Do>) {
        let p = pal();
        let hunt = self.live.as_ref().and_then(|l| l.shelf.hunt.get(&x.hash)).copied();
        if let FileKind::Voice(secs, bars) = &x.kind {
            let (r, _) = ui.allocate_exact_size(vec2(full.min(420.0), 52.0), Sense::hover());
            ui.painter().rect_filled(r, 12.0, p.raised);
            let c = r.left_center() + vec2(27.0, 0.0);
            let b = named(ui.interact(Rect::from_center_size(c, Vec2::splat(38.0)), Id::unique(("voice", m.id, ai, self.salt)), Sense::click()), Role::Button, "Play voice message").on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().circle_filled(c, if b.hovered() { 18.0 } else { 17.0 }, p.accent);
            ui.painter().text(c, Align2::CENTER_CENTER, if hunt == Some(Hunt::On) { i::DOWNLOAD_SIMPLE } else { i::PLAY }, ico_fill(16.0), p.accent_ink);
            let w = Rect::from_min_max(pos2(r.left() + 56.0, r.top()), pos2(r.right() - 52.0, r.bottom()));
            let n = bars.len().max(1) as f32;
            for (k, h) in bars.iter().take(200).enumerate() { let h = (*h as f32 / 255.0 * 30.0).max(3.0); ui.painter().rect_filled(Rect::from_center_size(pos2(w.left() + (k as f32 + 0.5) / n * w.width(), w.center().y), vec2((w.width() / n * 0.55).max(1.5), h)), 1.5, p.faint); }
            ui.painter().text(pos2(r.right() - 14.0, r.center().y), Align2::RIGHT_CENTER, clock(secs.clamp(0.0, 600.0) + 0.49), font(12.5, W::S), p.sub);
            if b.clicked() { acts.push(Do::Hear(f.clone(), m.id, 0.0)) }
            return;
        }
        // As large as it was when it was last open, so that nothing moves when it comes back.
        let size = self.size_of(f).map_or(vec2(full.min(300.0), 190.0), |(w, h)| { let s = vec2(w, h); (s * (full.min(430.0) / s.x).min(340.0 / s.y).min(1.0)).max(vec2(60.0, 40.0)) });
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        if !ui.is_rect_visible(r) { return }
        ui.painter().rect_filled(r, 11.0, p.raised);
        acts.push(Do::Look(f.clone()));
        let bad = self.live.as_ref().is_some_and(|l| l.shelf.unreadable(&x.hash));
        let who = if x.by == ME { "you" } else { self.user(x.by).name.split(' ').next().unwrap_or("") }.to_owned();
        let say = if bad { "This picture can't be opened".to_owned() } else if matches!(hunt, Some(Hunt::Off(_))) { format!("Shows when {who} is online") } else { return };
        ui.painter().text(r.center() - vec2(0.0, 14.0), Align2::CENTER_CENTER, i::IMAGE, ico(26.0), p.faint);
        text_c(ui.painter(), r.center() + vec2(0.0, 14.0), &say, font(13.0, W::M), p.sub, r.width() - 20.0);
        if r.height() > 120.0 { text_c(ui.painter(), r.center() + vec2(0.0, 34.0), &format!("{}, {}", f.name, f.size()), font(12.0, W::R), p.faint, r.width() - 20.0); }
    }

    fn attachments(&mut self, ui: &mut Ui, m: &Msg, narrow: bool, comm: Option<usize>, acts: &mut Vec<Do>) {
        let p = pal();
        let full = ui.available_width();
        let pics: Vec<(Med, &str)> = m.att.iter().filter_map(|a| match a { Att::Image(s, c) => Some((Med::Scene(*s), c.as_str())), Att::Photo(x) => Some((Med::Pic(x.clone()), x.name.as_str())), _ => None }).collect();
        if !pics.is_empty() {
            let cols = if pics.len() == 1 { 1 } else { 2 };
            let size = match &pics[..] {
                [(Med::Pic(x), _)] => { let s = vec2(x.img.width() as f32, x.img.height() as f32); (s * (full.min(430.0) / s.x).min(340.0 / s.y).min(1.0)).max(vec2(60.0, 40.0)) }
                [_] => vec2(full.min(430.0), full.min(430.0) * 0.56),
                _ => { let w = ((full.min(560.0) - 6.0) / 2.0).floor(); vec2(w, w * 0.74) }
            };
            for line in pics.chunks(cols) { ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (what, cap) in line {
                    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
                    let resp = named(resp, Role::Image, cap).on_hover_cursor(CursorIcon::PointingHand);
                    match what { Med::Pic(x) => art::paint_pic(ui.painter(), r, x, 11, 1.0, Vec2::ZERO), Med::Scene(s) => art::paint_scene(ui.painter(), r, *s, 11), _ => {} }
                    if resp.clicked() { acts.push(Do::Media(Att0 { what: what.clone(), caption: (*cap).to_owned() })) }
                }
            }); }
        }
        for (ai, a) in m.att.iter().enumerate() {
            match a {
                Att::Image(..) | Att::Photo(_) => {}
                Att::File(f) if let Some(x) = &f.far && !matches!(x.kind, FileKind::File | FileKind::Video) => self.absent(ui, m, f, x, ai, full, acts),
                Att::Clip(f) => {
                    let w = full.min(430.0);
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 118.0), Sense::click());
                    let resp = named(resp, Role::Button, "Play video").on_hover_cursor(CursorIcon::PointingHand);
                    ui.painter().rect_filled(r, 11.0, if resp.hovered() { p.active } else { p.raised });
                    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(118.0, 118.0)), CornerRadius { nw: 11, sw: 11, ..CornerRadius::ZERO }, p.rail);
                    let c = r.min + vec2(59.0, 59.0);
                    ui.painter().circle_filled(c, 25.0, p.accent);
                    ui.painter().text(c, Align2::CENTER_CENTER, i::PLAY, ico_fill(22.0), p.accent_ink);
                    text_l(ui.painter(), r.min + vec2(134.0, 38.0), &f.name, font(14.5, W::S), p.text, w - 190.0);
                    text_l(ui.painter(), r.min + vec2(134.0, 60.0), &format!("{}{}", f.size(), self.hunting(f)), font(12.5, W::R), p.sub, w - 144.0);
                    text_l(ui.painter(), r.min + vec2(134.0, 82.0), "Plays in your video player", font(12.5, W::R), p.sub, w - 144.0);
                    at(ui, UiBuilder::new().id_salt(("dl", ai)).max_rect(Rect::from_min_size(r.right_top() + vec2(-42.0, 10.0), Vec2::splat(32.0))), |ui| if icon_btn(ui, i::DOWNLOAD_SIMPLE, "Download").clicked() { acts.push(Do::Save(f.clone())) });
                    if resp.clicked() { acts.push(Do::Play(f.clone())) }
                }
                Att::Video(s, len) => {
                    let w = full.min(430.0);
                    let secs = (mins_secs(len)).max(1);
                    let id = Id::unique(("clip", m.id, ai));
                    // Playing, started, and seconds in. Shared, so both copies of a conversation agree.
                    let mut st: (bool, bool, f32) = ui.data(|d| d.get_temp(id)).unwrap_or((false, false, 0.0));
                    let (r, resp) = ui.allocate_exact_size(vec2(w, w * 0.56), Sense::click());
                    let resp = named(resp, Role::Button, if st.0 { "Pause video" } else { "Play video" }).on_hover_cursor(CursorIcon::PointingHand);
                    if st.0 && ui.is_rect_visible(r) {
                        st.2 += ui.input(|i| i.stable_dt).min(0.1);
                        if st.2 >= secs as f32 { st = (false, false, 0.0) }
                        ui.ctx().request_repaint();
                    }
                    self.clip_sound(ui, CLIP | m.id << 4 | ai, *s, secs, &mut st.0, st.2);
                    if st.1 { art::paint_moving(ui.painter(), r, *s, 11, st.2) } else { art::paint_scene(ui.painter(), r, *s, 11) }
                    let over = ui.rect_contains_pointer(r);
                    if !st.0 {
                        ui.painter().circle_filled(r.center(), if resp.hovered() { 30.0 } else { 27.0 }, p.accent);
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, i::PLAY, ico_fill(24.0), p.accent_ink);
                    }
                    if resp.clicked() { st.0 = !st.0; st.1 = true }
                    if st.1 && (over || !st.0) {
                        let bar = Rect::from_min_max(pos2(r.left() + 8.0, r.bottom() - 42.0), r.max - vec2(8.0, 8.0));
                        ui.painter().rect_filled(bar, 9.0, Color32::from_black_alpha(175));
                        ui.interact(bar, id.with(("bar", self.salt)), Sense::click());
                        let b = named(ui.interact(Rect::from_min_size(bar.min, Vec2::splat(34.0)), id.with(("p", self.salt)), Sense::click()), Role::Button, "Play or pause").on_hover_cursor(CursorIcon::PointingHand);
                        ui.painter().text(bar.min + vec2(17.0, 17.0), Align2::CENTER_CENTER, if st.0 { i::PAUSE } else { i::PLAY }, ico_fill(16.0), Color32::WHITE);
                        if b.clicked() { st.0 = !st.0 }
                        let tr = Rect::from_min_max(pos2(bar.left() + 38.0, bar.center().y - 2.0), pos2(bar.right() - if w > 330.0 { 212.0 } else { 122.0 }, bar.center().y + 2.0));
                        let k = ui.interact(tr.expand2(vec2(4.0, 10.0)), id.with(("s", self.salt)), Sense::click_and_drag()).on_hover_cursor(CursorIcon::PointingHand);
                        if let Some(q) = k.interact_pointer_pos() { st.2 = ((q.x - tr.left()) / tr.width()).clamp(0.0, 0.999) * secs as f32; self.audio.pause() }
                        let x = tr.left() + tr.width() * st.2 / secs as f32;
                        ui.painter().rect_filled(tr, 2.0, Color32::from_white_alpha(70));
                        ui.painter().rect_filled(tr.with_max_x(x), 2.0, p.accent);
                        ui.painter().circle_filled(pos2(x, tr.center().y), 5.5, p.accent);
                        if w > 330.0 { volume(ui, Rect::from_min_max(pos2(bar.right() - 122.0, bar.top()), pos2(bar.right() - 36.0, bar.bottom())), id.with(("v", self.salt)), &mut self.prefs.media, &mut self.prefs.media_off, Color32::WHITE) }
                        ui.painter().text(pos2(bar.right() - if w > 330.0 { 130.0 } else { 38.0 }, bar.center().y), Align2::RIGHT_CENTER, format!("{} / {len}", clock(st.2)), font(12.0, W::S), Color32::WHITE);
                        let fr = Rect::from_min_size(pos2(bar.right() - 34.0, bar.top()), Vec2::splat(34.0));
                        let f = named(ui.interact(fr, id.with(("f", self.salt)), Sense::click()), Role::Button, "Bigger").on_hover_cursor(CursorIcon::PointingHand);
                        ui.painter().text(fr.center(), Align2::CENTER_CENTER, i::ARROWS_OUT_SIMPLE, ico(16.0), if f.hovered() { p.accent } else { Color32::WHITE });
                        if f.on_hover_text("Bigger").clicked() {
                            st.0 = false;
                            ui.data_mut(|d| d.insert_temp(Id::unique("vid"), (true, st.2 / secs as f32)));
                            acts.push(Do::Media(Att0 { what: Med::Video(*s, secs), caption: "Clip".into() }));
                        }
                    } else if !st.1 {
                        let b = Rect::from_min_size(r.left_bottom() + vec2(10.0, -32.0), vec2(48.0, 22.0));
                        ui.painter().rect_filled(b, 7.0, Color32::from_black_alpha(170));
                        ui.painter().text(b.center(), Align2::CENTER_CENTER, len, font(12.5, W::S), Color32::WHITE);
                    }
                    ui.data_mut(|d| d.insert_temp(id, st));
                }
                Att::File(f) if f.big.is_some() => self.big_file(ui, f, ai, m.by, full, acts),
                Att::File(f) => {
                    let (r, _) = ui.allocate_exact_size(vec2(full.min(360.0), 58.0), Sense::hover());
                    ui.painter().rect_filled(r, 11.0, p.raised);
                    ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(10.0, 10.0), Vec2::splat(38.0)), 9.0, alpha(p.rose, 0.2));
                    ui.painter().text(r.min + vec2(29.0, 29.0), Align2::CENTER_CENTER, i::FILE_TEXT, ico_fill(21.0), p.rose);
                    text_l(ui.painter(), r.min + vec2(58.0, 21.0), &f.name, font(14.0, W::S), p.text, r.width() - 108.0);
                    text_l(ui.painter(), r.min + vec2(58.0, 40.0), &format!("{}{}", f.size(), self.hunting(f)), font(12.5, W::R), p.sub, r.width() - 108.0);
                    let br = Rect::from_center_size(pos2(r.right() - 26.0, r.center().y), Vec2::splat(32.0));
                    at(ui, UiBuilder::new().id_salt(("dl", ai)).max_rect(br), |ui| if icon_btn(ui, i::DOWNLOAD_SIMPLE, "Download").clicked() { acts.push(Do::Save(f.clone())) });
                }
                Att::Link(site, title, body, s) if self.prefs.previews && comm.is_none_or(|c| self.d.comms[c].allows(m.by, perm("Post link previews"))) => {
                    let w = full.min(500.0);
                    let th = if narrow || full < 400.0 { 0.0 } else { 128.0 };
                    let g = ui.painter().layout(body.clone(), font(13.0, W::R), p.sub, w - th - 36.0);
                    let h = (g.size().y + 66.0).max(98.0);
                    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                    ui.painter().rect_filled(r, 11.0, if resp.hovered() { p.active } else { p.raised });
                    text_l(ui.painter(), r.min + vec2(14.0, 20.0), site, font(12.5, W::M), p.sub, w - th - 30.0);
                    text_l(ui.painter(), r.min + vec2(14.0, 40.0), title, font(14.5, W::S), p.sky, w - th - 30.0);
                    ui.painter().galley(r.min + vec2(14.0, 54.0), g, p.sub);
                    if th > 0.0 { art::paint_scene(ui.painter(), Rect::from_min_max(pos2(r.right() - th, r.top()), r.max), *s, CornerRadius { ne: 11, se: 11, ..CornerRadius::ZERO }) }
                    resp.on_hover_cursor(CursorIcon::PointingHand);
                    if th > 0.0 {
                        let tb = named(ui.interact(Rect::from_min_max(pos2(r.right() - th, r.top()), r.max), Id::unique(("lt", m.id, ai, self.salt)), Sense::click()), Role::Image, title).on_hover_cursor(CursorIcon::PointingHand);
                        if tb.clicked() { acts.push(Do::Media(Att0 { what: Med::Scene(*s), caption: title.clone() })) }
                    }
                }
                Att::Link(..) => {}
                Att::Loop(k) => {
                    let (r, resp) = ui.allocate_exact_size(vec2(220.0_f32.min(full), 138.0), Sense::click());
                    art::paint_loop(ui.painter(), r, *k);
                    if named(resp, Role::Image, art::LOOPS[*k]).on_hover_cursor(CursorIcon::PointingHand).clicked() { acts.push(Do::Media(Att0 { what: Med::Loop(*k), caption: String::new() })) }
                }
                Att::Sticker(k) => {
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(148.0), Sense::hover());
                    art::paint_sticker(ui.painter(), r, *k);
                    named(resp, Role::Image, art::STICKERS[*k].0).on_hover_text(art::STICKERS[*k].0);
                }
                Att::Event(e) => self.event_card(ui, *e, full),
                Att::Plan(x) => {
                    let inside = self.comm_by(&x.from).is_some();
                    let e = if inside { self.event_in(&x.from, x.id) } else { x.ev.as_ref() }.cloned();
                    match self.event_face(ui, e.as_ref(), full, inside, true) { Some(Ok((k, on))) => acts.push(Do::Sign(m.id, k, on)), Some(Err(())) => acts.push(Do::Plan(x.from, x.id)), None => {} }
                }
                Att::Voice(vo) => {
                    let gain = self.media_gain();
                    let (on, at_s) = self.audio.state(m.id).unwrap_or((false, 0.0));
                    let bw = full.min(420.0);
                    let vol = bw > 300.0;
                    let (r, _) = ui.allocate_exact_size(vec2(bw, 52.0), Sense::hover());
                    ui.painter().rect_filled(r, 12.0, p.raised);
                    if vol { volume(ui, Rect::from_min_max(pos2(r.right() - 98.0, r.top()), pos2(r.right() - 10.0, r.bottom())), Id::unique(("vv", m.id, ai, self.salt)), &mut self.prefs.media, &mut self.prefs.media_off, p.sub) }
                    let end = if vol { r.right() - 96.0 } else { r.right() };
                    let c = r.left_center() + vec2(27.0, 0.0);
                    let id = Id::unique(("voice", m.id, ai, self.salt));
                    let b = named(ui.interact(Rect::from_center_size(c, Vec2::splat(38.0)), id, Sense::click()), Role::Button, if on { "Pause voice message" } else { "Play voice message" }).on_hover_cursor(CursorIcon::PointingHand);
                    ui.painter().circle_filled(c, if b.hovered() { 18.0 } else { 17.0 }, p.accent);
                    ui.painter().text(c, Align2::CENTER_CENTER, if on { i::PAUSE } else { i::PLAY }, ico_fill(16.0), p.accent_ink);
                    if b.clicked() { self.no_sound = false; if on { self.audio.pause() } else { self.audio.play(m.id, vo, at_s, gain) } }
                    if on { self.audio.gain(gain); ui.ctx().request_repaint() }
                    let w = Rect::from_min_max(pos2(r.left() + 56.0, r.top()), pos2(end - 52.0, r.bottom()));
                    // Click anywhere on the waveform to hear it from there.
                    let k = named(ui.interact(w, id.with("seek"), Sense::click()), Role::Slider, "Position").on_hover_cursor(CursorIcon::PointingHand);
                    if k.clicked() && let Some(q) = k.interact_pointer_pos() { self.audio.play(m.id, vo, (q.x - w.left()) / w.width() * vo.secs, gain) }
                    let n = vo.bars.len().max(1) as f32;
                    for (k, h) in vo.bars.iter().enumerate() {
                        let f = k as f32 / n;
                        ui.painter().rect_filled(Rect::from_center_size(pos2(w.left() + f * w.width() + 1.5, r.center().y), vec2(2.6, 4.0 + 22.0 * h)), 1.3, if f < at_s / vo.secs { p.accent_text() } else { p.faint });
                    }
                    ui.painter().text(pos2(end - 12.0, r.center().y), Align2::RIGHT_CENTER, clock(if at_s > 0.0 { vo.secs - at_s } else { vo.secs }.max(0.0) + 0.49), font(12.5, W::M), p.sub);
                }
                Att::Poll(q) => {
                    let w = full.min(420.0);
                    Frame::new().fill(p.raised).corner_radius(12).inner_margin(Margin::same(14)).show(ui, |ui| {
                        ui.set_width(w - 28.0);
                        ui.spacing_mut().item_spacing.y = 7.0;
                        label(ui, &q.q, 15.5, W::B, p.text);
                        let total: u32 = q.opts.iter().map(|o| o.1).sum();
                        for (k, (o, n)) in q.opts.iter().enumerate() {
                            let (r, resp) = ui.allocate_exact_size(vec2(w - 28.0, 36.0), Sense::click());
                            let resp = named(resp, Role::RadioButton, o).on_hover_cursor(CursorIcon::PointingHand);
                            let f = ui.ctx().animate_value_with_time(resp.id, *n as f32 / total.max(1) as f32, 0.3);
                            let mine = q.mine == Some(k);
                            ui.painter().rect_filled(r, 9.0, p.main);
                            ui.painter().rect_filled(Rect::from_min_size(r.min, vec2((r.width() * f).max(14.0), r.height())), 9.0, if mine { alpha(p.accent, 0.36) } else { p.active });
                            if mine || resp.hovered() { ui.painter().rect_stroke(r, 9.0, Stroke::new(1.0, if mine { p.accent } else { p.faint }), StrokeKind::Inside); }
                            text_l(ui.painter(), r.left_center() + vec2(12.0, 0.0), o, font(14.0, W::M), p.text, r.width() - 90.0);
                            ui.painter().text(r.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, format!("{}%", (f * 100.0).round()), font(13.0, W::S), p.sub);
                            if mine { ui.painter().text(r.right_center() - vec2(56.0, 0.0), Align2::CENTER_CENTER, i::CHECK_CIRCLE, ico_fill(16.0), p.accent_text()); }
                            if resp.clicked() { acts.push(Do::Vote(m.id, k)) }
                        }
                        let words = if total == 1 { "1 vote".to_owned() } else { format!("{total} votes") };
                        label(ui, if q.until.is_empty() { words } else { format!("{words} · {}", q.until) }, 12.5, W::R, p.sub);
                    });
                }
                Att::Invite(k) => {
                    let Some(cm) = self.d.comms.get(*k) else { continue };
                    let (r, _) = ui.allocate_exact_size(vec2(full.min(360.0), 70.0), Sense::hover());
                    ui.painter().rect_filled(r, 12.0, p.raised);
                    let t = Rect::from_min_size(r.min + vec2(12.0, 11.0), vec2(42.0, 47.0));
                    comm_icon(ui.painter(), t, cm, 21.0, 0.0);
                    text_l(ui.painter(), r.min + vec2(66.0, 27.0), &cm.name, font(15.0, W::B), p.text, r.width() - 150.0);
                    text_l(ui.painter(), r.min + vec2(66.0, 47.0), &format!("{} members", cm.total), font(12.5, W::R), p.sub, 140.0);
                    at(ui, UiBuilder::new().id_salt(("inv", ai)).max_rect(Rect::from_min_size(pos2(r.right() - 78.0, r.center().y - 15.0), vec2(66.0, 30.0))), |ui| if btn_s(ui, Kind::Primary, None, "Visit").clicked() { acts.push(Do::Invite(*k)) });
                }
            }
        }
    }

    /// A file too big to copy to everyone, which comes straight from whoever shared it.
    fn big_file(&mut self, ui: &mut Ui, f: &FileRef, ai: usize, by: usize, full: f32, acts: &mut Vec<Do>) {
        use crate::media::Src;
        use porchlight_core::files::State;
        let p = pal();
        let Some(h) = f.big else { return };
        let mine = by == ME;
        let (st, here) = self.big_state(&h, mine, ui.input(|i| i.time));
        let film = crate::media::is_video(&f.name);
        let name = self.user(by).name.split(' ').next().unwrap_or("").to_owned();
        let (r, _) = ui.allocate_exact_size(vec2(full.min(420.0), 72.0), Sense::hover());
        ui.painter().rect_filled(r, 11.0, p.raised);
        ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(10.0, 12.0), Vec2::splat(46.0)), 10.0, alpha(p.rose, 0.2));
        ui.painter().text(r.min + vec2(33.0, 35.0), Align2::CENTER_CENTER, if film { i::FILM_STRIP } else { i::FILE_TEXT }, ico_fill(24.0), p.rose);
        let part = |n: u64| FileRef { name: String::new(), src: Src::Bytes(Default::default()), len: n, big: None, far: None }.size();
        let left = |g: &porchlight_core::files::Progress| if g.speed == 0 { String::new() } else { let s = (g.len - g.got.min(g.len)) / g.speed.max(1); if s >= 3600 { format!(", {} h {} min left", s / 3600, s % 3600 / 60) } else if s >= 60 { format!(", {} min left", s.div_ceil(60)) } else { format!(", {} s left", s.max(1)) } };
        // What it says, the buttons, and how full the bar is.
        let (words, btns, bar): (String, Vec<(&str, &str, Do)>, Option<f32>) = match &st {
            _ if mine => (if here { format!("{}. Shared from your computer, so leave it where it is", f.size()) } else { "You moved or changed it, so nobody can get it".into() }, vec![], None),
            None => (format!("{}. Comes straight from {name}'s computer", f.size()), vec![(i::DOWNLOAD_SIMPLE, "Download", Do::Fetch(f.clone(), by))], None),
            Some(g) => {
                let much = g.got as f32 / g.len.max(1) as f32;
                match &g.state {
                    State::Going => (format!("{} of {}, {}/s{}", part(g.got), f.size(), part(g.speed), left(g)), vec![(i::X, "Stop and throw away", Do::Drop(h)), (i::PAUSE, "Pause", Do::Hold(h, true))], Some(much)),
                    State::Waiting => (format!("{} of {}. Goes on when {name} is online", part(g.got), f.size()), vec![(i::X, "Stop and throw away", Do::Drop(h)), (i::PAUSE, "Pause", Do::Hold(h, true))], Some(much)),
                    State::Paused => (format!("Paused at {} of {}", part(g.got), f.size()), vec![(i::X, "Stop and throw away", Do::Drop(h)), (i::PLAY, "Go on", Do::Hold(h, false))], Some(much)),
                    State::Checking => ("Checking that everything arrived".into(), vec![], Some(1.0)),
                    State::Failed(e) => (e.clone(), vec![(i::X, "Stop and throw away", Do::Drop(h)), (i::ARROW_CLOCKWISE, "Try again", Do::Fetch(f.clone(), by))], None),
                    State::Done(at) if !at.exists() => (format!("{}. No longer in your Downloads", f.size()), vec![(i::DOWNLOAD_SIMPLE, "Download again", Do::Fetch(f.clone(), by))], None),
                    State::Done(at) => {
                        let mut b = vec![(i::FOLDER_OPEN, "Show in folder", Do::Folder(at.clone()))];
                        if film { b.push((i::PLAY, "Play", Do::Play(FileRef { src: Src::Path(at.clone()), ..f.clone() }))) }
                        (format!("{}. In your Downloads", f.size()), b, None)
                    }
                }
            }
        };
        let end = r.right() - 10.0 - btns.len() as f32 * 36.0;
        text_l(ui.painter(), pos2(r.left() + 68.0, r.top() + if bar.is_some() { 21.0 } else { 27.0 }), &f.name, font(14.0, W::S), p.text, end - r.left() - 74.0);
        text_l(ui.painter(), pos2(r.left() + 68.0, r.top() + if bar.is_some() { 40.0 } else { 47.0 }), &words, font(12.5, W::R), if matches!(st, Some(porchlight_core::files::Progress { state: State::Failed(_), .. })) || mine && !here { p.rose } else { p.sub }, end - r.left() - 74.0);
        if let Some(b) = bar {
            let t = Rect::from_min_size(pos2(r.left() + 68.0, r.top() + 54.0), vec2(end - r.left() - 76.0, 6.0));
            ui.painter().rect_filled(t, 3.0, p.active);
            ui.painter().rect_filled(t.with_max_x(t.left() + (t.width() * b).max(6.0)), 3.0, p.accent);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        for (k, (icon, tip, what)) in btns.into_iter().enumerate() {
            let b = Rect::from_center_size(pos2(r.right() - 26.0 - k as f32 * 36.0, r.center().y), Vec2::splat(34.0));
            at(ui, UiBuilder::new().id_salt(("big", ai, k)).max_rect(b), |ui| if icon_btn_ex(ui, icon, 34.0, tip, false, None).clicked() { acts.push(what) });
        }
    }

    pub fn media_gain(&self) -> f32 { if self.prefs.media_off { 0.0 } else { self.prefs.output * self.prefs.media * 1.8 } }

    /// Keep a clip's sound in step with its picture.
    pub fn clip_sound(&mut self, ui: &Ui, id: usize, scene: u8, secs: u32, on: &mut bool, at: f32) {
        let now = self.audio.current();
        if !*on { if now == Some(id) { self.audio.pause() } return }
        self.clip_seen = true;
        if now == Some(id) { self.audio.gain(self.media_gain()); return }
        // Something else was started since, so this one gives way.
        if now.is_some() && self.audio.state(id).is_none() && at > 0.3 { *on = false; return }
        if self.no_sound || ui.input(|i| i.pointer.primary_down()) { return }
        let key = Id::unique(("clip_sound", id));
        let vo = ui.data(|d| d.get_temp::<std::sync::Arc<crate::audio::Voice>>(key)).unwrap_or_else(|| { let v = crate::audio::Voice::demo(secs, if scene == 6 { crate::audio::RAIN } else { 40 + scene as u32 }); ui.data_mut(|d| d.insert_temp(key, v.clone())); v });
        self.audio.play(id, &vo, at, self.media_gain());
    }

    /// Searchable emoji grid. Returns the picked emoji.
    pub fn emoji_grid(&mut self, ui: &mut Ui, w: f32, h: f32) -> Option<&'static str> {
        let p = pal();
        let mut hit = None;
        // Show which one was chosen for a moment before acting on it.
        let hold = Id::unique("emoji_hold");
        let now = ui.input(|i| i.time);
        let mut held: Option<(&'static str, f64)> = ui.data(|d| d.get_temp(hold));
        if let Some((n, t)) = held { ui.ctx().request_repaint(); if now - t > if p.motion { 0.18 } else { 0.08 } { hit = Some(n); held = None } }
        ui.set_width(w);
        field(ui, "emoji_q", &mut self.picker_q, "Find an emoji", Some(i::MAGNIFYING_GLASS), w);
        ui.add_space(4.0);
        let q = self.picker_q.to_lowercase();
        ScrollArea::vertical().id_salt("eg").max_height(h).min_scrolled_height(h).auto_shrink([false, false]).show(ui, |ui| {
            let mut found = false;
            for (g, title) in [("faces", "Faces"), ("hands", "Hands"), ("symbols", "Symbols"), ("nature", "Outdoors"), ("food", "Food"), ("things", "Things")] {
                let list: Vec<_> = EMOJI.iter().filter(|e| e.1 == g && e.0.contains(&q)).collect();
                if list.is_empty() { continue }
                found = true;
                label(ui, title, 12.5, W::S, p.sub);
                let n = ((w - 8.0) / 36.0) as usize;
                for line in list.chunks(n) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        for e in line {
                            let (r, resp) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
                            let resp = named(resp, Role::Button, e.0).on_hover_cursor(CursorIcon::PointingHand);
                            if resp.hovered() { ui.painter().rect_filled(r, 8.0, p.active); }
                            art::paint_emoji(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(match held { Some((n, t)) if n == e.0 => { ui.painter().rect_filled(r, 9.0, alpha(p.accent, 0.35)); ui.painter().rect_stroke(r, 9.0, Stroke::new(2.0, p.accent), StrokeKind::Inside); 24.0 + 9.0 * (((now - t) / 0.18) as f32 * std::f32::consts::PI).sin().max(0.0) } _ if resp.is_pointer_button_down_on() => 21.0, _ if resp.hovered() => 27.0, _ => 24.0 })), e.0);
                            if resp.on_hover_text(format!(":{}:", e.0)).clicked() && held.is_none() { held = Some((e.0, now)); ui.ctx().request_repaint() }
                        }
                    });
                }
            }
            if !found { label(ui, format!("Nothing called \"{}\"", self.picker_q), 14.0, W::R, p.sub); }
        });
        ui.data_mut(|d| if let Some(h) = held { d.insert_temp(hold, h); } else { d.remove::<(&'static str, f64)>(hold); });
        hit
    }

    fn composer(&mut self, ui: &mut Ui, v: View, narrow: bool) {
        let p = pal();
        let key = self.key(v);
        let mut draft = self.drafts.remove(&key).unwrap_or_default();
        let id = Id::unique(("draft", key.clone(), self.salt));
        let shut = if matches!(v, View::Chan(c, _) if self.lockdown && c == 0) { Some("Posting is paused while the watch looks into something.".to_owned()) } else { self.no_post(v) };
        let locked = shut.is_some();
        let files = Self::comm_of(v).is_none_or(|c| self.can(c, "Attach files"));
        let (mut send, mut post_att) = (false, None);
        // Suggestions for the word at the text cursor. Arrows choose, Tab or Enter takes one.
        let focus = ui.memory(|m| m.has_focus(id));
        let here = TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range()).map_or(usize::MAX, |r| r.primary.index.0);
        let cut = draft.char_indices().nth(here).map_or(draft.len(), |x| x.0);
        let from = draft[..cut].rfind([' ', '\n']).map_or(0, |x| x + 1);
        let word = draft[from..cut].to_owned();
        // Cards need a board to be on.
        let board = Self::comm_of(v).filter(|c| self.app_room(*c, AppKind::Boards).is_some());
        // What to write, icon or person, title, note
        let mut sug: Vec<(String, Option<usize>, &'static str, String, String)> = vec![];
        if word.starts_with('/') && from == 0 && cut == draft.len() {
            sug.extend(SLASH.iter().filter(|s| s.0.starts_with(&word) && match s.0 { "/card" => board.is_some(), "/remind" => !self.real(), _ => true }).map(|s| (s.0.to_owned(), None, s.2, s.0.to_owned(), s.1.to_owned())));
        } else if let Some(q) = word.strip_prefix('@') {
            let q = q.to_lowercase();
            let fits = |u: &User| u.handle.starts_with(&q) || u.name.to_lowercase().split(' ').any(|w| w.starts_with(&q));
            let here: Vec<usize> = match v { View::Chan(c, _) => self.d.comms[c].members.clone(), View::Dm(k) => self.d.dms[k].with.clone(), _ => vec![] };
            sug.extend(here.into_iter().filter(|u| *u != ME && fits(self.user(*u))).take(6).map(|u| { let x = self.user(u); (format!("@{}", x.handle), Some(u), "", x.name.clone(), format!("@{}", x.handle)) }));
            if matches!(v, View::Chan(..)) && sug.len() < 6 && "everyone".starts_with(&q) { sug.push(("@everyone".into(), None, i::USERS, "everyone".into(), "Everybody in this channel".into())) }
        }
        if focus { self.sug_open = !sug.is_empty() }
        let hush = id.with("hush");
        if sug.is_empty() || ui.data(|d| d.get_temp::<String>(hush)).is_some_and(|h| h == word) { sug.clear() } else {
            let sid = id.with("sug");
            let (mut k, last): (usize, String) = ui.data(|d| d.get_temp(sid)).unwrap_or_default();
            if last != word || k >= sug.len() { k = 0 }
            let mut take = None;
            if focus {
                let n = sug.len();
                // Already spelled out in full? Then Enter sends, as usual.
                let whole = sug.iter().any(|s| s.0 == word);
                ui.input_mut(|i| {
                    if i.consume_key(Modifiers::NONE, Key::ArrowDown) { k = (k + 1) % n }
                    if i.consume_key(Modifiers::NONE, Key::ArrowUp) { k = (k + n - 1) % n }
                    if i.consume_key(Modifiers::NONE, Key::Tab) || !whole && i.consume_key(Modifiers::NONE, Key::Enter) { take = Some(k) }
                    if i.consume_key(Modifiers::NONE, Key::Escape) { take = Some(usize::MAX) }
                });
            }
            let moved = ui.input(|i| i.pointer.delta() != Vec2::ZERO);
            Frame::new().fill(p.raised).corner_radius(12).inner_margin(Margin::same(6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 1.0;
                for (j, (_, who, icon, title, note)) in sug.iter().enumerate() {
                    let (r, resp) = row(ui, 36.0, k == j, title);
                    let c = r.left_center() + vec2(20.0, 0.0);
                    match who { Some(u) => avatar(ui.painter(), c, 12.0, self.user(*u), None), None => { ui.painter().text(c, Align2::CENTER_CENTER, *icon, ico(18.0), p.accent_text()); } }
                    let w = text_l(ui.painter(), r.left_center() + vec2(42.0, 0.0), title, font(14.0, W::S), p.text, 200.0);
                    text_l(ui.painter(), r.left_center() + vec2(54.0 + w, 0.0), note, font(13.0, W::R), p.sub, (r.width() - 110.0 - w).max(10.0));
                    if k == j { ui.painter().text(r.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, "Tab", font(12.0, W::S), p.faint); }
                    if resp.hovered() && moved { k = j }
                    if resp.clicked() { take = Some(j) }
                }
            });
            ui.data_mut(|d| d.insert_temp(sid, (k, word.clone())));
            match take {
                Some(usize::MAX) => { ui.data_mut(|d| d.insert_temp(hush, word.clone())); }
                Some(j) => {
                    let put = format!("{} ", sug[j].0);
                    let rest = draft[cut..].strip_prefix(' ').unwrap_or(&draft[cut..]).to_owned();
                    draft = format!("{}{put}{rest}", &draft[..from]);
                    caret(ui.ctx(), id, draft[..from + put.len()].chars().count());
                    ui.memory_mut(|m| m.request_focus(id));
                }
                None => {}
            }
        }
        let reply = self.reply.get(&key).copied();
        if let Some(rid) = reply {
            let who = self.msg_of(v, rid).map(|m| self.user(m.by).name.clone()).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                ui.label(ic(i::ARROW_BEND_UP_LEFT, 15.0, p.accent_text()));
                label(ui, format!("Replying to {who}"), 13.0, W::M, p.sub);
                if icon_btn_ex(ui, i::X, 22.0, "Cancel reply", false, None).clicked() { self.reply.remove(&key); }
            });
        }
        if !locked && files && (focus || self.salt == 0 && !narrow) { self.paste_to = Some((key.clone(), focus)).filter(|_| focus || self.paste_to.as_ref().is_none_or(|x| !x.1)).or(self.paste_to.take()) }
        self.tray(ui, &key);
        Frame::new().fill(p.raised).stroke(Stroke::new(1.0, if focus { mix(p.line, p.accent, 0.65) } else { p.line })).corner_radius(14).inner_margin(Margin { left: 7, right: 5, top: 6, bottom: 6 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let tight = ui.available_width() < 232.0;
            if locked { ui.horizontal(|ui| { ui.set_height(34.0); ui.add_space(6.0); ui.label(icf(i::LOCK_SIMPLE, 17.0, p.faint)); label(ui, shut.unwrap(), 14.0, W::R, p.sub) }); return }
            if self.fmt_bar {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (icon, tip, m) in [(i::TEXT_B, "Bold", "**"), (i::TEXT_ITALIC, "Italic", "*"), (i::TEXT_STRIKETHROUGH, "Strikethrough", "~~"), (i::CODE, "Code", "`")] {
                        if icon_btn_ex(ui, icon, 28.0, tip, false, None).clicked() {
                            {
                                let sel = TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range()).map(|r| { let r = r.as_sorted_char_range(); (r.start.0, r.end.0) }).filter(|r| r.0 != r.1);
                                let b = |k: usize| draft.char_indices().nth(k).map(|x| x.0).unwrap_or(draft.len());
                                if let Some((a, z)) = sel { let (a, z) = (b(a), b(z)); draft.insert_str(z, m); draft.insert_str(a, m) } else { draft += &format!("{m}text{m}") }
                            }
                            ui.memory_mut(|m| m.request_focus(id));
                        }
                    }
                });
            }
            if self.rec.as_ref().is_some_and(|x| x.0 == key && x.1 == self.salt) {
                self.rec_seen = true;
                ui.ctx().request_repaint();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if icon_btn_ex(ui, i::TRASH, 34.0, "Throw away", false, None).clicked() { self.rec = None; self.audio.discard() }
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 74.0, 34.0), Sense::hover());
                    let n = ((r.width() - 66.0) / 5.0).max(0.0) as usize;
                    let (on, secs, lv) = self.audio.taking(n);
                    let t = ui.input(|i| i.time);
                    ui.painter().circle_filled(r.left_center() + vec2(9.0, 0.0), 5.0, if on { alpha(p.rose, 0.55 + 0.45 * (t * 4.0).sin().abs() as f32) } else { p.faint });
                    ui.painter().text(r.left_center() + vec2(22.0, 0.0), Align2::LEFT_CENTER, clock(secs), font(14.0, W::S), p.text);
                    for k in 0..n {
                        let v = (k + lv.len()).checked_sub(n).map(|j| lv[j]);
                        ui.painter().rect_filled(Rect::from_center_size(pos2(r.left() + 64.0 + k as f32 * 5.0, r.center().y), vec2(2.6, 3.0 + 23.0 * v.unwrap_or(0.0))), 1.3, if v.is_some() { p.accent_text() } else { p.active });
                    }
                    if on { if icon_btn_ex(ui, i::STOP, 34.0, "Stop recording", false, None).clicked() { self.audio.stop() } }
                    else { let _ = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover()); }
                    if icon_btn_ex(ui, i::PAPER_PLANE_RIGHT, 34.0, "Send voice message", false, Some(p.accent_text())).clicked() | (ui.memory(|m| m.focused().is_none()) && enter_with(ui, |_| true)) {
                        self.rec = None;
                        match self.audio.finish() { Some(v) => post_att = Some(Att::Voice(v)), None => self.say(ui.ctx(), "Too short. Hold on a moment longer") }
                    }
                });
                return;
            }
            // A new line after "1. something" starts the next number. After an empty number it ends the list.
            if focus && sug.is_empty() && enter_with(ui, |m| m.shift == (self.prefs.send_enter == 0) && !m.command) {
                let from = draft[..cut].rfind('\n').map_or(0, |x| x + 1);
                if let Some((n, rest)) = draft[from..cut].split_once(". ").and_then(|(n, r)| n.parse::<u32>().ok().map(|n| (n, r.trim().is_empty()))) {
                    ui.input_mut(|i| { i.consume_key(Modifiers::SHIFT, Key::Enter); i.consume_key(Modifiers::NONE, Key::Enter) });
                    let put = if rest { draft.replace_range(from..cut, ""); String::new() } else { format!("\n{}. ", n + 1) };
                    let at = if rest { from } else { cut };
                    draft.insert_str(at, &put);
                    caret(ui.ctx(), id, draft[..at + put.len()].chars().count());
                }
            }
            // The box grows with what is written, up to eight lines.
            let tall = ui.painter().layout_job(draft_job(&draft, ui.available_width() - 36.0 - if tight { 72.0 } else { 144.0 })).size().y + if draft.ends_with('\n') { 1.0 } else { 0.0 };
            let h = (tall + 12.0).clamp(34.0, 164.0);
            // The buttons stay on the last line, next to where the writing is.
            let room = ui.available_width();
            ui.allocate_ui_with_layout(vec2(room, h), Layout::left_to_right(Align::Max), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.set_min_height(h);
                let b = icon_btn_ex(ui, i::PLUS_CIRCLE, 34.0, "Add something", false, None);
                Popup::menu(&b).width(160.0).align(RectAlign::TOP_START).show(|ui| {
                    if files && menu_item(ui, i::PAPERCLIP, "File", "", false).clicked() { self.pick_files(ui.ctx(), key.clone()) }
                    if menu_item(ui, i::CHART_BAR_HORIZONTAL, "Poll", "", false).clicked() { self.new_poll(v, std::mem::take(&mut draft)) }
                    if menu_item(ui, i::GIF, "GIF", "", false).clicked() { self.picker_tab = 1; self.open_pick = Some((key.clone(), self.salt)) }
                    if menu_item(ui, i::STICKER, "Sticker", "", false).clicked() { self.picker_tab = 2; self.open_pick = Some((key.clone(), self.salt)) }
                    if tight && files && menu_item(ui, i::MICROPHONE, "Voice message", "", false).clicked() { self.rec = Some((key.clone(), self.salt)); self.rec_seen = true; self.audio.record() }
                });
                // The buttons on the right are 34 wide with 2 between them, so they end exactly at the edge.
                let tail = if tight { 72.0 } else { 144.0 };
                let w = ui.available_width() - tail;
                let mut hint = format!("Message {}", self.title(v).1);
                while hint.chars().count() > 8 && ui.painter().layout_no_wrap(hint.clone(), font(15.0, W::R), p.faint).size().x > w - 8.0 { let mut c: Vec<char> = hint.trim_end_matches('…').chars().collect(); c.pop(); hint = c.into_iter().collect::<String>().trim_end().to_owned() + "…" }
                let enter = self.prefs.send_enter == 0;
                let r = ui.allocate_ui_with_layout(vec2(w, h), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_size(vec2(w, h));
                    let mut paint = |ui: &Ui, s: &dyn TextBuffer, wrap: f32| ui.painter().layout_job(draft_job(s.as_str(), wrap));
                    ScrollArea::vertical().id_salt("draft").max_height(h).min_scrolled_height(0.0).show(ui, |ui| ui.add(TextEdit::multiline(&mut draft).id(id).layouter(&mut paint).lock_focus(!sug.is_empty()).frame(Frame::NONE).desired_rows(1).desired_width(w).font(font(15.0, W::R)).text_color(p.text).hint_text(t(hint, 15.0, W::R, p.faint)).return_key(if enter { KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter) } else { KeyboardShortcut::new(Modifiers::NONE, Key::Enter) }))).inner
                }).inner;
                if r.has_focus() {
                    send = enter_with(ui, |m| if enter { !m.shift } else { m.command });
                    if draft.is_empty() && ui.input(|i| i.key_pressed(Key::ArrowUp)) && let Some(m) = self.msgs(v).iter().rev().find(|m| m.by == ME) { self.editing = Some((m.id, m.text.clone())) }
                }
                if !tight {
                    if icon_btn_ex(ui, i::TEXT_T, 34.0, "Formatting", self.fmt_bar, None).clicked() { self.fmt_bar = !self.fmt_bar }
                    if icon_btn_if(ui, files, i::MICROPHONE, 34.0, if files { "Voice message" } else { "Your role can't send files or voice messages here" }).clicked() { self.rec = Some((key.clone(), self.salt)); self.rec_seen = true; self.audio.record() }
                }
                let b = icon_btn_ex(ui, i::SMILEY, 34.0, "Emoji, GIFs and stickers", false, None);
                let pid = Id::unique(("picker", key.clone(), self.salt));
                if self.open_pick.as_ref().is_some_and(|x| x.0 == key && x.1 == self.salt) && !Popup::is_any_open(ui.ctx()) { self.open_pick = None; Popup::open_id(ui.ctx(), pid) } else if self.open_pick.is_some() { ui.ctx().request_repaint() }
                Popup::menu(&b).id(pid).width(330.0).align(RectAlign::TOP_END).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                    ui.set_width(330.0);
                    seg(ui, "pick", &mut self.picker_tab, &["Emoji", "GIFs", "Stickers"]);
                    ui.add_space(4.0);
                    if self.picker_tab == 0 { if let Some(n) = self.emoji_grid(ui, 330.0, 250.0) { if !draft.is_empty() && !draft.ends_with(' ') { draft.push(' ') } draft += &format!(":{n}: ") } }
                    else if self.picker_tab == 2 {
                        ScrollArea::vertical().id_salt("stk").max_height(330.0).show(ui, |ui| for l in 0..art::STICKERS.len() / 3 { ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 4.0; for k in l * 3..l * 3 + 3 {
                            let (r, resp) = ui.allocate_exact_size(vec2(104.0, 104.0), Sense::click());
                            let resp = named(resp, Role::Button, art::STICKERS[k].0).on_hover_cursor(CursorIcon::PointingHand);
                            if resp.hovered() { ui.painter().rect_filled(r, 14.0, p.active); }
                            art::paint_sticker(ui.painter(), r.shrink(if resp.is_pointer_button_down_on() { 9.0 } else { 5.0 }), k);
                            if resp.on_hover_text(art::STICKERS[k].0).clicked() { post_att = Some(Att::Sticker(k)); ui.close() }
                        } }); });
                    }
                    else { if btn_ex(ui, Kind::Soft, Some(i::FOLDER_OPEN), "Choose a GIF from your computer", 328.0, 34.0, true).clicked() { self.pick_files(ui.ctx(), key.clone()); ui.close() }
                    for k in (0..art::LOOPS.len()).step_by(2) { ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 6.0; for j in k..k + 2 {
                        let (r, resp) = ui.allocate_exact_size(vec2(161.0, 84.0), Sense::click());
                        let resp = named(resp, Role::Button, art::LOOPS[j]).on_hover_cursor(CursorIcon::PointingHand);
                        art::paint_loop(ui.painter(), r, j);
                        if resp.hovered() { ui.painter().rect_stroke(r, 10.0, Stroke::new(2.0, p.accent), StrokeKind::Inside); }
                        if resp.clicked() { post_att = Some(Att::Loop(j)); ui.close() }
                    } }); } }
                });
                let ready = !draft.trim().is_empty() || self.pending.get(&key).is_some_and(|x| !x.is_empty());
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
                let resp = named(resp, Role::Button, "Send").on_hover_cursor(CursorIcon::PointingHand);
                let k = ui.ctx().animate_bool_with_time(resp.id, ready, 0.12);
                ui.painter().rect_filled(r.shrink(1.0), 10.0, mix(p.active, p.accent, k));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, i::PAPER_PLANE_RIGHT, ico_fill(18.0), mix(p.faint, p.accent_ink, k));
                if resp.clicked() { send = true }
            });
        });
        // Both message boxes keep this line, so they stay level with each other.
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 15.0), Sense::hover());
        let time = ui.input(|i| i.time);
        if ui.input(|i| i.events.iter().any(|e| matches!(e, Event::Text(_)))) && focus { self.typed(v, time) }
        let under = if self.real() { self.under_box(v, time) } else { match v { View::Chan(0, ch) if ch == self.d.comms[0].groups[0].chans.get(1).map_or(0, |c| c.id) => Some("Odalys"), View::Dm(k) if self.d.dms[k].with == [3] => Some("Priya"), _ => None }.map(|n| (true, format!("{n} is typing"))) };
        if let Some((dots, s)) = under.filter(|u| !u.0 || self.prefs.typing) {
            let t = if p.motion { art::now(ui.ctx()) } else { 0.0 };
            if dots { for k in 0..3 { let y = (t * 5.0 - k as f32 * 0.8).sin().max(0.0) * 3.0; ui.painter().circle_filled(pos2(r.left() + 12.0 + k as f32 * 7.0, r.center().y + 1.0 - y), 2.3, p.sub); } art::animate(ui.ctx()) }
            else { ui.painter().text(pos2(r.left() + 18.0, r.center().y + 1.0), Align2::CENTER_CENTER, i::CLOCK, ico(14.0), p.sub); }
            text_l(ui.painter(), pos2(r.left() + if dots { 36.0 } else { 32.0 }, r.center().y + 1.0), &s, font(12.5, W::M), p.sub, r.width() - 40.0);
        }
        if send {
            let s = draft.trim().to_owned();
            let files = self.pending.remove(&key).unwrap_or_default();
            if !files.is_empty() {
                draft.clear();
                self.post(v, s, files, reply);
                self.reply.remove(&key);
                ui.memory_mut(|m| m.request_focus(id));
            } else if !s.is_empty() {
                draft.clear();
                let s2 = match s.split(' ').next().unwrap() { "/shrug" => format!("{} ¯\\_(ツ)_/¯", s.trim_start_matches("/shrug").trim()), "/roll" => { let n = 1 + (ui.input(|i| i.time) * 1000.0) as u64 % 20; format!(":dice: rolled **{n}** out of 20") } _ => s.clone() };
                if s.starts_with("/poll") { self.new_poll(v, s.trim_start_matches("/poll").trim().to_owned()) }
                else if s.starts_with("/event") { self.plan_from(v) }
                else if s.starts_with("/card") { if let Some(c) = board { self.modal = Modal_::NewCard(self.d.comms[c].key, 0) } else { self.say(ui.ctx(), "There is no board here to put a card on") } }
                else if s.starts_with("/remind") && !self.real() { self.say(ui.ctx(), "Ferry will remind you in an hour") }
                else { self.post(v, s2, vec![], reply); self.reply.remove(&key); }
                ui.memory_mut(|m| m.request_focus(id));
            }
        }
        if let Some(a) = post_att { self.post(v, String::new(), vec![a], None) }
        self.drafts.insert(key, draft);
    }

    // ------------------------------------------------------------ side panel
    fn side_panel(&mut self, ui: &mut Ui, v: View) {
        let p = pal();
        Panel::right("side_r").default_size(if matches!(self.side, Side::Thread(_)) { 330.0 } else { 254.0 }).size_range(220.0..=440.0).resizable(true).frame(Frame::new().fill(p.side)).show_separator_line(false).show(ui, |ui| {
            match self.side {
                Side::Members | Side::Chat => self.member_list(ui, v),
                Side::Pins => {
                    self.side_title(ui, "Pinned");
                    let list = self.pinned_in(v);
                    if list.is_empty() { empty(ui, i::PUSH_PIN, "Nothing pinned yet", "Pin a message from its menu and it will be kept here.") }
                    self.result_list(ui, v, &list);
                }
                Side::Thread(id) => self.thread(ui, v, id),
                Side::None => {}
            }
        });
    }

    fn side_title(&mut self, ui: &mut Ui, s: &str) {
        Frame::new().inner_margin(Margin { left: 16, right: 10, top: 12, bottom: 6 }).show(ui, |ui| ui.horizontal(|ui| {
            label(ui, s, 16.5, W::D, pal().text);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| if icon_btn_ex(ui, i::X, 28.0, "Close panel", false, None).clicked() { self.side = Side::None });
        }));
    }

    fn result_list(&mut self, ui: &mut Ui, v: View, list: &[Msg]) {
        let p = pal();
        ScrollArea::vertical().id_salt("res").auto_shrink([false, false]).show(ui, |ui| Frame::new().inner_margin(Margin::same(12)).show(ui, |ui| {
            for m in list {
                let r = Frame::new().fill(p.main).corner_radius(11).inner_margin(Margin::same(11)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                        art::paint_avatar(ui.painter(), r.center(), 10.0, self.user(m.by).seed, 0, false);
                        label(ui, &self.user(m.by).name, 13.5, W::S, p.text);
                        label(ui, &m.at, 12.0, W::R, p.faint);
                    });
                    rich(ui, if m.text.is_empty() { "*Attachment*" } else { &m.text }, 13.5, p.sub, "");
                }).response.interact(Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                if r.clicked() { self.apply_act(ui.ctx(), v, Do::Jump(m.id)) }
            }
        }));
    }

    fn member_list(&mut self, ui: &mut Ui, v: View) {
        let p = pal();
        let comm = Self::comm_of(v);
        let groups: Vec<(String, Vec<usize>)> = match v {
            View::Dm(k) if self.d.dms[k].with.len() == 1 => { let u = self.d.dms[k].with[0]; ScrollArea::vertical().show(ui, |ui| self.profile_card(ui, u, true)); return }
            View::Dm(k) => { let mut w = self.d.dms[k].with.clone(); w.insert(0, ME); vec![("In this chat".into(), w)] }
            View::Chan(c, _) => {
                let cm = &self.d.comms[c];
                let on = |u: &usize| self.user(*u).status != Status::Offline;
                // Everyone appears once, under their highest role that is shown separately.
                let home = |u: usize| cm.roles.iter().position(|r| r.id != 0 && r.separate && r.members.contains(&u));
                let mut g: Vec<(String, Vec<usize>)> = cm.roles.iter().enumerate().filter(|(_, r)| r.id != 0 && r.separate).map(|(k, r)| (r.name.clone(), cm.members.iter().copied().filter(|u| on(u) && home(*u) == Some(k)).collect())).collect();
                g.push(("Around".into(), cm.members.iter().copied().filter(|u| on(u) && home(*u).is_none()).collect()));
                g.push(("Offline".into(), cm.members.iter().copied().filter(|u| !on(u)).collect()));
                g
            }
            _ => vec![],
        };
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| Frame::new().inner_margin(Margin { left: 8, right: 8, top: 10, bottom: 12 }).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let voiced = comm.map(|c| self.in_voice(ui, c)).unwrap_or_default();
            for (name, who) in groups {
                let who: Vec<usize> = who.into_iter().filter(|u| !voiced.contains(u)).collect();
                if who.is_empty() { continue }
                ui.horizontal(|ui| { ui.set_height(28.0); ui.add_space(8.0); label(ui, &name, 13.0, W::S, p.sub); label(ui, who.len().to_string(), 13.0, W::M, p.faint) });
                for u in who {
                    let us = self.user(u).clone();
                    let (r, resp) = row(ui, 44.0, false, &us.name);
                    let bg = if resp.hovered() { p.hover } else { p.side };
                    let off = us.status == Status::Offline;
                    avatar(ui.painter(), r.left_center() + vec2(23.0, 0.0), 15.0, &us, if off { None } else { Some(bg) });
                    if off { ui.painter().circle_filled(r.left_center() + vec2(23.0, 0.0), 15.5, alpha(p.side, 0.55)); }
                    let act = !us.activity.is_empty() && self.prefs.activity;
                    let y = if act { -8.0 } else { 0.0 };
                    let col = if off { p.faint } else { self.name_color(comm, u) };
                    let look = if off { Cosmetics { effect: 0, font: 0, ..us.look.clone() } } else { us.look.clone() };
                    fancy(ui.painter(), r.left_center() + vec2(47.0, y), &us.name, 14.5, &look, col, r.width() - 78.0);
                    if comm.is_some_and(|c| self.d.comms[c].owner == u) { ui.painter().text(r.right_center() - vec2(16.0, 0.0), Align2::CENTER_CENTER, i::CROWN, ico_fill(14.0), p.accent_text()); }
                    if act { text_l(ui.painter(), r.left_center() + vec2(47.0, 10.0), &us.activity, font(12.5, W::R), p.sub, r.width() - 56.0); }
                    if resp.clicked() { self.show_profile(ui.ctx(), u, r.left_top() - vec2(330.0, 0.0)) }
                    self.person_menu(&resp, u, comm);
                }
                ui.add_space(8.0);
            }
        }));
    }

    /// People in this community's voice channels. Volume bars and live levels show only in the call I am in.
    fn in_voice(&mut self, ui: &mut Ui, c: usize) -> Vec<usize> {
        let p = pal();
        let now = art::now(ui.ctx());
        let mut seen = vec![];
        let list: Vec<(usize, String)> = self.d.comms[c].groups.iter().flat_map(|g| &g.chans).filter(|x| x.kind == ChanKind::Voice && self.sees(c, x.id)).map(|x| (x.id, x.name.clone())).collect();
        for (id, name) in list {
            let v = View::Chan(c, id);
            let mut who = self.people(v);
            let mine = self.call.as_ref().is_some_and(|k| k.at == v);
            if mine { who.insert(0, ME) }
            if who.is_empty() { continue }
            if mine { art::animate(ui.ctx()) }
            ui.horizontal(|ui| { ui.set_height(28.0); ui.add_space(8.0); ui.label(icf(i::SPEAKER_HIGH, 14.0, p.leaf)); label(ui, &name, 13.0, W::S, p.text); label(ui, who.len().to_string(), 13.0, W::M, p.faint) });
            for u in who {
                let us = self.user(u).clone();
                let talk = self.talking(u, now, v);
                let (r, resp) = row(ui, 38.0, false, &us.name);
                let at = r.left_center() + vec2(23.0, 0.0);
                if talk { ui.painter().circle_stroke(at, 17.0, Stroke::new(2.0, p.leaf)); }
                avatar(ui.painter(), at, 14.0, &us, None);
                fancy(ui.painter(), r.left_center() + vec2(47.0, 0.0), &us.name, 14.5, &us.look, if talk { p.text } else { self.name_color(Some(c), u) }, r.width() - 80.0);
                let quiet = self.mic_off(u) || self.quiet.contains(&u);
                self.voice_marks(ui.painter(), r.right_center() - vec2(16.0, 0.0), u, 15.0);
                if resp.clicked() { self.show_profile(ui.ctx(), u, r.left_top() - vec2(330.0, 0.0)) }
                self.person_menu(&resp, u, Some(c));
                seen.push(u);
                if !mine { continue }
                ui.horizontal(|ui| {
                    ui.add_space(39.0);
                    let w = (ui.available_width() - 52.0).max(60.0);
                    let vol = if u == ME { &mut self.prefs.input } else { self.volumes.entry(u).or_insert(1.0) };
                    let max = if u == ME { 1.0 } else { 2.0 };
                    let s = slider(ui, vol, 0.0..=max, w, &format!("Volume of {}", us.name)).on_hover_text(if u == ME { "Your microphone" } else { "How loud they are for you" });
                    let (vol, pct) = (*vol, *vol * 100.0);
                    label(ui, format!("{pct:.0}%"), 12.0, W::M, p.sub);
                    let lv = if u == ME { if talk { self.audio.mic().0 } else { 0.0 } } else if talk && !quiet { (0.35 + 0.55 * ((now * 8.0 + u as f32).sin() * (now * 5.1).cos()).abs()) * (vol / max).sqrt() } else { 0.0 };
                    let b = Rect::from_min_size(s.rect.left_bottom() + vec2(0.0, -1.0), vec2(w, 3.0));
                    ui.painter().rect_filled(b, 1.5, alpha(p.active, 0.6));
                    if lv > 0.0 { ui.painter().rect_filled(Rect::from_min_size(b.min, vec2(w * lv.min(1.0), 3.0)), 1.5, p.leaf); }
                });
                ui.add_space(7.0);
            }
            ui.add_space(6.0);
        }
        seen
    }

    fn thread(&mut self, ui: &mut Ui, v: View, id: usize) {
        let p = pal();
        self.side_title(ui, "Thread");
        let Some(m) = self.msg_of(v, id).cloned() else { return };
        Panel::bottom("th_in").frame(Frame::new().inner_margin(Margin::same(12))).show_separator_line(false).show(ui, |ui| {
            let w = ui.available_width();
            let r = field(ui, "th", self.s("th"), "Reply in thread", None, w);
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.s("th").trim().is_empty() {
                let s = std::mem::take(self.s("th"));
                if let Some(k) = self.to(v) { let ctx = ui.ctx().clone(); self.answer_in(&ctx, k, id, s.trim().into()); return r.request_focus() }
                self.d.next += 1;
                let n = Msg { id: self.d.next, by: ME, text: s, at: "Now".into(), day: "Today", reply: None, react: vec![], att: vec![], edited: false, pinned: false, kind: MsgKind::Normal, thread: vec![], quotes: vec![] };
                if let Some(m) = self.msgs_mut(v).iter_mut().find(|m| m.id == id) { m.thread.push(n) }
                r.request_focus();
            }
        });
        ScrollArea::vertical().id_salt("thr").auto_shrink([false, false]).show(ui, |ui| Frame::new().inner_margin(Margin::symmetric(14, 6)).show(ui, |ui| {
            for (k, x) in std::iter::once(&m).chain(&m.thread).enumerate() {
                ui.horizontal_top(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                    art::paint_avatar(ui.painter(), r.center(), 14.0, self.user(x.by).seed, 0, false);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| { label(ui, &self.user(x.by).name, 14.0, W::S, self.name_color(Self::comm_of(v), x.by)); label(ui, &x.at, 12.0, W::R, p.faint) });
                        body(ui, &x.text, 14.5, mix(p.text, p.sub, 0.25), "wren", &[]);
                        for a in &x.att {
                            let what = match a { Att::Image(s, _) => Med::Scene(*s), Att::Photo(x) => Med::Pic(x.clone()), _ => continue };
                            let w = ui.available_width();
                            let (r, resp) = ui.allocate_exact_size(vec2(w, 110.0), Sense::click());
                            match &what { Med::Pic(x) => art::paint_pic(ui.painter(), r, x, 9, 1.0, Vec2::ZERO), Med::Scene(s) => art::paint_scene(ui.painter(), r, *s, 9), _ => {} }
                            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() { self.modal = Modal_::Media(Att0 { what, caption: String::new() }) }
                        }
                    });
                });
                ui.add_space(6.0);
                if k == 0 { ui.horizontal(|ui| { label(ui, match m.thread.len() { 0 => "No replies yet".to_owned(), 1 => "1 reply".into(), n => format!("{n} replies") }, 12.5, W::S, p.sub); let r = ui.available_rect_before_wrap(); ui.painter().hline(r.x_range(), r.top() + 9.0, Stroke::new(1.0, p.line)) }); ui.add_space(6.0) }
            }
        }));
    }
}

/// Enter was pressed, judged by the keys held at that very moment. Fast typists let go of Shift within the same frame.
fn enter_with(ui: &Ui, ok: impl Fn(&Modifiers) -> bool) -> bool {
    ui.input(|i| i.events.iter().any(|e| matches!(e, Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if ok(modifiers))))
}

/// The text being written. A real mention turns blue as soon as it is complete.
fn draft_job(s: &str, wrap: f32) -> LayoutJob {
    use eframe::egui::text::TextFormat;
    let p = pal();
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    let base = TextFormat::simple(font(15.0, W::R), p.text);
    let quiet = TextFormat { color: p.sub, ..base.clone() };
    for l in s.split_inclusive('\n') { if l.starts_with("> ") { job.append(l, 0.0, quiet.clone()); continue } for w in l.split_inclusive([' ', '\n']) {
        let core = w.trim_end_matches([' ', '\n', ',', '.', '!', '?', ')']);
        if core.starts_with('@') && is_person(core) {
            job.append(core, 0.0, TextFormat { font_id: font(15.0, W::S), color: p.sky, background: alpha(p.sky, 0.17), expand_bg: 1.5, ..Default::default() });
            job.append(&w[core.len()..], 0.0, base.clone());
        } else if w.as_ptr() == l.as_ptr() && w.strip_suffix(". ").is_some_and(|n| n.len() < 3 && n.chars().all(|c| c.is_ascii_digit())) { job.append(w, 0.0, quiet.clone()) }
        else { job.append(w, 0.0, base.clone()) }
    } }
    job
}

/// Seconds in a "1:07" label.
fn mins_secs(s: &str) -> u32 { s.split_once(':').map_or(0, |(m, s)| m.parse::<u32>().unwrap_or(0) * 60 + s.parse::<u32>().unwrap_or(0)) }

pub fn react(m: &mut Msg, n: &'static str) {
    if let Some(k) = m.react.iter().position(|r| r.name == n) {
        let r = &mut m.react[k];
        if r.mine { r.n -= 1 } else { r.n += 1 }
        r.mine = !r.mine;
        if r.n == 0 { m.react.remove(k); }
    } else { m.react.push(Reaction { name: n, n: 1, mine: true }) }
}

/// Minutes since midnight for "9:40 AM" style labels. "Now" counts as late.
pub fn mins(s: &str) -> i32 {
    let Some((h, rest)) = s.split_once(':') else { return 24 * 60 };
    let h: i32 = h.parse().unwrap_or(0);
    let m: i32 = rest.get(..2).and_then(|x| x.parse().ok()).unwrap_or(0);
    (h % 12 + if rest.ends_with("PM") { 12 } else { 0 }) * 60 + m
}
