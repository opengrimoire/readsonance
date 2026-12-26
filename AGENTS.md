# Readsonance

Readsonance is an e-reader that plays a soundtrack chosen for what you are reading. It understands the text, follows your position and picks music that fits the scene, from YouTube, local files and later Spotify. It is a free, open-source (AGPL 3.0), local-first app for desktop and mobile.

The prototype is in progress. It has no release.

## How to read this file

Every product and architecture statement, here and in `docs/`, has one of these labels:

- **Decided:** the maintainer chose it. Do not change it without asking.
- **Proposed:** the current recommendation. The maintainer can still reject it, so confirm it before you build something that is hard to undo.
- **Open:** no choice exists. Ask before you assume one.

Update the label when a decision changes. Keep this file short: it holds durable context, not detailed designs. `docs/architecture.md` explains how the parts work, `docs/music-data.md` explains the music data, and `docs/dependencies.md` says why each package is here.

## Purpose

Many people already read with anime, videogame or ambient music ("medieval", "tavern"), but they pick it by hand and it stops fitting when the scene changes. The goal is that each moment feels curated, as in a film or a series.

The music matching is the product. The reader around it must be good, but it is not where the project competes.

## Product

**Decided:**

- It works on desktop and mobile, with sync between them.
- It is free, local and open source. The project has no money, so it must be fast and use little memory and disk space.
- The match considers the type of music, its instruments and its peaks, together with the reading position and pace.
- Characters can have their own theme, which adds personality and helps to recognize who is present. It must never feel repetitive.
- Understanding text and understanding music are both automatic. Users, including composers, can contribute to the music data.
- Everything works with local music files too, not only with YouTube. YouTube is the first online source, because it has many official soundtracks. Spotify is a later source, because its API is restrictive.
- It opens as many bought e-books as possible. It respects the limits of DRM.
- It converts PDF files intelligently to a reflowable e-reader format.
- Physical e-readers stay in mind in every design, even before there is one to test with.
- Manga and manhwa, with music that follows the scroll, come much later, because the experience is hard to do well.
- The app never removes DRM. It opens files without DRM, such as the EPUB files that some stores sell.
- Book text never leaves the device. An analysis can be shared only as positions and tags, without any text.
- A wrong song is worse than no song. The app keeps the current track, or stays silent, when no track fits.
- The user can always see why a track plays, change it and lock it.

**Proposed:**

- Most e-readers have no speakers, so the phone or computer plays the music while the e-reader sends its position.

## Architecture

**Decided:**

- The app has no YouTube player, because a visible video ruins the reading. YouTube plays in a normal browser tab on the computer, and a small browser extension of this project controls it.
- A reader on any device can control the music of a paired computer. A phone alone plays its local files.
- Tauri v2 with Svelte 5. An EPUB is web content, so the app needs a web view on every platform anyway.
- The reader uses `foliate-js` (MIT) at a pinned commit, because its API is not stable. A strict content policy blocks scripts from books.
- Domain logic lives in Rust crates that do not depend on Tauri: books, scene analysis, music data, matching and the playback director. The interface shows their state and sends commands.
- Scenes and tracks are described with one small, versioned vocabulary: mood, energy, tension, setting, function and instruments. Matching compares those tags, so the data stays small, editable and independent of any model.
- Music data is a set of small static files with tags and links, never audio.
- The playback director runs on the device that makes the sound, and there is only one for a reading session. The device that reads sends its position, the scene tags and the buttons that the person presses.
- Every book format, PDF included, becomes an EPUB when it is imported. The reader, the positions and the analysis know only EPUB.
- Sync is small and goes directly between the paired devices of one person on the local network, without a server. It carries positions, choices, themes and analysis. Books travel only by choice, and music never does.
- A track has its own ID and can have many sources. MusicBrainz IDs and file paths are never required to identify it.

**Proposed:** the first delivery of music data beyond the app is over HTTPS, and contributions are pull requests. BitTorrent makes sense only if the project later shares freely licensed audio.

**Open:** the license of the music data.

## Rules for music sources

The YouTube rules come from its [terms of service](https://www.youtube.com/static?template=terms), checked on 2026-12-24. Check them again before you change playback. The terms forbid access by "automated means", and YouTube has not said whether an extension may choose the next video. This is a gray area, so keep these limits, and keep the app complete without YouTube.

- The app and the extension do not use the YouTube API or the embedded player. Both bring the stricter [developer policies](https://developers.google.com/youtube/terms/developer-policies), which require a visible player.
- The person starts each session. The extension controls only the tab of that session: open a video, play, pause, move to a time and change the volume. It reads only the state of the player, and the address and title of a video that the person adds.
- Never skip, block, hide or mute an ad, and never change the page.
- Never download, cache, proxy, separate or analyze YouTube audio, and never scrape YouTube.
- Never open YouTube with an automated browser, in tests, CI or development. Use a fake page.
- Music tags come from people, open metadata or audio that the analyst may use. A model may suggest tags from general knowledge, but they stay marked as provisional until a person or an analysis replaces them.
- Analyze audio only from files that the user owns or that have an open license.
- Check the license of each model and dataset. Several good music models, such as MuQ-MuLan and MERT, forbid commercial use and are not allowed here.
- The mood data of AcousticBrainz is not reliable. Its own team closed the project for that reason.

## Engineering rules

- Coding agents write the code, so aim high. Do not choose a weaker solution only because the better one is a lot of work. The real limits are quality, memory, maintenance and the maintainer's time.
- Own what makes the product different, such as matching, playback decisions and themes. Reuse mature libraries for the rest, such as page layout, decoding and encryption.
- The personal books and music of the maintainer are private. Their files, titles and analysis never go into commits, pull requests, CI or requests to other services.
- Web code is plain Svelte 5 with runes, TypeScript and `pnpm`. Do not use SvelteKit. Rust uses edition 2024.
- Do not build implicit state machines. A process with states has one state type and one owner of its transitions. This matters most for playback.
- Treat books, metadata, music data and web content as hostile. Validate them at the boundary, with limits on size and count.
- The core works offline and without an account. There is no telemetry, and no core behavior depends on a server of the project.
- Interface texts live in typed catalogs, in English and Spanish. Colors come from semantic tokens.
- Store every position in a book as a stable locator that another device or a new layout can resolve. Never store a page number as a position.
- Tests sit next to the code and describe behavior. Measure matching on labeled scenes against a random choice, and never tune on the final test set.
- Do not commit books, audio, models or datasets, except small fixtures with a clear license.
- Before you add a dependency, check its license, maintenance and advisories. Ask before you add one that ships in the app.
- Comments describe the current code, not its history. There are no compatibility layers until there are users.

## Working rules

- The maintainer's first language is not English. Ask when a request is unclear or has more than one relevant meaning.
- Challenge a technical choice when you see a better option, and explain why. Check current sources, because libraries and terms change.
- Work in short-lived topic branches from `dev`, with neutral names such as `feat/prototype`. Open pull requests into `dev`. Do not push directly to `dev` or `main`, and merge only when the maintainer asks.
- Sign commits. If signing fails, stop and report it.
- Write documentation in simplified technical English: short sentences, active voice and one idea per sentence.
- Use sentence case. Do not hard-wrap paragraphs. Do not use em dashes or double dashes in prose.
- `goal/` holds local planning notes and is ignored by Git. Never commit it or link to it from tracked files.
- Keep the commands below current.

## Commands

| Command | What it does |
| --- | --- |
| `pnpm install` | Installs the development packages. Install scripts stay off. |
| `pnpm run setup:hooks` | Turns on the check of commit messages. Run it once per checkout. |
| `pnpm run format` | Formats Rust, TypeScript and Python. |
| `pnpm run validate` | Runs every check: format, lint, types, commit messages, licenses, audits and tests. Run it before each push. |
| `pnpm run test:rust`, `test:web`, `test:reader`, `test:extension`, `test:py` | Runs one group of tests. `test:reader` opens the sample books in Chromium. `test:extension` tries the extension in Chromium against a false page. |
| `pnpm run shots`, `shots:app [BOOK]` | Saves pictures in `apps/client/dist-shots`: each screen with sample books, or the real app on a virtual display. `shots:app` needs a debug build, `xvfb` and `ffmpeg`. |
| `pnpm run build:web` | Builds the interface. The Rust code of the app needs it before it compiles. |
| `pnpm run build:extension` | Builds the browser extension in `extensions/chromium/dist`. |
| `pnpm run build:browser` | Builds the native host and the extension for the app, which needs them to use YouTube. |
| `pnpm run fetch:runtime` | Gets the official ONNX Runtime, which runs the models, and checks its hash. Run it once per checkout. With `android` it gets the one for the Android package. |
| `pnpm run build:app` | Builds the packages of the app for this system. It gets the runtime and builds the parts for the browser. |
| `pnpm run build:android` | Builds the Android package for tests, which has its own name and a public key. It needs Java 21, the Android SDK and its NDK, as in `.github/workflows/android.yml`. |
| `pnpm --filter @readsonance/client tauri dev` | Runs the app. |

`validate` needs `cargo-deny` (`cargo install --locked cargo-deny`), `uv`, the [system libraries of Tauri](https://v2.tauri.app/start/prerequisites/) and Chromium (`pnpm --filter @readsonance/client exec playwright install chromium`). CI runs `validate` on Linux and the Rust tests on Windows. It also builds the Android package and opens it in an emulator. It works only for pull requests into `dev`.
