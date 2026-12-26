# Porchlight

A desktop community chat interface in pure Rust, built with [egui](https://github.com/emilk/egui).
It is the interface only: no server, no network and no calls between people. The microphone, camera, screen
sharing and voice messages are real, but stay on your computer. Everything else runs on
in-memory demo data and resets when you close it.

## Run it

    cargo run --release

Needs Rust 1.95 or newer (`rustup update stable`). On Windows, use the default MSVC toolchain.
On Linux you may need `libxkbcommon`, `libasound2-dev` and OpenGL drivers.

## Where things are

| File | What it holds |
| --- | --- |
| `src/app.rs` | State, tabs, pop-out windows, community rail, sidebar, shortcuts |
| `src/data.rs` | Data types and all demo content. Replace `Data::demo()` to connect a backend |
| `src/theme.rs` | Palettes, custom theme builder, fonts |
| `src/kit.rs` | Buttons, toggles, fields, rich text, dialogs |
| `src/art.rs` | Generated avatars, scenes, frames and loops |
| `src/views/chat.rs` | Messages, composer, threads, search, pins |
| `src/views/call.rs` | Voice, camera tiles, screen share, drawing, pings, reactions |
| `src/audio.rs` | Microphone and speakers: voice messages, call sounds, microphone test, choosing devices |
| `src/clean.rs` | Echo removal, noise removal and an even level |
| `src/capture.rs` | Real screens, windows and cameras, and the sound of a share |
| `src/views/share.rs` | Choosing what to share, how sharp, with which sound, and the camera |
| `vendor/deep_filter` | DeepFilterNet 3, the network that takes noise out of voices |
| `src/views/roles.rs` | What roles allow, private channels, handing over ownership |
| `src/views/voice.rs` | Who is in voice, call sounds, and pretend activity until there is a network |
| `src/views/find.rs` | Search panel |
| `src/media.rs`, `src/views/files.rs` | Loading, pasting, saving and copying files, plus polls |
| `src/views/float.rs` | Docked messages panel and bubble |
| `src/views/apps.rs` | Boards, sign-ups, pages, game server console, jukebox |
| `src/views/home.rs` | Friends, app shelf, new tab |
| `src/views/settings.rs` | Personal settings and profile editor |
| `src/views/community.rs` | Community settings, roles, moderation view |
| `src/views/dialogs.rs` | Dialogs, inbox, quick switcher, sign-in |

`PORCHLIGHT_SHOTS=folder cargo run` saves a picture of every screen.

## Credits

Code: MIT. Noise network: DeepFilterNet (MIT or Apache 2.0). Echo removal: sonora, from WebRTC (BSD). Fonts: SIL Open Font License. Icons: Phosphor (MIT). Emoji: Twemoji (CC-BY 4.0).
License texts are in `assets/licenses`. Avatars, banners and the logo are original and drawn by the code.
