//! Search across the channel, the community or all private messages.
use crate::app::*;
use crate::art;
use crate::data::*;
use crate::icons as i;
use crate::kit::*;
use crate::theme::*;
use crate::live::To;
use eframe::egui::*;
use porchlight_core::{FileKind, Key as Person, Part, Ref, Said};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[derive(Clone)]
pub struct Hit { pub v: View, pub id: usize, pub thread: Option<usize>, pub by: usize, pub text: String, pub at: String, pub day: &'static str }

/// Something a search came across in what is kept on this computer.
pub struct Found { to: To, id: Ref, thread: Option<Ref>, text: String, at: i64, order: i64 }
/// A search through everything, which runs beside the window. A new one stops the one before.
#[derive(Default)]
pub struct Search { asked: Option<(String, usize, View)>, run: u64, stop: Arc<AtomicBool>, new: Vec<Found>, hits: Vec<(i64, Hit)>, pub done: bool }
impl Search { pub fn heard(&mut self, run: u64, list: Vec<Found>, done: bool) { if run == self.run { self.new.extend(list); self.done |= done } } }
/// Most hits from one search. Whoever gets that many needs a better word.
const ENOUGH: usize = 300;

/// What a search asks for: from:name and has:file narrow things down, the rest are plain words.
struct Ask { from: Vec<String>, has: Vec<String>, words: Vec<String> }
impl Ask {
    fn new(q: &str) -> Self {
        let mut a = Ask { from: vec![], has: vec![], words: vec![] };
        for w in q.to_lowercase().split_whitespace() { if let Some(x) = w.strip_prefix("from:") { a.from.push(x.into()) } else if let Some(x) = w.strip_prefix("has:") { a.has.push(x.into()) } else { a.words.push(w.into()) } }
        a
    }
    fn fits(&self, text: &str, name: &str, extra: &str) -> bool { self.from.iter().all(|x| name.contains(x.as_str())) && self.has.iter().all(|x| extra.contains(x.as_str())) && self.words.iter().all(|x| text.contains(x.as_str()) || extra.contains(x.as_str()) || name.contains(x.as_str())) }
}
/// The same as `carries`, for messages as they are kept.
fn brings(m: &Said) -> String {
    let mut s: String = m.parts.iter().map(|p| match p {
        Part::File { name, kind, .. } => format!("{name} {} ", match kind { FileKind::Picture => "picture", FileKind::Video => "video", FileKind::Voice(..) => "voice message", FileKind::File => "file" }),
        Part::Loop(_) => "gif ".into(), Part::Event { .. } => "event ".into(), Part::Sticker(k) => format!("{} sticker ", art::STICKERS[*k as usize % art::STICKERS.len()].0),
    }).collect();
    if let Some(p) = &m.poll { s += &format!("{} {} poll ", p.q, p.opts.iter().map(|o| o.0.as_str()).collect::<Vec<_>>().join(" ")) }
    if m.text.contains("http://") || m.text.contains("https://") { s += "link " }
    s.to_lowercase()
}
fn shown(text: &str, extra: &str) -> String { if text.is_empty() { let mut c = extra.trim().chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() } else { text.into() } }

/// Names and kinds of what a message carries, so files can be found too.
fn carries(m: &Msg) -> String {
    m.att.iter().map(|a| match a {
        Att::Image(_, n) => format!("{n} picture "), Att::Photo(x) => format!("{} picture ", x.name), Att::Clip(f) => format!("{} video ", f.name), Att::File(f) => format!("{} file ", f.name),
        Att::Link(a, b, c, _) => format!("{a} {b} {c} link "), Att::Video(..) => "video ".into(), Att::Voice(_) => "voice message ".into(), Att::Loop(_) => "gif ".into(), Att::Sticker(k) => format!("{} sticker ", art::STICKERS[*k].0),
        Att::Poll(q) => format!("{} {} poll ", q.q, q.opts.iter().map(|o| o.0.as_str()).collect::<Vec<_>>().join(" ")), Att::Event(_) => "event ".into(), Att::Plan(p) => format!("{} event ", p.ev.as_ref().map_or("", |e| &e.title)), Att::Invite(_) => "invite ".into(),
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
            let (hits, words) = self.look_for(ctx, &q, scope);
            let busy = self.real() && q.trim().len() > 1 && !self.search.done;
            let n = hits.len().min(60);
            let (d, u, e) = ui.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp), i.key_pressed(Key::Enter)));
            if n > 0 { if d { sel = (sel + 1) % n } if u { sel = (sel + n - 1) % n } sel = sel.min(n - 1) }
            if e && let Some(h) = hits.get(sel) { go = Some((h.v, h.id, h.thread)) }
            // The box keeps its size, so nothing jumps while typing.
            let tall = (ctx.content_rect().height() * 0.5).clamp(200.0, 400.0);
            ScrollArea::vertical().id_salt("find_l").max_height(tall).min_scrolled_height(tall).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                if q.trim().len() < 2 { empty(ui, i::MAGNIFYING_GLASS, "Find a message", "Type a word, a file name or a person. from:priya finds what Priya wrote."); return }
                if n == 0 && busy { return }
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
            ui.horizontal(|ui| { ui.set_height(22.0); ui.add_space(6.0); label(ui, if n == 0 { "Enter opens a message, Esc closes".to_owned() } else if hits.len() == 1 { "1 message".to_owned() } else { if hits.len() >= ENOUGH { format!("The newest {ENOUGH} messages. Add a word to find older ones") } else { format!("{} messages", hits.len()) } }, 12.5, W::M, p.faint) });
            *self.i("find_sel") = sel;
            *self.s("find_q") = q;
        });
        if let Some((v, id, thread)) = go { self.jump(ctx, v, id, thread); return true }
        r
    }

    /// Messages matching a search, the newest first, and the plain words in it.
    pub fn look_for(&mut self, ctx: &Context, q: &str, scope: usize) -> (Vec<Hit>, Vec<String>) {
        let ask = Ask::new(q);
        let words = ask.words.clone();
        if q.trim().len() < 2 { self.search.asked = None; return (vec![], words) }
        let v = self.view();
        if self.real() {
            let key = (q.trim().to_owned(), scope, v);
            if self.search.asked.as_ref() != Some(&key) { self.search.asked = Some(key); self.start_search(ctx, ask, scope) }
            for f in std::mem::take(&mut self.search.new) {
                let Some(v) = self.view_to(&f.to) else { continue };
                let (id, thread) = (self.number_of(&f.to, f.id), f.thread.map(|t| self.number_of(&f.to, t)));
                let by = if f.id.by == self.live.as_ref().unwrap().core.me() { ME } else { self.user_for(&f.id.by) };
                let (at, day) = crate::live::stamp(f.at);
                let at = Hit { v, id, thread, by, text: f.text, at, day };
                let l = &mut self.search.hits;
                let k = l.partition_point(|x| x.0 >= f.order);
                l.insert(k, (f.order, at));
            }
            return (self.search.hits.iter().take(ENOUGH).map(|h| h.1.clone()).collect(), words);
        }
        let mut hits: Vec<Hit> = vec![];
        let mut look = |v: View, m: &Msg, thread: Option<usize>| {
            let u = self.user(m.by);
            let extra = carries(m);
            if ask.fits(&m.text.to_lowercase(), &format!("{} {}", u.name.to_lowercase(), u.handle), &extra) { hits.push(Hit { v, id: m.id, thread, by: m.by, text: shown(&m.text, &extra), at: m.at.clone(), day: m.day }) }
        };
        let mut scan = |v: View, list: &[Msg]| for m in list.iter().rev() { look(v, m, None); for t in m.thread.iter().rev() { look(v, t, Some(m.id)) } };
        if scope == 0 { scan(v, self.msgs(v)); return (hits, words) }
        for (c, cm) in self.d.comms.iter().enumerate().filter(|(c, _)| scope == 2 || Self::comm_of(v) == Some(*c)) { for ch in cm.groups.iter().flat_map(|g| &g.chans).filter(|x| self.sees(c, x.id)) { scan(View::Chan(c, ch.id), &ch.msgs) } }
        if scope == 2 { for (k, d) in self.d.dms.iter().enumerate() { scan(View::Dm(k), &d.msgs) } }
        (hits, words)
    }
    fn start_search(&mut self, ctx: &Context, ask: Ask, scope: usize) {
        self.search.stop.store(true, Relaxed);
        let stop = Arc::new(AtomicBool::new(false));
        self.search = Search { asked: self.search.asked.take(), run: self.search.run + 1, stop: stop.clone(), ..Default::default() };
        let v = self.view();
        let mut views = vec![];
        if scope == 0 { views.push(v) } else {
            for (c, cm) in self.d.comms.iter().enumerate().filter(|(c, _)| scope == 2 || Self::comm_of(v) == Some(*c)) { for ch in cm.groups.iter().flat_map(|g| &g.chans).filter(|x| self.sees(c, x.id)) { views.push(View::Chan(c, ch.id)) } }
            if scope == 2 { views.extend((0..self.d.dms.len()).map(View::Dm)) }
        }
        let l = self.live.as_ref().unwrap();
        let places: Vec<_> = views.into_iter().filter_map(|v| self.to(v)).map(|t| (t, l.core.reader(&t.0, t.1))).collect();
        let mut names: HashMap<Person, String> = l.keys.iter().enumerate().filter_map(|(u, k)| { let x = self.user(u); Some(((*k)?, format!("{} {}", x.name.to_lowercase(), x.handle))) }).collect();
        let x = self.user(ME);
        names.insert(l.core.me(), format!("{} {}", x.name.to_lowercase(), x.handle));
        let (tx, ctx, run) = (self.tx.clone(), ctx.clone(), self.search.run);
        std::thread::spawn(move || {
            // While someone is still typing, nothing needs to be read.
            std::thread::sleep(std::time::Duration::from_millis(120));
            let mut n = 0;
            for (to, rd) in places {
                let mut out = vec![];
                let mut sent = std::time::Instant::now();
                rd.walk(|m| {
                    if stop.load(Relaxed) { return false }
                    for (x, of) in m.thread.iter().rev().map(|t| (t, Some(m.id))).chain([(&m, None)]) {
                        let extra = brings(x);
                        if ask.fits(&x.text.to_lowercase(), names.get(&x.id.by).map_or("", |s| s.as_str()), &extra) { n += 1; out.push(Found { to, id: x.id, thread: of, text: shown(&x.text, &extra), at: x.at, order: x.order }) }
                    }
                    if !out.is_empty() && sent.elapsed().as_millis() > 100 { let _ = tx.send(crate::media::Back::Hits(run, std::mem::take(&mut out), false)); ctx.request_repaint(); sent = std::time::Instant::now() }
                    n < ENOUGH
                });
                if !out.is_empty() { let _ = tx.send(crate::media::Back::Hits(run, out, false)); }
                if stop.load(Relaxed) { return }
                if n >= ENOUGH { break }
            }
            let _ = tx.send(crate::media::Back::Hits(run, vec![], true));
            ctx.request_repaint();
        });
    }

    /// Open a conversation at one message and light it up.
    pub fn jump(&mut self, ctx: &Context, v: View, id: usize, thread: Option<usize>) {
        self.go(v);
        let id = thread.unwrap_or(id);
        if !self.reach(v, id) { return self.say(ctx, "That message was deleted") }
        if thread.is_some() { self.side = Side::Thread(id) }
        self.bottom = None;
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
