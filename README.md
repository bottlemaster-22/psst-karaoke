# Psst Karaoke

A fork of [Psst](https://github.com/jpochyla/psst), a native Spotify client written in Rust, rebuilt around [lyrics](#lyrics): every song can play as a 3D lyric video cut to its beat, or as large lines that fill in word by word.

A fast Spotify client with a native GUI written in Rust, without Electron.
Psst is still very early in development, lacking in features, stability, and general user experience.
It's fully cross-platform, supporting Windows, Linux, and macOS.
Contributions are welcome!

**Note:** A Spotify Premium account is required.

> **ℹ️ As of February 2026, Spotify [changed developer access](https://developer.spotify.com/blog/2026-02-06-update-on-developer-access-and-platform-security), and Psst now requires your own Spotify Developer Client ID for Web API features (search, library, playlists).** Register an app at the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard) (redirect URI: `http://127.0.0.1:8888/login` and enable Web API), then enter its Client ID on Psst's sign-in screen. Friends can use the same Client ID once you have added each one's Spotify email under **Settings → User Management** of that app (up to five people); until then Spotify turns them away and nothing plays.

[![Build](https://github.com/bottlemaster-22/psst-karaoke/actions/workflows/build.yml/badge.svg)](https://github.com/bottlemaster-22/psst-karaoke/actions)

![Home](./docs/home.jpg)

## Lyrics

Press **Lyrics** in the player bar, or Ctrl+L (⌘L on macOS). There are two views, one click apart.

### Dynamic Lyrics

![Dynamic Lyrics](./docs/dynamic.jpg)

- The words are solid letters in a 3D scene: a city street, a stage, a tunnel, the sky, a wall of posters and more, picked to fit the song and lit in the colours of its cover.
- The camera follows what is being sung, and cuts and hits land on beats heard in the song itself.
  Parts without singing are cut like a music video.
- Every kind of music has its own places, lettering, colours and things in the scene, and about 3,500 artists are known by name, with their cities, labels and records.
  Indie pop and drum and bass look nothing alike.
- Songs have to be processed once, which happens on your computer.
  Use the button on a song, album, playlist or your Liked Songs, or turn on *Process songs as they play* in Settings → Dynamic Lyrics.
- Songs that Hatsune Miku or Kasane Teto sing have them on stage: they dance to the beat, sing the words and look at you.
  [Whose models and whose moves those are](#credits) is said below.
- *Intensity*, *Reduce motion* and *No flashes* are in the same place.

### Simple

![Simple lyrics](./docs/simple.jpg)

Each word fills in as it is sung, next to the cover. Click a line to jump to it, or scroll to look around.

Both views are drawn on the GPU, with word timing and animation in shaders, so that the app can stay open next to a game.

### Shortcuts

| Key             | Action                                                  |
| --------------- | ------------------------------------------------------- |
| Space           | Play / pause                                            |
| ← / →           | Seek back / forward                                     |
| Shift+← / →     | Previous / next song                                    |
| ↑ / ↓           | In lyrics: previous / next line                         |
| [ / ]           | In lyrics: show them earlier / later, kept for the song |
| F               | In lyrics: fullscreen                                   |
| Esc             | Leave the lyrics                                        |
| Ctrl+F, Ctrl+K  | Search                                                  |
| Ctrl+L          | Open / close the lyrics                                 |

To try the lyrics without Spotify, `cargo run --release -p psst-lyrics` plays two built-in demo songs.

## Dark mode

The moon next to the settings button turns the pages near-black, with the artwork's colours left in the buttons. The lyrics keep their own colours.

## Download

GitHub Actions automatically builds and releases new versions when changes are pushed to the `main` branch.
You can download the latest release for Windows, Linux, and macOS from the [GitHub Releases page](https://github.com/bottlemaster-22/psst-karaoke/releases/latest).

| Platform               | Download Link                                                                            |
| ---------------------- | ---------------------------------------------------------------------------------------- |
| Linux (x86_64)         | [Download](https://github.com/bottlemaster-22/psst-karaoke/releases/latest/download/psst-linux-x86_64)  |
| Linux (aarch64)        | [Download](https://github.com/bottlemaster-22/psst-karaoke/releases/latest/download/psst-linux-aarch64) |
| Debian Package (amd64) | [Download](https://github.com/bottlemaster-22/psst-karaoke/releases/latest/download/psst-amd64.deb)     |
| Debian Package (arm64) | [Download](https://github.com/bottlemaster-22/psst-karaoke/releases/latest/download/psst-arm64.deb)     |
| macOS                  | [Download](https://github.com/bottlemaster-22/psst-karaoke/releases/latest/download/Psst.dmg)           |
| Windows                | [Download](https://github.com/bottlemaster-22/psst-karaoke/releases/latest/download/Psst.exe)           |

Unofficial builds of the original Psst, without these lyrics, are available through the [AUR](https://aur.archlinux.org/packages/psst-git) and [Homebrew](https://formulae.brew.sh/cask/psst).

## Building

On all platforms, the **latest [Rust](https://rustup.rs/) stable** is required.
For platform-specific requirements, see the dropdowns below.

<details>
<summary>Linux</summary>

Before building on Linux, make sure the ALSA headers are installed.

### Debian/Ubuntu

```shell
sudo apt-get install pkg-config libasound2-dev
```

### RHEL/Fedora

```shell
sudo dnf install pkgconf-pkg-config alsa-lib-devel
```

</details>

---

#### Build from Source

```shell
cargo build
# Append `--release` for a release build.
```

#### Run from Source

```shell
cargo run --bin psst-gui
# Append `--release` for a release build.
```

#### Build Installation Bundle (i.e., macOS .app)

```shell
cargo install cargo-bundle
cargo bundle --release
```

## Roadmap

- [x] Vorbis track playback
- [x] Browsing saved albums and tracks
- [x] Save / unsave albums and tracks
- [x] Browsing followed playlists
- [x] Search for artists, albums, and tracks
- [x] Podcast support
- [x] Media keys control
- [x] Open Spotify links through the search bar
- [x] Audio volume control
- [x] Audio loudness normalization
- [x] Genre playlists and "For You" content
- [x] Dark theme
- [x] Credits support
- [ ] Resilience to network errors (automatically retry timed-out requests)
- [ ] Managing playlists
  - Follow/unfollow
  - Add/remove tracks
  - Reorder tracks
  - Rename playlist
  - Playlist folders
- [x] Playback queue
- [ ] React to audio output device events
  - Pause after disconnecting headphones
  - Transfer playback after connecting headphones
- [ ] Better caching
  - Cache as many WebAPI responses as possible
  - Visualize cache utilization
    - Total cache usage in the config dialog
    - Show time origin of cached data, allow to refresh
- [ ] Trivia on the artist page, Wikipedia links
- [ ] Downloading encrypted tracks
- [ ] Reporting played tracks to Spotify servers
- [ ] OS-specific application bundles
- UI
  - [ ] Rethink the current design, consider a two-pane layout
    - Left pane for browsing
    - Right pane for current playback
  - [ ] Detect light/dark OS theme
  - [ ] Robust error states, ideally with a retry button
  - [ ] Correct playback highlight
    - Highlight now-playing track only in the correct album/playlist
    - Keep highlighted track in viewport
  - [ ] Paging or virtualized lists for albums and tracks
  - [ ] Grid for albums and artists
  - [ ] Robust active/inactive menu visualization
  - [ ] Save playback state

## Development

Contributions are very welcome!  
Here's the basic project structure:

- `/psst-core` - Core library, takes care of Spotify TCP session, audio file retrieval, decoding, audio output, playback queue, etc.
- `/psst-gui` - The app: its window, pages, players and Spotify's Web API, built with [`winit`](https://github.com/rust-windowing/winit), [`wgpu`](https://github.com/gfx-rs/wgpu) and [`egui`](https://github.com/emilk/egui).
- `/psst-lyrics` - Both lyrics views, drawn with `wgpu`: `kinetic` directs and stages Dynamic Lyrics, `space` is its 3D renderer, `scene` and `gpu` are the Simple view.
- `/psst-cli` - Example CLI that plays a track. Credentials must be configured in the code.

## Privacy Policy

Psst connects to the official Spotify servers and does not call home.
Two optional features use others: Last.fm scrobbling, and *Time words from the vocals*, which downloads its speech model from Hugging Face the first time. The listening itself happens on your computer.
Caches of various things are stored locally and can be deleted anytime.
User credentials are not stored at all; instead, a re-usable authentication token from Spotify is used.

## Thanks

This project would not exist without the following:

- Big thank you to [`librespot`](https://github.com/librespot-org/librespot), the Open Source Spotify client library for Rust. Most of `psst-core` is directly inspired by the ideas and code of `librespot`, although with a few differences:
  - Spotify Connect (remote control) is not supported yet.
  - Psst is completely synchronous, without `tokio` or other `async` runtime, although it will probably change in the future.
  - Psst is using HTTPS-based CDN audio file retrieval, similar to the official Web client or [`librespot-java`](https://github.com/librespot-org/librespot-java), instead of the channel-based approach in `librespot`.
- [`egui`](https://github.com/emilk/egui), [`wgpu`](https://github.com/gfx-rs/wgpu), [`winit`](https://github.com/rust-windowing/winit), and [`cosmic-text`](https://github.com/pop-os/cosmic-text), which the app and its lyrics are built on, and the [Inter](https://rsms.me/inter/) typeface they use (SIL Open Font License).
- The typefaces Dynamic Lyrics sets words in, all from [Google Fonts](https://fonts.google.com), among them Anton, Bangers, Monoton, Pirata One, Rubik Glitch, Special Elite, Unbounded, VT323 and Noto Emoji, and for other scripts Dela Gothic One, Reggae One, Kaisei Tokumin, DotGothic16, Black Han Sans, Song Myung, Lalezar, Rakkas, Secular One, Kanit and Rozha One. Each one's licence (SIL Open Font License or Apache License 2.0) sits next to it in `psst-lyrics/assets/fonts/dynamic`.
- [BudouX](https://github.com/google/budoux), whose models (Apache License 2.0, in `psst-lyrics/assets/budoux`) tell where a line of Japanese, Chinese or Thai may be broken.
- [`ncspot`](https://github.com/hrkfdn/ncspot) cross-platform ncurses Spotify client written in Rust, using `librespot`.
- ...and of course other libraries and projects.

### Credits

The singers on stage in Dynamic Lyrics are the work of others. What was changed about each is in [`psst-lyrics/assets/singers`](./psst-lyrics/assets/singers/README.md).

- **Hatsune Miku**: the model ["Hatsune Miku - Idle Animation"](https://sketchfab.com/3d-models/hatsune-miku-idle-animation-b06131c534314462b43005a404c6e84b) by [fatymazali](https://sketchfab.com/fatymazali), under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), with changes.
- **Kasane Teto**: the model ["Kasane Teto"](https://sketchfab.com/3d-models/kasane-teto-c29fb90fb1dc49ca8bd750efe569be4b) by xunbile, under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), with changes.
- **Their dances**: moves of real dancers from [AIST++](https://google.github.io/aistplusplus_dataset/) by Google LLC, under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), fitted to the two models. (R. Li, S. Yang, D. A. Ross, A. Kanazawa: *AI Choreographer: Music Conditioned 3D Dance Generation with AIST++*, ICCV 2021; S. Tsuchida, S. Fukayama, M. Hamasaki, M. Goto: *AIST Dance Video Database*, ISMIR 2019.)
- **The characters**: this app features an adaptation of Hatsune Miku, © Crypton Future Media, Inc. 2007, licensed under a [CC BY-NC](https://creativecommons.org/licenses/by-nc/3.0/). Kasane Teto was drawn by 線 and voiced by 小山乃舞世, and is looked after by [TWINDRILL](https://kasaneteto.jp/guidelines/character.html). Whoever passes this app on keeps to [both](https://piapro.net/intl/en_for_creators.html) owners' terms: not for money, and nothing violent or sexual with them.

## License

Free for anyone to use, change and share, for any purpose. The one thing nobody may do is sell it.

What this project adds to psst is under the MIT License with the [Commons Clause](https://commonsclause.com). psst itself stays under the MIT License of Jan Pochyla and contributors. The full terms are in [LICENSE.md](./LICENSE.md).
