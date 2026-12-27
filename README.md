
**[Download](https://github.com/tkatcho/ouinn/releases/latest)**

- Windows: get `porchlight-windows.exe` and start it. Windows warns the first time, because the app is not signed with a
  certificate it knows. Choose "More info", then "Run anyway".
- Arch Linux: get `porchlight-arch-x86_64`, or `porchlight-arch-aarch64` for ARM. Put it somewhere in your home folder,
  so that it can update itself, then `chmod +x` it and start it. It needs `alsa-lib`.

Direct messages, calls and shared servers are real and go straight from computer to computer. There is no company
server in the middle that keeps anything.

## Run it

    cargo run --release

On Windows, `run.bat` builds and starts it. `test.bat` runs the tests, and puts the full report in `target\tests.txt`.
By hand: `cargo test --release -p porchlight -p porchlight-core`.

Needs Rust 1.95 or newer (`rustup update stable`). On Windows, use the default MSVC toolchain.
On Linux you may need `libxkbcommon`, `libasound2-dev` and OpenGL drivers.

## Share it with friends

`pack.bat` builds and tests a version that needs nothing else installed, and puts it in `share\` as a zip to send.
Windows warns about it at the first start, because it is not signed. The note inside says what to do.

## How friends work

- Start with a name. The app makes a secret key, and your friend code (`porch-...`) comes from it.
- Send a friend your code. It is hidden in Settings, Account, with a copy button. They add it under Friends, you say yes, and you are connected.
- Everyone keeps their own copy of the conversation. What you write while a friend is away waits on your computer
  and is handed over when you are both online. Each message is signed, and both sides end up with the same order.
- On Windows, closing the window leaves the app running by the clock, so messages and calls still arrive. Quit from
  the icon there, or from the menu on the lantern.
- Settings, Account has a recovery text. It is the only way to be yourself again on another computer. Whoever has
  it can be you, so keep it private.
- Connections use [iroh](https://github.com/n0-computer/iroh). It finds a direct way between the two computers, and
  uses its public relays when there is none. What passes through a relay is encrypted and cannot be read there.
- Pictures are fetched when they come into view, other files when you click them, and voice messages when you play them:
  from whoever shared them, or anyone else in the conversation who has them. Settings, Storage says how much room they
  may take (1 GB unless you change it), for everything and for single servers. What you haven't looked at for longest
  goes first, and comes back when someone who has it is online. What you shared yourself always stays.
- Files over 25 MB are never copied by themselves. They are fetched straight from the place they were shared from, so
  leave them there. A download can be paused, and goes on after a restart.
- Clear chat, on the right-click menu of a private chat, removes it from this computer for good. If you want, what you
  wrote goes from your friend's computer as well.
- An event from plans can be sent to any chat as a card, and people sign up right on it. Friends who are not in that
  server see how many places are taken, but not by whom. Their sign-ups reach the server through whoever sent the card.
- Links open only after you have seen the address they really lead to.
- Screens, cameras and drawings go along in calls. A shared screen only goes to people who press Watch. While nobody
  watches, nothing is captured, packed or sent.
- Porchlight sends no faster than the line carries, so that games and calls on the same connection are not held up.
- The picture gets smaller by itself when the connection cannot keep up, or when it starts to slow down everything else
  on it. The share dialog has an upload limit too.
- On Windows the graphics card shrinks and packs the picture when it can. Rest the pointer on the name of your own share
  to see who watches, how much it sends and what made it. Without a card that can, the processor does it.

Your data is in `%LOCALAPPDATA%\Porchlight` on Windows and `~/.local/share/Porchlight` on Linux. Messages are not
encrypted on your own disk. On Windows the secret key is locked to your Windows account.

## Servers

- Make one from a template, then invite friends from the menu on its name. They say yes, and everyone in it keeps a copy.
- People in a server connect to each other even when they are not friends. Whoever is online passes on what was
  missed, so the more people are around, the sooner everybody is up to date.
- Channels, roles, boards, sign-ups, pages and the jukebox are shared. Every change is signed, and each computer
  checks for itself whether that person was allowed to make it.
- A private channel is hidden by the app from people without the right role, but their computers do hold its
  messages. Don't use one for real secrets.
- Voice rooms connect everyone with everyone. Four people is comfortable. More works, but asks a lot of upload.

- What an app holds belongs to one server. Deleting the last channel of an app deletes its cards, events, pages or songs
  there for everyone, and the question before it says how many. Whoever may manage channels may add and remove apps.
- `/event` in a private chat makes an event in one of your servers and sends a card of it to that chat.

## Jukebox

Paste a link from YouTube or YouTube Music and vote. The song with most votes is next. Opening the
jukebox only shows it. Press Listen to join in where the song is now. It goes on while you are in other channels, servers or calls, with its picture above
your name, until you press Leave, or Listen in another server. You are only ever at one. A server has one jukebox,
and a small note on its icon shows that something is playing. The note is lit where you listen yourself. It plays in
YouTube's own player, which stays visible while it plays. Some songs may not
be played outside YouTube. Those are passed over and stay in the list with the reason. The player is only on Windows so far and uses WebView2, which is part of Windows 11.

## Updates

Settings, Account, Updates looks at the releases page of this project, only when you ask. Next to the apps there is a
list of their checksums, `SHA256SUMS`, and its signature, `SHA256SUMS.sig`. The app installs a download only when the
signature is right, the list is for that version, and the checksum matches. The signature is ML-DSA-87 (FIPS 204), which
is made to withstand quantum computers. To check a download by hand, with OpenSSL 3.5 or newer:

    openssl pkeyutl -verify -rawin -pubin -inkey assets/release-key.der -in SHA256SUMS -sigfile SHA256SUMS.sig
    sha256sum -c --ignore-missing SHA256SUMS

To publish a version, raise `version` in `Cargo.toml` on `main`. `.github/workflows/release.yml` builds, tests, signs and
publishes it, in about half an hour. Until it is all there, the release is a draft that nobody sees. If something fails
on the way, choose "Re-run failed jobs", or push the fix.

It signs with the secret `RELEASE_KEY`, the private half of `assets/release-key.der`. `tools/key` makes that key. Keep a
copy of the private half somewhere safe, and never in this folder. Apps only trust the key they were built with, so if it
is lost, everybody has to download the next version by hand. By hand it goes like this:

    cargo run --release --manifest-path tools/key/Cargo.toml -- new /somewhere/safe/release-key.pem
    cargo run --release --manifest-path tools/key/Cargo.toml -- public /somewhere/safe/release-key.pem assets
    gh secret set RELEASE_KEY < /somewhere/safe/release-key.pem

## Not there yet

Invite links, webhooks, phone apps, and big calls that don't lean on
everyone's upload.

Where the graphics card cannot help, the processor makes the pictures in calls small. With [NASM](https://nasm.us) installed while building, that takes
about half the work.

`PORCHLIGHT_HOME=folder` runs with its data somewhere else, which is how two copies can run on one computer.

## Where things are

| File | What it holds |
| --- | --- |
| `core/` | Everything without a window: messages, saving, keys, connections and voice packets |
| `src/live.rs` | Joins the window to the core |
| `src/pages.rs` | Which part of a conversation is loaded, opening and fetching attachments, and the room they take |
| `src/checks.rs` | Tests that run the real window code without a window, for things that were once broken or slow |
| `src/apps.rs` | The list of apps, and what is the same for all of them |
| `src/world.rs` | Servers shared with others: what changed here, and what others changed |
| `src/juke.rs` | The jukebox: links, votes, staying in step, YouTube's player |
| `src/update.rs` | Looking for and installing new versions |
| `src/keep.rs` | What the window remembers between starts |
| `src/door.rs` | The icon by the clock, hiding, one copy at a time |
| `src/app.rs` | State, tabs, pop-out windows, community rail, sidebar, shortcuts |
| `src/data.rs` | Data types and all demo content. `Data::demo()` is the made-up world |
| `src/theme.rs` | Palettes, custom theme builder, fonts |
| `src/kit.rs` | Buttons, toggles, fields, rich text, dialogs |
| `src/art.rs` | Generated avatars, scenes, frames and loops |
| `src/views/chat.rs` | Messages, composer, threads, search, pins |
| `src/views/call.rs` | Voice, camera tiles, screen share, drawing, pings, reactions |
| `src/audio.rs` | Microphone and speakers: voice messages, call sounds, microphone test, choosing devices |
| `src/clean.rs` | Echo removal, noise removal and an even level |
| `src/plans.rs` | Events inside messages, and signing up on them |
| `core/src/pace.rs` | How fast to send without slowing down the rest of the line |
| `tools/key` | Makes the key that signs releases |
| `src/video.rs` | Making pictures small for sending, and large again |
| `src/gpu.rs` | Windows: the graphics card shrinks and packs a shared screen |
| `src/capture.rs` | Real screens, windows and cameras, and the sound of a share |
| `src/views/share.rs` | Choosing what to share, how sharp, with which sound, and the camera |
| `vendor/deep_filter` | DeepFilterNet 3, the network that takes noise out of voices |
| `src/views/roles.rs` | What roles allow, private channels, handing over ownership |
| `src/views/voice.rs` | Who is in voice, call sounds, and pretend activity in the made-up world |
| `src/views/find.rs` | Search panel |
| `src/media.rs`, `src/views/files.rs` | Loading, pasting, saving and copying files, plus polls |
| `src/views/crop.rs` | Moving and zooming a picture for a profile, an icon or a banner |
| `src/views/float.rs` | Docked messages panel and bubble |
| `src/views/apps.rs` | Boards, sign-ups, pages, game server console, jukebox |
| `src/views/home.rs` | Friends, app shelf, new tab |
| `src/views/settings.rs` | Personal settings and profile editor |
| `src/views/community.rs` | Community settings, roles, moderation view |
| `src/views/dialogs.rs` | Dialogs, inbox, quick switcher, sign-in |

`PORCHLIGHT_SHOTS=folder cargo run` saves a picture of every screen.

## Adding an app

Everything that lists, names, counts, adds or removes apps goes by the table in `src/apps.rs`. A new app needs:

1. A name in `AppKind` and what it holds in `Stuff`, both in `src/data.rs`. `Stuff` is there once for each server.
2. Its entry in `APPS` in `src/apps.rs`. Take the next free `wire` number, from 8 on. Never change or reuse one: it is
   how other computers know what kind of channel it is.
3. A function that draws it, in `src/views/apps.rs`. It is given the server and works on `self.d.comms[c].stuff`. Name text
   boxes and dragged things by the server's `key` and the item's own number, never by a place in a list. A dialog keeps the
   `key` too, because something else may be open behind it.
4. How it travels, in `src/world.rs`: `flat` turns it into names and values, `unflat` turns them back. What comes in is from
   other people, so keep every length and number within bounds. Names whose changes are clicks rather than typing also go
   into the list in `tell_changes`.
5. Who may change it: its names in `can_put` in `core/src/space.rs`. Copies that don't know a name turn it down.

Versions after 0.3.0 show a channel of an app they don't know with a note that it needs a newer version, and leave it as
it is. Version 0.3.0 shows it as a text channel, and turns it into one for everybody when someone there changes it.

## Credits

Code: MIT. Noise network: DeepFilterNet (MIT or Apache 2.0). Echo removal: sonora, from WebRTC (BSD). Connections: iroh (MIT or Apache 2.0). Database: redb (MIT or Apache 2.0). Voice codec: Opus (BSD). Video codec: OpenH264 (BSD). Fonts: SIL Open Font License. Icons: Phosphor (MIT). Emoji: Twemoji (CC-BY 4.0).
License texts are in `assets/licenses`. Avatars, banners and the logo are original and drawn by the code.
