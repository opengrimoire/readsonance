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

## Models and their runtime

The app downloads each model on first use and checks its size and hash, which are in `crates/readsonance-models/src/files.rs`. The conversions state no license of their own, only the one of the original model.

| File | License | Reason |
| --- | --- | --- |
| ONNX Runtime 1.32.0, official release | MIT | Runs the models. |
| `intfloat/multilingual-e5-small`, converted by `Xenova/multilingual-e5-small`, 118 MB and 17 MB for its tokenizer | MIT | Reads scenes in many languages. |
| Audio part of `laion/larger_clap_music_and_speech`, converted by `Xenova/larger_clap_music_and_speech`, 78 MB | Apache 2.0 | Hears what a track is like. |

## Development only

| Package | License | Reason |
| --- | --- | --- |
| `typescript`, `eslint`, `typescript-eslint`, `prettier` | Apache 2.0, MIT | Types, lint and format. TypeScript stays on version 6 until `typescript-eslint` supports version 7. |
| `jiti` | MIT | ESLint needs it to read a configuration in TypeScript. |
| `vite`, `vitest` | MIT | Tests of TypeScript. |
| `cargo-deny` | MIT or Apache 2.0 | Checks licenses, sources and advisories of Rust packages. |
| `uv`, `ruff`, `mypy`, `pytest` | MIT or Apache 2.0 | Run and check the Python lab. |
| `onnxruntime`, `transformers`, `numpy`, `scipy`, `soundfile` | MIT, Apache 2.0, BSD | Reference analysis and metrics in the lab. |

## Advisories that are ignored

None.
