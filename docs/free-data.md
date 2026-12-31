# Playing without the CD: the free data

The port can play without anything of the original game: `--free`, or
**Play without the CD** in the browser. Its pictures, sounds, speech, music, texts,
tables and islands then are the *free data*, made from Marcel Wysocki's
[holiday-free-data](https://github.com/maci0/holiday-free-data), which is
dedicated to the public domain (CC0 1.0). The rules are the port's own, as
always; the scenarios have the original's goals, but other names, islands
and events.

```sh
vacationdestination --free               # downloads it the first time
vacationdestination free-data-1.zip      # a zip built or downloaded by hand
```

Started from its icon with no game to be found, the port asks whether to
play with the CD or without it. Where nothing can show that question
(Linux without zenity), cancelling the file dialog opens the port's own
window, which takes `free` for an answer. The port remembers the answer in
`game-path.txt` in its data directory; delete that to be asked again, for
example to change to the CD.

The zip (27 MB) is on the project's page, beside the browser build:
<https://doridian.github.io/VacationDestination/free-data-1.zip>. Natively
it's kept in the port's data directory (`platform::storage::data_dir`).
The browser build fetches it from beside its own page, so a copy of the
page on another server needs the zip next to it.

It has both languages, texts and speech: `--lang=`, else `settings.ini`'s
`language=`, else the system's language, English if that's neither.

## What's different

- **No films.** The game goes on where one would play, as it does for any
  missing film. A zip with them can be built (below).
- **Network games:** the tables (prices, buildings, ...) aren't the
  original's, so everybody in a game needs the free data, or nobody
  ([networking.md](networking.md)). The language doesn't matter.
- **Saved games** go to the same folder as those of the original's data. Each
  is best loaded on the data it was started with.

## Building the zip

```sh
tools/free-data/build.py [--films lo|hi] [OUT.zip]    # needs git, Pillow, numpy
```

It fetches the pack at the commit named in the script. `build.yml` builds
the zip on every push and pull request, and publishes it with the page
from `main`. A new version (a new commit, or a change to the script) gets
a new number in its file name, `free-data-N.zip`, in the script,
`crates/vacationdestination/src/free.rs` and `build.yml`: the port downloads
the file of that name.

What the script changes:

- **The palette.** The original's pictures share one palette, and the game
  works on palette indices: masks are ANDed and pictures ORed or XORed onto
  each other, with black at 0 and white at 255. The pack's have a palette
  each, which Windows would match up for `HOLIDAY.EXE`. The script gives
  all of them one palette (the title pictures keep their own, as in the
  original), with the four other indices the port draws with itself
  (`PINNED`) at fitting colours.
- **Both languages in one zip:** German at the root, and what differs in
  English below `EN/`, over it (`platform::free`). The pack has
  `UPGRADE\` in English only; its German texts are made as the pack's own
  installer makes them.

## In the port

- `platform::free`: opens the zip and gives a view of it in one language,
  which is mounted as the game's folder.
- `free` (`crates/vacationdestination`): the download, the language, and
  `game::lang::replace_files`, which puts the pack's texts in the place of
  [lang/](../lang/README.md)'s, whose scenarios and news aren't the pack's. The
  strings of `strings.toml` (message boxes, the port's own texts) stay.
- `layout`: the port's own forms, as there's no `HOLIDAY.EXE` to read them
  from: the names of their images, three backgrounds and three positions.
  The game places the rest itself.

`tests/free_data.rs` plays the normal game and every scenario in both
languages:

```sh
VACATIONDESTINATION_FREE_DATA=$PWD/free-data-1.zip \
    cargo test -p vacationdestination free_data -- --ignored
```
