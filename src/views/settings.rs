//! Personal settings. Every control changes the running interface or its stored value.
use crate::app::*;
use crate::art;
use crate::data::*;
use crate::icons as i;
use crate::kit::*;
use crate::theme::*;
use eframe::egui::*;

pub const NAV: [(&str, &str); 13] = [
    (i::USER_CIRCLE, "Account"), (i::PALETTE, "Profile"), (i::PAINT_BRUSH, "Theme"), (i::MICROPHONE, "Voice and video"), (i::BELL, "Notifications"), (i::CHAT_CIRCLE, "Chat"),
    (i::LOCK_SIMPLE, "Privacy"), (i::EYE, "Accessibility"), (i::KEYBOARD, "Shortcuts"), (i::BROADCAST, "Streaming and overlay"), (i::DESKTOP, "Desktop"), (i::TRANSLATE, "Language"), (i::HARD_DRIVES, "Storage"),
];
const LANGS: [(&str, &str); 14] = [("English", "English"), ("Español", "Spanish"), ("Français", "French"), ("Deutsch", "German"), ("Português", "Portuguese"), ("Italiano", "Italian"), ("Nederlands", "Dutch"), ("Svenska", "Swedish"), ("Norsk", "Norwegian"), ("Dansk", "Danish"), ("Suomi", "Finnish"), ("Bahasa Indonesia", "Indonesian"), ("Íslenska", "Icelandic"), ("Català", "Catalan")];

/// Title and note on the left, a control on the right.
pub fn opt(ui: &mut Ui, title: &str, note: &str, add: impl FnOnce(&mut Ui)) {
    let p = pal();
    let w = ui.available_width();
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width((w * 0.56).min(w - 60.0));
            ui.spacing_mut().item_spacing.y = 2.0;
            if note.is_empty() { ui.add_space(7.0) }
            ui.add(Label::new(t(title, 15.0, W::M, p.text)).wrap());
            if !note.is_empty() { ui.add(Label::new(t(note, 13.5, W::R, p.sub)).wrap()); }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), add);
    });
    hline(ui, 17.0);
}

pub fn head(ui: &mut Ui, s: &str, sub: &str) {
    let p = pal();
    label(ui, s, 28.0, W::D, p.text);
    if !sub.is_empty() { label(ui, sub, 15.0, W::R, p.sub); }
    ui.add_space(14.0);
}

pub fn sub_head(ui: &mut Ui, s: &str) {
    ui.add_space(10.0);
    label(ui, s, 17.5, W::B, pal().text);
    ui.add_space(4.0);
}

/// Left list, centered content, close button. Returns true when closed.
pub fn settings_frame(ui: &mut Ui, title: &str, nav: &[(&str, &str)], cur: &mut usize, wide: f32, ok: impl Fn(usize) -> bool, add: impl FnOnce(&mut Ui, usize)) -> bool {
    let p = pal();
    let mut close = false;
    Panel::left(("set_nav", title.to_owned())).exact_size(250.0).frame(Frame::new().fill(p.side).inner_margin(Margin { left: 12, right: 12, top: 18, bottom: 8 })).show_separator_line(false).show(ui, |ui| {
        ui.horizontal(|ui| { if icon_btn(ui, i::ARROW_LEFT, "Back (Esc)").clicked() { close = true } let w = ui.available_width(); let (r, _) = ui.allocate_exact_size(vec2(w, 32.0), Sense::hover()); text_l(ui.painter(), r.left_center(), title, font(18.0, W::D), p.text, w); });
        ui.add_space(8.0);
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (k, (icon, n)) in nav.iter().enumerate() {
                if !ok(k) { continue }
                let on = *cur == k;
                let (r, resp) = row(ui, 37.0, on, n);
                ui.painter().text(r.left_center() + vec2(20.0, 0.0), Align2::CENTER_CENTER, *icon, if on { ico_fill(18.0) } else { ico(18.0) }, if on { p.accent_text() } else { p.sub });
                text_l(ui.painter(), r.left_center() + vec2(40.0, 0.0), n, font(14.5, if on { W::S } else { W::M }), if on || resp.hovered() { p.text } else { p.sub }, r.width() - 48.0);
                if resp.clicked() { *cur = k }
            }
        });
    });
    let k = *cur;
    CentralPanel::no_frame().frame(Frame::new().fill(p.main)).show(ui, |ui| {
        ScrollArea::vertical().id_salt((title.to_owned(), k)).auto_shrink([false, false]).show(ui, |ui| {
            let w = ui.available_width();
            let inner = wide.min(w - 72.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(((w - inner) * 0.42).max(36.0));
                ui.vertical(|ui| { ui.set_width(inner); ui.spacing_mut().item_spacing.x = 8.0; ui.add_space(30.0); add(ui, k); ui.add_space(50.0) });
            });
        });
        let r = Rect::from_min_size(ui.max_rect().right_top() + vec2(-54.0, 16.0), Vec2::splat(38.0));
        at(ui, UiBuilder::new().max_rect(r), |ui| if icon_btn_ex(ui, i::X, 36.0, "Close (Esc)", false, None).clicked() { close = true });
    });
    close
}

fn secret_box(ui: &mut Ui, s: &str) {
    let p = pal();
    Frame::new().fill(p.raised).corner_radius(12).inner_margin(Margin::same(12)).show(ui, |ui| { ui.set_width(ui.available_width()); ui.add(Label::new(RichText::new(s).font(mono(13.0)).color(p.text)).wrap_mode(TextWrapMode::Wrap)); });
    ui.add_space(6.0);
}

impl App {
    pub fn settings(&mut self, ui: &mut Ui) {
        let mut cur = *self.i("set");
        let wide = if cur == 1 { 900.0 } else { 690.0 };
        if settings_frame(ui, "Settings", &NAV, &mut cur, wide, |_| true, |ui, k| self.set_page(ui, k)) { self.page = Page::App }
        if cur == 12 && *self.i("set") != 12 { self.tidy_soon() }
        *self.i("set") = cur;
    }

    /// There is no account anywhere else. A key on this computer is who I am.
    fn updates(&mut self, ui: &mut Ui) {
        use crate::update::{Update, VERSION};
        let p = pal();
        let ctx = ui.ctx().clone();
        let s = self.update.clone();
        let words = match &s {
            Update::Idle => "Looks for a newer one when you ask".to_owned(), Update::Looking => "Looking".into(), Update::Newest => "This is the newest version".into(),
            Update::Found(n) => format!("Version {} is out", n.version), Update::Getting(n, f) => format!("Downloading version {}, {:.0}%", n.version, f * 100.0), Update::Ready(v) => format!("Version {v} is ready. It starts when you restart"), Update::Failed(e) => e.clone(),
        };
        opt(ui, &format!("Version {VERSION}"), &words, |ui| match &s {
            Update::Found(_) => if btn_s(ui, Kind::Primary, Some(i::DOWNLOAD_SIMPLE), "Update").clicked() { self.get_update(&ctx) },
            Update::Ready(_) => if btn_s(ui, Kind::Primary, None, "Restart now").clicked() { self.restart_into_update(&ctx) },
            Update::Looking | Update::Getting(..) => { ui.add(Spinner::new().size(18.0).color(p.accent)); }
            _ => if btn_s(ui, Kind::Soft, None, "Check for updates").clicked() { self.look_for_update(&ctx) },
        });
        if let Update::Found(n) = &s && !n.notes.trim().is_empty() { Frame::new().fill(p.raised).corner_radius(12).inner_margin(Margin::same(12)).show(ui, |ui| { ui.set_width(ui.available_width()); ui.add(Label::new(t(n.notes.trim(), 14.0, W::R, p.sub)).wrap()) }); }
    }

    /// Choose a picture for my profile. It is made anew at a small size on a thread of its own.
    fn choose_face(&mut self, ctx: &Context) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let Some(f) = std::env::var_os("PORCHLIGHT_TEST_FACE").map(Into::into).or_else(|| rfd::FileDialog::new().set_title("Your picture").add_filter("Pictures", &["png", "jpg", "jpeg", "gif", "webp", "bmp"]).pick_file()) else { return };
            let _ = tx.send(crate::media::Back::MyFace(crate::media::make_face(&f)));
            ctx.request_repaint();
        });
    }
    pub fn my_face(&mut self, ctx: &Context, r: Result<(Vec<u8>, std::sync::Arc<crate::media::Pic>), String>) {
        let (raw, p) = match r { Ok(x) => x, Err(e) => return self.say(ctx, e) };
        let hash = match &self.live { Some(l) => match l.core.store.keep_file(&raw) { Ok(h) => h, Err(e) => return self.say(ctx, e) }, None => *blake3::hash(&raw).as_bytes() };
        let seed = crate::live::pic_seed(&hash);
        art::set_face(ctx, seed, &p);
        let u = &mut self.d.users[ME];
        (u.pic, u.seed) = (Some((hash, raw.len() as u64)), seed);
    }

    fn set_account(&mut self, ui: &mut Ui) {
        let p = pal();
        let Some(l) = &self.live else { return };
        let (code, secret) = (l.core.code(), l.core.recovery());
        let shown = *self.i("code") == 1;
        opt(ui, "Friend code", "Send it to someone, they add it under Friends, and you say yes", |ui| {
            if btn_s(ui, Kind::Soft, None, if shown { "Hide" } else { "Show" }).clicked() { *self.i("code") = !shown as usize }
            if btn_s(ui, Kind::Primary, Some(i::COPY), "Copy").clicked() { ui.ctx().copy_text(code.clone()); self.say(ui.ctx(), "Copied. Send it to a friend") }
        });
        if shown { secret_box(ui, &code) }
        sub_head(ui, "If you lose this computer");
        ui.add(Label::new(t("There is no password to reset. This recovery text is the only way back to being you. Keep it somewhere safe, like on paper or in a password manager.", 14.0, W::R, p.sub)).wrap());
        ui.add_space(6.0);
        let shown = *self.i("secret") == 1;
        opt(ui, "Recovery text", "Whoever has it can be you. Never send it to anyone", |ui| {
            if btn_s(ui, Kind::Soft, None, if shown { "Hide" } else { "Show" }).clicked() { *self.i("secret") = !shown as usize }
            if shown && btn_s(ui, Kind::Soft, Some(i::COPY), "Copy").clicked() { ui.ctx().copy_text(secret.clone()); self.say(ui.ctx(), "Copied. Put it somewhere safe") }
        });
        if shown { secret_box(ui, &secret) }
        sub_head(ui, "Updates");
        self.updates(ui);
        sub_head(ui, "Your data");
        opt(ui, "Saved on this computer", "Messages, files and settings. Nothing is kept anywhere else", |ui| if btn_s(ui, Kind::Soft, Some(i::FOLDER_OPEN), "Open folder").clicked() { let _ = open::that(crate::live::home()); });
    }

    fn set_page(&mut self, ui: &mut Ui, k: usize) {
        let p = pal();
        match k {
            0 => {
                head(ui, "Account", "");
                let hide = self.prefs.streamer && self.prefs.stream_hide[0];
                card(ui, 18, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(84.0, 80.0), Sense::hover());
                        avatar(ui.painter(), r.center() - vec2(6.0, 0.0), 32.0, self.user(ME), None);
                        ui.vertical(|ui| { ui.add_space(12.0); label(ui, &self.user(ME).name, 21.0, W::D, p.text); label(ui, format!("@{}", self.user(ME).handle), 14.5, W::R, p.sub) });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| if btn(ui, Kind::Soft, None, "Edit profile").clicked() { *self.i("set") = 1 });
                    });
                });
                ui.add_space(14.0);
                if self.real() { self.set_account(ui) } else {
                for (a, b) in [("Email", if hide { "Hidden while streaming" } else { "wren@porchlight.example" }), ("Phone", if hide { "Hidden while streaming" } else { "Not added" })] { opt(ui, a, b, |ui| if btn_s(ui, Kind::Soft, None, if b == "Not added" { "Add" } else { "Change" }).clicked() { self.say(ui.ctx(), "This needs a server, so it is just for show") }); }
                opt(ui, "Password", "Last changed in October", |ui| if btn_s(ui, Kind::Soft, None, "Change").clicked() { self.say(ui.ctx(), "This needs a server, so it is just for show") });
                opt(ui, "Two-step sign-in", "Ask for a code when you sign in somewhere new", |ui| { let mut on = self.n.get("2fa").copied().unwrap_or(1) == 1; if toggle(ui, &mut on, "Two-step sign-in").changed() { self.n.insert("2fa", on as usize); } });
                sub_head(ui, "Signed in on");
                for (icon, a, b) in [(i::DESKTOP, "This computer", "Active now"), (i::DEVICE_MOBILE, "Phone", "Two hours ago")] { ui.horizontal(|ui| { ui.set_height(46.0); ui.label(ic(icon, 22.0, p.sub)); ui.vertical(|ui| { ui.add_space(4.0); ui.spacing_mut().item_spacing.y = 0.0; label(ui, a, 15.0, W::M, p.text); label(ui, b, 13.0, W::R, p.sub) }) }); }
                ui.add_space(12.0);
                if btn(ui, Kind::Danger, Some(i::SIGN_OUT), "Sign out").clicked() { self.modal = Modal_::Confirm("Sign out?".into(), "Your tabs will be here when you come back.".into(), Act::SignOut) }
                }
            }
            1 => self.set_profile(ui),
            12 => self.set_storage(ui),
            2 => {
                head(ui, "Theme", "Saved to your account, so it follows you.");
                let w = (ui.available_width() - 28.0) / 3.0;
                for l in [[0usize, 1, 2], [3, 4, 5]] {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        for n in l {
                            let c = |x: [u8; 3]| Color32::from_rgb(x[0], x[1], x[2]);
                            let q = if n == 5 { derive(c(self.prefs.custom_bg), c(self.prefs.custom_accent)) } else { preset(n) };
                            let on = self.prefs.theme == n;
                            let (r, resp) = ui.allocate_exact_size(vec2(w, 142.0), Sense::click());
                            let resp = named(resp, Role::RadioButton, THEMES[n]).on_hover_cursor(CursorIcon::PointingHand);
                            let b = Rect::from_min_size(r.min, vec2(w, 108.0));
                            let g = ui.painter();
                            g.rect_filled(b, 13.0, q.main);
                            g.rect_filled(b.with_max_x(b.left() + 24.0), CornerRadius { nw: 13, sw: 13, ..CornerRadius::ZERO }, q.rail);
                            g.rect_filled(Rect::from_min_max(pos2(b.left() + 24.0, b.top()), pos2(b.left() + w * 0.40, b.bottom())), 0.0, q.side);
                            for j in 0..4 { let t = Rect::from_min_size(b.min + vec2(6.0, 9.0 + j as f32 * 19.0), vec2(12.0, 13.5)); g.rect_filled(t, art::arch(12.0), if j == 0 { q.accent } else { q.active }); }
                            for j in 0..4 { g.rect_filled(Rect::from_min_size(b.min + vec2(32.0, 14.0 + j as f32 * 15.0), vec2(w * 0.40 - 42.0 - (j % 2) as f32 * 12.0, 6.0)), 3.0, if j == 1 { q.sub } else { q.active }); }
                            for j in 0..3 { let y = b.top() + 17.0 + j as f32 * 25.0; g.circle_filled(pos2(b.left() + w * 0.40 + 17.0, y + 2.0), 7.0, [q.rose, q.sky, q.accent][j]); g.rect_filled(Rect::from_min_size(pos2(b.left() + w * 0.40 + 31.0, y - 4.0), vec2(w * 0.2, 5.0)), 2.5, q.text); g.rect_filled(Rect::from_min_size(pos2(b.left() + w * 0.40 + 31.0, y + 5.0), vec2(w * (0.42 - j as f32 * 0.07), 5.0)), 2.5, q.faint); }
                            g.rect_stroke(b, 13.0, Stroke::new(if on { 2.5 } else { 1.0 }, if on { p.accent } else if resp.hovered() { p.faint } else { p.line }), if on { StrokeKind::Outside } else { StrokeKind::Inside });
                            text_l(g, r.left_bottom() + vec2(3.0, -17.0), THEMES[n], font(14.5, if on { W::B } else { W::M }), if on { p.text } else { p.sub }, w - 30.0);
                            if on { g.text(r.right_bottom() + vec2(-12.0, -17.0), Align2::CENTER_CENTER, i::CHECK_CIRCLE, ico_fill(18.0), p.accent_text()); }
                            if resp.clicked() { self.prefs.theme = n }
                        }
                    });
                }
                if self.prefs.theme == 5 {
                    ui.add_space(6.0);
                    opt(ui, "Background", "Everything else is worked out from this color", |ui| { ui.color_edit_button_srgb(&mut self.prefs.custom_bg); });
                    opt(ui, "Accent", "Buttons, selections and lights", |ui| { ui.color_edit_button_srgb(&mut self.prefs.custom_accent); });
                }
                ui.add_space(8.0);
                opt(ui, "Compact messages", "Hide avatars in chat and fit more on screen", |ui| { toggle(ui, &mut self.prefs.compact, "Compact messages"); });
                opt(ui, "Lite mode", "No animation, less drawing. Good for older computers and long battery days", |ui| { toggle(ui, &mut self.prefs.lite, "Lite mode"); });
            }
            3 => {
                head(ui, "Voice and video", "");
                // Look again every few seconds, so something just plugged in shows up.
                let key = Id::unique("looked");
                let now = ui.input(|i| i.time);
                if ui.data(|d| d.get_temp::<f64>(key)).is_none_or(|t| now - t > 3.0) { self.audio.look(); ui.data_mut(|d| d.insert_temp(key, now)); }
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                let (mics, outs) = self.audio.found();
                let pick = |ui: &mut Ui, id: &str, list: &[String], cur: &mut String| {
                    let gone = !cur.is_empty() && !list.is_empty() && !list.contains(cur);
                    ComboBox::from_id_salt(id).width(250.0).truncate().selected_text(if cur.is_empty() { "System default".to_owned() } else if gone { format!("{cur} (unplugged)") } else { cur.clone() }).show_ui(ui, |ui| {
                        ui.selectable_value(cur, String::new(), "System default");
                        for n in list { ui.selectable_value(cur, n.clone(), n); }
                    });
                };
                opt(ui, "Microphone", "What people hear you through", |ui| pick(ui, "dev_in", &mics, &mut self.prefs.mic));
                opt(ui, "Microphone volume", "", |ui| { slider(ui, &mut self.prefs.input, 0.0..=1.0, 250.0, "Microphone volume"); });
                opt(ui, "Speakers", "Where sound comes out", |ui| pick(ui, "dev_out", &outs, &mut self.prefs.speaker));
                opt(ui, "Speaker volume", "", |ui| { slider(ui, &mut self.prefs.output, 0.0..=1.0, 250.0, "Speaker volume"); });
                self.test_seen = true;
                let on = self.audio.testing();
                // It stopped by itself, because the microphone could not be opened.
                if !on && self.before_test.is_some() { self.mic_test(false) }
                let note = if on { "Everything you say comes straight back. If it echoes, put headphones on" } else { "Hear yourself the way others do. Best with headphones" };
                opt(ui, "Try your microphone", note, |ui| {
                    if btn_s(ui, if on { Kind::Primary } else { Kind::Soft }, None, if on { "Stop" } else { "Start" }).clicked() { self.mic_test(!on) }
                    let (r, _) = ui.allocate_exact_size(vec2(190.0, 18.0), Sense::hover());
                    if on { ui.ctx().request_repaint() }
                    let (lv, talk) = if on { self.audio.mic() } else { (0.0, false) };
                    for k in 0..27 { let f = k as f32 / 27.0; ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(k as f32 * 7.1, 0.0), vec2(4.6, 18.0)), 2.0, if f < lv { if f > 0.92 { p.rose } else if talk { p.leaf } else { p.faint } } else { p.active }); }
                });
                if on && self.call.is_some() { ui.add_space(8.0); label(ui, "You are deafened in your call until you stop.", 13.5, W::R, p.sub); ui.add_space(2.0); }
                sub_head(ui, "Cleaner sound");
                opt(ui, "Remove background noise", ["Everything your microphone hears goes out", "Takes out steady noise, like a fan", "Only your voice gets through. Turn it down to play an instrument"][self.prefs.noise.min(2)], |ui| { seg(ui, "nz", &mut self.prefs.noise, &["Off", "Light", "Strong"]); });
                opt(ui, "Remove echo", "Takes out what your speakers play. Turn off if you always wear headphones", |ui| { toggle(ui, &mut self.prefs.echo, "Remove echo"); });
                opt(ui, "Keep my volume even", "Lifts a quiet voice and tames a loud one", |ui| { toggle(ui, &mut self.prefs.even, "Keep my volume even"); });
                opt(ui, "Talk when", "Push to talk uses the key you set in Shortcuts", |ui| { let mut k = self.prefs.ptt as usize; seg(ui, "ptt", &mut k, &["I speak", "I hold a key"]); self.prefs.ptt = k == 1 });
                sub_head(ui, "Camera");
                self.camera_settings(ui);
                sub_head(ui, "Sharing your screen");
                opt(ui, "Sharpness", "Smaller windows are never blown up", |ui| { seg(ui, "ql", &mut self.prefs.quality, &super::share::TALLS); });
                opt(ui, "Smoothness", "Pictures a second", |ui| { seg(ui, "qf", &mut self.prefs.fps, &super::share::RATES); });
                opt(ui, "Show my mouse pointer", "To everyone watching", |ui| { toggle(ui, &mut self.prefs.pointer, "Show my mouse pointer"); });
            }
            4 => {
                head(ui, "Notifications", "");
                opt(ui, "Tell me about", "Each community and channel can have its own rule too", |ui| { seg(ui, "nt", &mut self.prefs.notify, &["Everything", "Mentions", "Nothing"]); });
                opt(ui, "Show message text", "Turn off to see only who wrote", |ui| { toggle(ui, &mut self.prefs.preview_text, "Show message text"); });
                opt(ui, "Sounds", "Joining, leaving, muting and deafening in calls", |ui| { toggle(ui, &mut self.prefs.sounds, "Sounds"); });
                opt(ui, "Flash the taskbar", "Until you come back to the window", |ui| { toggle(ui, &mut self.prefs.flash, "Flash the taskbar"); });
                opt(ui, "Quiet hours", "10 PM to 7 AM, except calls from friends", |ui| { toggle(ui, &mut self.prefs.quiet_on, "Quiet hours"); });
                sub_head(ui, "Communities");
                for c in 0..self.d.comms.len() { let n = self.d.comms[c].name.clone(); opt(ui, &n, "", |ui| { let mut on = !self.d.comms[c].muted; if toggle(ui, &mut on, &n).changed() { self.d.comms[c].muted = !on } }); }
            }
            5 => {
                head(ui, "Chat", "");
                opt(ui, "Send with", "", |ui| { seg(ui, "se", &mut self.prefs.send_enter, &["Enter", "Ctrl Enter"]); });
                opt(ui, "Link previews", "Show a card under links", |ui| { toggle(ui, &mut self.prefs.previews, "Link previews"); });
                opt(ui, "Play videos and loops automatically", "", |ui| { toggle(ui, &mut self.prefs.autoplay, "Autoplay"); });
                opt(ui, "Check spelling", "", |ui| { toggle(ui, &mut self.prefs.spell, "Check spelling"); });
                opt(ui, "Show when someone is typing", "", |ui| { toggle(ui, &mut self.prefs.typing, "Typing indicator"); });
            }
            6 => {
                head(ui, "Privacy", "Decide who can reach you and what they see.");
                opt(ui, "Direct messages from", "", |ui| { seg(ui, "dmw", &mut self.prefs.dm_who, &["Friends", "Shared places", "Anyone"]); });
                opt(ui, "Friend requests from", "", |ui| { seg(ui, "frw", &mut self.prefs.friend_who, &["Nobody", "Shared places", "Anyone"]); });
                opt(ui, "Share what I'm doing", "The game or app you have open", |ui| { toggle(ui, &mut self.prefs.activity, "Share activity"); });
                opt(ui, "Read receipts", "In direct messages only", |ui| { toggle(ui, &mut self.prefs.receipts, "Read receipts"); });
                opt(ui, "Blocked people", &format!("{} blocked", self.d.blocked.len()), |ui| if btn_s(ui, Kind::Soft, None, "Review").clicked() { *self.i("friends") = 3; self.go(View::Friends) });
                opt(ui, "Download my data", "We put it together and send you a link", |ui| if btn_s(ui, Kind::Soft, None, "Request").clicked() { self.say(ui.ctx(), "This needs a server, so it is just for show") });
            }
            7 => {
                head(ui, "Accessibility", "");
                let mut z = self.prefs.zoom;
                opt(ui, "Size of everything", &format!("{:.0}%", z * 100.0), |ui| { let mut k = [0.85, 1.0, 1.15, 1.3].iter().position(|x| (x - z).abs() < 0.01).unwrap_or(1); if seg(ui, "zm", &mut k, &["Small", "Normal", "Large", "Larger"]) { z = [0.85, 1.0, 1.15, 1.3][k] } });
                self.prefs.zoom = z;
                opt(ui, "Space between messages", "", |ui| { slider(ui, &mut self.prefs.gap, 0.4..=2.2, 190.0, "Space between messages"); });
                opt(ui, "Reduce motion", "Stops animated avatars, name effects and loops", |ui| { toggle(ui, &mut self.prefs.reduce_motion, "Reduce motion"); });
                opt(ui, "Role colors", "", |ui| { let mut k = if self.prefs.role_colors == 2 { 1 } else { 0 }; seg(ui, "rc", &mut k, &["In names", "Off"]); self.prefs.role_colors = k * 2 });
            }
            8 => {
                head(ui, "Shortcuts", "These work anywhere in the app.");
                for (a, k) in [("Search or jump to", "Ctrl K"), ("New tab", "Ctrl T"), ("Close tab", "Ctrl W"), ("Next tab", "Ctrl Tab"), ("Previous tab", "Ctrl Shift Tab"), ("Move tab to its own window", "Ctrl Shift O"), ("Mute or unmute", "Ctrl Shift M"), ("Deafen or undeafen", "Ctrl Shift D"), ("Settings", "Ctrl ,"), ("Edit your last message", "Up arrow"), ("Quick edit and delete on a message", "Hold Shift"), ("Undo a deleted message", "Ctrl Z"), ("Finish a name after @", "Tab"), ("Search this community", "Ctrl F"), ("Mark as read", "Esc")] {
                    opt(ui, a, "", |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        for part in if matches!(k, "Up arrow" | "Hold Shift") { vec![k] } else { k.split(' ').rev().collect() } {
                            let g = ui.painter().layout_no_wrap(part.into(), font(13.0, W::S), p.text);
                            let (r, _) = ui.allocate_exact_size(vec2((g.size().x + 16.0).max(28.0), 28.0), Sense::hover());
                            ui.painter().rect_filled(r.translate(vec2(0.0, 2.0)), 7.0, p.line);
                            ui.painter().rect_filled(r, 7.0, p.raised);
                            ui.painter().rect_stroke(r, 7.0, Stroke::new(1.0, p.line), StrokeKind::Inside);
                            ui.painter().galley(r.center() - g.size() * 0.5, g, p.text);
                        }
                    });
                }
            }
            9 => {
                head(ui, "Streaming and overlay", "");
                opt(ui, "Streamer mode", "Hides the things below while you are live", |ui| { toggle(ui, &mut self.prefs.streamer, "Streamer mode"); });
                for (k, n) in ["Email and phone", "Invite links", "Notification text", "Names of people in calls"].into_iter().enumerate() { opt(ui, &format!("Hide {}", n.to_lowercase()), "", |ui| { toggle(ui, &mut self.prefs.stream_hide[k], n); }); }
                sub_head(ui, "In-game overlay");
                opt(ui, "Show the overlay", "See who is talking, and watch a shared screen, without leaving the game", |ui| { toggle(ui, &mut self.prefs.overlay, "Show the overlay"); });
                opt(ui, "Opacity", "", |ui| { slider(ui, &mut self.prefs.overlay_alpha, 0.2..=1.0, 190.0, "Overlay opacity"); });
                label(ui, "Click a corner to move it", 14.0, W::R, p.sub);
                let w = ui.available_width();
                let (r, _) = ui.allocate_exact_size(vec2(w, w * 0.46), Sense::hover());
                art::paint_scene(ui.painter(), r, 3, 14);
                for k in 0..4 {
                    let s = vec2(168.0, 92.0);
                    let o = vec2(if k % 2 == 0 { 14.0 } else { r.width() - s.x - 14.0 }, if k < 2 { 14.0 } else { r.height() - s.y - 14.0 });
                    let b = Rect::from_min_size(r.min + o, s);
                    let resp = named(ui.interact(b, ui.scope_id().with(("ov", k)), Sense::click()), Role::RadioButton, "Overlay corner").on_hover_cursor(CursorIcon::PointingHand);
                    if self.prefs.overlay_pos == k && self.prefs.overlay {
                        ui.painter().rect_filled(b, 11.0, alpha(Color32::from_rgb(20, 16, 24), self.prefs.overlay_alpha));
                        for (j, u) in [1, 8, 10].into_iter().enumerate() { let c = b.min + vec2(20.0, 19.0 + j as f32 * 27.0); if j == 0 { ui.painter().circle_filled(c, 12.5, p.leaf); } art::paint_avatar(ui.painter(), c, 10.5, self.user(u).seed, 0, false); text_l(ui.painter(), c + vec2(19.0, 0.0), &self.user(u).name, font(13.0, W::S), Color32::WHITE, 116.0); }
                    } else { let q = [b.left_top(), b.right_top(), b.right_bottom(), b.left_bottom(), b.left_top()]; ui.painter().extend(Shape::dashed_line(&q, Stroke::new(1.5, alpha(Color32::WHITE, if resp.hovered() { 0.9 } else { 0.4 })), 6.0, 5.0)); }
                    if resp.clicked() { self.prefs.overlay_pos = k }
                }
            }
            10 => {
                head(ui, "Desktop", "");
                opt(ui, "Open when the computer starts", "", |ui| { toggle(ui, &mut self.prefs.boot, "Open at startup"); });
                opt(ui, "Keep running in the tray", "Closing the window leaves you reachable", |ui| { toggle(ui, &mut self.prefs.tray, "Keep running in the tray"); });
                opt(ui, "Use the graphics card", "Takes effect next time you open the app", |ui| { toggle(ui, &mut self.prefs.hw, "Use the graphics card"); });
                opt(ui, "Developer tools", "Adds copy ID to menus", |ui| { toggle(ui, &mut self.prefs.dev, "Developer tools"); });
                ui.add_space(8.0);
                label(ui, format!("Porchlight {}", env!("CARGO_PKG_VERSION")), 13.5, W::R, p.faint);
            }
            _ => {
                head(ui, "Language", "The interface text itself is English only for now.");
                for (n, (a, b)) in LANGS.iter().enumerate() {
                    let on = self.prefs.lang == n;
                    let (r, resp) = row(ui, 44.0, on, b);
                    text_l(ui.painter(), r.left_center() + vec2(16.0, 0.0), a, font(15.5, if on { W::B } else { W::M }), p.text, 260.0);
                    ui.painter().text(r.right_center() - vec2(44.0, 0.0), Align2::RIGHT_CENTER, *b, font(14.0, W::R), p.sub);
                    if on { ui.painter().text(r.right_center() - vec2(20.0, 0.0), Align2::CENTER_CENTER, i::CHECK, ico(17.0), p.accent_text()); }
                    if resp.clicked() { self.prefs.lang = n }
                }
            }
        }
    }

    fn set_storage(&mut self, ui: &mut Ui) {
        let p = pal();
        head(ui, "Storage", "Pictures and files are fetched when you look at them, and stay with whoever shared them. When this computer runs out of the room you give it, those you haven't looked at for longest go first. They come back when someone who has them is online.");
        const ALL: [(u32, &str); 6] = [(250, "250 MB"), (500, "500 MB"), (1024, "1 GB"), (2048, "2 GB"), (5120, "5 GB"), (0, "No limit")];
        const ONE: [(u32, &str); 5] = [(0, "No own limit"), (100, "100 MB"), (250, "250 MB"), (500, "500 MB"), (1024, "1 GB")];
        let u = self.live.as_ref().map(|l| l.shelf.usage.clone()).unwrap_or_default();
        let size = crate::media::size;
        let mut changed = false;
        card(ui, 16, |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
            let most = if self.prefs.room == 0 { (u.theirs * 2).max(1) } else { (self.prefs.room as u64) << 20 };
            text_l(ui.painter(), pos2(r.left(), r.top() + 10.0), &if self.prefs.room == 0 { format!("{} used", size(u.theirs)) } else { format!("{} of {} used", size(u.theirs), size(most)) }, font(16.0, W::S), p.text, r.width());
            let bar = Rect::from_min_max(pos2(r.left(), r.top() + 28.0), pos2(r.right(), r.top() + 38.0));
            ui.painter().rect_filled(bar, 5.0, p.active);
            if u.theirs > 0 { ui.painter().rect_filled(bar.with_max_x(bar.left() + (bar.width() * (u.theirs as f32 / most as f32).min(1.0)).max(10.0)), 5.0, p.accent); }
            ui.add(Label::new(t(format!("What you shared takes {} more. It stays, because your friends get it from here.", size(u.mine)), 13.5, W::R, p.sub)).wrap());
        });
        ui.add_space(14.0);
        label(ui, "Room for files from others", 15.0, W::M, p.text);
        ui.add_space(6.0);
        let mut k = ALL.iter().position(|x| x.0 == self.prefs.room).unwrap_or(2);
        if seg(ui, "room", &mut k, &ALL.map(|x| x.1)) { self.prefs.room = ALL[k].0; changed = true }
        hline(ui, 17.0);
        // Servers always, private chats once there is something in them.
        let mut list: Vec<([u8; 32], String, u64)> = self.d.comms.iter().filter_map(|c| Some((c.space?, c.name.clone(), *u.per.get(&c.space?).unwrap_or(&0)))).collect();
        if let Some(l) = &self.live { for k in 0..self.d.dms.len() { if let Some(key) = self.peer(View::Dm(k)) { let c = porchlight_core::talk(l.core.me(), key); let n = *u.per.get(&c).unwrap_or(&0); if n > 0 || self.prefs.room_in.contains_key(&porchlight_core::space::hex(&c)) { list.push((c, self.dm_title(k), n)) } } } }
        if !list.is_empty() {
            sub_head(ui, "Each server and chat");
            label(ui, "A server or chat can have less than the rest. Text is not counted: a thousand messages take about a quarter of a megabyte.", 13.5, W::R, p.sub);
            ui.add_space(8.0);
            for (c, name, n) in list {
                let key = porchlight_core::space::hex(&c);
                let mut k = ONE.iter().position(|x| x.0 == self.prefs.room_in.get(&key).copied().unwrap_or(0)).unwrap_or(0);
                label(ui, &format!("{name}, {}", size(n)), 15.0, W::M, p.text);
                ui.add_space(4.0);
                if seg(ui, &format!("room{key}"), &mut k, &ONE.map(|x| x.1)) { if k == 0 { self.prefs.room_in.remove(&key); } else { self.prefs.room_in.insert(key, ONE[k].0); } changed = true }
                ui.add_space(12.0);
            }
        }
        ui.add_space(6.0);
        if btn(ui, Kind::Soft, Some(i::BROOM), "Remove all of it now").clicked() { let ctx = ui.ctx().clone(); self.empty_shelf(&ctx); self.say(&ctx, "Removed. Everything comes back when you look at it and someone who has it is online") }
        if changed { self.tidy_soon() }
    }

    fn set_profile(&mut self, ui: &mut Ui) {
        let p = pal();
        if self.saved_look.is_none() { self.saved_look = Some(self.user(ME).clone()) }
        head(ui, "Profile", "Everything here is free.");
        let w = ui.available_width();
        let side = 312.0;
        let mut pick = false;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                let cw = (w - side - 34.0).max(260.0);
                ui.set_width(cw);
                let u = &mut self.d.users[ME];
                ui.horizontal(|ui| {
                    ui.vertical(|ui| { label(ui, "Name", 13.5, W::S, p.sub); field(ui, "pn", &mut u.name, "Your name", None, cw * 0.62 - 4.0) });
                    ui.vertical(|ui| { label(ui, "Pronouns", 13.5, W::S, p.sub); field(ui, "pp", &mut u.pronouns, "Optional", None, cw * 0.38 - 4.0) });
                });
                label(ui, "About you", 13.5, W::S, p.sub);
                area_field(ui, "pb", &mut u.bio, "A line or two", 2, cw);
                sub_head(ui, "Avatar");
                let (mut choose, mut clear) = (false, false);
                ui.horizontal(|ui| {
                    if u.pic.is_some() { let (r, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover()); art::paint_avatar(ui.painter(), r.center(), 26.0, u.seed, 0, false); }
                    choose = btn(ui, Kind::Soft, Some(i::IMAGE), if u.pic.is_some() { "Change picture" } else { "Use your own picture" }).clicked();
                    if u.pic.is_some() { clear = btn(ui, Kind::Ghost, None, "Take it off").clicked() }
                });
                label(ui, "PNG, JPG, WebP or GIF. Moving ones keep moving.", 13.0, W::R, p.sub);
                ui.add_space(4.0);
                if clear { u.pic = None; u.seed = 5 }
                if choose { pick = true }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    for s in [5u32, 12, 21, 32, 60, 71, 83, 97, 104, 131, 142, 157] {
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::click());
                        let resp = named(resp, Role::RadioButton, "Avatar").on_hover_cursor(CursorIcon::PointingHand);
                        if u.seed == s { ui.painter().circle_stroke(r.center(), 25.0, Stroke::new(2.5, p.accent)); }
                        art::paint_avatar(ui.painter(), r.center(), if resp.hovered() { 22.5 } else { 21.0 }, s, 0, false);
                        if resp.clicked() { u.seed = s; u.pic = None }
                    }
                });
                ui.add_space(4.0);
                opt(ui, "Animate it", "Blinks and bobs a little", |ui| { toggle(ui, &mut u.look.animated, "Animate avatar"); });
                sub_head(ui, "Frame");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    for (k, n) in art::FRAMES.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(84.0, 92.0), Sense::click());
                        let resp = named(resp, Role::RadioButton, n).on_hover_cursor(CursorIcon::PointingHand);
                        let on = u.look.frame as usize == k;
                        ui.painter().rect_filled(r, 12.0, if on || resp.hovered() { p.active } else { p.raised });
                        if on { ui.painter().rect_stroke(r, 12.0, Stroke::new(2.0, p.accent), StrokeKind::Inside); }
                        art::paint_avatar(ui.painter(), r.center() - vec2(0.0, 10.0), 21.0, u.seed, k as u8, false);
                        let g = line(ui.painter(), n, font(12.0, W::M), p.sub, 80.0);
                        ui.painter().galley(pos2(r.center().x - g.size().x * 0.5, r.bottom() - 21.0), g, p.sub);
                        if resp.clicked() { u.look.frame = k as u8 }
                    }
                });
                sub_head(ui, "Banner");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    let bw = ((cw - 32.0) / 5.0).floor();
                    for (k, n) in art::SCENES.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(bw, 50.0), Sense::click());
                        let resp = named(resp, Role::RadioButton, n).on_hover_cursor(CursorIcon::PointingHand);
                        art::paint_scene(ui.painter(), r, k as u8, 10);
                        if u.look.banner as usize == k { ui.painter().rect_stroke(r, 10.0, Stroke::new(3.0, p.accent), StrokeKind::Outside); }
                        if resp.on_hover_text(*n).clicked() { u.look.banner = k as u8 }
                    }
                });
                sub_head(ui, "Name style");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    for (k, (n, f)) in NAME_FONTS.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(((cw - 16.0) / 3.0).floor(), 44.0), Sense::click());
                        let resp = named(resp, Role::RadioButton, n).on_hover_cursor(CursorIcon::PointingHand);
                        let on = u.look.font as usize == k;
                        ui.painter().rect_filled(r, 11.0, if on || resp.hovered() { p.active } else { p.raised });
                        if on { ui.painter().rect_stroke(r, 11.0, Stroke::new(2.0, p.accent), StrokeKind::Inside); }
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, *n, FontId::new([16.0, 16.0, 15.0, 13.5, 19.0, 13.0][k], fam(f)), p.text);
                        if resp.clicked() { u.look.font = k as u8 }
                    }
                    for (k, n) in EFFECTS.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(((cw - 16.0) / 3.0).floor(), 44.0), Sense::click());
                        let resp = named(resp, Role::RadioButton, n).on_hover_cursor(CursorIcon::PointingHand);
                        let on = u.look.effect as usize == k;
                        ui.painter().rect_filled(r, 11.0, if on || resp.hovered() { p.active } else { p.raised });
                        if on { ui.painter().rect_stroke(r, 11.0, Stroke::new(2.0, p.accent), StrokeKind::Inside); }
                        let n = if k == 0 { "No effect" } else { n };
                        let tw = ui.painter().layout_no_wrap(n.into(), font(15.0, W::S), p.text).size().x;
                        fancy(ui.painter(), r.center() - vec2(tw * 0.5, 0.0), n, 15.0, &Cosmetics { effect: k as u8, font: 0, ..u.look.clone() }, p.text, r.width());
                        if resp.clicked() { u.look.effect = k as u8 }
                    }
                });
                ui.add_space(6.0);
                opt(ui, "Name colors", "Used by effects and by your tile in calls", |ui| { ui.color_edit_button_srgba(&mut u.look.c2); ui.color_edit_button_srgba(&mut u.look.c1); });
                ui.horizontal(|ui| {
                    if btn(ui, Kind::Primary, None, "Save").clicked() { self.saved_look = Some(self.d.users[ME].clone()); self.say(ui.ctx(), "Profile saved") }
                    if btn(ui, Kind::Ghost, None, "Undo changes").clicked() && let Some(u) = self.saved_look.clone() { self.d.users[ME] = u }
                });
            });
            ui.add_space(24.0);
            ui.vertical(|ui| {
                ui.set_width(side);
                label(ui, "Preview", 13.5, W::S, p.sub);
                Frame::new().fill(p.side).stroke(Stroke::new(1.0, p.line)).corner_radius(16).show(ui, |ui| { ui.set_width(side); self.profile_card(ui, ME, false) });
                ui.add_space(8.0);
                Frame::new().fill(p.side).stroke(Stroke::new(1.0, p.line)).corner_radius(16).inner_margin(Margin::same(14)).show(ui, |ui| {
                    ui.set_width(side - 28.0);
                    let (r, _) = ui.allocate_exact_size(vec2(side - 28.0, 46.0), Sense::hover());
                    let me = self.user(ME);
                    avatar(ui.painter(), r.left_top() + vec2(22.0, 22.0), 18.0, me, None);
                    let w = fancy(ui.painter(), r.left_top() + vec2(52.0, 12.0), &me.name, 15.0, &me.look, p.text, 160.0);
                    text_l(ui.painter(), r.left_top() + vec2(60.0 + w, 13.0), "Now", font(12.0, W::R), p.faint, 60.0);
                    text_l(ui.painter(), r.left_top() + vec2(52.0, 34.0), "This is how you look in chat", font(14.5, W::R), p.sub, 220.0);
                });
            });
        });
        if pick { let ctx = ui.ctx().clone(); self.choose_face(&ctx) }
    }
}
