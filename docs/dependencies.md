# Dependencies

Each dependency has a reason. Check the license, the maintenance and the advisories before you add one, and record it here. `pnpm run validate` checks the licenses and the advisories of all of them, the indirect ones included.

## In the app

| Package | License | Reason |
| --- | --- | --- |
| `serde`, `serde_json` | MIT or Apache 2.0 | Reads and writes typed data, with validation at the boundary. |
| `thiserror` | MIT or Apache 2.0 | Typed errors without repeated code. |
| `sha2` | MIT or Apache 2.0 | Checks files against a known hash. |
| `zip` | MIT | Reads EPUB archives. Only decompression with `zlib-rs` is on. |
| `quick-xml` | MIT | Reads XML without expanding the entities that a file defines. |
| `html5ever` | MIT or Apache 2.0 | Reads wrong markup in the same way as a browser. |
| `ort` | MIT or Apache 2.0 | Calls ONNX Runtime, which runs the models. Its own download of a library is off, and the app gives the path of the official one. |
| `tokenizers` | Apache 2.0 | Splits text in the way that the text model learned. Only the parts for that model are on. |
| `rustfft` | MIT or Apache 2.0 | Turns sound into the picture that the audio model reads. |
| `symphonia` | MPL 2.0 | Decodes local music files in Rust. Only the formats of the app are on. |
| `symphonia-adapter-libopus` | MIT or Apache 2.0 | Decodes Opus, which `symphonia` cannot do. It builds `libopus` (BSD), which is C code, so keep it updated. |
| `rodio` | MIT or Apache 2.0 | Opens the sound output of the system, through `cpal` (Apache 2.0). Its decoders are off. On Linux it needs ALSA (`libasound2`), which is part of every desktop. The Android app does not have it. |
| `ndk` | MIT or Apache 2.0 | Opens the sound output on Android, with AAudio. `cpal` also calls Java there, and that call made the music stop in the tests. Tauri brings it already. |
| `tauri`, `tauri-build`, `@tauri-apps/api` | MIT or Apache 2.0 | The window, the web view and the commands between them. |
| `tauri-plugin-dialog` | MIT or Apache 2.0 | The file dialog of the system. |
| `tauri-plugin-opener` | MIT or Apache 2.0 | Opens a link of a book in the browser, after the app checks it. |
| `sqlx` | MIT or Apache 2.0 | The local database. Only SQLite is on, which is built from its C source, so keep it updated. |
| `tokio` | MIT | Runs the database, the background work and the connection with the browser extension. |
| `url` | MIT or Apache 2.0 | Checks the address of a link before the app opens it. |
| `reqwest` | MIT or Apache 2.0 | Downloads the models over HTTPS, and only after the person agrees. It sends no user agent. |
| `libc` | MIT or Apache 2.0 | Two calls. One gives the memory of a model back to the system on Linux. The other lets the interface go before the analysis on Linux and Android. It was already in the app through other packages. |
| `rustls` | MIT or Apache 2.0 | The encryption of `reqwest`, with `ring`, which builds on every platform without more tools. `ring` has no post-quantum key exchange. That is enough for public files with a known hash, and between two devices of one person on a local network. |
| `base64` | MIT or Apache 2.0 | Carries the parts of a converted book from the interface. Tauri brings it already. |
| `webkit2gtk` | MIT | One setting of the web view on Linux: plain drawing on a computer without a graphics card, which saves more than 100 MB. Tauri brings it already. |
| `getrandom` | MIT or Apache 2.0 | Random numbers of the system, for the secrets between the app and the browser extension. It was already in the app through other packages. |
| `tokio-rustls` | MIT or Apache 2.0 | Joins `rustls` with the connections of `tokio`, for the devices of a person. `reqwest` brings it already. |
| `ring` | Apache 2.0 and ISC | The proof that both devices know the code of the pairing. `rustls` uses it already. |
| `rcgen` | MIT or Apache 2.0 | Makes the key and the certificate of a device. Only `ring` is on. |
| `mdns-sd` | MIT or Apache 2.0 | Finds the devices of a person on the local network, on every platform and without a service of the system. |
| `if-addrs` | MIT or BSD 3-Clause | The local addresses of a device, for the code of the pairing. `mdns-sd` brings it already. |
| `qrcode` | MIT or Apache 2.0 | The cells of the QR code of the pairing. The interface draws them. |
| `unicode-normalization` | MIT or Apache 2.0 | Search finds a word with or without its accents. |
| `svelte` | MIT | The interface. |
| `@lucide/svelte` | ISC | The icons. Only the ones in use are in the app. |
| `foliate-js`, some files at a pinned commit, with its copy of `fflate` | MIT | Reads the structure of an EPUB and lays out its pages. Reads MOBI, AZW3 and FB2 files to convert them. The files are in `apps/client/src/vendor`, and a test checks that they are unchanged. |
| `pdfjs-dist` | Apache 2.0 | Reads PDF files to convert them, in a worker without rights. The package also has data with other licenses, which go in the app next to it: CMaps of Adobe (BSD 3-Clause), the fonts of Foxit (BSD 3-Clause), the fonts of Liberation (GPL 2 with the exception for fonts, each in its own file with its content unchanged, as in Firefox), and the decoders OpenJPEG (BSD 2-Clause) and JBIG2 of PDFium (BSD 3-Clause). Its optional canvas for Node is off. The build changes one place of its worker (`apps/client/scripts/pdf-files.ts`), so that the converter can read a page without decoding its pictures. |
| `androidx.webkit`, `androidx.appcompat`, `androidx.activity`, `com.google.android.material`, `androidx.lifecycle` | Apache 2.0 | Android only. The web view and the window of Tauri need them. |

## Models and their runtime

The app downloads each model on first use and checks its size and hash, which are in `crates/readsonance-models/src/files.rs`. The conversions state no license of their own, only the one of the original model.

| File | License | Reason |
| --- | --- | --- |
| ONNX Runtime 1.32.0, official release | MIT | Runs the models. `pnpm run fetch:runtime` gets it, checks its hash and puts it in the package of the app. For Android the library comes from the official package on Maven Central, with `pnpm run fetch:runtime android`. |
| `intfloat/multilingual-e5-small`, converted by `Xenova/multilingual-e5-small`, 118 MB and 17 MB for its tokenizer | MIT | Reads scenes in many languages. |
| Audio part of `laion/larger_clap_music_and_speech`, converted by `Xenova/larger_clap_music_and_speech`, 78 MB | Apache 2.0 | Hears what a track is like. |

## Development only

| Package | License | Reason |
| --- | --- | --- |
| `typescript`, `eslint`, `typescript-eslint`, `prettier` | Apache 2.0, MIT | Types, lint and format. TypeScript stays on version 6 until `typescript-eslint` supports version 7. |
| `jiti` | MIT | ESLint needs it to read a configuration in TypeScript. |
| `vite`, `@sveltejs/vite-plugin-svelte`, `vitest` | MIT | Build of the interface and tests of TypeScript. |
| `svelte-check`, `eslint-plugin-svelte`, `prettier-plugin-svelte`, `globals` | MIT | Types, lint and format of Svelte. |
| `@playwright/test`, `axe-core` | Apache 2.0, MPL 2.0 | Tests of the reader in Chromium, screenshots and accessibility checks. |
| `@tauri-apps/cli` | MIT or Apache 2.0 | Builds the app. |
| `cargo-deny` | MIT or Apache 2.0 | Checks licenses, sources and advisories of Rust packages. |
| `uv`, `ruff`, `mypy`, `pytest` | MIT or Apache 2.0 | Run and check the Python lab. |
| `onnxruntime`, `transformers`, `numpy`, `scipy`, `soundfile` | MIT, Apache 2.0, BSD | Reference analysis and metrics in the lab. |
| `typst`, `weasyprint` | Apache 2.0, BSD | Make PDF files with a known answer, to measure how the app reads them. |

## Advisories that are ignored

| Advisory | Package | Why |
| --- | --- | --- |
| GHSA-rr9w-vmjp-9cg9 (2026-12-25) | `pillow`, only in the lab | A division in its `ImageMath` module can crash, and no version has a fix. `weasyprint` needs the package, but neither it nor the lab uses that module. The check ends the exception when a fix exists. |
