# Readsonance

An e-reader that plays a soundtrack chosen for what you are reading.

Many people read with music from anime, videogames or ambient playlists. It works until the scene changes: the tavern song is still there when the battle starts. Readsonance reads the book with you, follows your page, and picks music that fits the scene.

## What it does

- **It understands the book.** A small language model on your device splits the book into scenes and describes each one: its mood, its tension, what happens and where.
- **It understands your music.** Another small model listens to your files and describes them with the same words. Songs with lyrics stay out unless you want them.
- **It follows your reading.** Music changes at the start of a scene, and only when it no longer fits. Quick page turns and searches change nothing. When nothing fits, it stays silent.
- **It gives characters a theme.** The main characters of a book get a few tracks of their own, which return with them now and then.
- **You decide.** You can see why a track plays, skip it, keep it for a scene or a book, block it, or correct its tags.
- **It connects your devices.** Pair two devices on your network, and your books continue where you left them. You can read on the phone while the computer plays the music.

It opens EPUB, PDF, MOBI, AZW3 and FB2 files without DRM. Every format becomes an EPUB inside the app, so a PDF file has text of any size, and you can compare it with its original pages.

## Where the music comes from

- **Your files.** Choose a folder with MP3, FLAC, Ogg, Opus, M4A, WAV or WebM files. This works without a connection.
- **YouTube.** On a computer, the app can play videos in a normal tab of Chrome, Chromium, Brave or Edge, through a small extension that comes with it. The app shows how to add it. It never skips or hides ads, and it touches only the tab that you started. A small [catalog](docs/music-data.md) of soundtracks comes with the app, and you can add any video.

## Your privacy

There is no account, no server and no telemetry. The text of your books never leaves your devices, and your music files stay where they are. The app downloads the two models from Hugging Face once, after you agree. Your devices talk directly to each other, with encryption.

## Build it

You need Rust, Node 24, `pnpm` and the [system libraries of Tauri](https://v2.tauri.app/start/prerequisites/).

```
pnpm install
pnpm run build:app
```

The first build takes a while. The packages are in `target/release/bundle`: a `.deb` file on Linux and an installer on Windows. On Linux, the build also needs `cmake` and `libasound2-dev`.

For Android 10 or later, `pnpm run build:android` makes a package for tests. It needs Java 21 and the Android SDK with its NDK.

## Take part

- [Architecture](docs/architecture.md): how the parts work together, and why.
- [Music data](docs/music-data.md): how to add a track or correct one.
- [Dependencies](docs/dependencies.md): what the app uses, and under which license.

Before you send a change, run `pnpm run validate`.

## License

[AGPL 3.0](LICENSE).
