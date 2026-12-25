# Music data

These files describe tracks. They contain names, links and tags, and never audio.

Each file has one track per line, in JSON:

| Field | Meaning |
| --- | --- |
| `id` | The ID of the track in Readsonance: 12 lowercase letters or digits. It never changes. |
| `musicbrainz`, `isrc` | The IDs of the recording, when somebody found them. |
| `title`, `artist`, `work` | The names. The work is the game, the series or the film. |
| `links` | Where the track can be played. For YouTube, this is the ID of the video. |
| `claims` | The tags, for each origin. |

The origin says who describes the track:

- `person`: somebody who knows the track.
- `analysis`: the analysis of the sound of a file.
- `assistant`: the general knowledge of a language model that did not hear the track. These tags are provisional.

A person wins over an analysis, and an analysis wins over the assistant. The app decides this for each tag, so a person can correct only the mood and keep the rest.

The lists of tags are in [`vocabulary-v1.json`](../crates/readsonance-music/data/vocabulary-v1.json). `pnpm run test:rust` checks every line.

All tags have the origin `assistant` today. The links go to videos of official channels, and each one was checked once. A video can still be blocked in a country or disappear.

The license of this data is not decided.
