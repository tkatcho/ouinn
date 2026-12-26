//! What each role allows, private channels, picking roles, and handing over ownership.
use crate::app::*;
use crate::art;
use crate::data::*;
use crate::icons as i;
use crate::kit::*;
use crate::media::Loaded;
use crate::theme::*;
use eframe::egui::*;

impl App {
    /// Whether I may do something in a community, or whether the role being tried out may.
    pub fn can(&self, c: usize, what: &str) -> bool {
        let (cm, k) = (&self.d.comms[c], perm(what));
        match self.as_role { Some((x, id)) if x == c => decide(cm.roles.iter().filter(|r| r.id == id || r.id == 0), k), _ => cm.allows(ME, k) }
    }
    fn in_list(&self, c: usize, list: &[usize]) -> bool {
        let cm = &self.d.comms[c];
        if list.is_empty() || self.can(c, "Manage channels") { return true }
        match self.as_role { Some((x, id)) if x == c => list.contains(&id), _ => cm.ranks(ME).any(|r| list.contains(&r.id)) }
    }
    pub fn sees(&self, c: usize, ch: usize) -> bool { self.d.comms.get(c).and_then(|x| x.chan(ch)).is_some_and(|x| self.in_list(c, &x.access)) }
    /// Why I cannot post here, if I cannot.
    pub fn no_post(&self, v: View) -> Option<String> {
        let View::Chan(c, ch) = v else { return None };
        let x = self.d.comms[c].chan(ch)?;
        if !self.can(c, "Send messages") { Some("Your role can read here, but not post.".into()) }
        else if !self.in_list(c, &x.writers) { Some(format!("Only {} can post here.", self.d.comms[c].who(&x.writers))) }
        else { None }
    }
    /// People below my own highest role.
    pub fn outranks(&self, c: usize, u: usize) -> bool {
        let cm = &self.d.comms[c];
        let me = match self.as_role { Some((x, id)) if x == c => 1 + cm.roles.iter().position(|r| r.id == id).unwrap_or(cm.roles.len()), _ => cm.height(ME) };
        u != ME && u != cm.owner && me < cm.height(u)
    }
    /// Pages of the community settings I may open, by position in the list.
    pub fn may_open(&self, c: usize, page: usize) -> bool {
        match page { 1 => self.can(c, "Manage roles"), 2 => self.can(c, "Manage channels"), 3 => ["Manage roles", "Remove members", "Ban members"].iter().any(|x| self.can(c, x)), 5 => self.can(c, "Manage apps"), 7 => self.can(c, "See the activity log"), _ => self.can(c, "Manage community") }
    }

    /// Shown above the channels while trying out a role.
    pub fn role_strip(&mut self, ui: &mut Ui, c: usize) {
        let Some((x, id)) = self.as_role else { return };
        if x != c { return }
        let p = pal();
        let Some(name) = self.d.comms[c].roles.iter().find(|r| r.id == id).map(|r| r.name.clone()) else { self.as_role = None; return };
        Frame::new().fill(alpha(p.accent, 0.16)).corner_radius(10).inner_margin(Margin { left: 10, right: 5, top: 5, bottom: 5 }).show(ui, |ui| ui.horizontal(|ui| {
            let w = ui.available_width();
            let (r, _) = ui.allocate_exact_size(vec2(w - 62.0, 28.0), Sense::hover());
            text_l(ui.painter(), r.left_center(), &format!("Seeing as {name}"), font(13.5, W::S), p.text, r.width());
            if btn_s(ui, Kind::Primary, None, "Stop").clicked() { self.as_role = None }
        }));
        ui.add_space(6.0);
    }

    pub fn access_modal(&mut self, ctx: &Context, c: usize, ch: usize) -> bool {
        let Some(x) = self.d.comms[c].chan(ch) else { return true };
        let (mut see, mut post, name, text) = (x.access.clone(), x.writers.clone(), x.name.clone(), matches!(x.kind, ChanKind::Text | ChanKind::News));
        let (voice, mut away) = (x.kind == ChanKind::Voice, x.away);
        let p = pal();
        let close = modal(ctx, "access", 480.0, &format!("Who can use {name}"), "Pick one role or several. People who manage channels always can.", |ui| {
            label(ui, "Can see it", 14.0, W::S, p.sub);
            role_chips(ui, &self.d.comms[c], &mut see);
            if text { ui.add_space(10.0); label(ui, "Can post in it", 14.0, W::S, p.sub); role_chips(ui, &self.d.comms[c], &mut post) }
            if voice { ui.add_space(10.0); crate::views::settings::opt(ui, "A room for being away", "People are deafened when they come in, until they undeafen themselves", |ui| { toggle(ui, &mut away, "A room for being away"); }) }
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| btn_ex(ui, Kind::Primary, None, "Done", 100.0, 38.0, true).clicked()).inner
        });
        let who = self.d.comms[c].who(&see);
        let x = self.d.comms[c].chan_mut(ch).unwrap();
        let changed = x.access != see;
        x.access = see;
        x.writers = post;
        x.away = away;
        // One line in the log for the whole visit, however many roles were tried.
        let key = Id::unique("access_was");
        if changed { ctx.data_mut(|d| d.insert_temp(key, true)); }
        if close && ctx.data_mut(|d| d.remove_temp::<bool>(key)).is_some() { self.d.comms[c].note(i::LOCK_SIMPLE, format!("opened **{name}** to {who}")) }
        close
    }

    /// Roles people may give themselves.
    pub fn my_roles(&mut self, ctx: &Context, c: usize) -> bool {
        let p = pal();
        modal(ctx, "myroles", 400.0, "Pick your roles", "Take any of these. Roles change your name color and what you can do.", |ui| {
            for r0 in self.d.comms[c].roles.iter_mut().filter(|r| r.id != 0 && r.self_assign) {
                let on = r0.members.contains(&ME);
                let (r, resp) = row(ui, 44.0, on, &r0.name);
                ui.painter().rect_filled(Rect::from_center_size(r.left_center() + vec2(22.0, 0.0), vec2(16.0, 18.0)), art::arch(16.0), r0.color);
                text_l(ui.painter(), r.left_center() + vec2(42.0, 0.0), &r0.name, font(15.0, W::S), p.text, 250.0);
                ui.painter().text(r.right_center() - vec2(22.0, 0.0), Align2::CENTER_CENTER, if on { i::CHECK_CIRCLE } else { i::CIRCLE }, if on { ico_fill(20.0) } else { ico(20.0) }, if on { p.accent_text() } else { p.faint });
                if resp.clicked() { if on { r0.members.retain(|u| *u != ME) } else { r0.members.push(ME) } }
            }
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| btn_ex(ui, Kind::Primary, None, "Done", 100.0, 38.0, true).clicked()).inner
        })
    }

    pub fn give_role(&mut self, c: usize, id: usize, u: usize) {
        let who = self.user(u).name.clone();
        let cm = &mut self.d.comms[c];
        let Some(r) = cm.roles.iter_mut().find(|r| r.id == id) else { return };
        let had = r.members.contains(&u);
        if had { r.members.retain(|x| *x != u) } else { r.members.push(u) }
        let n = r.name.clone();
        cm.note(i::CROWN, if had { format!("took **{n}** from {who}") } else { format!("gave **{n}** to {who}") });
    }

    pub fn hand_over(&mut self, ctx: &Context, c: usize) -> bool {
        let p = pal();
        let mut next = None;
        let close = modal(ctx, "own", 440.0, "Hand over ownership", "Pick who looks after this place from now on.", |ui| {
            field(ui, "own_q", self.s("own_q"), "Search members", Some(i::MAGNIFYING_GLASS), 440.0);
            let q = self.s("own_q").to_lowercase();
            ScrollArea::vertical().max_height(320.0).min_scrolled_height(320.0).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let mut list: Vec<usize> = self.d.comms[c].members.iter().copied().filter(|u| *u != self.d.comms[c].owner && self.user(*u).pronouns != "bot" && self.user(*u).name.to_lowercase().contains(&q)).collect();
                list.sort_by_key(|u| self.d.comms[c].height(*u));
                if list.is_empty() { label(ui, "Nobody else here yet.", 14.0, W::R, p.sub); }
                for u in list {
                    let us = self.user(u).clone();
                    let (r, resp) = row(ui, 48.0, false, &us.name);
                    avatar(ui.painter(), r.left_center() + vec2(26.0, 0.0), 16.0, &us, None);
                    text_l(ui.painter(), r.left_center() + vec2(54.0, 0.0), &us.name, font(15.0, W::S), p.text, 200.0);
                    if let Some(x) = self.d.comms[c].role_of(u) { let g = line(ui.painter(), &x.name, font(13.0, W::M), p.sub, 130.0); ui.painter().galley(pos2(r.right() - 14.0 - g.size().x, r.center().y - g.size().y * 0.5), g, p.sub); }
                    if resp.clicked() { next = Some(u) }
                }
            });
            false
        });
        if let Some(u) = next {
            let (n, place) = (self.user(u).name.clone(), self.d.comms[c].name.clone());
            self.s("own_q").clear();
            self.modal = Modal_::Confirm(format!("Make {n} the owner?"), format!("{n} will have the last word in {place}. You keep your roles, but only {n} can give it back."), Act::Own(c, u));
            return false;
        }
        close
    }

    pub fn pick_look(&mut self, ctx: &Context, c: usize, icon: bool) {
        self.load_in_background(ctx, format!("look:{}:{c}", if icon { "icon" } else { "banner" }), || rfd::FileDialog::new().set_title("Choose a picture").add_filter("Pictures", &["png", "jpg", "jpeg", "gif", "webp", "bmp"]).pick_file().into_iter().collect());
    }
    /// A picture chosen for a community's banner or icon.
    pub fn new_look(&mut self, ctx: &Context, key: &str, list: Vec<Loaded>) {
        let mut parts = key.split(':').skip(1);
        let (what, c) = (parts.next().unwrap_or(""), parts.next().and_then(|x| x.parse::<usize>().ok()).unwrap_or(usize::MAX));
        let Some(Loaded::Pic(x)) = list.into_iter().next() else { self.say(ctx, "That isn't a picture this app can open"); return };
        let Some(cm) = self.d.comms.get_mut(c) else { return };
        if what == "icon" { cm.icon_pic = Some(x) } else { cm.banner_pic = Some(x) }
        cm.note(i::IMAGE, format!("changed the {what}"));
    }
}
