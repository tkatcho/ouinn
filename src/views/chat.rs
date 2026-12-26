//! Text channels and direct messages: header, message list, composer and side panel.
use crate::app::*;
use crate::art;
use crate::data::*;
use crate::emoji_table::EMOJI;
use crate::icons as i;
use crate::kit::*;
use crate::media::{FileRef, Med};
use crate::theme::*;
use eframe::egui::*;

enum Do { Reply(usize), Edit(usize, String), Delete(usize), Pin(usize), React(usize, &'static str), Thread(usize), Profile(usize, Pos2), Vote(usize, usize), Media(Att0), Copy(String), Save(FileRef), SavePic(Med), CopyPic(Med), Play(FileRef), Jump(usize), Chan(String), Invite(usize) }

pub const SLASH: [(&str, &str, &str); 6] = [("/poll", "Ask everyone a question", i::CHART_BAR_HORIZONTAL), ("/event", "Plan something with sign-ups", i::CALENDAR_CHECK), ("/card", "Add a card to a board", i::KANBAN), ("/remind", "Ferry will nudge you later", i::BELL), ("/roll", "Roll a die", i::DICE_FIVE), ("/shrug", "You know the one", i::HAND_WAVING)];

impl App {
    pub fn msgs(&self, v: View) -> &Vec<Msg> {
        match v { View::Dm(k) => &self.d.dms[k].msgs, View::Chan(c, ch) => &self.d.comms[c].chan(ch).unwrap().msgs, _ => unreachable!() }
    }
    pub fn msgs_mut(&mut self, v: View) -> &mut Vec<Msg> {
        match v { View::Dm(k) => &mut self.d.dms[k].msgs, View::Chan(c, ch) => &mut self.d.comms[c].chan_mut(ch).unwrap().msgs, _ => unreachable!() }
    }
    pub fn post(&mut self, v: View, text: String, att: Vec<Att>, reply: Option<usize>) {
        self.d.next += 1;
        let m = Msg { id: self.d.next, by: ME, text, at: "Now".into(), day: "Today", reply, react: vec![], att, edited: false, pinned: false, kind: MsgKind::Normal, thread: vec![] };
        self.msgs_mut(v).push(m);
        self.scroll_down = true;
    }

    pub fn channel(&mut self, ui: &mut Ui, v: View, popped: bool) -> bool {
        let kind = match v { View::Chan(c, ch) => self.d.comms[c].chan(ch).unwrap().kind, _ => ChanKind::Text };
        let dock = self.chan_header(ui, v, kind, popped);
        if kind != ChanKind::Voice && self.call.as_ref().is_some_and(|c| c.at == v) {
            Panel::top(("dmcall", format!("{v:?}"))).default_size(330.0).size_range(200.0..=560.0).resizable(true).frame(Frame::new().fill(pal().rail)).show(ui, |ui| self.stage(ui, v));
        }
        match kind {
            ChanKind::Voice => {
                let chat = popped || self.side == Side::Chat;
                if (popped && ui.available_width() > 680.0) || (!popped && self.side != Side::None) {
                    Panel::right(("vside", popped, chat)).default_size(if chat { 336.0 } else { 268.0 }).size_range(if chat { 326.0 } else { 220.0 }..=460.0).resizable(true).frame(Frame::new().fill(if chat { pal().main } else { pal().side })).show(ui, |ui| if chat { self.chat_column(ui, v, true) } else { self.member_list(ui, v) });
                }
                CentralPanel::no_frame().frame(Frame::new().fill(pal().rail)).show(ui, |ui| self.stage(ui, v));
            }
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
        let mut dock = false;
        Panel::top(("head", format!("{v:?}"), popped)).exact_size(54.0).frame(Frame::new().fill(p.main).inner_margin(Margin::symmetric(16, 0))).show_separator_line(false).show(ui, |ui| {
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
                    else if !matches!(kind, ChanKind::App(_)) && !popped {
                        side(ui, i::USERS, "People", Side::Members);
                        side(ui, i::PUSH_PIN, "Pinned messages", Side::Pins);
                        side(ui, i::MAGNIFYING_GLASS, "Search this channel", Side::Search);
                    }
                    match v {
                        View::Chan(c, ch) if kind != ChanKind::Voice => { let x = self.d.comms[c].chan_mut(ch).unwrap(); if icon_btn(ui, if x.muted { i::BELL_SLASH } else { i::BELL }, if x.muted { "Unmute channel" } else { "Mute channel" }).clicked() { x.muted = !x.muted } }
                        View::Dm(_) if self.call.as_ref().is_none_or(|c| c.at != v) => {
                            if icon_btn(ui, i::VIDEO_CAMERA, "Start a video call").clicked() { self.join(ui.ctx(), v); if let Some(c) = &mut self.call { c.cam = true } }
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
        Panel::bottom(("comp", format!("{v:?}"), narrow)).frame(Frame::new().fill(pal().main).inner_margin(Margin { left: 14, right: 14, top: 4, bottom: 12 })).show_separator_line(false).show(ui, |ui| self.composer(ui, v, narrow));
        CentralPanel::no_frame().show(ui, |ui| self.message_list(ui, v, narrow));
    }

    fn message_list(&mut self, ui: &mut Ui, v: View, narrow: bool) {
        let p = pal();
        let msgs = std::mem::take(self.msgs_mut(v));
        let comm = Self::comm_of(v);
        let mut acts = vec![];
        // Row heights settle over the first few frames, so keep following the end for a moment.
        let settle = Id::unique(("settle", narrow, ui.ctx().viewport_id()));
        let left: u8 = if std::mem::take(&mut self.scroll_down) { 8 } else { ui.data(|d| d.get_temp(settle)).unwrap_or(0) };
        let down = left > 0;
        ui.data_mut(|d| d.insert_temp(settle, left.saturating_sub(1)));
        if down { ui.ctx().request_repaint() }
        let jump = self.flash.filter(|f| ui.input(|i| i.time) - f.1 < 0.05).map(|f| f.0);
        let out = ScrollArea::vertical().id_salt(("msgs", format!("{v:?}"), narrow)).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if !narrow || msgs.is_empty() { self.chan_intro(ui, v, narrow) }
            let mut prev: Option<&Msg> = None;
            for m in &msgs {
                if prev.is_none_or(|q| q.day != m.day) {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                    let g = ui.painter().layout_no_wrap(m.day.into(), font(12.5, W::S), p.sub);
                    let w = g.size().x + 20.0;
                    ui.painter().hline(Rangef::new(r.left() + 16.0, r.center().x - w * 0.5), r.center().y, Stroke::new(1.0, p.line));
                    ui.painter().hline(Rangef::new(r.center().x + w * 0.5, r.right() - 16.0), r.center().y, Stroke::new(1.0, p.line));
                    ui.painter().galley(r.center() - g.size() * 0.5, g, p.sub);
                    prev = None;
                }
                let grouped = prev.is_some_and(|q| q.by == m.by && q.kind == m.kind && m.reply.is_none() && q.day == m.day && m.kind == MsgKind::Normal && mins(&m.at) - mins(&q.at) < 7);
                let quoted = m.reply.and_then(|id| msgs.iter().find(|x| x.id == id));
                let r = self.message(ui, m, grouped, quoted, comm, narrow, &mut acts);
                if jump == Some(m.id) { r.scroll_to_me(Some(Align::Center)) }
                prev = Some(m);
            }
            ui.add_space(14.0);
            if down { ui.scroll_to_cursor_animation(Some(Align::BOTTOM), style::ScrollAnimation::none()) }
        });
        *self.msgs_mut(v) = msgs;
        // jump-to-latest button
        let away = out.content_size.y - out.inner_rect.height() - out.state.clamped_offset().y;
        if away > 260.0 {
            let r = Rect::from_center_size(pos2(out.inner_rect.center().x, out.inner_rect.bottom() - 22.0), vec2(150.0, 32.0));
            let b = named(ui.interact(r, ui.scope_id().with("latest"), Sense::click()), Role::Button, "Jump to latest").on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().rect_filled(r, 16.0, if b.hovered() { mix(p.accent, Color32::WHITE, 0.15) } else { p.accent });
            ui.painter().text(r.center() - vec2(8.0, 0.0), Align2::CENTER_CENTER, "Jump to latest", font(13.0, W::S), p.accent_ink);
            ui.painter().text(pos2(r.right() - 18.0, r.center().y), Align2::CENTER_CENTER, i::ARROW_DOWN, ico(14.0), p.accent_ink);
            if b.clicked() { self.scroll_down = true }
        }
        for a in acts { self.apply_act(ui.ctx(), v, a) }
    }

    fn apply_act(&mut self, ctx: &Context, v: View, a: Do) {
        let key = format!("{v:?}");
        match a {
            Do::Reply(id) => { self.reply.insert(key.clone(), id); ctx.memory_mut(|m| m.request_focus(Id::unique(("draft", key, self.salt)))) }
            Do::Edit(id, s) => if let Some(m) = self.msgs_mut(v).iter_mut().find(|m| m.id == id) && m.text != s { m.text = s; m.edited = true },
            Do::Delete(id) => self.modal = Modal_::Confirm("Delete this message?".into(), "It disappears for everyone in the conversation.".into(), Act::DeleteMsg(v, id)),
            Do::Pin(id) => { let mut on = false; if let Some(m) = self.msgs_mut(v).iter_mut().find(|m| m.id == id) { m.pinned = !m.pinned; on = m.pinned } self.say(ctx, if on { "Pinned" } else { "Unpinned" }) }
            Do::React(id, n) => { self.fx = Some((id, n, ctx.input(|i| i.time))); if let Some(m) = self.msgs_mut(v).iter_mut().find(|m| m.id == id) { react(m, n) } }
            Do::Thread(id) => self.side = Side::Thread(id),
            Do::Profile(u, at) => self.show_profile(ctx, u, at),
            Do::Vote(id, o) => if let Some(m) = self.msgs_mut(v).iter_mut().find(|m| m.id == id) { for a in &mut m.att { if let Att::Poll(q) = a { if let Some(b) = q.mine { q.opts[b].1 -= 1 } if q.mine == Some(o) { q.mine = None } else { q.opts[o].1 += 1; q.mine = Some(o) } } } },
            Do::Media(m) => self.modal = Modal_::Media(m),
            Do::Copy(s) => { ctx.copy_text(s); self.say(ctx, "Copied") }
            Do::Save(f) => self.save_file(ctx, f),
            Do::SavePic(m) => self.save_pic(ctx, m),
            Do::CopyPic(m) => self.copy_pic(ctx, m),
            Do::Play(f) => if let crate::media::Src::Path(path) = f.src && open::that_detached(path).is_err() { self.say(ctx, "No video player could open that") },
            Do::Jump(id) => { self.flash = Some((id, ctx.input(|i| i.time))); ctx.request_repaint() }
            Do::Chan(n) => if let View::Chan(c, _) = v && let Some(id) = self.d.comms[c].groups.iter().flat_map(|g| &g.chans).find(|x| x.name == n).map(|x| x.id) { self.go(View::Chan(c, id)) },
            Do::Invite(k) => self.go_comm(k),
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
                        let nb = named(ui.interact(name_r, row_id.with("name"), Sense::click()), Role::Button, &u.name).on_hover_cursor(CursorIcon::PointingHand);
                        if nb.hovered() { ui.painter().hline(Rangef::new(name_r.left(), name_r.right() - 7.0), r.bottom() - 1.0, Stroke::new(1.0, col)); }
                        on_person |= nb.contains_pointer();
                        self.person_menu(&nb, m.by, comm);
                        if nb.clicked() { acts.push(Do::Profile(m.by, r.left_bottom())) }
                    }
                    let maxw = ui.available_width().min(760.0);
                    ui.allocate_ui_with_layout(vec2(maxw, 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_max_width(maxw);
                        if let Some((id, buf)) = &mut self.editing && *id == m.id {
                            let r = area_field(ui, ("edit", *id, self.salt), buf, "Edit your message", 1, maxw);
                            let (mut save, mut cancel) = (false, false);
                            ui.horizontal(|ui| { save = btn_s(ui, Kind::Primary, None, "Save").clicked(); cancel = btn_s(ui, Kind::Ghost, None, "Cancel").clicked() });
                            if !r.has_focus() && !r.lost_focus() && !save { r.request_focus() }
                            if ui.input(|i| i.key_pressed(Key::Escape)) { cancel = true }
                            if save { let (id, s) = self.editing.take().unwrap(); acts.push(Do::Edit(id, s)) } else if cancel { self.editing = None }
                        } else if m.kind == MsgKind::Join {
                            label(ui, &m.text, 14.5, W::R, p.sub);
                        } else {
                            let list = m.text.contains('\n') && !m.text.contains('`');
                            for (k, ln) in m.text.split('\n').enumerate() {
                                if ln.is_empty() { continue }
                                if list && k > 0 { ui.horizontal_top(|ui| { ui.add_space(6.0); label(ui, format!("{k}"), 14.0, W::S, p.accent_text()); ui.add_space(8.0); ui.vertical(|ui| rich(ui, ln, 15.0, mix(p.text, p.sub, 0.25), &me_handle)); }); }
                                else if let Some(hit) = rich(ui, ln, 15.0, mix(p.text, p.sub, 0.25), &me_handle) {
                                    if let Some(h) = hit.strip_prefix('@') && let Some(u) = self.d.users.iter().position(|u| u.handle == h) { acts.push(Do::Profile(u, ui.input(|i| i.pointer.interact_pos()).unwrap_or(ui.min_rect().max))) }
                                    else if let Some(h) = hit.strip_prefix('#') { acts.push(Do::Chan(h.into())) }
                                }
                            }
                        }
                        if m.edited { label(ui, "edited", 11.5, W::R, p.faint); }
                        self.attachments(ui, m, narrow, acts);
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
                            let w = text_l(ui.painter(), pos2(x, r.center().y), &format!("{} replies", m.thread.len()), font(13.5, W::S), p.sky, 100.0);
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
        if over && m.kind != MsgKind::Join { self.hover_bar(ui, m, r, narrow, acts) }
        // Right-clicking the person opens their menu instead.
        if !(on_person && ui.input(|i| i.pointer.secondary_released() || i.pointer.secondary_pressed())) { row_resp.container_context_menu(|ui| self.msg_menu(ui, m, acts)); }
        row_resp.with_new_rect(r)
    }

    fn react_popup(&mut self, b: &Response, pid: Id, id: usize, acts: &mut Vec<Do>) {
        Popup::menu(b).id(pid).width(300.0).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| if let Some(n) = self.emoji_grid(ui, 300.0, 220.0) { acts.push(Do::React(id, n)); ui.close() });
    }

    fn msg_menu(&mut self, ui: &mut Ui, m: &Msg, acts: &mut Vec<Do>) {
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
        if menu_item(ui, i::CHATS_CIRCLE, "Start a thread", "", false).clicked() { acts.push(Do::Thread(m.id)) }
        let pic = m.att.iter().find_map(|a| match a { Att::Image(s, _) => Some(Med::Scene(*s)), Att::Photo(x) => Some(Med::Pic(x.clone())), _ => None });
        if let Some(x) = pic {
            if menu_item(ui, i::IMAGE, "Copy picture", "", false).clicked() { acts.push(Do::CopyPic(x.clone())) }
            if menu_item(ui, i::DOWNLOAD_SIMPLE, "Save picture", "", false).clicked() { acts.push(Do::SavePic(x)) }
        }
        if let Some(f) = m.att.iter().find_map(|a| match a { Att::File(f) | Att::Clip(f) => Some(f.clone()), _ => None }) && menu_item(ui, i::DOWNLOAD_SIMPLE, "Download file", "", false).clicked() { acts.push(Do::Save(f)) }
        if !m.text.is_empty() && menu_item(ui, i::COPY, "Copy text", "", false).clicked() { acts.push(Do::Copy(m.text.clone())) }
        if menu_item(ui, i::LINK, "Copy link", "", false).clicked() { acts.push(Do::Copy(format!("porchlight://message/{}", m.id))) }
        if menu_item(ui, i::PUSH_PIN, if m.pinned { "Unpin" } else { "Pin" }, "", false).clicked() { acts.push(Do::Pin(m.id)) }
        menu_sep(ui);
        if m.by == ME && menu_item(ui, i::PENCIL_SIMPLE, "Edit", "", false).clicked() { self.editing = Some((m.id, m.text.clone())) }
        if menu_item(ui, i::TRASH, "Delete", "", true).clicked() { acts.push(Do::Delete(m.id)) }
    }

    fn hover_bar(&mut self, ui: &mut Ui, m: &Msg, r: Rect, narrow: bool, acts: &mut Vec<Do>) {
        let p = pal();
        let n = if m.by == ME { 5.0 } else { 4.0 };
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
            let b = icon_btn_ex(ui, i::DOTS_THREE, 28.0, "More", false, None);
            Popup::menu(&b).id(Id::unique(("mm", m.id, self.salt))).width(214.0).show(|ui| self.msg_menu(ui, m, acts));
        });
    }

    fn attachments(&mut self, ui: &mut Ui, m: &Msg, narrow: bool, acts: &mut Vec<Do>) {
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
                Att::Clip(f) => {
                    let w = full.min(430.0);
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 118.0), Sense::click());
                    let resp = named(resp, Role::Button, "Play video").on_hover_cursor(CursorIcon::PointingHand);
                    ui.painter().rect_filled(r, 11.0, if resp.hovered() { p.active } else { p.raised });
                    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(118.0, 118.0)), CornerRadius { nw: 11, sw: 11, ..CornerRadius::ZERO }, p.rail);
                    let c = r.min + vec2(59.0, 59.0);
                    ui.painter().circle_filled(c, 25.0, p.accent);
                    ui.painter().text(c + vec2(1.0, 0.0), Align2::CENTER_CENTER, i::PLAY, ico_fill(22.0), p.accent_ink);
                    text_l(ui.painter(), r.min + vec2(134.0, 38.0), &f.name, font(14.5, W::S), p.text, w - 190.0);
                    text_l(ui.painter(), r.min + vec2(134.0, 60.0), &f.size(), font(12.5, W::R), p.sub, 120.0);
                    text_l(ui.painter(), r.min + vec2(134.0, 82.0), "Plays in your video player", font(12.5, W::R), p.sub, w - 144.0);
                    at(ui, UiBuilder::new().id_salt(("dl", ai)).max_rect(Rect::from_min_size(r.right_top() + vec2(-42.0, 10.0), Vec2::splat(32.0))), |ui| if icon_btn(ui, i::DOWNLOAD_SIMPLE, "Download").clicked() { acts.push(Do::Save(f.clone())) });
                    if resp.clicked() { acts.push(Do::Play(f.clone())) }
                }
                Att::Video(s, len) => {
                    let w = full.min(430.0);
                    let (r, resp) = ui.allocate_exact_size(vec2(w, w * 0.56), Sense::click());
                    let resp = named(resp, Role::Button, "Play video").on_hover_cursor(CursorIcon::PointingHand);
                    art::paint_scene(ui.painter(), r, *s, 11);
                    ui.painter().circle_filled(r.center(), if resp.hovered() { 30.0 } else { 27.0 }, p.accent);
                    ui.painter().text(r.center() + vec2(1.0, 0.0), Align2::CENTER_CENTER, i::PLAY, ico_fill(24.0), p.accent_ink);
                    let b = Rect::from_min_size(r.left_bottom() + vec2(10.0, -32.0), vec2(48.0, 22.0));
                    ui.painter().rect_filled(b, 7.0, Color32::from_black_alpha(170));
                    ui.painter().text(b.center(), Align2::CENTER_CENTER, len, font(12.5, W::S), Color32::WHITE);
                    if resp.clicked() { acts.push(Do::Media(Att0 { what: Med::Video(*s), caption: "Clip".into() })) }
                }
                Att::File(f) => {
                    let (r, _) = ui.allocate_exact_size(vec2(full.min(360.0), 58.0), Sense::hover());
                    ui.painter().rect_filled(r, 11.0, p.raised);
                    ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(10.0, 10.0), Vec2::splat(38.0)), 9.0, alpha(p.rose, 0.2));
                    ui.painter().text(r.min + vec2(29.0, 29.0), Align2::CENTER_CENTER, i::FILE_TEXT, ico_fill(21.0), p.rose);
                    text_l(ui.painter(), r.min + vec2(58.0, 21.0), &f.name, font(14.0, W::S), p.text, r.width() - 108.0);
                    text_l(ui.painter(), r.min + vec2(58.0, 40.0), &f.size(), font(12.5, W::R), p.sub, 100.0);
                    let br = Rect::from_center_size(pos2(r.right() - 26.0, r.center().y), Vec2::splat(32.0));
                    at(ui, UiBuilder::new().id_salt(("dl", ai)).max_rect(br), |ui| if icon_btn(ui, i::DOWNLOAD_SIMPLE, "Download").clicked() { acts.push(Do::Save(f.clone())) });
                }
                Att::Link(site, title, body, s) if self.prefs.previews => {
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
                Att::Voice(secs) => {
                    let id = Id::unique(("voice", m.id, self.salt));
                    let mut st: (bool, f32) = ui.data(|d| d.get_temp(id)).unwrap_or((false, 0.0));
                    let (r, resp) = ui.allocate_exact_size(vec2(full.min(330.0), 52.0), Sense::click());
                    let resp = named(resp, Role::Button, if st.0 { "Pause voice note" } else { "Play voice note" }).on_hover_cursor(CursorIcon::PointingHand);
                    ui.painter().rect_filled(r, 12.0, p.raised);
                    ui.painter().circle_filled(r.left_center() + vec2(27.0, 0.0), 17.0, p.accent);
                    ui.painter().text(r.left_center() + vec2(27.0, 0.0), Align2::CENTER_CENTER, if st.0 { i::PAUSE } else { i::PLAY }, ico_fill(16.0), p.accent_ink);
                    if resp.clicked() { st.0 = !st.0 }
                    if st.0 { st.1 += ui.input(|i| i.stable_dt).min(0.1); if st.1 > *secs as f32 { st = (false, 0.0) } ui.ctx().request_repaint() }
                    let n = 42;
                    let w = r.width() - 116.0;
                    for k in 0..n {
                        let h = 4.0 + 22.0 * ((k as f32 * 0.9 + m.id as f32).sin() * (k as f32 * 0.37 + 1.0).cos()).abs();
                        let x = r.left() + 56.0 + k as f32 / n as f32 * w;
                        ui.painter().rect_filled(Rect::from_center_size(pos2(x, r.center().y), vec2(2.6, h)), 1.3, if (k as f32 / n as f32) < st.1 / *secs as f32 { p.accent_text() } else { p.faint });
                    }
                    let left = *secs - st.1 as u32;
                    ui.painter().text(pos2(r.right() - 14.0, r.center().y), Align2::RIGHT_CENTER, format!("{}:{:02}", left / 60, left % 60), font(12.5, W::M), p.sub);
                    ui.data_mut(|d| d.insert_temp(id, st));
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
                        label(ui, if q.until.is_empty() { format!("{total} votes") } else { format!("{total} votes · {}", q.until) }, 12.5, W::R, p.sub);
                    });
                }
                Att::Invite(k) => {
                    let Some(cm) = self.d.comms.get(*k) else { continue };
                    let (r, _) = ui.allocate_exact_size(vec2(full.min(360.0), 70.0), Sense::hover());
                    ui.painter().rect_filled(r, 12.0, p.raised);
                    let t = Rect::from_min_size(r.min + vec2(12.0, 11.0), vec2(42.0, 47.0));
                    ui.painter().rect_filled(t, art::arch(42.0), cm.color);
                    ui.painter().text(t.center(), Align2::CENTER_CENTER, cm.icon, ico_fill(21.0), ink_on(cm.color));
                    text_l(ui.painter(), r.min + vec2(66.0, 27.0), &cm.name, font(15.0, W::B), p.text, r.width() - 150.0);
                    text_l(ui.painter(), r.min + vec2(66.0, 47.0), &format!("{} members", cm.total), font(12.5, W::R), p.sub, 140.0);
                    at(ui, UiBuilder::new().id_salt(("inv", ai)).max_rect(Rect::from_min_size(pos2(r.right() - 78.0, r.center().y - 15.0), vec2(66.0, 30.0))), |ui| if btn_s(ui, Kind::Primary, None, "Visit").clicked() { acts.push(Do::Invite(*k)) });
                }
            }
        }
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
        let key = format!("{v:?}");
        let mut draft = self.drafts.remove(&key).unwrap_or_default();
        let id = Id::unique(("draft", key.clone(), self.salt));
        let locked = matches!(v, View::Chan(c, _) if self.lockdown && c == 0);
        let (mut send, mut post_att) = (false, None);
        // slash and mention suggestions
        let last = draft.rsplit([' ', '\n']).next().unwrap_or("").to_owned();
        if draft.starts_with('/') && !draft.contains(' ') {
            let hits: Vec<_> = SLASH.iter().filter(|s| s.0.starts_with(&draft)).collect();
            if !hits.is_empty() { Frame::new().fill(p.raised).corner_radius(12).inner_margin(Margin::same(6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 1.0;
                for s in hits {
                    let (r, resp) = row(ui, 36.0, false, s.0);
                    ui.painter().text(r.left_center() + vec2(20.0, 0.0), Align2::CENTER_CENTER, s.2, ico(18.0), p.accent_text());
                    let w = text_l(ui.painter(), r.left_center() + vec2(40.0, 0.0), s.0, font(14.0, W::S), p.text, 120.0);
                    text_l(ui.painter(), r.left_center() + vec2(54.0 + w, 0.0), s.1, font(13.5, W::R), p.sub, r.width() - 80.0 - w);
                    if resp.clicked() { draft = format!("{} ", s.0); ui.memory_mut(|m| m.request_focus(id)) }
                }
            }); }
        } else if let Some(q) = last.strip_prefix('@') {
            let q = q.to_lowercase();
            let hits: Vec<usize> = (1..self.d.users.len()).filter(|u| { let u = &self.d.users[*u]; u.handle.starts_with(&q) || u.name.to_lowercase().starts_with(&q) }).take(5).collect();
            if !hits.is_empty() { Frame::new().fill(p.raised).corner_radius(12).inner_margin(Margin::same(6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 1.0;
                for u in hits {
                    let nm = self.user(u).name.clone();
                    let (r, resp) = row(ui, 36.0, false, &nm);
                    avatar(ui.painter(), r.left_center() + vec2(20.0, 0.0), 12.0, self.user(u), None);
                    let w = text_l(ui.painter(), r.left_center() + vec2(42.0, 0.0), &nm, font(14.0, W::S), p.text, 180.0);
                    text_l(ui.painter(), r.left_center() + vec2(52.0 + w, 0.0), &format!("@{}", self.user(u).handle), font(13.0, W::R), p.sub, 140.0);
                    if resp.clicked() { draft.truncate(draft.len() - last.len()); draft += &format!("@{} ", self.user(u).handle); ui.memory_mut(|m| m.request_focus(id)) }
                }
            }); }
        }
        let reply = self.reply.get(&key).copied();
        if let Some(rid) = reply {
            let who = self.msgs(v).iter().find(|m| m.id == rid).map(|m| self.user(m.by).name.clone()).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                ui.label(ic(i::ARROW_BEND_UP_LEFT, 15.0, p.accent_text()));
                label(ui, format!("Replying to {who}"), 13.0, W::M, p.sub);
                if icon_btn_ex(ui, i::X, 22.0, "Cancel reply", false, None).clicked() { self.reply.remove(&key); }
            });
        }
        let focus = ui.memory(|m| m.has_focus(id));
        if focus || self.salt == 0 && !narrow { self.paste_to = Some((key.clone(), focus)).filter(|_| focus || self.paste_to.as_ref().is_none_or(|x| !x.1)).or(self.paste_to.take()) }
        self.tray(ui, &key);
        Frame::new().fill(p.raised).stroke(Stroke::new(1.0, if focus { mix(p.line, p.accent, 0.65) } else { p.line })).corner_radius(14).inner_margin(Margin { left: 7, right: 5, top: 6, bottom: 6 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let tight = ui.available_width() < 232.0;
            if locked { ui.horizontal(|ui| { ui.set_height(34.0); ui.add_space(6.0); ui.label(icf(i::LOCK_KEY, 17.0, p.rose)); label(ui, "Posting is paused while the watch looks into something.", 14.0, W::R, p.sub) }); return }
            if self.fmt_bar {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (icon, tip, m) in [(i::TEXT_B, "Bold", "**"), (i::TEXT_ITALIC, "Italic", "*"), (i::TEXT_STRIKETHROUGH, "Strikethrough", "~~"), (i::CODE, "Code", "`"), (i::QUOTES, "Quote", ">")] {
                        if icon_btn_ex(ui, icon, 28.0, tip, false, None).clicked() {
                            if m == ">" { draft.insert_str(0, "> ") } else {
                                let sel = TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range()).map(|r| { let r = r.as_sorted_char_range(); (r.start.0, r.end.0) }).filter(|r| r.0 != r.1);
                                let b = |k: usize| draft.char_indices().nth(k).map(|x| x.0).unwrap_or(draft.len());
                                if let Some((a, z)) = sel { let (a, z) = (b(a), b(z)); draft.insert_str(z, m); draft.insert_str(a, m) } else { draft += &format!("{m}text{m}") }
                            }
                            ui.memory_mut(|m| m.request_focus(id));
                        }
                    }
                });
            }
            if let Some((_, _, from)) = self.rec.clone().filter(|x| x.0 == key && x.1 == self.salt) {
                let secs = (ui.input(|i| i.time) - from) as f32;
                ui.ctx().request_repaint();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if icon_btn_ex(ui, i::TRASH, 34.0, "Throw away", false, None).clicked() { self.rec = None }
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 38.0, 34.0), Sense::hover());
                    ui.painter().circle_filled(r.left_center() + vec2(9.0, 0.0), 5.0, alpha(p.rose, 0.55 + 0.45 * (secs * 4.0).sin().abs()));
                    ui.painter().text(r.left_center() + vec2(22.0, 0.0), Align2::LEFT_CENTER, format!("{}:{:02}", secs as u32 / 60, secs as u32 % 60), font(14.0, W::S), p.text);
                    let n = ((r.width() - 66.0) / 5.0).max(0.0) as usize;
                    for k in 0..n {
                        let a = secs * 9.0 - (n - k) as f32;
                        let h = if a < 0.0 { 3.0 } else { 4.0 + 20.0 * ((a * 0.9).sin() * (a * 0.37).cos()).abs() };
                        ui.painter().rect_filled(Rect::from_center_size(pos2(r.left() + 64.0 + k as f32 * 5.0, r.center().y), vec2(2.6, h)), 1.3, if a < 0.0 { p.active } else { p.accent_text() });
                    }
                    if icon_btn_ex(ui, i::PAPER_PLANE_RIGHT, 34.0, "Send voice message", false, Some(p.accent_text())).clicked() { self.rec = None; post_att = Some(Att::Voice((secs as u32).max(1))) }
                });
                return;
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let b = icon_btn_ex(ui, i::PLUS_CIRCLE, 34.0, "Add something", false, None);
                Popup::menu(&b).width(160.0).align(RectAlign::TOP_START).show(|ui| {
                    if menu_item(ui, i::PAPERCLIP, "File", "", false).clicked() { self.pick_files(ui.ctx(), key.clone()) }
                    if menu_item(ui, i::CHART_BAR_HORIZONTAL, "Poll", "", false).clicked() { self.new_poll(v, std::mem::take(&mut draft)) }
                    if menu_item(ui, i::GIF, "GIF", "", false).clicked() { self.picker_tab = 1; self.open_pick = Some((key.clone(), self.salt)) }
                    if menu_item(ui, i::STICKER, "Sticker", "", false).clicked() { self.picker_tab = 2; self.open_pick = Some((key.clone(), self.salt)) }
                    if tight && menu_item(ui, i::MICROPHONE, "Voice message", "", false).clicked() { self.rec = Some((key.clone(), self.salt, ui.input(|i| i.time))) }
                });
                // The buttons on the right are 34 wide with 2 between them, so they end exactly at the edge.
                let tail = if tight { 72.0 } else { 144.0 };
                let w = ui.available_width() - tail;
                let mut hint = format!("Message {}", self.title(v).1);
                while hint.chars().count() > 8 && ui.painter().layout_no_wrap(hint.clone(), font(15.0, W::R), p.faint).size().x > w - 8.0 { let mut c: Vec<char> = hint.trim_end_matches('…').chars().collect(); c.pop(); hint = c.into_iter().collect::<String>().trim_end().to_owned() + "…" }
                let enter = self.prefs.send_enter == 0;
                let r = ui.allocate_ui_with_layout(vec2(w, 34.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_width(w);
                    ui.add(TextEdit::multiline(&mut draft).id(id).frame(Frame::NONE).desired_rows(1).desired_width(w).font(font(15.0, W::R)).text_color(p.text).hint_text(t(hint, 15.0, W::R, p.faint)).return_key(if enter { KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter) } else { KeyboardShortcut::new(Modifiers::NONE, Key::Enter) }))
                }).inner;
                if r.has_focus() {
                    send = ui.input(|i| i.key_pressed(Key::Enter) && if enter { !i.modifiers.shift } else { i.modifiers.command });
                    if draft.is_empty() && ui.input(|i| i.key_pressed(Key::ArrowUp)) && let Some(m) = self.msgs(v).iter().rev().find(|m| m.by == ME) { self.editing = Some((m.id, m.text.clone())) }
                }
                if !tight {
                    if icon_btn_ex(ui, i::TEXT_T, 34.0, "Formatting", self.fmt_bar, None).clicked() { self.fmt_bar = !self.fmt_bar }
                    if icon_btn_ex(ui, i::MICROPHONE, 34.0, "Voice message", false, None).clicked() { self.rec = Some((key.clone(), self.salt, ui.input(|i| i.time))) }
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
        let typing = match v { View::Chan(0, ch) if ch == self.d.comms[0].groups[0].chans.get(1).map_or(0, |c| c.id) => Some("Odalys"), View::Dm(k) if self.d.dms[k].with == [3] => Some("Priya"), _ => None };
        if let Some(n) = typing.filter(|_| self.prefs.typing) {
            let t = if p.motion { art::now(ui.ctx()) } else { 0.0 };
            for k in 0..3 { let y = (t * 5.0 - k as f32 * 0.8).sin().max(0.0) * 3.0; ui.painter().circle_filled(pos2(r.left() + 12.0 + k as f32 * 7.0, r.center().y + 1.0 - y), 2.3, p.sub); }
            art::animate(ui.ctx());
            text_l(ui.painter(), pos2(r.left() + 36.0, r.center().y + 1.0), &format!("{n} is typing"), font(12.5, W::M), p.sub, r.width() - 40.0);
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
                else if s.starts_with("/event") { self.modal = Modal_::NewEvent }
                else if s.starts_with("/card") { self.modal = Modal_::NewCard(0) }
                else if s.starts_with("/remind") { self.say(ui.ctx(), "Ferry will remind you in an hour") }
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
                    let list: Vec<Msg> = self.msgs(v).iter().filter(|m| m.pinned).cloned().collect();
                    if list.is_empty() { empty(ui, i::PUSH_PIN, "Nothing pinned yet", "Pin a message from its menu and it will be kept here.") }
                    self.result_list(ui, v, &list);
                }
                Side::Search => {
                    self.side_title(ui, "Search");
                    Frame::new().inner_margin(Margin::symmetric(12, 0)).show(ui, |ui| { let w = ui.available_width(); field(ui, "chq", self.s("chq"), "Words, names or files", Some(i::MAGNIFYING_GLASS), w) });
                    let q = self.s("chq").to_lowercase();
                    if q.len() < 2 { empty(ui, i::MAGNIFYING_GLASS, "Find a message", "Type at least two letters.") }
                    else {
                        let list: Vec<Msg> = self.msgs(v).iter().filter(|m| m.text.to_lowercase().contains(&q) || self.user(m.by).name.to_lowercase().contains(&q)).cloned().collect();
                        if list.is_empty() { empty(ui, i::MAGNIFYING_GLASS, "No matches", "Try a shorter word, or someone's name.") }
                        self.result_list(ui, v, &list);
                    }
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
                let mut g: Vec<_> = cm.roles.iter().map(|r| (if r.name == "Everyone" { "Around".to_owned() } else { r.name.clone() }, r.members.iter().copied().filter(|u| on(u) && cm.members.contains(u)).collect::<Vec<_>>())).collect();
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
                    if act { text_l(ui.painter(), r.left_center() + vec2(47.0, 10.0), &us.activity, font(12.5, W::R), p.sub, r.width() - 56.0); }
                    if resp.clicked() { self.show_profile(ui.ctx(), u, r.left_top() - vec2(330.0, 0.0)) }
                    self.person_menu(&resp, u, comm);
                }
                ui.add_space(8.0);
            }
        }));
    }

    /// People in this community's voice channels, each with a volume bar and a live level under the name.
    fn in_voice(&mut self, ui: &mut Ui, c: usize) -> Vec<usize> {
        let p = pal();
        let now = art::now(ui.ctx());
        let mut seen = vec![];
        let list: Vec<(usize, String)> = self.d.comms[c].groups.iter().flat_map(|g| &g.chans).filter(|x| x.kind == ChanKind::Voice).map(|x| (x.id, x.name.clone())).collect();
        for (id, name) in list {
            let v = View::Chan(c, id);
            let mut who = self.people(v);
            if self.call.as_ref().is_some_and(|k| k.at == v) { who.insert(0, ME) }
            if who.is_empty() { continue }
            art::animate(ui.ctx());
            ui.horizontal(|ui| { ui.set_height(28.0); ui.add_space(8.0); ui.label(icf(i::SPEAKER_HIGH, 14.0, p.leaf)); label(ui, &name, 13.0, W::S, p.text); label(ui, who.len().to_string(), 13.0, W::M, p.faint) });
            for u in who {
                let us = self.user(u).clone();
                let talk = self.talking(u, now, v);
                let (r, resp) = row(ui, 38.0, false, &us.name);
                let at = r.left_center() + vec2(23.0, 0.0);
                if talk { ui.painter().circle_stroke(at, 17.0, Stroke::new(2.0, p.leaf)); }
                avatar(ui.painter(), at, 14.0, &us, None);
                fancy(ui.painter(), r.left_center() + vec2(47.0, 0.0), &us.name, 14.5, &us.look, if talk { p.text } else { self.name_color(Some(c), u) }, r.width() - 80.0);
                let hushed = self.quiet.contains(&u);
                let quiet = self.mic_off(u) || hushed;
                if quiet { ui.painter().text(r.right_center() - vec2(16.0, 0.0), Align2::CENTER_CENTER, if hushed { i::SPEAKER_SLASH } else { i::MICROPHONE_SLASH }, ico_fill(15.0), if hushed || self.silenced.contains(&u) { p.rose } else { p.faint }); }
                if resp.clicked() { self.show_profile(ui.ctx(), u, r.left_top() - vec2(330.0, 0.0)) }
                self.person_menu(&resp, u, Some(c));
                ui.horizontal(|ui| {
                    ui.add_space(39.0);
                    let w = (ui.available_width() - 52.0).max(60.0);
                    let vol = if u == ME { &mut self.prefs.input } else { self.volumes.entry(u).or_insert(1.0) };
                    let max = if u == ME { 1.0 } else { 2.0 };
                    let s = slider(ui, vol, 0.0..=max, w, &format!("Volume of {}", us.name)).on_hover_text(if u == ME { "Your microphone" } else { "How loud they are for you" });
                    let (vol, pct) = (*vol, *vol * 100.0);
                    label(ui, format!("{pct:.0}%"), 12.0, W::M, p.sub);
                    let lv = if talk && !quiet { (0.35 + 0.55 * ((now * 8.0 + u as f32).sin() * (now * 5.1).cos()).abs()) * (vol / max).sqrt() } else { 0.0 };
                    let b = Rect::from_min_size(s.rect.left_bottom() + vec2(0.0, -1.0), vec2(w, 3.0));
                    ui.painter().rect_filled(b, 1.5, alpha(p.active, 0.6));
                    if lv > 0.0 { ui.painter().rect_filled(Rect::from_min_size(b.min, vec2(w * lv.min(1.0), 3.0)), 1.5, p.leaf); }
                });
                ui.add_space(7.0);
                seen.push(u);
            }
            ui.add_space(6.0);
        }
        seen
    }

    fn thread(&mut self, ui: &mut Ui, v: View, id: usize) {
        let p = pal();
        self.side_title(ui, "Thread");
        let Some(m) = self.msgs(v).iter().find(|m| m.id == id).cloned() else { return };
        Panel::bottom("th_in").frame(Frame::new().inner_margin(Margin::same(12))).show_separator_line(false).show(ui, |ui| {
            let w = ui.available_width();
            let r = field(ui, "th", self.s("th"), "Reply in thread", None, w);
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.s("th").trim().is_empty() {
                let s = std::mem::take(self.s("th"));
                self.d.next += 1;
                let n = Msg { id: self.d.next, by: ME, text: s, at: "Now".into(), day: "Today", reply: None, react: vec![], att: vec![], edited: false, pinned: false, kind: MsgKind::Normal, thread: vec![] };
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
                        rich(ui, &x.text, 14.5, mix(p.text, p.sub, 0.25), "wren");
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
                if k == 0 { ui.horizontal(|ui| { label(ui, format!("{} replies", m.thread.len()), 12.5, W::S, p.sub); let r = ui.available_rect_before_wrap(); ui.painter().hline(r.x_range(), r.top() + 9.0, Stroke::new(1.0, p.line)) }); ui.add_space(6.0) }
            }
        }));
    }
}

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
