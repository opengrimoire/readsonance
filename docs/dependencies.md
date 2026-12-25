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

## Development only

| Package | License | Reason |
| --- | --- | --- |
| `typescript`, `eslint`, `typescript-eslint`, `prettier` | Apache 2.0, MIT | Types, lint and format. TypeScript stays on version 6 until `typescript-eslint` supports version 7. |
| `jiti` | MIT | ESLint needs it to read a configuration in TypeScript. |
| `vite`, `vitest` | MIT | Tests of TypeScript. |
| `cargo-deny` | MIT or Apache 2.0 | Checks licenses, sources and advisories of Rust packages. |
| `uv`, `ruff`, `mypy`, `pytest` | MIT or Apache 2.0 | Run and check the Python lab. |
| `onnxruntime`, `transformers`, `numpy`, `scikit-learn`, `soundfile` | MIT, Apache 2.0, BSD | Reference analysis and metrics in the lab. |

## Advisories that are ignored

None.
