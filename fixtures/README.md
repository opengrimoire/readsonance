# Fixtures

Small books that the tests of Rust and of the reader share. Each one is an unpacked EPUB.

| Book | What it is for | Source of the text |
| --- | --- | --- |
| `alice` | A normal book in English | Three chapters by Lewis Carroll (1865), in the public domain |
| `quiroga` | A normal book in Spanish | Three stories by Horacio Quiroga (1917), in the public domain |
| `rules` | Every rule about which characters count for a position | Written for this project |
| `hostile` | Tries to run scripts, load remote files and leave its frame | Written for this project |

`locators/` holds what Rust reads in each book: its sections, their lengths and the place of each paragraph. The reader must find the same. A test checks that these files are current. After a change on purpose, write them again:

```
READSONANCE_WRITE_FIXTURES=1 cargo test -p readsonance-book --test fixtures
```
