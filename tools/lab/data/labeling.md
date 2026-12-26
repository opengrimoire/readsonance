# How to label a scene

Each scene is a passage of about 300 words. Label what the passage itself feels like to a person who reads it now, as if you chose the background music for it. Do not use what you know about the rest of the book.

Write one JSON object per scene, on one line, in the order of the file:

`{"id":"treasure-island-01","mood":-0.25,"energy":0.25,"tension":0.5,"functions":["mystery","danger"],"settings":["tavern"],"colors":["classical"]}`

| Field | Values |
| --- | --- |
| `mood` | From -1 (dark, sad and hopeless) to 1 (bright, happy and hopeful), in steps of 0.25. 0 is neutral or mixed. |
| `energy` | From 0 (still, slow and quiet) to 1 (fast, loud and full of action), in steps of 0.25. |
| `tension` | From 0 (relaxed and safe) to 1 (something bad can happen at any moment), in steps of 0.25. |
| `functions` | From 1 to 3 values of the vocabulary, the main one first. Add a second or third one only if music for it would also fit this passage. |
| `settings` | From 0 to 3 values. Only places, weather or times that the passage shows. An empty list is a good answer. |
| `colors` | From 0 to 2 values. Only when the passage gives a clear sign of the period or the culture. |

The allowed values and their descriptions are in `crates/readsonance-music/data/vocabulary-v1.json`. Use no other value. Read every passage completely. Judge each one alone, and do not copy the answer of the one before it.

A preface, a letter to the reader or an essay also gets labels: usually `daily_life`, or the function of what it tells.
