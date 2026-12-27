//! Plain data types plus the demo content the interface runs on.
use crate::icons as i;
use eframe::egui::Color32;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq)]
#[derive(Serialize, Deserialize)]
pub enum Status { Online, Idle, Busy, Offline }
pub const STATUSES: [(Status, &str); 4] = [(Status::Online, "Online"), (Status::Idle, "Away"), (Status::Busy, "Do not disturb"), (Status::Offline, "Invisible")];

#[derive(Clone)]
#[derive(Serialize, Deserialize)]
pub struct Cosmetics {
    pub banner: u8,
    pub frame: u8,
    pub font: u8,
    pub effect: u8,
    
    pub c1: Color32,
    pub c2: Color32,
    pub animated: bool,
}

#[derive(Clone)]
#[derive(Serialize, Deserialize)]
pub struct User {
    pub name: String,
    pub handle: String,
    pub pronouns: String,
    pub bio: String,
    pub seed: u32,
    pub status: Status,
    pub activity: String,
    pub look: Cosmetics,
    /// A picture of one's own, by its hash and size.
    #[serde(default)]
    pub pic: Option<([u8; 32], u64)>,
}

#[derive(Clone, Copy, PartialEq, Debug, Hash, Eq)]
#[derive(Serialize, Deserialize)]
pub enum AppKind { Boards, Muster, Pages, Console, Jukebox }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ChanKind { Text, News, Voice, App(AppKind), /// Something from a newer version, by its number, so that it stays what it is.
    Unknown(u8) }

/// Which server something belongs to. Its place in the list changes when another one goes, and its number in the core is
/// only there once it is shared, so each gets one of these when it comes into the window. It isn't saved.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Srv(usize);
impl Srv {
    /// No server in particular.
    pub const ANY: Self = Self(0);
    pub fn new() -> Self { static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1); Self(N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) }
}
impl std::fmt::Display for Srv { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { write!(f, "#{}", self.0) } }
/// An event of a server. Saved as its number alone, as it always was.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EventAt(pub Srv, pub usize);
impl Serialize for EventAt { fn serialize<S: serde::Serializer>(&self, o: S) -> Result<S::Ok, S::Error> { self.1.serialize(o) } }
impl<'de> Deserialize<'de> for EventAt { fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> { Ok(Self(Srv::ANY, usize::deserialize(d)?)) } }

#[derive(Clone)]
#[derive(Serialize, Deserialize)]
pub struct Poll { pub q: String, pub opts: Vec<(String, u32)>, pub mine: Option<usize>, pub until: String }

#[derive(Clone)]
#[derive(Serialize, Deserialize)]
pub enum Att {
    Image(u8, String),
    #[serde(with = "crate::keep::pic")]
    Photo(std::sync::Arc<crate::media::Pic>),
    Clip(crate::media::FileRef),
    File(crate::media::FileRef),
    Link(String, String, String, u8),
    Video(u8, String),
    #[serde(with = "crate::keep::voice")]
    Voice(std::sync::Arc<crate::audio::Voice>),
    /// An event from the sign-ups app. Always shows its current state.
    Event(EventAt),
    /// The same from a server shared with friends.
    #[serde(skip)]
    Plan(Box<crate::plans::Plan>),
    Loop(usize),
    Sticker(usize),
    Poll(Poll),
    Invite(usize),
}

#[derive(Clone)]
#[derive(Serialize, Deserialize)]
pub struct Reaction { pub name: &'static str, pub n: u32, pub mine: bool }

#[derive(Clone, Copy, PartialEq)]
#[derive(Serialize, Deserialize)]
pub enum MsgKind { Normal, Join, Bot(&'static str) }

#[derive(Clone)]
#[derive(Serialize, Deserialize)]
pub struct Msg {
    pub id: usize,
    pub by: usize,
    pub text: String,
    pub at: String,
    pub day: &'static str,
    pub reply: Option<usize>,
    pub react: Vec<Reaction>,
    pub att: Vec<Att>,
    pub edited: bool,
    pub pinned: bool,
    pub kind: MsgKind,
    pub thread: Vec<Msg>,
    /// Quoted passages in the text and the messages they came from.
    pub quotes: Vec<(String, usize)>,
}

#[derive(Serialize, Deserialize)]
pub struct Channel {
    pub id: usize,
    pub name: String,
    pub icon: &'static str,
    pub kind: ChanKind,
    pub topic: String,
    pub unread: u32,
    pub mentions: u32,
    /// Roles that can see it, by id. Empty means everyone.
    pub access: Vec<usize>,
    /// Roles that can post in it, by id. Empty means everyone who can see it.
    pub writers: Vec<usize>,
    /// A voice channel for being away: everyone is deafened on the way in.
    pub away: bool,
    pub muted: bool,
    /// Kept by the core, so they are not written a second time with the window's own things.
    #[serde(default, skip_serializing)]
    pub msgs: Vec<Msg>,
    #[serde(default, skip_serializing)]
    pub voice: Vec<usize>,
}

#[derive(Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'static"))]
pub struct Group { #[serde(default)] pub id: usize, pub name: String, pub open: bool, pub chans: Vec<Channel> }

#[derive(Clone)]
#[derive(Serialize, Deserialize)]
pub struct Rank { /// Stays the same when roles are moved or renamed. Everyone is 0.
    pub id: usize, pub name: String, pub color: Color32, pub perms: Vec<u8>, pub members: Vec<usize>, pub separate: bool, pub self_assign: bool }

#[derive(Serialize, Deserialize)]
pub struct Community {
    pub name: String,
    pub icon: &'static str,
    pub color: Color32,
    pub banner: u8,
    pub about: String,
    pub total: u32,
    pub online: u32,
    pub groups: Vec<Group>,
    pub roles: Vec<Rank>,
    pub members: Vec<usize>,
    pub muted: bool,
    pub owner: usize,
    /// Personal pictures, used in place of the built-in banner and icon.
    #[serde(with = "crate::keep::maybe_pic")]
    pub banner_pic: Option<std::sync::Arc<crate::media::Pic>>,
    #[serde(with = "crate::keep::maybe_pic")]
    pub icon_pic: Option<std::sync::Arc<crate::media::Pic>>,
    pub log: Vec<(usize, &'static str, String, &'static str)>,
    pub banned: Vec<(usize, String)>,
    /// The number it has for everyone, once it is shared.
    #[serde(default)]
    pub space: Option<[u8; 32]>,
    #[serde(default)]
    pub stuff: Stuff,
    #[serde(skip, default = "Srv::new")]
    pub key: Srv,
}

/// What the apps of a server hold.
#[derive(Serialize, Deserialize, Default)]
#[serde(default, bound(deserialize = "'de: 'static"))]
pub struct Stuff { pub cards: Vec<BoardCard>, pub events: Vec<Event>, pub docs: Vec<Doc>, pub tracks: Vec<Track>, pub now: crate::world::Now }

/// Stands for "no role at all" in a channel's list, leaving only people who manage channels.
pub const NOBODY: usize = usize::MAX;

impl Community {
    /// A person's roles from highest to lowest, always ending with Everyone.
    pub fn ranks(&self, u: usize) -> impl Iterator<Item = &Rank> { self.roles.iter().filter(move |r| r.id == 0 || r.members.contains(&u)) }
    /// The highest role that says yes or no decides. The owner can do everything.
    pub fn allows(&self, u: usize, p: usize) -> bool { self.owner == u || decide(self.ranks(u), p) }
    pub fn height(&self, u: usize) -> usize { if self.owner == u { 0 } else { 1 + self.roles.iter().position(|r| r.id != 0 && r.members.contains(&u)).unwrap_or(self.roles.len()) } }
    /// Everybody who can see a channel or post in it, in words.
    pub fn who(&self, list: &[usize]) -> String {
        if list.is_empty() { return "Everyone".into() }
        let v: Vec<&str> = self.roles.iter().filter(|r| list.contains(&r.id)).map(|r| r.name.as_str()).collect();
        if v.is_empty() { "Channel managers only".into() } else { v.join(", ") }
    }
    pub fn note(&mut self, icon: &'static str, what: String) { self.log.insert(0, (0, icon, what, "Now")) }
    pub fn chan(&self, id: usize) -> Option<&Channel> { self.groups.iter().flat_map(|g| &g.chans).find(|c| c.id == id) }
    pub fn chan_mut(&mut self, id: usize) -> Option<&mut Channel> { self.groups.iter_mut().flat_map(|g| &mut g.chans).find(|c| c.id == id) }
    pub fn mentions(&self) -> u32 { self.groups.iter().flat_map(|g| &g.chans).map(|c| c.mentions).sum() }
    pub fn unread(&self) -> bool { !self.muted && self.groups.iter().flat_map(|g| &g.chans).any(|c| c.unread > 0 && !c.muted) }
    pub fn role_of(&self, u: usize) -> Option<&Rank> { self.roles.iter().find(|r| r.id != 0 && r.members.contains(&u)) }
}

#[derive(Serialize, Deserialize)]
pub struct Dm { pub with: Vec<usize>, pub title: Option<String>, /// Kept by the core.
    #[serde(skip)] pub msgs: Vec<Msg>, pub unread: u32 }

#[derive(Serialize, Deserialize)]
pub struct BoardCard { #[serde(default)] pub id: usize, pub title: String, pub tag: usize, pub who: Vec<usize>, pub due: String, pub done: (u32, u32), pub col: usize }
#[derive(Clone)]
#[derive(Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'static"))]
pub struct Event { pub id: usize, pub title: String, pub day: usize, pub time: String, pub slots: Vec<Slot>, pub signed: Vec<(usize, usize)>, pub note: String, pub banner: u8, pub reserve: bool, pub multi: bool,
    /// People from outside of the server, and in a copy how many places are taken by others.
    #[serde(default)] pub guests: Vec<crate::plans::Guest>, #[serde(default)] pub more: Vec<u32> }
/// A role of an event. One that was taken away while somebody was signed up for it keeps its place with no room in it,
/// because people say which role they take by its place in the list, and only they can change that.
#[derive(Clone, PartialEq)]
#[derive(Serialize, Deserialize)]
pub struct Slot { pub name: String, pub icon: &'static str, pub max: u32 }
pub fn slot(name: &str, icon: &'static str, max: u32) -> Slot { Slot { name: name.into(), icon, max } }
#[derive(Serialize, Deserialize)]
pub struct Doc { #[serde(default)] pub id: usize, pub title: String, pub icon: &'static str, pub body: String, pub by: usize, pub checks: Vec<(String, bool)> }
#[derive(Serialize, Deserialize)]
pub struct Track { pub title: String, pub by: String, pub len: u32, pub votes: i32, pub from: usize, pub art: u8, pub mine: bool, #[serde(default)] pub id: usize, /// Which YouTube video it is.
    #[serde(default)] pub vid: String, #[serde(default)] pub at: i64, /// Everyone who voted for it.
    #[serde(default)] pub fans: Vec<usize> }
#[derive(Serialize, Deserialize)]
pub struct Notice { pub icon: &'static str, pub who: usize, pub title: String, pub body: String, pub at: String, pub read: bool, pub go: Option<(usize, usize)> }

pub struct StoreApp {
    pub name: &'static str, pub by: &'static str, pub icon: &'static str, pub color: Color32, pub tag: &'static str, pub cat: usize,
    pub desc: &'static str, pub stars: f32, pub homes: u32, pub bot: bool, pub scene: u8, pub needs: &'static [&'static str],
}

pub const TAGS: [(&str, u32); 5] = [("Design", 0xBAA0F2), ("Build", 0x83B8EB), ("Writing", 0x92CE92), ("Bug", 0xF2808E), ("Idea", 0xFFC145)];
pub const BOARD_COLS: [&str; 4] = ["Someday", "This week", "In progress", "Finished"];
pub const APP_CATS: [&str; 6] = ["All", "Planning", "Games", "Music", "Moderation", "Fun"];

pub const PERMS: [(&str, &[(&str, &str)]); 5] = [
    ("Community", &[("Manage community", "Edit the name and banner"), ("Manage roles", "Create roles and hand them out"), ("Manage channels", "Add, edit, move and remove channels and apps"), ("See the activity log", "Read who changed what")]),
    ("Members", &[("Invite people", "Create invite links"), ("Remove members", "Members can rejoin with a new invite"), ("Ban members", "Removes them and blocks rejoining")]),
    ("Text channels", &[("Send messages", "Post in channels they can see"), ("Post link previews", "Links expand into cards"), ("Attach files", "Images, video and documents"), ("Pin and remove messages", "Applies to everyone's messages")]),
    ("Voice channels", &[("Speak", "Talk in voice channels"), ("Share screen", "Share a window, game or display"), ("Draw on shared screens", "Sketch and ping on someone's share"), ("React during shares", "Send floating reactions"), ("Mute others", "Mute or deafen for everybody"), ("Move people", "Take people from one voice channel to another")]),
    ("Apps", &[("Use apps", "Open and interact with app channels"), ("Manage apps", "Add, configure and remove apps")]),
];

pub fn decide<'a>(ranks: impl Iterator<Item = &'a Rank>, p: usize) -> bool { ranks.map(|r| r.perms.get(p).copied().unwrap_or(1)).find(|v| *v != 1) == Some(2) }

/// Where a permission sits in a role's list.
pub fn perm(name: &str) -> usize { PERMS.iter().flat_map(|g| g.1).position(|p| p.0 == name).unwrap_or(0) }

impl Event {
    pub fn when(&self) -> String { { let d = crate::views::apps::week()[self.day % 7]; format!("{} at {}", d.format("%A, %B %-d"), self.time) } }
    /// The places in `slots` of the roles that are there to be seen.
    pub fn roles(&self) -> Vec<usize> { (0..self.slots.len()).filter(|k| self.slots[*k].max > 0).collect() }
    pub fn count(&self, slot: usize) -> u32 { self.signed.iter().filter(|x| x.1 == slot).count() as u32 + self.more.get(slot).copied().unwrap_or(0) }
    /// Places filled and places there are.
    pub fn filled(&self) -> (u32, u32) { ((0..self.slots.len()).map(|k| self.count(k).min(self.slots[k].max)).sum(), self.slots.iter().map(|s| s.max).sum()) }
    /// Where things stand, in a sentence or two, ready to send.
    pub fn status(&self) -> String {
        let need: Vec<String> = self.slots.iter().enumerate().filter(|(k, s)| self.count(*k) < s.max).map(|(k, s)| format!("{} {}", s.max - self.count(k), s.name)).collect();
        let day = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"][self.day];
        if need.is_empty() { format!("{} is {day} at {}. Every place is taken.", self.title, self.time) } else { format!("{} is {day} at {}. Still needed: {}.", self.title, self.time, need.join(", ")) }
    }
}

pub fn hex(h: u32) -> Color32 { Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8) }

#[derive(Serialize, Deserialize, Default)]
#[serde(default, bound(deserialize = "'de: 'static"))]
pub struct Data {
    pub users: Vec<User>,
    pub comms: Vec<Community>,
    pub dms: Vec<Dm>,
    pub friends: Vec<usize>,
    pub incoming: Vec<usize>,
    pub outgoing: Vec<usize>,
    pub blocked: Vec<usize>,
    pub notices: Vec<Notice>,
    pub next: usize,
    /// From before these belonged to servers. They go to the first one that isn't shared yet, and wait here until there is one.
    #[serde(rename = "cards", skip_serializing_if = "Vec::is_empty")] pub loose_cards: Vec<BoardCard>,
    #[serde(rename = "events", skip_serializing_if = "Vec::is_empty")] pub loose_events: Vec<Event>,
    #[serde(rename = "docs", skip_serializing_if = "Vec::is_empty")] pub loose_docs: Vec<Doc>,
}

fn u(name: &str, handle: &str, pr: &str, seed: u32, status: Status, activity: &str, bio: &str, animated: bool, l: (u8, u8, u8, u8), c1: u32, c2: u32) -> User {
    User { name: name.into(), handle: handle.into(), pronouns: pr.into(), bio: bio.into(), seed, status, activity: activity.into(),
        look: Cosmetics { banner: l.0, frame: l.1, font: l.2, effect: l.3, c1: hex(c1), c2: hex(c2), animated }, pic: None }
}

struct B { next: usize }
impl B {
    fn m(&mut self, by: usize, day: &'static str, at: &str, text: &str) -> Msg {
        self.next += 1;
        Msg { id: self.next, by, text: text.into(), at: at.into(), day, reply: None, react: vec![], att: vec![], edited: false, pinned: false, kind: MsgKind::Normal, thread: vec![], quotes: vec![] }
    }
    fn ch(&mut self, name: &str, icon: &'static str, kind: ChanKind, topic: &str) -> Channel {
        self.next += 1;
        Channel { id: self.next, name: name.into(), icon, kind, topic: topic.into(), unread: 0, mentions: 0, access: vec![], writers: vec![], away: false, muted: false, msgs: vec![], voice: vec![] }
    }
}
impl Msg {
    fn r(mut self, rs: &[(&'static str, u32, bool)]) -> Self { self.react = rs.iter().map(|r| Reaction { name: r.0, n: r.1, mine: r.2 }).collect(); self }
    fn a(mut self, a: Att) -> Self { self.att.push(a); self }
    fn re(mut self, id: usize) -> Self { self.reply = Some(id); self }
    fn pin(mut self) -> Self { self.pinned = true; self }
    fn kind(mut self, k: MsgKind) -> Self { self.kind = k; self }
}

pub fn default_perms(level: u8) -> Vec<u8> {
    // 0 = no, 1 = inherit, 2 = yes
    let n: usize = PERMS.iter().map(|p| p.1.len()).sum();
    (0..n).map(|k| match level { 2 => 2, 1 => if k < 2 { 1 } else { 2 }, _ => if [4, 7, 8, 9, 11, 12, 13, 14, 17].contains(&k) { 2 } else { 1 } }).collect()
}

fn role(name: &str, c: u32, lvl: u8, m: &[usize]) -> Rank {
    Rank { id: if name == "Everyone" { 0 } else { usize::MAX - 1 }, name: name.into(), color: hex(c), perms: default_perms(lvl), members: m.to_vec(), separate: true, self_assign: lvl == 0 }
}

impl Community {
    /// Give every role its lasting number.
    fn numbered(mut self) -> Self { for (k, r) in self.roles.iter_mut().enumerate() { if r.id != 0 { r.id = k + 1 } } self }
}

/// What a starter channel can be. A tea room is a voice channel for being away.
#[derive(Clone, Copy, PartialEq)]
pub enum Sort { Text, News, Voice, Tea, App(AppKind) }
impl Sort {
    /// Its icon, kind and topic.
    pub fn looks(self) -> (&'static str, ChanKind, &'static str) { match self { Self::Text => (i::HASH, ChanKind::Text, ""), Self::News => (i::MEGAPHONE, ChanKind::News, ""), Self::Voice => (i::SPEAKER_HIGH, ChanKind::Voice, ""), Self::Tea => (i::COFFEE, ChanKind::Voice, "Away from the keyboard"), Self::App(a) => (a.info().shelf.icon, ChanKind::App(a), a.info().topic) } }
}

/// A new community with a sensible set of starter channels.
pub fn starter(name: &str, icon: &'static str, color: Color32, banner: u8, names: &[(&str, &[(&str, Sort)])], next: &mut usize) -> Community {
    let mut b = B { next: *next };
    let groups = names.iter().map(|(g, cs)| Group { id: 0, name: (*g).into(), open: true, chans: cs.iter().map(|(c, k)| {
        let (icon, kind, topic) = k.looks();
        let mut ch = b.ch(c, icon, kind, topic);
        ch.away = *k == Sort::Tea;
        ch
    }).collect() }).collect();
    *next = b.next;
    Community { name: name.into(), icon, color, banner, about: String::new(), total: 1, online: 1, groups, roles: vec![role("Keeper", 0xFFC145, 2, &[0]), role("Everyone", 0xC2B6C4, 0, &[])], members: vec![0], muted: false, owner: 0, banner_pic: None, icon_pic: None, log: vec![], banned: vec![], space: None, stuff: Stuff::default(), key: Srv::new() }.numbered()
}

impl Data {
    /// Only me, in a place with nothing in it yet.
    pub fn fresh(name: &str) -> Self {
        let handle: String = name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).take(20).collect();
        let seed = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) % 4000;
        Self { users: vec![u(name, if handle.is_empty() { "me" } else { &handle }, "", seed, Status::Online, "", "", true, ((seed % 10) as u8, 0, 0, 0), 0xFFC145, 0xEF7F8E)], next: 100, ..Default::default() }
    }
    pub fn demo() -> Self {
        use Status::*;
        let users = vec![
            u("Wren Okafor", "wren", "she/her", 5, Online, "Sorting the week's cards", "Keeps the lamp on. Makes small tools and larger soups.", true, (0, 1, 0, 1), 0xFFC145, 0xEF7F8E),
            u("Teodor Lind", "teo", "he/him", 12, Online, "Playing Saltmarsh Keep", "Raid lead, bread baker, reluctant spreadsheet person.", true, (7, 2, 0, 0), 0x83B8EB, 0xBAA0F2),
            u("Mika Sato", "mikasato", "they/them", 21, Busy, "Recording until 6", "Synths, field recordings, long walks.", true, (6, 5, 5, 4), 0xBAA0F2, 0x83B8EB),
            u("Priya Raman", "priya.r", "she/her", 32, Online, "In Workbench", "Letterpress and type. Ask me about ink.", false, (5, 0, 1, 1), 0xEF7F8E, 0xFFC145),
            u("Jonah Pike", "pike", "he/him", 44, Idle, "", "Builds boats that mostly float.", false, (1, 0, 0, 0), 0x83B8EB, 0xFFFFFF),
            u("Odalys Reyes", "oda", "she/her", 9, Online, "Listening to Slow Tides", "Community gardener. Bean evangelist.", true, (8, 3, 2, 2), 0x92CE92, 0xFFC145),
            u("Bastian Kerr", "bast", "he/they", 60, Online, "", "Map nerd.", false, (7, 0, 3, 1), 0xFFC145, 0x92CE92),
            u("Lumi Halvorsen", "lumi", "she/her", 71, Idle, "Reading", "Night owl. North of the trees.", true, (4, 6, 4, 0), 0xBAA0F2, 0x92CE92),
            u("Ezra Quill", "ezraq", "he/him", 83, Online, "Playing Saltmarsh Keep", "I will heal you if you ask nicely.", false, (3, 0, 0, 0), 0xEF7F8E, 0x83B8EB),
            u("Noor Haddad", "noor", "she/her", 97, Offline, "", "Back in January.", false, (2, 0, 0, 0), 0x83B8EB, 0xEF7F8E),
            u("Calla Whitt", "calla", "she/her", 104, Online, "Streaming in Game Den", "Speedruns and sea shanties.", true, (9, 4, 1, 3), 0xFFC145, 0xEF7F8E),
            u("Sol Abernathy", "sol", "they/them", 118, Offline, "", "", false, (3, 0, 0, 0), 0xFFC145, 0xEF7F8E),
            u("Ferry", "ferry", "bot", 129, Online, "Watching 14 channels", "Carries messages between channels so nobody misses a schedule change.", false, (1, 0, 0, 0), 0x83B8EB, 0x92CE92),
            u("Ines Duarte", "ines", "she/her", 131, Online, "", "Potter. Everything I own has clay on it.", false, (8, 0, 0, 0), 0xEF7F8E, 0xFFC145),
            u("Kit Marlowe", "kitm", "they/them", 142, Offline, "", "", false, (2, 0, 0, 0), 0x83B8EB, 0xEF7F8E),
            u("Rafferty Bloom", "raff", "he/him", 157, Idle, "On a train", "Trains, tea, tiny photographs.", false, (0, 0, 0, 0), 0x92CE92, 0xEF7F8E),
        ];
        let mut b = B { next: 100 };
        const Y: &str = "Yesterday";
        const T: &str = "Today";

        // ---- The Workbench
        let mut news = b.ch("bulletin", i::MEGAPHONE, ChanKind::News, "Only keepers post here");
        news.writers = vec![1];
        news.msgs = vec![
            b.m(0, Y, "9:02 AM", "**Winter open bench is Saturday the 9th.** Bring one unfinished thing and one snack. Doors at 10, and the kiln will already be warm.").a(Att::Image(0, "The porch, last January".into())).r(&[("tada", 14, true), ("tent", 5, false), ("tea", 9, false)]).pin(),
            b.m(3, T, "8:15 AM", "Tool library hours change next week: Tuesday and Thursday, 4 to 8. The label maker has been found. It was in the bread bin.").r(&[("joy", 11, false), ("bread", 7, true)]),
        ];
        let mut lounge = b.ch("front-porch", i::HASH, ChanKind::Text, "Pull up a chair. Anything goes, kindly.");
        let m1 = b.m(4, Y, "6:41 PM", "The dinghy took on water, but *slowly*, which I am calling progress").a(Att::Image(1, "harbour-test-3.png".into())).r(&[("wavewater", 8, true), ("clap", 4, false)]);
        let m2 = b.m(5, Y, "6:44 PM", "Slowly is just quickly with better manners").re(m1.id).r(&[("joy", 12, true)]);
        let m3 = b.m(13, Y, "7:20 PM", "").a(Att::Loop(7));
        let mut m4 = b.m(3, T, "10:02 AM", "Morning! Two proofs for the winter poster. The left one is louder, the right one is easier to read from across a street. @wren which way are you leaning?").a(Att::Image(5, "poster-a.png".into())).a(Att::Image(8, "poster-b.png".into())).r(&[("heart_eyes", 6, false), ("art", 3, true)]);
        m4.thread = vec![b.m(1, T, "10:06 AM", "Right one. I walked past the left one twice in my head."), b.m(5, T, "10:09 AM", "Left for the shop window, right for the lamp posts?"), b.m(3, T, "10:12 AM", "That is annoyingly sensible")];
        let m5 = b.m(1, T, "10:31 AM", "Quick vote so Ferry can book the room").a(Att::Poll(Poll { q: "When should we hold the repair night?".into(), opts: vec![("Tuesday, 7 PM".into(), 9), ("Thursday, 7 PM".into(), 14), ("Sunday, 3 PM".into(), 6)], mine: None, until: "closes at 9 PM".into() }));
        let m6 = b.m(12, T, "10:32 AM", "Poll closes tonight at 9. I will post the result here and in #bulletin").kind(MsgKind::Bot("Ferry"));
        let m7 = b.m(6, T, "11:18 AM", "Found the original street plan for the block. There used to be a **canal** where the bike racks are").a(Att::Link("Harrow County Archive".into(), "Plan of the lower wharves, 1884".into(), "Hand-colored survey sheet showing the wharves, the ropeworks and the filled canal.".into(), 7)).r(&[("map", 5, false), ("eyes", 7, false)]);
        let m8 = b.m(6, T, "11:19 AM", "Typed up the notes from the back of it too").a(Att::File(crate::media::FileRef::text("lower-wharves-notes.txt", "Notes from the back of the lower wharves plan, 1884\n\n1. The canal ran where the bike racks are now.\n2. The ropeworks closed in 1891.\n3. North is not where the arrow says it is.\n")));
        let m9 = b.m(5, T, "11:40 AM", "I am absolutely printing it big :fire: :fire:").re(m7.id);
        let m10 = b.m(2, T, "11:52 AM", "").a(Att::Voice(crate::audio::Voice::demo(23, 7))).r(&[("headphones", 4, false)]);
        lounge.msgs = vec![m1, m2, m3, m4, m5, m6, m7, m8, m9, m10];
        lounge.unread = 0;
        let mut show = b.ch("show-and-tell", i::PALETTE, ChanKind::Text, "Finished, half-finished and gloriously broken things");
        show.msgs = vec![
            b.m(13, T, "9:12 AM", "Glaze test from last night. The orange was supposed to be brown. I am not going to argue with it").a(Att::Image(8, "kiln-load-12.jpg".into())).r(&[("fire", 9, false), ("sunflower", 3, false)]),
            b.m(2, T, "9:50 AM", "Thirty seconds of rain on the workshop roof, pitched down a fifth").a(Att::Video(6, "0:32".into())).r(&[("headphones", 6, false)]),
        ];
        show.unread = 2;
        let mut help = b.ch("ask-the-bench", i::QUESTION, ChanKind::Text, "No question too small. Say what you tried.");
        help.msgs = vec![
            b.m(8, T, "11:02 AM", "How do you stop cedar from splitting when the screw is this close to the edge?"),
            b.m(4, T, "11:05 AM", "Three things, in order:\n1. Drill a pilot hole, a touch narrower than the screw\n2. Blunt the tip with a hammer so it crushes the fibers instead of wedging them\n3. Wax the threads"),
            b.m(8, T, "11:09 AM", "@wren he is right, isn't he").r(&[("salute", 2, false)]),
        ];
        help.unread = 3;
        help.mentions = 1;
        let mut wood = b.ch("woodwork", i::HAMMER, ChanKind::Text, "Joints, jigs and sharpening");
        wood.msgs = vec![b.m(4, Y, "4:10 PM", "Sharpening evening went well. Seventeen chisels, zero plasters used.").r(&[("muscle", 5, false)])];
        let mut print = b.ch("letterpress", i::PEN_NIB, ChanKind::Text, "Type, ink, paper");
        print.msgs = vec![b.m(3, Y, "2:30 PM", "New ink arrived. It is called *Tuesday Blue* and I would die for it.")];
        let mut keepers = b.ch("keepers-only", i::LOCK_SIMPLE, ChanKind::Text, "Planning and hard conversations");
        keepers.access = vec![1];
        keepers.msgs = vec![b.m(1, T, "8:40 AM", "Three join requests waiting. Two look fine, one has the same avatar as last month's spam wave.")];
        let boards = b.ch("winter-open-bench", i::KANBAN, ChanKind::App(AppKind::Boards), "Everything we need done by the 9th");
        let pages = b.ch("handbook", i::BOOK_OPEN, ChanKind::App(AppKind::Pages), "How this place works");
        let mut v1 = b.ch("Workroom", i::SPEAKER_HIGH, ChanKind::Voice, "Quiet company while you make things");
        v1.voice = vec![3, 13, 5];
        v1.msgs = vec![b.m(13, T, "11:30 AM", "Kiln timer goes off at noon, sorry in advance"), b.m(5, T, "11:31 AM", "We will be brave")];
        let mut v2 = b.ch("Tea break", i::COFFEE, ChanKind::Voice, "Away for a bit");
        v2.away = true;
        let bench = Community {
            name: "The Workbench".into(), icon: i::HAMMER, color: hex(0xD9576A), banner: 0, about: "A neighborhood workshop that also exists online. Come make something slightly wonky.".into(), total: 1284, online: 212,
            groups: vec![Group { id: 0, name: "Welcome".into(), open: true, chans: vec![news, lounge, show, help] }, Group { id: 0, name: "Projects".into(), open: true, chans: vec![boards, pages, wood, print] }, Group { id: 0, name: "Voice".into(), open: true, chans: vec![v1, v2] }, Group { id: 0, name: "Keepers".into(), open: true, chans: vec![keepers] }],
            roles: vec![role("Keeper", 0xFFC145, 2, &[0, 1]), role("Bench lead", 0x83B8EB, 1, &[3, 4]), role("Maker", 0x92CE92, 0, &[5, 6, 13, 2, 8, 7]), role("Helper bots", 0xBAA0F2, 1, &[12]), role("Everyone", 0xC2B6C4, 0, &[9, 15, 11, 14])],
            members: (0..16).collect(), muted: false, owner: 0, banner_pic: None, icon_pic: None, log: vec![], banned: vec![], space: None, stuff: Stuff::default(), key: Srv::new(),
        }.numbered();

        // ---- Saltmarsh
        let mut plans = b.ch("war-table", i::HASH, ChanKind::Text, "Strategy, builds and gentle bragging");
        plans.msgs = vec![
            b.m(1, T, "12:01 PM", "Route for tonight: in by the sluice gate, *not* the bridge. The bridge is a trap. The bridge has always been a trap").a(Att::Image(7, "marsh-route-v4.png".into())).r(&[("salute", 8, true), ("skull", 6, false)]).pin(),
            b.m(8, T, "12:04 PM", "I would like it noted that I said this last week"),
            b.m(10, T, "12:05 PM", "Noted. Ignored, but noted").r(&[("joy", 9, true)]),
            b.m(12, T, "12:06 PM", "**Lantern Run** starts in 6 hours. 7 of 10 places filled. We still need 1 shield and 2 menders.").kind(MsgKind::Bot("Ferry")),
        ];
        plans.unread = 4;
        plans.mentions = 2;
        let mut clips = b.ch("clips", i::FILM_STRIP, ChanKind::Text, "Best moments, worst moments");
        clips.msgs = vec![b.m(10, Y, "11:48 PM", "One hit point left. One.").a(Att::Video(3, "1:07".into())).r(&[("scream", 12, false), ("trophy", 8, true)])];
        let muster = b.ch("sign-ups", i::CALENDAR_CHECK, ChanKind::App(AppKind::Muster), "Pick a role so we can plan");
        let console = b.ch("keep-server", i::TERMINAL_WINDOW, ChanKind::App(AppKind::Console), "Live view of our game server");
        let mut den = b.ch("Game Den", i::GAME_CONTROLLER, ChanKind::Voice, "Main voice for runs");
        den.voice = vec![10, 1, 8];
        den.msgs = vec![b.m(10, T, "12:20 PM", "Screen is up, watch the left flank")];
        let quiet = b.ch("Lobby", i::SPEAKER_HIGH, ChanKind::Voice, "");
        let salt = Community {
            name: "Saltmarsh Runners".into(), icon: i::SWORD, color: hex(0x2F7F86), banner: 7, about: "Weekly co-op runs in Saltmarsh Keep. Learners welcome, always.".into(), total: 342, online: 58,
            groups: vec![Group { id: 0, name: "Camp".into(), open: true, chans: vec![plans, clips] }, Group { id: 0, name: "Run planning".into(), open: true, chans: vec![muster, console] }, Group { id: 0, name: "Voice".into(), open: true, chans: vec![den, quiet] }],
            roles: vec![role("Captain", 0xF2808E, 2, &[1]), role("Runner", 0x83B8EB, 0, &[10, 8, 0, 6]), role("Helper bots", 0xBAA0F2, 1, &[12]), role("Everyone", 0xC2B6C4, 0, &[4, 15])],
            members: vec![0, 1, 4, 6, 8, 10, 12, 15], muted: false, owner: 1, banner_pic: None, icon_pic: None, log: vec![], banned: vec![], space: None, stuff: Stuff::default(), key: Srv::new(),
        }.numbered();

        // ---- Slow Tides
        let mut lst = b.ch("listening-room", i::MUSIC_NOTE, ChanKind::Text, "What is in your ears?");
        lst.msgs = vec![b.m(2, T, "10:44 AM", "New rough mix is up. Headphones if you have them, the low end is shy.").a(Att::Voice(crate::audio::Voice::demo(94, 3))).r(&[("headphones", 15, true), ("moon", 4, false)]), b.m(5, T, "10:58 AM", "The bit at 0:40 where everything drops out :melting:")];
        let juke = b.ch("jukebox", i::MUSIC_NOTE, ChanKind::App(AppKind::Jukebox), "Shared queue, votes decide");
        let mut gear = b.ch("gear-talk", i::SLIDERS, ChanKind::Text, "Knobs");
        gear.msgs = vec![b.m(7, Y, "1:22 AM", "Traded two pedals for a tape machine that only works when it is cold. Perfect.")];
        let mut stage = b.ch("Night session", i::MOON_STARS, ChanKind::Voice, "Live sets after dark");
        stage.voice = vec![7];
        let tides = Community {
            name: "Slow Tides".into(), icon: i::MUSIC_NOTE, color: hex(0x5F4BA3), banner: 9, about: "Ambient, drone and other patient music.".into(), total: 806, online: 97,
            groups: vec![Group { id: 0, name: "Listen".into(), open: true, chans: vec![lst, juke, gear] }, Group { id: 0, name: "Voice".into(), open: true, chans: vec![stage] }],
            roles: vec![role("Host", 0xBAA0F2, 2, &[2]), role("Player", 0x83B8EB, 0, &[7, 5]), role("Everyone", 0xC2B6C4, 0, &[0, 3, 15])],
            members: vec![0, 2, 3, 5, 7, 15], muted: false, owner: 2, banner_pic: None, icon_pic: None, log: vec![], banned: vec![], space: None, stuff: Stuff::default(), key: Srv::new(),
        }.numbered();

        let mut gard = b.ch("plot-talk", i::PLANT, ChanKind::Text, "What is coming up, what is not");
        gard.msgs = vec![b.m(5, Y, "8:00 AM", "Seed swap list is open. I have eleven kinds of bean and no self control.").r(&[("herb", 6, false)])];
        let mut wx = b.ch("frost-watch", i::SUN_HORIZON, ChanKind::Text, "");
        wx.msgs = vec![b.m(12, T, "6:00 AM", "Low of 28°F tonight. Cover the brassicas.").kind(MsgKind::Bot("Ferry"))];
        let garden = Community {
            name: "Alder Lane Garden".into(), icon: i::PLANT, color: hex(0x5C8A4A), banner: 4, about: "Shared plots behind the old school.".into(), total: 64, online: 9,
            groups: vec![Group { id: 0, name: "Garden".into(), open: true, chans: vec![gard, wx] }], roles: vec![role("Steward", 0x92CE92, 2, &[5]), role("Everyone", 0xC2B6C4, 0, &[0, 13, 4])], members: vec![0, 5, 13, 4], muted: true, owner: 5, banner_pic: None, icon_pic: None, log: vec![], banned: vec![], space: None, stuff: Stuff::default(), key: Srv::new(),
        }.numbered();

        let dms = vec![
            Dm { with: vec![3], title: None, unread: 1, msgs: vec![
                b.m(0, Y, "5:30 PM", "Do you still have the brass type, or did we lend it out?"),
                b.m(3, Y, "5:41 PM", "It is under my desk, being used as a doorstop. A *very* elegant doorstop").r(&[("joy", 1, true)]),
                b.m(3, T, "10:20 AM", "Bringing it Saturday. Also bringing cake").a(Att::Loop(4)) ] },
            Dm { with: vec![1], title: None, unread: 0, msgs: vec![b.m(1, T, "9:40 AM", "Can you cover the desk for twenty minutes at two?"), b.m(0, T, "9:44 AM", "Yes, as long as the kettle is included"), b.m(1, T, "9:44 AM", "The kettle is always included")] },
            Dm { with: vec![5, 3, 13], title: Some("Poster crew".into()), unread: 1, msgs: vec![b.m(5, Y, "3:12 PM", "Final file by Wednesday?"), b.m(13, Y, "3:15 PM", "Wednesday is good"), b.m(3, Y, "3:18 PM", "Wednesday *evening* is better").a(Att::File(crate::media::FileRef::text("poster-checklist.txt", "Poster checklist\n\n- Bleed on all sides\n- Date is Saturday the 9th\n- Two sizes: shop window and lamp post\n")))] },
            Dm { with: vec![2], title: None, unread: 1, msgs: vec![b.m(2, Y, "11:10 PM", "Could I record the kiln cooling down some time? It makes a sound like a slow bell"), b.m(0, Y, "11:32 PM", "That is the best request I have had all month")] },
            Dm { with: vec![7], title: None, unread: 2, msgs: vec![b.m(7, Y, "2:04 AM", "Aurora is out. Look up if you are awake").a(Att::Image(4, "from-the-roof.jpg".into()))] },
        ];

        let nid = |c: &Community, n: &str| c.groups.iter().flat_map(|g| &g.chans).find(|c| c.name == n).map(|c| c.id).unwrap();
        let n = |icon, who, title: &str, body: &str, at: &str, read, go| Notice { icon, who, title: title.into(), body: body.into(), at: at.into(), read, go };
        let notices = vec![
            n(i::AT, 8, "Ezra mentioned you in #ask-the-bench", "@wren he is right, isn't he", "11:09 AM", false, Some((0, nid(&bench, "ask-the-bench")))),
            n(i::AT, 1, "Teodor mentioned @everyone in #war-table", "In by the sluice gate, not the bridge", "12:01 PM", false, Some((1, nid(&salt, "war-table")))),
            n(i::CALENDAR_CHECK, 12, "Lantern Run starts tonight", "You are signed up as a mender", "12:06 PM", false, Some((1, nid(&salt, "sign-ups")))),
            n(i::USER_PLUS, 6, "Bastian accepted your friend request", "Say hello", "Yesterday", true, None),
            n(i::KANBAN, 3, "Priya assigned you a card", "Print the winter posters", "Yesterday", true, Some((0, nid(&bench, "winter-open-bench")))),
        ];
        let mut k = |title: &str, tag, who: &[usize], due: &str, done, col| BoardCard { id: { b.next += 1; b.next }, title: title.into(), tag, who: who.to_vec(), due: due.into(), done, col };
        let cards = vec![
            k("Print the winter posters", 0, &[3, 0], "Wed", (2, 5), 2), k("Borrow folding chairs from the school", 4, &[1], "Fri", (0, 0), 1), k("Write the beginner's safety sheet", 2, &[4], "Thu", (3, 4), 2),
            k("Fix the flickering light over bench 4", 3, &[6], "Today", (0, 2), 1), k("Snack table: who is bringing what", 4, &[5, 13], "Fri", (4, 9), 1), k("Open mic corner?", 4, &[2], "", (0, 0), 0),
            k("Paint new tool outlines on the pegboard", 0, &[13], "", (0, 3), 0), k("Book the kiln technician", 1, &[13], "Mon", (1, 1), 3), k("Order label maker tape", 1, &[3], "Mon", (0, 0), 3), k("Portable ramp for the side door", 1, &[4, 1], "Sat", (1, 6), 2),
        ];
        let slots = |a, b, c, d| vec![slot("Shield", i::SHIELD, a), slot("Mender", i::FIRST_AID, b), slot("Blade", i::SWORD, c), slot("Scout", i::COMPASS, d)];
        let events = vec![
            Event { id: 1, title: "Lantern Run".into(), day: 4, time: "6:00 PM".into(), slots: slots(2, 3, 4, 1), signed: vec![(1, 0), (0, 1), (10, 2), (6, 3), (8, 2), (15, 2), (4, 2)], note: "Bring two lamp oils each. We go in by the sluice gate.".into(), banner: 1, reserve: true, multi: false, guests: vec![], more: vec![] },
            Event { id: 2, title: "Learners' night".into(), day: 5, time: "7:30 PM".into(), slots: slots(1, 2, 3, 1), signed: vec![(10, 0), (8, 1)], note: "Slow pace, lots of talking, no blame.".into(), banner: 3, reserve: true, multi: false, guests: vec![], more: vec![] },
            Event { id: 3, title: "The Drowned Belfry".into(), day: 6, time: "8:00 PM".into(), slots: slots(3, 4, 6, 2), signed: vec![(1, 0), (8, 1), (10, 2), (6, 3)], note: "Full group needed. Reserve list opens Saturday.".into(), banner: 2, reserve: true, multi: false, guests: vec![], more: vec![] },
        ];
        let docs = vec![
            Doc { id: { b.next += 1; b.next }, title: "House rules".into(), icon: i::HOUSE, by: 0, body: "Be the neighbor you would like to have.\n\nAsk before you use someone's bench, tools or photographs. Clean as you go, and leave the space a little better than you found it.\n\nIf something goes wrong, tell a keeper early. Nobody has ever been in trouble for telling us early.".into(), checks: vec![("Read the safety sheet".into(), true), ("Introduce yourself in #front-porch".into(), true), ("Label your shelf".into(), false)] },
            Doc { id: { b.next += 1; b.next }, title: "Kiln guide".into(), icon: i::FIRE, by: 13, body: "Load from the back. Leave a finger's width between pieces, two if you are unsure of the glaze.\n\nThe slow program takes eleven hours. Do not open the door above 200°F, no matter how curious you are.".into(), checks: vec![("Check the cone".into(), false), ("Vent open".into(), false), ("Write your name on the log".into(), false)] },
            Doc { id: { b.next += 1; b.next }, title: "Tool library".into(), icon: i::WRENCH, by: 4, body: "Tools go out for a week at a time. Renew by posting in #ask-the-bench.\n\nIf it comes back sharp, you get to skip the queue next time.".into(), checks: vec![] },
        ];
        let mut tr = |title: &str, by: &str, len, votes, from, art| Track { title: title.into(), by: by.into(), len, votes, from, art, mine: false, id: { b.next += 1; b.next }, vid: String::new(), at: 0, fans: vec![] };
        let tracks = vec![tr("Harbor, 4 AM", "Mika Sato", 412, 0, 2, 9), tr("Kettle Hymn", "Low Ceiling", 268, 12, 5, 6), tr("Snowblind Radio", "Lumi H.", 355, 9, 7, 4), tr("Paper Boats", "The Undertow Club", 301, 7, 3, 1), tr("Orchard in Reverse", "Fen & Daughters", 224, 4, 0, 8)];
        let log = vec![(1, i::USER_MINUS, "removed **quickdeals_88** for spam".into(), "12:14 PM"), (3, i::HASH, "changed the topic of #letterpress".into(), "11:03 AM"), (0, i::CROWN, "gave **Bench lead** to Jonah Pike".into(), "Yesterday"), (1, i::PUSH_PIN, "pinned a message in #bulletin".into(), "Yesterday"), (12, i::KANBAN, "archived 6 finished cards in #winter-open-bench".into(), "Yesterday"), (0, i::SMILEY, "added the emoji **:tent:**".into(), "Monday"), (4, i::FOLDER, "created the group **Projects**".into(), "Monday")];
        let (mut bench, mut salt, mut tides) = (bench, salt, tides);
        (bench.stuff.cards, bench.stuff.docs, salt.stuff.events, tides.stuff.tracks) = (cards, docs, events, tracks);
        bench.log = log;
        bench.banned = vec![(14, "Repeated spam links".into())];
        Data { users, comms: vec![bench, salt, tides, garden], dms, friends: vec![1, 2, 3, 4, 5, 6, 7, 8, 10, 13, 9], incoming: vec![14], outgoing: vec![11], blocked: vec![], notices, next: b.next, ..Default::default() }
    }
}

pub const fn hx(h: u32) -> Color32 { Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8) }

/// What else could be on the shelf one day. Only the made-up world shows these.
pub const IDEAS: [StoreApp; 7] = [
    StoreApp { name: "Ferry", by: "Dockside Tools", icon: i::ROBOT, color: hx(0x83B8EB), tag: "Carries updates between channels", cat: 1, desc: "A quiet helper that posts reminders, poll results and schedule changes where they need to go. Set it up with a few slash commands.", stars: 4.4, homes: 9120, bot: true, scene: 1, needs: &["Read messages", "Send channel messages"] },
    StoreApp { name: "Gatehouse", by: "Porchlight", icon: i::SHIELD_CHECK, color: hx(0xFFC145), tag: "Greets newcomers, slows down raids", cat: 4, desc: "Ask new members a question, hold suspicious joins for review and slow the door when too many people arrive at once.", stars: 4.7, homes: 11200, bot: true, scene: 2, needs: &["Hold new members", "Remove messages"] },
    StoreApp { name: "Tidy", by: "Broom Cupboard", icon: i::PROHIBIT, color: hx(0xF2808E), tag: "Clears spam before you see it", cat: 4, desc: "Removes repeated links and obvious spam, then leaves a short note in the activity log.", stars: 4.2, homes: 6480, bot: true, scene: 6, needs: &["Read messages", "Remove messages"] },
    StoreApp { name: "Dice Tray", by: "Oddment Games", icon: i::DICE_FIVE, color: hx(0xF2808E), tag: "Roll together, argue later", cat: 2, desc: "A shared tray with dice for every table. Rolls are visible to everyone and stay in the history.", stars: 4.6, homes: 8330, bot: false, scene: 5, needs: &["Read member names"] },
    StoreApp { name: "Sketch Pass", by: "Oddment Games", icon: i::SCRIBBLE, color: hx(0xFFC145), tag: "Draw a bit, pass it on", cat: 5, desc: "Each person adds to a drawing after seeing only the last sliver of it. The reveal is the best part.", stars: 4.8, homes: 5920, bot: false, scene: 8, needs: &["Read member names"] },
    StoreApp { name: "Weathervane", by: "Dockside Tools", icon: i::CLOUD, color: hx(0x83B8EB), tag: "Frost, rain and good evenings", cat: 5, desc: "Morning forecast in the channel of your choice, with a nudge when frost is on the way.", stars: 4.3, homes: 3010, bot: true, scene: 4, needs: &["Send channel messages"] },
    StoreApp { name: "Stage Timer", by: "Slow Tides Audio", icon: i::HOURGLASS, color: hx(0x92CE92), tag: "Keep sets and talks on time", cat: 3, desc: "A big shared clock for voice channels with gentle warnings at five minutes and one minute.", stars: 4.1, homes: 1880, bot: false, scene: 2, needs: &["Join voice channels"] },
];


#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_highest_role_with_an_opinion_decides() {
        let mut c = Data::demo().comms.remove(0);
        let (post, manage, remove) = (perm("Send messages"), perm("Manage community"), perm("Pin and remove messages"));
        assert!(c.allows(c.owner, manage));
        // Priya is a Bench lead, Bastian a Maker.
        assert!(c.allows(3, remove) && !c.allows(3, manage));
        assert!(c.allows(6, post) && !c.allows(6, remove));
        // Not set passes the question down to Everyone.
        let maker = c.roles.iter().position(|r| r.name == "Maker").unwrap();
        c.roles[maker].perms[post] = 1;
        c.roles.last_mut().unwrap().perms[post] = 0;
        assert!(!c.allows(6, post));
        // A higher yes wins over a lower no.
        c.roles[0].members.push(6);
        assert!(c.allows(6, post));
        assert!(c.height(c.owner) < c.height(3) && c.height(3) < c.height(9));
    }
}
