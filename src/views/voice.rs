//! Who is in voice, the sounds of a call, and what each role may do in one.
use crate::app::*;
use crate::data::*;
use crate::icons as i;
use crate::kit::*;
use crate::theme::*;
use eframe::egui::*;

/// What a call sounded like a moment ago: where, me muted and deafened, and the same for each person.
pub struct Heard { at: View, me: (bool, bool), who: Vec<(usize, bool, bool)> }

// (pitch, start) of each note. Going up means more, going down means less.
const JOIN: &[(f32, f32)] = &[(392.0, 0.0), (587.3, 0.10)];
const LEAVE: &[(f32, f32)] = &[(587.3, 0.0), (392.0, 0.10)];
const MUTE: &[(f32, f32)] = &[(329.6, 0.0), (246.9, 0.07)];
const UNMUTE: &[(f32, f32)] = &[(246.9, 0.0), (329.6, 0.07)];
const DEAFEN: &[(f32, f32)] = &[(440.0, 0.0), (329.6, 0.07), (220.0, 0.14)];
const UNDEAFEN: &[(f32, f32)] = &[(220.0, 0.0), (329.6, 0.07), (440.0, 0.14)];

impl App {
    /// Voice channels with people in them that I can see: name and people.
    pub fn voices(&self, c: usize) -> Vec<(String, Vec<usize>)> {
        self.d.comms[c].groups.iter().flat_map(|g| &g.chans).filter(|x| x.kind == ChanKind::Voice && self.sees(c, x.id)).filter_map(|x| {
            let mut who = x.voice.clone();
            if self.call.as_ref().is_some_and(|k| k.at == View::Chan(c, x.id)) { who.insert(0, ME) }
            (!who.is_empty()).then(|| (x.name.clone(), who))
        }).collect()
    }
    pub fn deaf(&self, u: usize) -> bool { if u == ME { self.call.as_ref().is_some_and(|c| c.deaf) } else { self.deafs.contains(&u) || self.shut.contains(&u) } }

    /// Muted and deafened, right to left from `at`. Red means someone who runs the place did it,
    /// the usual color means they did it themselves or I muted them for me. Returns how wide it is.
    pub fn voice_marks(&self, q: &Painter, at: Pos2, u: usize, size: f32) -> f32 {
        let p = pal();
        let mut list: Vec<(&str, Color32)> = vec![];
        if self.shut.contains(&u) { list.push((i::HEADPHONES_SLASH, p.rose)) } else if self.deaf(u) { list.push((i::HEADPHONES_SLASH, p.sub)) }
        if self.silenced.contains(&u) { list.push((i::MICROPHONE_SLASH, p.rose)) } else if self.mic_off(u) { list.push((i::MICROPHONE_SLASH, p.sub)) }
        if self.quiet.contains(&u) { list.push((i::SPEAKER_SLASH, p.sub)) }
        for (k, (icon, col)) in list.iter().enumerate() { q.text(at - vec2(k as f32 * (size + 4.0), 0.0), Align2::CENTER_CENTER, *icon, ico_fill(size), *col); }
        list.len() as f32 * (size + 4.0)
    }

    pub fn toggle_mute(&mut self) {
        if self.before_test.is_some() { return self.mic_test(false) }
        let Some(c) = &mut self.call else { return };
        // Speaking means hearing too.
        if c.muted && c.deaf { c.deaf = false }
        c.muted = !c.muted;
    }
    pub fn toggle_deaf(&mut self) {
        if self.before_test.is_some() { return self.mic_test(false) }
        let Some(c) = &mut self.call else { return };
        c.deaf = !c.deaf;
        if c.deaf { c.was_muted = c.muted; c.muted = true } else { c.muted = c.was_muted }
    }

    /// While testing, nobody in the call is heard and nobody hears the test.
    pub fn mic_test(&mut self, on: bool) {
        if on == self.before_test.is_some() { return }
        self.audio.test(on);
        if on {
            self.before_test = Some(self.call.as_ref().map(|c| (c.muted, c.deaf)).unwrap_or_default());
            if let Some(c) = &mut self.call { c.muted = true; c.deaf = true }
        } else if let Some((m, d)) = self.before_test.take() && let Some(c) = &mut self.call { c.muted = m; c.deaf = d }
        // Not a change anyone made, so it makes no sound.
        if let (Some(h), Some(c)) = (&mut self.heard, &self.call) { h.me = (c.muted, c.deaf) }
    }

    pub fn move_menu(&mut self, ui: &mut Ui, c: usize, u: usize) {
        let mine = |x: &Channel| x.voice.contains(&u) || u == ME && self.call.as_ref().is_some_and(|k| k.at == View::Chan(c, x.id));
        let rooms: Vec<(usize, &'static str, String, bool)> = self.d.comms[c].groups.iter().flat_map(|g| &g.chans).filter(|x| x.kind == ChanKind::Voice && self.sees(c, x.id)).map(|x| (x.id, x.icon, x.name.clone(), mine(x))).collect();
        if !rooms.iter().any(|r| r.3) || rooms.len() < 2 { return }
        menu_sep(ui);
        label(ui, "Move to", 12.5, W::S, pal().sub);
        for (id, icon, name, _) in rooms.into_iter().filter(|r| !r.3) { if menu_item(ui, icon, &name, "", false).clicked() { self.move_person(ui.ctx(), c, u, id) } }
    }

    /// Take someone to another voice channel. What they set for themselves goes with them.
    pub fn move_person(&mut self, ctx: &Context, c: usize, u: usize, to: usize) {
        let v = View::Chan(c, to);
        if u == ME { if self.call.as_ref().is_none_or(|k| k.at != v) { self.join(ctx, v) } return }
        if self.d.comms[c].chan(to).is_none_or(|x| x.kind != ChanKind::Voice || x.voice.contains(&u)) || !self.can(c, "Move people") { return }
        if let (Some(s), Some(k)) = (self.space_of(c), self.key_of(u)) { if let Some(l) = &self.live && let Ok(b) = postcard::to_stdvec(&crate::live::Passing::Come(s, to as u64)) { l.core.extra(&k, b) } return }
        for x in self.d.comms[c].groups.iter_mut().flat_map(|g| &mut g.chans) { x.voice.retain(|w| *w != u) }
        let x = self.d.comms[c].chan_mut(to).unwrap();
        x.voice.push(u);
        let name = x.name.clone();
        if x.away { self.deafs.insert(u); self.hush.insert(u); }
        self.away.retain(|a| a.1 != u);
        let n = self.user(u).name.clone();
        self.say(ctx, format!("Moved {n} to {name}"));
    }

    /// Hold the call to what my role allows.
    pub fn voice_rules(&mut self, ctx: &Context) {
        let Some(c) = self.call.as_ref().and_then(|k| Self::comm_of(k.at)) else { return };
        let (speak, share, draw) = (self.can(c, "Speak"), self.can(c, "Share screen"), self.can(c, "Draw on shared screens"));
        let k = self.call.as_mut().unwrap();
        let mut why = None;
        if !speak && !k.muted { k.muted = true; why = Some("Your role can listen here, but not talk") }
        if !share && k.sharing.is_some() { k.sharing = None; if k.watching == Some(ME) { k.watching = None } why = Some("Your role can't share a screen here") }
        if !draw && k.tool > 0 { let first = k.strokes.iter().all(|s| s.who != ME) && !k.live; k.tool = 0; k.live = false; if !first { why = Some("Your role can't draw here") } }
        if let Some(w) = why { self.say(ctx, w) }
    }

    /// Notice what changed in the call since the last frame and make the matching sound.
    pub fn call_sounds(&mut self, ctx: &Context) {
        self.pretend(ctx);
        let now = self.call.as_ref().map(|c| (c.at, (c.muted, c.deaf))).map(|(at, me)| Heard { at, me, who: self.people(at).into_iter().map(|u| (u, self.mic_off(u), self.deaf(u))).collect() });
        self.audio.in_call(now.is_some());
        self.audio.listen(self.call.as_ref().is_some_and(|c| !c.muted));
        let mut play: Vec<(&[(f32, f32)], f32)> = vec![];
        match (&self.heard, &now) {
            (None, Some(_)) => play.push((JOIN, 1.0)),
            (Some(_), None) => play.push((LEAVE, 1.0)),
            (Some(a), Some(b)) if a.at != b.at => play.push((JOIN, 1.0)),
            (Some(a), Some(b)) => {
                if a.me.1 != b.me.1 { play.push((if b.me.1 { DEAFEN } else { UNDEAFEN }, 0.9)) } else if a.me.0 != b.me.0 { play.push((if b.me.0 { MUTE } else { UNMUTE }, 0.9)) }
                // Everyone else is quieter. While deafened I hear none of it.
                if !b.me.1 {
                    for x in &b.who { match a.who.iter().find(|y| y.0 == x.0) {
                        None => play.push((JOIN, 0.5)),
                        Some(y) if y.2 != x.2 => play.push((if x.2 { DEAFEN } else { UNDEAFEN }, 0.4)),
                        Some(y) if y.1 != x.1 => play.push((if x.1 { MUTE } else { UNMUTE }, 0.4)),
                        _ => {}
                    } }
                    if a.who.iter().any(|y| !b.who.iter().any(|x| x.0 == y.0)) { play.push((LEAVE, 0.5)) }
                }
            }
            _ => {}
        }
        if self.prefs.sounds { for (n, g) in play { self.audio.chime(n, g * self.prefs.output * 1.2) } }
        self.heard = now;
    }

    /// There is no network yet, so people in a call mute, deafen, step out and come back by themselves.
    fn pretend(&mut self, ctx: &Context) {
        if self.real() { return }
        let t = ctx.input(|i| i.time);
        let Some(at) = self.call.as_ref().map(|c| c.at) else {
            for (v, u) in std::mem::take(&mut self.away) { if let View::Chan(c, ch) = v && let Some(x) = self.d.comms.get_mut(c).and_then(|c| c.chan_mut(ch)) && !x.voice.contains(&u) { x.voice.push(u) } }
            self.next_act.0 = 0.0;
            return;
        };
        if self.next_act.0 == 0.0 { self.next_act.0 = t + 12.0 }
        if t < self.next_act.0 { return }
        let k = self.next_act.1;
        self.next_act = (t + 14.0 + (k * 7 % 11) as f64, k + 1);
        let live = self.sharers(at);
        let mut who = self.people(at);
        if matches!(at, View::Chan(c, ch) if self.d.comms[c].chan(ch).is_some_and(|x| x.away)) { return }
        who.retain(|u| !live.contains(u) && !self.silenced.contains(u));
        if k % 4 == 3 && let Some(n) = self.away.iter().position(|x| x.0 == at) {
            let (_, u) = self.away.remove(n);
            if let View::Chan(c, ch) = at && let Some(x) = self.d.comms[c].chan_mut(ch) { x.voice.push(u) }
            return;
        }
        let Some(&u) = who.get(k / 4 % who.len().max(1)) else { return };
        match k % 4 {
            0 => { if !self.hush.remove(&u) { self.hush.insert(u); } }
            // Undeafening is always their own doing. In a room for being away they stay that way.
            1 => if !self.deafs.remove(&u) { self.deafs.insert(u); self.hush.insert(u); } else { self.hush.remove(&u); },
            2 => if let View::Chan(c, ch) = at && let Some(x) = self.d.comms[c].chan_mut(ch) { x.voice.retain(|x| *x != u); self.away.push((at, u)) },
            _ => {}
        }
    }
}
