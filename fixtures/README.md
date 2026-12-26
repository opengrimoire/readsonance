# Fixtures

## Books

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

## Sounds

`sounds/` holds the same three seconds in every format that the app promises to open: a tone of 440 Hz on the left and one of 660 Hz on the right. They were made for this project with FFmpeg 6.1, with the same labels in each file:

```
ffmpeg -f lavfi -i "aevalsrc=exprs=0.3*sin(2*PI*440*t)|0.3*sin(2*PI*660*t):s=44100:d=3" -metadata title="A  tone" -metadata artist=Somebody -metadata album="Test sounds" -metadata genre=Ambient -metadata track=3 -fflags +bitexact -flags:a +bitexact -c:a libmp3lame -b:a 64k mp3.mp3
```

The files without compression use 8,000 Hz, so they stay small. `adts.aac` has no labels, and `video.mp4` has a black picture.

`variable.mp3` is noise and then a calm tone, with a variable bit rate and no header, so nothing in it says its length:

```
ffmpeg -f lavfi -i "anoisesrc=d=0.5:a=0.5:r=44100:seed=7" -f lavfi -i "sine=f=440:d=2.5:r=44100" -filter_complex "[0][1]concat=n=2:v=0:a=1,aformat=channel_layouts=stereo" -c:a libmp3lame -q:a 6 -write_xing 0 -id3v2_version 0 -fflags +bitexact variable.mp3
```
