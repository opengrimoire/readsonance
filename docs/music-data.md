# Music data

Scenes and tracks have the same kind of tags, so the app can compare them. This page explains the tags, the catalog that comes with the app, and how to add or correct a track.

## The vocabulary

The lists are closed and have a version. The exact names, with a description of each one in English and Spanish, are in [`vocabulary-v1.json`](../crates/readsonance-music/data/vocabulary-v1.json).

| Dimension | Values |
| --- | --- |
| `mood` | From -1 (dark, sad) to 1 (bright, happy) |
| `energy` | From 0 (still) to 1 (full of action) |
| `tension` | From 0 (safe) to 1 (threatening) |
| `functions` | What happens: `combat`, `chase`, `danger`, `mystery`, `grief`, `romance`, `wonder`, `triumph`, `travel`, `rest`, `daily_life`, `comedy`, `ceremony` |
| `settings` | Where: `tavern`, `town`, `castle`, `forest`, `sea`, `mountain`, `desert`, `snow`, `ruins`, `sacred_place`, `night`, `rain`, `technology` |
| `colors` | The period or the culture: `medieval`, `classical`, `modern`, `futuristic`, `east_asian`, `nordic`, `celtic`, `middle_eastern`, `western_frontier` |

Each function, setting and color has a weight from 0 to 1. Leave out what you do not know. An empty dimension means "unknown", not "neutral".

A track also has:

- `instruments`: the ones that stand out, from the closed list of the vocabulary.
- `vocals`: `none`, `wordless` (a choir without words), `lyrics` or `speech`. Tracks with lyrics or speech distract from reading, so the app does not choose them unless the person allows it.

## The catalog

The files are in [`catalog/`](../catalog): `games.jsonl`, `anime.jsonl` and `ambient.jsonl`. Each line is one track, in JSON. They never contain audio. This is one track, with line breaks to make it readable:

```json
{
  "id": "vfnd4pia22ts",
  "musicbrainz": "4ffe6e4f-2e78-48e2-8124-b0f442021b63",
  "title": "Secunda",
  "artist": "Jeremy Soule",
  "work": "The Elder Scrolls V: Skyrim",
  "links": [{ "youtube": "iqkQRgGdAPo" }],
  "claims": {
    "assistant": {
      "tags": {
        "mood": 0.3,
        "energy": 0.1,
        "tension": 0.1,
        "functions": { "wonder": 1.0, "rest": 0.8 },
        "settings": { "night": 1.0, "snow": 0.4 },
        "colors": { "nordic": 1.0 }
      },
      "instruments": ["choir", "strings", "synthesizer"],
      "vocals": "wordless"
    }
  }
}
```

| Field | Required | Meaning |
| --- | --- | --- |
| `id` | Yes | 12 lowercase letters or digits, at random. It never changes. |
| `title`, `artist` | Yes | At most 300 characters each. |
| `work` | No | The game, the series or the film. |
| `musicbrainz`, `isrc` | No | The IDs of the recording. |
| `links` | Yes | From 1 to 16 places to play it. For YouTube, the 11 characters of the video ID, not the address. |
| `claims` | Yes | The tags, for each origin. |

### Who says it

The key inside `claims` is the origin of the tags:

- `person`: somebody who knows the track.
- `analysis`: the analysis of the sound, from a file that the analyst owns or that has an open license.
- `assistant`: the general knowledge of a language model that did not hear the track. These tags are provisional.

A person wins over an analysis, and an analysis wins over the assistant. This happens for each dimension on its own. So you can correct only the mood, and the rest stays.

## Add a track

1. Listen to it, and find it on an official channel.
2. Add a line at the end of the right file, on one line, with a new `id`. This makes one: `node -p "crypto.randomUUID().replaceAll('-', '').slice(0, 12)"`.
3. Write your tags under `person`.
4. Run `pnpm run test:rust`. It checks every line, and it finds a repeated ID or link.

## Correct a track

Add a `person` entry next to the one that is there, with only the dimensions that you want to change. Do not delete the `assistant` entry.

You can also correct a track inside the app. That correction is yours: it stays on your devices and wins over the catalog.

## Rules

- Never get the audio of a video, in any way, to tag it. Tag what you heard as a listener.
- Never copy tags from a database without checking its license.
- Do not use AcousticBrainz for moods. Its own team closed it because the data was not reliable.

The license of this data is not decided.
