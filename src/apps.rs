//! The list of apps: all that the rest of the window has to know about each one. README.md, "Adding an app", says what
//! else a new one needs. What an app holds is in `Stuff`, one for each server, and nothing of it is shared between them.
use crate::app::App;
use crate::data::*;
use crate::icons as i;
use eframe::egui::Ui;

pub struct AppInfo {
    pub kind: AppKind,
    /// Its number in what servers tell each other. That is part of the format: it never changes, and no other app gets it.
    pub wire: u8,
    /// The others are only ideas. They show up in the made-up world and nowhere else.
    pub works: bool,
    /// A server has only one channel of it.
    pub single: bool,
    /// For the list of channels one can add, and under the name of a channel that comes with a new server.
    pub short: &'static str, pub topic: &'static str,
    /// What one of its things is called, and several.
    pub unit: (&'static str, &'static str),
    pub count: fn(&Stuff) -> usize,
    pub clear: fn(&mut Stuff),
    /// Its things by number and title, if one of them is open at a time.
    pub list: Option<fn(&Stuff) -> Vec<(usize, &str)>>,
    /// Draws it: the server by its place in the list, and the channel.
    pub draw: fn(&mut App, &mut Ui, usize, usize),
    pub shelf: StoreApp,
}

pub static APPS: [AppInfo; 5] = [
    AppInfo {
        kind: AppKind::Boards, wire: 3, works: true, single: false, short: "Cards and columns", topic: "Who is doing what", unit: ("card", "cards"),
        count: |s| s.cards.len(), clear: |s| s.cards.clear(), list: None, draw: |a, ui, c, _| a.boards(ui, c),
        shelf: StoreApp { name: "Boards", by: "Porchlight", icon: i::KANBAN, color: hx(0x83B8EB), tag: "Cards, columns and who is doing what", cat: 1, desc: "Plan a project where you already talk about it. Drag cards between columns, take the ones you want to do, and filter them by tag. Everyone in the server sees changes as they happen.", stars: 4.8, homes: 18420, bot: false, scene: 5, needs: &["Keep cards in the server", "Show who takes which card"] },
    },
    AppInfo {
        kind: AppKind::Muster, wire: 4, works: true, single: false, short: "Events with sign-ups", topic: "Plans with sign-ups", unit: ("event", "events"),
        count: |s| s.events.len(), clear: |s| s.events.clear(), list: Some(|s| s.events.iter().map(|e| (e.id, e.title.as_str())).collect()), draw: |a, ui, c, _| a.muster(ui, c),
        shelf: StoreApp { name: "Muster", by: "Porchlight", icon: i::CALENDAR_CHECK, color: hx(0xF2808E), tag: "Sign-ups for runs, rides and rehearsals", cat: 1, desc: "Post an event with roles to fill and let people claim a place. Muster keeps a reserve list and shows what is still missing. An event can be sent to any chat as a card, and people sign up right on it.", stars: 4.7, homes: 12760, bot: false, scene: 3, needs: &["Keep events in the server", "Show who signed up"] },
    },
    AppInfo {
        kind: AppKind::Pages, wire: 5, works: true, single: false, short: "Shared notes", topic: "Notes to keep", unit: ("page", "pages"),
        count: |s| s.docs.len(), clear: |s| s.docs.clear(), list: Some(|s| s.docs.iter().map(|d| (d.id, d.title.as_str())).collect()), draw: |a, ui, c, _| a.pages(ui, c),
        shelf: StoreApp { name: "Pages", by: "Porchlight", icon: i::BOOK_OPEN, color: hx(0xFFC145), tag: "Handbooks and shared notes", cat: 1, desc: "Short documents that live in a channel. Write together and keep checklists.", stars: 4.6, homes: 15310, bot: false, scene: 0, needs: &["Keep pages in the server"] },
    },
    AppInfo {
        kind: AppKind::Console, wire: 6, works: false, single: false, short: "Your game server", topic: "Live view of a game server", unit: ("line", "lines"),
        count: |_| 0, clear: |_| (), list: None, draw: |a, ui, _, _| a.keepside(ui),
        shelf: StoreApp { name: "Keepside", by: "Porchlight", icon: i::TERMINAL_WINDOW, color: hx(0x92CE92), tag: "Your game server, inside a channel", cat: 2, desc: "See who is on, where they are and how the server is doing. Run commands and read the log without leaving the conversation.", stars: 4.5, homes: 7840, bot: false, scene: 7, needs: &["Connect to an outside server", "Read member names"] },
    },
    AppInfo {
        kind: AppKind::Jukebox, wire: 7, works: true, single: true, short: "A shared music queue", topic: "One queue, votes decide what plays next", unit: ("song", "songs"),
        count: |s| s.tracks.len(), clear: |s| { s.tracks.clear(); s.now = Default::default() }, list: None, draw: |a, ui, c, ch| if a.real() { a.real_jukebox(ui, c, ch) } else { a.jukebox(ui, c) },
        shelf: StoreApp { name: "Jukebox", by: "Porchlight", icon: i::MUSIC_NOTE, color: hx(0xBAA0F2), tag: "One queue, everybody votes", cat: 3, desc: "Add songs from YouTube, vote them up and listen together. The most wanted song plays next.", stars: 4.9, homes: 21050, bot: false, scene: 9, needs: &["Keep a queue in the server", "Play songs in YouTube's own player"] },
    },
];

impl AppKind {
    pub fn info(self) -> &'static AppInfo { APPS.iter().find(|a| a.kind == self).expect("every app is in the list") }
}

/// The shelf: the apps, and in the made-up world the ideas after them.
pub fn shelf(real: bool) -> Vec<usize> { if real { (0..APPS.len()).filter(|k| APPS[*k].works).collect() } else { (0..APPS.len() + IDEAS.len()).collect() } }
/// What stands at a place on it, if that place exists.
pub fn on_shelf(k: usize) -> Option<&'static StoreApp> { APPS.get(k).map(|a| &a.shelf).or_else(|| IDEAS.get(k - APPS.len())) }

impl ChanKind {
    /// The number a kind of channel has in what servers tell each other.
    pub fn wire(self) -> u8 { match self { Self::Text => 0, Self::News => 1, Self::Voice => 2, Self::App(a) => a.info().wire, Self::Unknown(n) => n } }
    pub fn of_wire(n: u8) -> Self { match n { 0 => Self::Text, 1 => Self::News, 2 => Self::Voice, n => APPS.iter().find(|a| a.wire == n).map_or(Self::Unknown(n), |a| Self::App(a.kind)) } }
    /// People can write in it.
    pub fn talks(self) -> bool { matches!(self, Self::Text | Self::News | Self::Voice) }
}
/// Saved the way version 0.3.0 did it, which gives up on everything if there is a kind it has never heard of. The number
/// comes from the server again at the next start, so until then such a channel can pass for one with text.
impl serde::Serialize for ChanKind {
    fn serialize<S: serde::Serializer>(&self, o: S) -> Result<S::Ok, S::Error> {
        match self { Self::App(a) if a.info().wire <= 7 => o.serialize_newtype_variant("ChanKind", 3, "App", a), Self::News => o.serialize_unit_variant("ChanKind", 1, "News"), Self::Voice => o.serialize_unit_variant("ChanKind", 2, "Voice"), _ => o.serialize_unit_variant("ChanKind", 0, "Text") }
    }
}
impl<'de> serde::Deserialize<'de> for ChanKind {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        enum Was { Text, News, Voice, App(AppKind) }
        Ok(match serde_json::from_value(serde_json::Value::deserialize(d)?) { Ok(Was::News) => Self::News, Ok(Was::Voice) => Self::Voice, Ok(Was::App(a)) => Self::App(a), Ok(Was::Text) | Err(_) => Self::Text })
    }
}

impl Community {
    /// The channels of an app.
    pub fn rooms_of(&self, a: AppKind) -> impl Iterator<Item = &Channel> { self.groups.iter().flat_map(|g| &g.chans).filter(move |x| x.kind == ChanKind::App(a)) }
}

impl App {
    /// Where a server stands in the list now, if it is still there.
    pub fn comm_at(&self, s: Srv) -> Option<usize> { self.d.comms.iter().position(|c| c.key == s) }
    /// The first channel of an app that I can see and use.
    pub fn app_room(&self, c: usize, a: AppKind) -> Option<usize> { if !self.can(c, "Use apps") { return None } self.d.comms.get(c)?.rooms_of(a).find(|x| self.sees(c, x.id)).map(|x| x.id) }
    /// Whether something from the shelf is in a server. For an app that means its channel is there.
    pub fn has_app(&self, c: usize, k: usize) -> bool { match APPS.get(k) { Some(a) => self.d.comms[c].rooms_of(a.kind).next().is_some(), None => self.installed.contains(&(c, k)) } }
    /// Give a server an app, in a channel of its own.
    pub fn add_app(&mut self, c: usize, a: AppKind) -> usize {
        let a = a.info();
        self.d.next += 1;
        let (id, cm) = (self.d.next, &mut self.d.comms[c]);
        if cm.groups.is_empty() { cm.groups.push(Group { id: 0, name: "Apps".into(), open: true, chans: vec![] }) }
        cm.groups[0].chans.push(Channel { id, name: a.shelf.name.to_lowercase(), icon: a.shelf.icon, kind: ChanKind::App(a.kind), topic: a.shelf.tag.into(), unread: 0, mentions: 0, access: vec![], writers: vec![], away: false, muted: false, msgs: vec![], voice: vec![] });
        cm.note(a.shelf.icon, format!("added **{}**", a.shelf.name));
        id
    }

    /// Which of an app's things is open in the window that is being drawn, by number. 0 if there is none.
    pub fn on_item(&self, c: usize, a: AppKind) -> usize {
        let (Some(cm), Some(list)) = (self.d.comms.get(c), a.info().list) else { return 0 };
        let l = list(&cm.stuff);
        self.open.get(&(self.win, cm.key, a)).copied().filter(|x| l.iter().any(|y| y.0 == *x)).or(l.first().map(|x| x.0)).unwrap_or(0)
    }
    pub fn open_item(&mut self, c: usize, a: AppKind, id: usize) { let k = self.d.comms[c].key; self.open.insert((self.win, k, a), id); }
    /// A page that moves to another window takes along what is open on it.
    pub fn carry(&mut self, from: u64, to: u64) {
        let o: Vec<_> = self.open.iter().filter(|x| x.0.0 == from).map(|x| ((to, x.0.1, x.0.2), *x.1)).collect();
        self.open.extend(o);
        let t: Vec<_> = self.tags.iter().filter(|x| x.0.0 == from).map(|x| ((to, x.0.1), *x.1)).collect();
        self.tags.extend(t);
    }

    /// Take channels out of a server. What an app holds goes with its last channel there.
    pub fn drop_rooms(&mut self, c: usize, ids: &[usize]) {
        let kinds: Vec<ChanKind> = ids.iter().filter_map(|x| self.d.comms[c].chan(*x)).map(|x| x.kind).collect();
        for id in ids {
            if let Some(n) = self.d.comms[c].chan(*id).map(|x| x.name.clone()) { self.d.comms[c].note(i::TRASH, format!("deleted **{n}**")) }
            for g in &mut self.d.comms[c].groups { g.chans.retain(|x| x.id != *id) }
            self.close_room(c, *id);
        }
        for k in kinds { if let ChanKind::App(a) = k && self.d.comms[c].rooms_of(a).next().is_none() { (a.info().clear)(&mut self.d.comms[c].stuff) } }
    }
    /// The question before a channel is deleted.
    pub fn ask_drop(&mut self, c: usize, id: usize) {
        let cm = &self.d.comms[c];
        let Some(x) = cm.chan(id) else { return };
        let body = match x.kind {
            ChanKind::App(a) => {
                let n = (a.info().count)(&cm.stuff);
                if n == 0 { "This cannot be undone.".into() }
                else if cm.rooms_of(a).count() > 1 { format!("{} in it {}, because another channel here shows the same.", many(a, n), if n == 1 { "stays" } else { "stay" }) }
                else { format!("{} in it {} too, for everyone here. This cannot be undone.", many(a, n), if n == 1 { "goes" } else { "go" }) }
            }
            ChanKind::Unknown(_) => "This version of Porchlight doesn't know what is in it. This cannot be undone.".into(),
            _ => "Everything in it goes too. This cannot be undone.".into(),
        };
        self.modal = crate::app::Modal_::Confirm(format!("Delete {}?", x.name), body, crate::app::Act::DeleteChan(c, id));
    }
    /// The same for an app with all its channels.
    pub fn ask_remove(&mut self, c: usize, a: AppKind) {
        let cm = &self.d.comms[c];
        let names: Vec<String> = cm.rooms_of(a).map(|x| format!("\"{}\"", x.name)).collect();
        let n = (a.info().count)(&cm.stuff);
        let body = format!("{} {}{}, for everyone here. This cannot be undone.", if names.len() == 1 { "Its channel" } else { "Its channels" }, names.join(", "), if n == 0 { if names.len() == 1 { " goes".to_owned() } else { " go".into() } } else { format!(" and {} go", many(a, n)) });
        self.modal = crate::app::Modal_::Confirm(format!("Remove {} from {}?", a.info().shelf.name, cm.name), body, crate::app::Act::RemoveApp(c, a));
    }
}
/// So many of an app's things, in words.
pub fn many(a: AppKind, n: usize) -> String { let u = a.info().unit; if n == 1 { format!("1 {}", u.0) } else { format!("{n} {}", u.1) } }

#[cfg(test)]
mod tests {
    use super::*;
    /// These numbers are in every server there is.
    #[test]
    fn numbers_of_channel_kinds_never_change() {
        for (k, n) in [(ChanKind::Text, 0), (ChanKind::News, 1), (ChanKind::Voice, 2), (ChanKind::App(AppKind::Boards), 3), (ChanKind::App(AppKind::Muster), 4), (ChanKind::App(AppKind::Pages), 5), (ChanKind::App(AppKind::Console), 6), (ChanKind::App(AppKind::Jukebox), 7)] { assert_eq!((k.wire(), ChanKind::of_wire(n)), (n, k)) }
        for n in 0..=255u8 { assert_eq!(ChanKind::of_wire(n).wire(), n) }
        let save = |k: ChanKind| serde_json::to_string(&k).unwrap();
        assert_eq!((save(ChanKind::News), save(ChanKind::App(AppKind::Pages)), save(ChanKind::Unknown(9))), ("\"News\"".into(), "{\"App\":\"Pages\"}".into(), "\"Text\"".into()));
        let read = |s: &str| serde_json::from_str::<ChanKind>(s).unwrap();
        assert_eq!((read("\"Voice\""), read("{\"App\":\"Muster\"}"), read("{\"App\":\"Tomorrow\"}")), (ChanKind::Voice, ChanKind::App(AppKind::Muster), ChanKind::Text));
    }
}
