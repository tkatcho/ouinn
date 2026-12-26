//! Search across the channel, the community or all private messages.
use crate::app::*;
use crate::art;
use crate::data::*;
use crate::icons as i;
use crate::kit::*;
use crate::theme::*;
use eframe::egui::*;

struct Hit { v: View, id: usize, thread: Option<usize>, by: usize, text: String, at: String, day: &'static str }

/// Names and kinds of what a message carries, so files can be found too.
fn carries(m: &Msg) -> String {
    m.att.iter().map(|a| match a {
        Att::Image(_, n) => format!("{n} picture "), Att::Photo(x) => format!("{} picture ", x.name), Att::Clip(f) => format!("{} video ", f.name), Att::File(f) => format!("{} file ", f.name),
        Att::Link(a, b, c, _) => format!("{a} {b} {c} link "), Att::Video(..) => "video ".into(), Att::Voice(_) => "voice message ".into(), Att::Loop(_) => "gif ".into(), Att::Sticker(k) => format!("{} sticker ", art::STICKERS[*k].0),
        Att::Poll(q) => format!("{} {} poll ", q.q, q.opts.iter().map(|o| o.0.as_str()).collect::<Vec<_>>().join(" ")), Att::Event(_) => "event ".into(), Att::Invite(_) => "invite ".into(),
    }).collect::<String>().to_lowercase()
}

impl App {
    pub fn open_find(&mut self) { self.modal = if self.modal == Modal_::Find { Modal_::None } else { *self.i("find_sel") = 0; Modal_::Find } }

    /// Same place and shape as the quick switcher, for messages.
    pub fn find_modal(&mut self, ctx: &Context) -> bool {
        let p = pal();
        let v = self.view();
        let comm = Self::comm_of(v);
        let here = matches!(v, View::Dm(_)) || matches!(v, View::Chan(c, ch) if self.d.comms[c].chan(ch).is_some_and(|x| !matches!(x.kind, ChanKind::App(_))));
        // Where to look: 0 this conversation, 1 this community, 2 everywhere.
        let mut scopes: Vec<(usize, String)> = vec![];
        if here { scopes.push((0, if comm.is_some() { "This channel".into() } else { "This chat".into() })) }
        if let Some(c) = comm { scopes.push((1, self.d.comms[c].name.clone())) }
        scopes.push((2, "Everywhere".into()));
        let mut scope = self.n.get("find_scope").copied().unwrap_or(1);
        if !scopes.iter().any(|s| s.0 == scope) { scope = scopes[scopes.len().min(2) - 1].0 }
        const W: f32 = 600.0;
        let mut go = None;
        let r = crate::views::dialogs::quick(ctx, "find", W, |ui| {
            let mut q = std::mem::take(self.s("find_q"));
            let r = field(ui, "find_q", &mut q, "Search messages", Some(i::MAGNIFYING_GLASS), W);
            if !r.has_focus() { r.request_focus() }
            let mut sel = *self.i("find_sel");
            if r.changed() { sel = 0 }
            ui.add_space(4.0);
            let names: Vec<&str> = scopes.iter().map(|s| s.1.as_str()).collect();
            let mut k = scopes.iter().position(|s| s.0 == scope).unwrap_or(0);
            let mut add = None;
            ui.horizontal(|ui| {
                ui.set_width(W);
                if names.len() > 1 && seg(ui, "find_w", &mut k, &names) { self.n.insert("find_scope", scopes[k].0); sel = 0 }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (icon, t, tip) in [(i::LINK, "has:link", "With a link"), (i::PAPERCLIP, "has:file", "With a file"), (i::IMAGE, "has:picture", "With a picture"), (i::MICROPHONE, "has:voice", "Voice messages")] {
                        if icon_btn_ex(ui, icon, 30.0, tip, q.contains(t), None).clicked() { add = Some(t) }
                    }
                });
            });
            if let Some(t) = add { if q.contains(t) { q = q.replace(t, "").trim().to_owned() } else { q = format!("{t} {}", q.trim_start()) } sel = 0; caret(ui.ctx(), Id::unique("find_q"), q.chars().count()) }
            let scope = scopes[k].0;
            ui.add_space(4.0);
            let (hits, words) = self.look_for(&q, scope);
            let n = hits.len().min(60);
            let (d, u, e) = ui.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp), i.key_pressed(Key::Enter)));
            if n > 0 { if d { sel = (sel + 1) % n } if u { sel = (sel + n - 1) % n } sel = sel.min(n - 1) }
            if e && let Some(h) = hits.get(sel) { go = Some((h.v, h.id, h.thread)) }
            // The box keeps its size, so nothing jumps while typing.
            let tall = (ctx.content_rect().height() * 0.5).clamp(200.0, 400.0);
            ScrollArea::vertical().id_salt("find_l").max_height(tall).min_scrolled_height(tall).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                if q.trim().len() < 2 { empty(ui, i::MAGNIFYING_GLASS, "Find a message", "Type a word, a file name or a person. from:priya finds what Priya wrote."); return }
                if n == 0 { empty(ui, i::MAGNIFYING_GLASS, "No matches", if scope < 2 { "Try a shorter word, or look everywhere." } else { "Try a shorter word, or someone's name." }); return }
                for (k, h) in hits.iter().take(n).enumerate() {
                    let us = self.user(h.by);
                    let (r, resp) = row(ui, 54.0, k == sel, &us.name);
                    art::paint_avatar(ui.painter(), r.left_center() + vec2(28.0, 0.0), 16.0, us.seed, 0, false);
                    let (icon, place) = self.title(h.v);
                    let g = line(ui.painter(), &if h.thread.is_some() { format!("{place}, thread") } else { place }, font(12.5, W::M), p.sub, 170.0);
                    let x = r.right() - 14.0 - g.size().x;
                    ui.painter().text(pos2(x - 11.0, r.top() + 18.0), Align2::CENTER_CENTER, icon, ico(13.0), p.faint);
                    ui.painter().galley(pos2(x, r.top() + 18.0 - g.size().y * 0.5), g, p.sub);
                    let w = text_l(ui.painter(), pos2(r.left() + 56.0, r.top() + 18.0), &us.name, font(14.0, W::S), p.text, 190.0);
                    text_l(ui.painter(), pos2(r.left() + 64.0 + w, r.top() + 18.5), &if h.day == "Today" { h.at.clone() } else { format!("{}, {}", h.day, h.at) }, font(12.0, W::R), p.faint, 150.0);
                    let g = ui.painter().layout_job(marked(&h.text, &words, r.width() - 72.0));
                    ui.painter().galley(pos2(r.left() + 56.0, r.top() + 37.0 - g.size().y * 0.5), g, p.sub);
                    if (d || u) && k == sel { resp.scroll_to_me(None) }
                    if resp.clicked() { go = Some((h.v, h.id, h.thread)) }
                }
            });
            ui.horizontal(|ui| { ui.set_height(22.0); ui.add_space(6.0); label(ui, if n == 0 { "Enter opens a message, Esc closes".to_owned() } else if hits.len() == 1 { "1 message".to_owned() } else { format!("{} messages", hits.len()) }, 12.5, W::M, p.faint) });
            *self.i("find_sel") = sel;
            *self.s("find_q") = q;
        });
        if let Some((v, id, thread)) = go { self.jump(ctx, v, id, thread); return true }
        r
    }

    /// Messages matching a search, newest first in each place, and the plain words in it.
    fn look_for(&self, q: &str, scope: usize) -> (Vec<Hit>, Vec<String>) {
        let q = q.to_lowercase();
        // from:name and has:file narrow things down, the rest are plain words.
        let (mut from, mut has, mut words) = (vec![], vec![], vec![]);
        for w in q.split_whitespace() { if let Some(x) = w.strip_prefix("from:") { from.push(x.to_owned()) } else if let Some(x) = w.strip_prefix("has:") { has.push(x.to_owned()) } else { words.push(w.to_owned()) } }
        let mut hits: Vec<Hit> = vec![];
        if q.trim().len() < 2 { return (hits, words) }
        let mut look = |v: View, m: &Msg, thread: Option<usize>| {
            let u = self.user(m.by);
            let (text, name, extra) = (m.text.to_lowercase(), format!("{} {}", u.name.to_lowercase(), u.handle), carries(m));
            if from.iter().all(|x| name.contains(x.as_str())) && has.iter().all(|x| extra.contains(x.as_str())) && words.iter().all(|x| text.contains(x.as_str()) || extra.contains(x.as_str()) || name.contains(x.as_str())) {
                let text = if m.text.is_empty() { let mut c = extra.trim().chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() } else { m.text.clone() };
                hits.push(Hit { v, id: m.id, thread, by: m.by, text, at: m.at.clone(), day: m.day });
            }
        };
        let mut scan = |v: View, list: &[Msg]| for m in list.iter().rev() { look(v, m, None); for t in m.thread.iter().rev() { look(v, t, Some(m.id)) } };
        let v = self.view();
        if scope == 0 { scan(v, self.msgs(v)); return (hits, words) }
        for (c, cm) in self.d.comms.iter().enumerate().filter(|(c, _)| scope == 2 || Self::comm_of(v) == Some(*c)) { for ch in cm.groups.iter().flat_map(|g| &g.chans).filter(|x| self.sees(c, x.id)) { scan(View::Chan(c, ch.id), &ch.msgs) } }
        if scope == 2 { for (k, d) in self.d.dms.iter().enumerate() { scan(View::Dm(k), &d.msgs) } }
        (hits, words)
    }

    /// Open a conversation at one message and light it up.
    pub fn jump(&mut self, ctx: &Context, v: View, id: usize, thread: Option<usize>) {
        self.go(v);
        self.bottom = None;
        let id = thread.unwrap_or(id);
        if thread.is_some() { self.side = Side::Thread(id) }
        self.jump_to = Some((id, 4));
        self.flash = Some((id, ctx.input(|i| i.time)));
        ctx.request_repaint();
    }
}

/// One line of a message with the matching words lit up.
fn marked(s: &str, words: &[String], w: f32) -> text::LayoutJob {
    let p = pal();
    let s = s.replace("**", "").replace(['*', '`'], "").replace('\n', " ");
    let low = s.to_lowercase();
    let mut on = vec![false; s.len() + 1];
    // Lowercasing can change lengths in some languages. Then nothing is lit, which is better than the wrong thing.
    if low.len() == s.len() { for x in words { let mut at = 0; while let Some(k) = low[at..].find(x.as_str()) { on[at + k..at + k + x.len()].fill(true); at += k + x.len() } } }
    // Start near the first match, so it is always in view.
    let first = on.iter().position(|x| *x).unwrap_or(0);
    let start = if first > 60 { s[..s.floor_char_boundary(first - 40)].rfind(' ').map_or(0, |k| k + 1) } else { 0 };
    let mut job = text::LayoutJob::default();
    job.wrap = text::TextWrapping { max_width: w, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let plain = text::TextFormat::simple(font(13.5, W::R), p.sub);
    let lit = text::TextFormat { background: alpha(p.accent, 0.28), expand_bg: 1.0, ..text::TextFormat::simple(font(13.5, W::S), p.text) };
    if start > 0 { job.append("…", 0.0, plain.clone()) }
    let mut a = start;
    for (k, _) in s.char_indices().filter(|(k, _)| *k > start).chain([(s.len(), ' ')]) { if k == s.len() || on[k] != on[a] { job.append(&s[a..k], 0.0, if on[a] { lit.clone() } else { plain.clone() }); a = k } }
    job
}

#[cfg(test)]
mod tests {
    /// The words before a match can hold letters of any length.
    #[test]
    fn matches_far_into_accented_text() {
        for pad in ["ü", "你", "\u{1F642}", "aü ", "e"] { for n in 0..90 { let _ = super::marked(&format!("{}needle ü", pad.repeat(n)), &["needle".into()], 300.0); } }
    }
}
