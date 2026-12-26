# Architecture

This page explains how the parts of Readsonance work together, and the reasons behind them. The code explains the details: each crate starts with a description, and `cargo doc --open` shows them all.

## Overview

```
crates/
  readsonance-book       reads EPUB files into sections, paragraphs and locators, and writes them
  readsonance-scenes     splits a book into scenes, tags them and finds the characters
  readsonance-music      vocabulary, catalog, scan and analysis of music files
  readsonance-models     runs the text model and the audio model
  readsonance-analysis   does the slow analysis in the background
  readsonance-director   matches scenes with tracks and decides what plays, as pure logic
  readsonance-playback   plays files, and joins the director with the players
  readsonance-browser    controls one YouTube tab, with its native host
  readsonance-library    database, books, positions, choices and their merge
  readsonance-sync       pairs devices, exchanges changes and plays on another device
apps/client/             the interface in Svelte, and the shell in Tauri (src-tauri)
extensions/chromium/     the extension that controls the YouTube tab
catalog/                 the music data that comes with the app
tools/lab/               measures the analysis and the matching, and never ships
```

No crate depends on Tauri. The shell passes commands and events between the interface and the crates. The interface shows their state and sends commands, and it keeps no second copy of a decision.

This is the way from a page to a sound:

1. The reader tells which part of the text is on the screen, as two locators.
2. The background analysis gives a **cue sheet**: the scenes of the book, with their tags.
3. The director estimates where the person reads, compares the tags of the scene with the tags of each track, and gives an order.
4. A player obeys: the engine for files, or the YouTube tab. It tells the director what really happens.

## Positions

A locator is the index of a section, a character offset in its normalized text, and a short hash of the text around it. The hash finds the place again when the layout or the converter changes. Rust and TypeScript count characters in the same way, and both are tested with the same books in `fixtures/`. A page number is never a position, because it depends on the screen.

## Books

A book is hostile input. The archive has limits of size, count and compression, and a path never leaves it. The interface shows a book in a frame without scripts, and a content policy blocks its network requests.

Inside the app, every book is an EPUB. MOBI, AZW3, FB2 and PDF files are converted once, when they are added:

- Rust recognizes the format from the content of the file, and keeps the original.
- The conversion runs in a hidden frame without an origin, so it has no commands, no storage and no network. PDF files are read by PDF.js in a worker inside that frame, which the app can stop at any moment.
- The frame sends pages and pictures. Rust checks each one and writes the EPUB.

The PDF rules use only the numbers in the file: places, sizes and fonts of the text. They find columns, titles, notes, captions and repeated headers. Tables and formulas become pictures. A page that the rules cannot read stays a picture of the whole page.

A book is known by the hash of the file that the person added, so two devices that add the same file have the same book.

## Scenes

1. The text is cut into passages of about 80 words.
2. The text model turns each passage into a vector.
3. Small linear classifiers turn each vector into tags.
4. An exact search finds the cheapest split into scenes. A break that the book shows makes a new scene cheaper.

The result has locators and tags, and no text. The analysis starts at the page of the person, and its results are stored, so it continues after a restart.

Characters come from repeated names, titles and dialogue. The app shows only the ones that the person has already met.

## Music

Each file is decoded once. The signal gives its loudness, its dynamics and its energy curve. The audio model hears three windows of 10 seconds, and small classifiers turn the result into tags. A detector finds songs and speech, which stay out by default.

Until a file is analyzed, only its title, its album and its genre describe it, and it plays only when they say that it is a soundtrack.

A track has its own ID and can have many sources. Corrections and choices belong to the track, never to a path. A file that moves keeps its analysis, because the hash of its audio data recognizes it. The page about [music data](music-data.md) explains the tags.

## The director

`readsonance-director` is a state machine without a clock, network or sound. Time, positions and player events come in, and commands go out, so a test can read a book for hours in a moment. All its numbers are in `config.rs`. The main rules:

- Music changes at the border of a scene, and only when the track no longer fits. A track plays for at least 90 seconds before that.
- A page counts after 4 seconds, and a jump after 30, because a person who looks something up comes back.
- A track rests for 45 minutes after it was heard.
- When nothing fits, the music fades out and waits.
- A theme only raises the score of its tracks. It never forces them.
- A choice of the person always wins.
- Each choice keeps its reasons, and the interface shows them in one sentence.

## Players

**Files.** One thread decodes each file ahead, another one mixes, and the sound device takes ready blocks. Each track gets the same average loudness (EBU R 128), with a limiter. Tracks fade over each other.

**YouTube.** The app has no YouTube player, because a visible video ruins the reading.

```
app <-> native host <-> extension <-> one YouTube tab
```

- The person starts each session with a button. The app opens a tab with a mark that works once, and the extension controls only that tab.
- The browser starts the native host, a small program that only passes messages. It reaches the app through a Unix socket or a Windows pipe, with a random key that only the same user can read.
- A message carries the ID of a video, never an address, so a bad message cannot open another site.
- The extension can open a video, play, pause, move to a time and change the volume. It never touches an ad or changes the page. When the page looks different, it stops and says so.
- A tab that the person takes, pauses or closes is theirs. The app does not fight for it.

The tests use a false page, and block every other address.

**Android.** The same engine plays the files. A foreground service keeps it alive and shows its controls. The person chooses folders with the system picker, so the app needs no permission for storage.

## Storage and sync

SQLite holds everything except the books, their originals and their covers, which are files. Each thing that a person changes is one field of one record, with a hybrid logical clock. The latest change of a field wins, and a deletion is a field too. The reading position is stored for each device, and the person chooses where to continue.

Devices talk directly on the local network, with TLS. Pairing uses a short code, or a QR code, that proves to each device that the other one knows it. After that, each device accepts only the certificate that it saw. They exchange changes and cue sheets. A book travels only when the person asks, and music never does.

When the music plays on another device, the director runs there. The device that reads sends the cue sheet, its position and the buttons. If the connection is lost for 30 seconds, the other device lets its track end.

## Models

| Model | Use | Size |
| --- | --- | --- |
| `multilingual-e5-small` | Scenes | 135 MB with its tokenizer |
| The audio part of CLAP | Music | 78 MB |

The app downloads each one after the person agrees, and checks its hash. ONNX Runtime comes in the package. Only one model is in memory at a time, and none a minute after the work ends.

## How the matching is measured

`tools/lab` measures the matching on labeled scenes of public domain books and on tracks with an open license. The books, the tracks and the limits were fixed before the test. A test set opens once, and `tools/lab/data/gate-results.jsonl` keeps the result.

The first test used 59 scenes of 2 books and 39 tracks. Compared with a random choice, a chosen track fitted the scene 2.45 times as often (interval 1.90 to 3.04), and clashed with it 0.49 times as often (0.35 to 0.64, with a limit of 0.50). It passed, but it is weak evidence:

- Scenes were not shown to be better than one mood per chapter (+0.03, interval −0.06 to 0.14).
- One of the two books, in Spanish, had no gain over chapters.
- The clashes passed the limit by one track.
- A model wrote the labels, and most tracks are by one artist, who also made most of the tracks that taught the classifiers.

It measures open tracks with automatic tags, not the catalog, and it cannot say whether the music feels right.

The conversion of PDF files is measured with files that have a known text: `tools/lab/python/pdf_set.py` makes them, `jats_answer.py` reads the text of a published article, and `apps/client/scripts/measure-pdf.ts` compares.

## Code from other projects

Some parts were adapted from [Ganbaru](https://github.com/opengrimoire/ganbaru), which has the same owner and license: the check of certificates between devices, the rules for local addresses, the discovery on the network, the setup of the browser extension, the reading of the YouTube page, and on Android the folder picker, the backup rules and the limits of the web bridge.

The files of `foliate-js` in `apps/client/src/vendor` are unchanged. The [list of dependencies](dependencies.md) has the rest.
