//! Choosing, pasting, dropping, saving and copying files, plus the poll editor.
use crate::app::*;
use crate::art;
use crate::data::*;
use crate::icons as i;
use crate::kit::*;
use crate::media::{self, Back, FileRef, Loaded, Med, Src};
use crate::theme::*;
use eframe::egui::{self, *};
use std::path::PathBuf;
use std::sync::Arc;

impl App {
    pub fn load_in_background(&self, ctx: &Context, key: String, find: impl FnOnce() -> Vec<PathBuf> + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let list: Vec<Loaded> = find().into_iter().filter_map(media::load).collect();
            if !list.is_empty() { let _ = tx.send(Back::Files(key, list)); ctx.request_repaint() }
        });
    }

    pub fn pick_files(&self, ctx: &Context, key: String) {
        self.load_in_background(ctx, key, || rfd::FileDialog::new().set_title("Add files").pick_files().unwrap_or_default());
    }

    /// Put loaded files in the tray of a conversation, ready to send.
    pub fn attach(&mut self, ctx: &Context, key: String, list: Vec<Loaded>) {
        let tray = self.pending.entry(key.clone()).or_default();
        let room = 10usize.saturating_sub(tray.len());
        let extra = list.len() > room;
        tray.extend(list.into_iter().take(room).map(|x| match x { Loaded::Pic(p) => Att::Photo(p), Loaded::Video(f) => Att::Clip(f), Loaded::File(f) => Att::File(f) }));
        if extra { self.say(ctx, "Ten files at a time is the most") }
        ctx.memory_mut(|m| m.request_focus(Id::unique(("draft", key, 0u8))));
    }

    /// Pasted pictures and files, and files dropped on the window.
    pub fn take_input_files(&mut self, ctx: &Context) {
        let p = pal();
        let paste_files = std::mem::take(&mut self.paste_files);
        if self.page != Page::App || self.modal != Modal_::None { return }
        let Some((key, _)) = self.paste_to.clone() else { return };
        let (imgs, drops, over) = ctx.input(|i| (
            i.events.iter().filter_map(|e| if let egui::Event::PasteImage(x) = e { Some(x.clone()) } else { None }).collect::<Vec<_>>(),
            i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect::<Vec<PathBuf>>(),
            !i.raw.hovered_files.is_empty(),
        ));
        for x in imgs {
            let (tx, ctx, key) = (self.tx.clone(), ctx.clone(), key.clone());
            std::thread::spawn(move || if let Some(x) = media::pasted(&x) { let _ = tx.send(Back::Files(key, vec![Loaded::Pic(x)])); ctx.request_repaint() });
        }
        if !drops.is_empty() { self.load_in_background(ctx, key.clone(), move || drops) }
        if paste_files { self.load_in_background(ctx, key, || arboard::Clipboard::new().and_then(|mut c| c.get().file_list()).unwrap_or_default()) }
        if over {
            let q = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("drop")));
            let r = ctx.content_rect().shrink(18.0);
            q.rect_filled(r, 20.0, alpha(p.rail, 0.88));
            q.rect_stroke(r, 20.0, Stroke::new(3.0, p.accent), StrokeKind::Inside);
            q.text(r.center() - vec2(0.0, 26.0), Align2::CENTER_CENTER, i::UPLOAD_SIMPLE, ico_fill(46.0), p.accent);
            q.text(r.center() + vec2(0.0, 24.0), Align2::CENTER_CENTER, "Drop to add to your message", font(22.0, W::D), p.text);
        }
    }

    /// Previews of what will go out with the next message.
    pub fn tray(&mut self, ui: &mut Ui, key: &str) {
        let p = pal();
        let Some(list) = self.pending.get_mut(key).filter(|l| !l.is_empty()) else { return };
        let (mut del, mut look) = (None, None);
        ScrollArea::horizontal().id_salt("tray").show(ui, |ui| ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (k, a) in list.iter().enumerate() {
                let wide = !matches!(a, Att::Photo(_));
                let (r, open) = ui.allocate_exact_size(vec2(if wide { 190.0 } else { 84.0 }, 72.0), Sense::click());
                if matches!(a, Att::Photo(_) | Att::Clip(_)) {
                    let open = named(open, Role::Button, "Look at it first").on_hover_cursor(CursorIcon::PointingHand);
                    if open.clicked() { look = Some(a.clone()) }
                }
                ui.painter().rect_filled(r, 11.0, p.raised);
                match a {
                    Att::Photo(x) => art::paint_pic(ui.painter(), r, x, 11, 1.0, Vec2::ZERO),
                    Att::File(f) | Att::Clip(f) => {
                        ui.painter().text(r.left_center() + vec2(24.0, 0.0), Align2::CENTER_CENTER, if matches!(a, Att::Clip(_)) { i::FILM_STRIP } else { i::FILE_TEXT }, ico_fill(25.0), p.rose);
                        text_l(ui.painter(), r.left_center() + vec2(46.0, -9.0), &f.name, font(13.5, W::S), p.text, r.width() - 74.0);
                        text_l(ui.painter(), r.left_center() + vec2(46.0, 10.0), &f.size(), font(12.5, W::R), p.sub, r.width() - 60.0);
                    }
                    _ => {}
                }
                let c = r.right_top() + vec2(-13.0, 13.0);
                let b = named(ui.interact(Rect::from_center_size(c, Vec2::splat(24.0)), ui.scope_id().with(("rm", k)), Sense::click()), Role::Button, "Remove").on_hover_cursor(CursorIcon::PointingHand);
                ui.painter().circle_filled(c, 10.0, if b.hovered() { p.rose } else { Color32::from_black_alpha(170) });
                ui.painter().text(c, Align2::CENTER_CENTER, i::X, ico(11.0), Color32::WHITE);
                if b.clicked() { del = Some(k) }
            }
        }));
        if let Some(k) = del { list.remove(k); }
        else if let Some(a) = look { match a {
            Att::Photo(x) => self.modal = Modal_::Media(Att0 { caption: x.name.clone(), what: Med::Pic(x) }),
            Att::Clip(f) => self.play_file(ui.ctx(), &f),
            _ => {}
        } }
        ui.add_space(3.0);
    }

    pub fn play_file(&mut self, ctx: &Context, f: &FileRef) {
        let Src::Path(path) = &f.src else { return };
        if !media::is_video(&f.name) { return self.say(ctx, "Save it first, then open it yourself") }
        // What came from a friend is kept under a name that no player knows.
        let named = if media::is_video(&path.to_string_lossy()) { path.clone() } else {
            let to = std::env::temp_dir().join("Porchlight").join(path.file_name().unwrap_or_default().to_string_lossy().chars().take(12).collect::<String>()).join(porchlight_core::files::tidy(&f.name));
            if !to.exists() && (std::fs::create_dir_all(to.parent().unwrap()).is_err() || std::fs::copy(path, &to).is_err()) { return self.say(ctx, "Couldn't open that. Try saving it first") }
            to
        };
        if open::that_detached(&named).is_err() { self.say(ctx, "No video player could open that") }
    }
    /// Open the folder that a finished download is in, with the file picked out where that is possible.
    pub fn show_in_folder(&self, path: &std::path::Path) {
        #[cfg(windows)]
        { use std::os::windows::process::CommandExt; if std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn().is_ok() { return } }
        let _ = open::that_detached(path.parent().unwrap_or(path));
    }

    pub fn save_file(&mut self, ctx: &Context, f: FileRef) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let s = match media::save(&f.name, &f.src) { Ok(to) => format!("Saved {} to Downloads", to.file_name().unwrap_or_default().to_string_lossy()), Err(e) => format!("Couldn't save it: {e}") };
            let _ = tx.send(Back::Note(s));
            ctx.request_repaint();
        });
    }

    /// Pictures are drawn, packed and handed over away from the window, which would otherwise pause.
    pub fn save_pic(&mut self, ctx: &Context, m: Med) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let done = match m {
                Med::Pic(x) => media::save(&x.name, &x.src),
                Med::Scene(k) => media::save(&format!("{}.png", art::SCENES[k as usize].to_lowercase().replace(' ', "-")), &Src::Bytes(Arc::new(media::png(&art::scene_image(k))))),
                _ => return,
            };
            let _ = tx.send(Back::Note(match done { Ok(to) => format!("Saved {} to Downloads", to.file_name().unwrap_or_default().to_string_lossy()), Err(e) => format!("Couldn't save it: {e}") }));
            ctx.request_repaint();
        });
    }

    pub fn copy_pic(&mut self, ctx: &Context, m: Med) {
        // Kept open for as long as the app runs, because on Linux the owner serves the picture.
        static CLIP: std::sync::Mutex<Option<arboard::Clipboard>> = std::sync::Mutex::new(None);
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let img = match m { Med::Pic(x) => media::open_large(&x).map_or_else(|| x.img.clone(), |l| l.img.clone()), Med::Scene(k) => Arc::new(art::scene_image(k)), _ => return };
            let bytes: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
            let mut c = CLIP.lock().unwrap_or_else(|e| e.into_inner());
            if c.is_none() { *c = arboard::Clipboard::new().ok() }
            let ok = c.as_mut().is_some_and(|c| c.set_image(arboard::ImageData { width: img.width(), height: img.height(), bytes: bytes.into() }).is_ok());
            let _ = tx.send(Back::Note(if ok { "Picture copied" } else { "Couldn't reach the clipboard. Try again" }.into()));
            ctx.request_repaint();
        });
    }

    pub fn new_poll(&mut self, v: View, q: String) {
        self.poll = Poll { q, opts: vec![(String::new(), 0), (String::new(), 0)], mine: None, until: String::new() };
        self.modal = Modal_::NewPoll(v);
    }

    pub fn poll_editor(&mut self, ctx: &Context, v: View) -> bool {
        let p = pal();
        let w = 440.0;
        let mut ends = self.n.get("poll_end").copied().unwrap_or(1);
        let mut post = false;
        let close = modal(ctx, "poll", w, "New poll", "", |ui| {
            label(ui, "Question", 13.5, W::S, p.sub);
            field(ui, "poll_q", &mut self.poll.q, "What do we think?", None, w);
            label(ui, "Answers", 13.5, W::S, p.sub);
            let n = self.poll.opts.len();
            let mut del = None;
            ScrollArea::vertical().max_height(270.0).show(ui, |ui| for (k, (s, _)) in self.poll.opts.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    field(ui, ("poll_o", k), s, &format!("Answer {}", k + 1), None, if n > 2 { w - 46.0 } else { w });
                    if n > 2 && icon_btn_ex(ui, i::TRASH, 32.0, "Remove answer", false, None).clicked() { del = Some(k) }
                });
            });
            if let Some(k) = del { self.poll.opts.remove(k); }
            if n < 10 && btn_s(ui, Kind::Ghost, Some(i::PLUS), "Add an answer").clicked() { self.poll.opts.push((String::new(), 0)); ui.memory_mut(|m| m.request_focus(Id::unique(("poll_o", n)))) }
            ui.add_space(4.0);
            ui.horizontal(|ui| { label(ui, "Open for", 14.0, W::M, p.sub); seg(ui, "poll_e", &mut ends, &["1 hour", "1 day", "1 week", "Always"]); });
            ui.add_space(8.0);
            let ok = !self.poll.q.trim().is_empty() && self.poll.opts.iter().filter(|o| !o.0.trim().is_empty()).count() >= 2;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| post = btn_ex(ui, Kind::Primary, None, "Post poll", 100.0, 38.0, ok).clicked());
            post
        });
        self.n.insert("poll_end", ends);
        if post {
            let mut q = self.poll.clone();
            q.opts.retain(|o| !o.0.trim().is_empty());
            q.until = ["closes in 1 hour", "closes in 1 day", "closes in 1 week", ""][ends].into();
            self.post(v, String::new(), vec![Att::Poll(q)], None);
        }
        close
    }
}
