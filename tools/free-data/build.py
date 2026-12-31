#!/usr/bin/env python3
"""Builds the free data (docs/free-data.md): one zip that the port plays
without the game's CD, from Marcel Wysocki's holiday-free-data
(https://github.com/maci0/holiday-free-data, CC0) at a pinned commit.

Usage: tools/free-data/build.py [--source DIR] [--films lo|hi] [OUT.zip]

--source  a checkout of holiday-free-data; else the files are fetched with git
--films   the films too (lo: 120 MB more, hi: 220 MB)

What it changes:
- Every bitmap gets one shared palette. The game draws with palette
  indices (masks are ANDed and pictures ORed or XORed onto each other), so
  all its pictures must agree on them, with black at 0 and white at 255.
  The pack's bitmaps have a palette each, which Windows would match up.
- Both languages go into the one zip: German at the root, and under EN/
  the files that are different in English. UPGRADE/, which the pack has in
  English only, gets German texts as the pack's own installer
  (scripts/hd.py) makes them.

Needs Pillow and numpy; and git without --source.
"""

import argparse
import io
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

import numpy as np
from PIL import Image

# Its name; the number goes up with each new version (also in
# crates/vacationdestination/src/free.rs and .github/workflows/build.yml).
FILE = "free-data-1.zip"

REPO = "https://github.com/maci0/holiday-free-data"
COMMIT = "d90ef3383d7e6d2f3887579726cadddb1ab28115"

# The colours the port draws with by their index (crates/game):
# uebersichtsmap's BIG_FRAME_COLOUR (the original's pink), and hauptschirm's
# PANEL, here in the pack's walnut: its dark edge, light edge and fill.
PINNED = {
    0: (0, 0, 0),
    16: (247, 118, 253),
    185: (142, 92, 68),
    187: (104, 60, 42),
    188: (58, 32, 24),
    255: (255, 255, 255),
}

# The map's pictures: the ground, the buildings and the palms.
MAP = ("GRAFIK/GFXGROU", "GRAFIK/GFXHAUS", "GRAFIK/GFXPALM")

# The later build's six scenarios in German: the pack's scripts/hd.py.
UPGRADE_DE = [
    "Landzunge", "Bilde bis Ende 2015 eine einzige Landfläche mit mind. 42 Feldern.",
    "Dünencamp", "Beherberge zur Januarbilanz 2011 mindestens 5.000 Zeltgäste.",
    "Molencafé", "Bleibe bis 2021 zahlungsfähig.",
    "Weltruhm", "Laste vor 2026 neun ersteigerte Wahrzeichen zu je mind. 80 % aus.",
    "Gezeiten", "Bleibe bis 2001 zahlungsfähig.",
    "Fernes Ufer", "Gewinne vor 2026 auf jeder Insel über 50 % der Übernachtungsgäste.",
]

README = f"""VacationDestination's free data

Pictures, sounds, speech, texts, tables and islands to play
VacationDestination (https://github.com/Doridian/VacationDestination)
without the CD of the original game. It's made from holiday-free-data by
Marcel Wysocki, which is dedicated to the public domain (CC0 1.0, LICENSE):

{REPO}
commit {COMMIT}

The pictures were converted to one shared palette (tools/free-data).
"""


def fetch(to: Path, films: str | None) -> None:
    """The needed files of REPO at COMMIT, without its gigabytes of history."""

    def git(*args: str) -> None:
        subprocess.run(["git", "-C", str(to), *args], check=True)

    git("init", "-q")
    git("remote", "add", "origin", REPO)
    wanted = ["/pack/", "/english-overlay/", "/LICENSE"]
    for bank in ("lo", "hi"):
        if films != bank:
            wanted += [f"!/pack/FILM{bank.upper()}/", f"!/english-overlay/FILM{bank.upper()}/"]
    git("sparse-checkout", "set", "--no-cone", *wanted)
    git("fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", COMMIT)
    git("checkout", "-q", "FETCH_HEAD")


def tree(root: Path) -> dict[str, bytes]:
    """Every file below `root`, by its path in upper case."""
    return {
        p.relative_to(root).as_posix().upper(): p.read_bytes()
        for p in sorted(root.rglob("*"))
        if p.is_file()
    }


def text(rows: list[str]) -> bytes:
    return ("\r\n".join(rows) + "\r\n").encode("cp1252")


def german_upgrade(files: dict[str, bytes]) -> dict[str, bytes]:
    """UPGRADE/'s texts in German, from TEXTE/ and UPGRADE_DE."""

    def rows(name: str) -> list[str]:
        return files[f"TEXTE/{name}"].decode("cp1252").splitlines()

    names = UPGRADE_DE[::2]
    scenarios = rows("SZENARIO.TXT") + UPGRADE_DE
    other = rows("SONSTIGE.TXT")
    hints = other.index("Hinweise")
    other[hints:hints] = ["Text 25", "Löschen"]
    end = rows("SCHLUSS.TXT")
    end[21:21] = [f"{name}: Saison geschlossen." for name in names]
    end[13:13] = [f"{name}: Ziel erfüllt." for name in names]
    return {
        "UPGRADE/SZENARIO.TXT": text(scenarios),
        "UPGRADE/SONSTIGE.TXT": text(other),
        "UPGRADE/SCHLUSS.TXT": text(end),
        "UPGRADE/HIGHSCO2.TXT": text(names),
    }


def merge(source: Path, films: str | None) -> dict[str, bytes]:
    """The zip's files: German at the root, what differs in English in EN/."""
    german = tree(source / "pack")
    english = {}
    for path, data in tree(source / "english-overlay").items():
        # The speech folders under their German names, which the port looks
        # for first.
        english[path.replace("SPRACHE", "SPRADEU", 1)] = data
    upgrade = german_upgrade(german)
    for path, data in english.items():
        if path.startswith("UPGRADE/"):
            german[path] = upgrade.get(path, data)
    german["UPGRADE/CREDITS.BMP"] = german["GRAFIK/CREDITS.BMP"]
    for path, data in upgrade.items():
        got, want = (len(d.splitlines()) for d in (data, english[path]))
        if got != want:
            sys.exit(f"{path}: {got} lines in German, {want} in English")
    out = dict(german)
    out.update({f"EN/{p}": d for p, d in english.items() if german.get(p) != d})
    skipped = tuple(f"FILM{b}/" for b in ("LO", "HI") if films is None or films.upper() != b)
    return {
        p: d
        for p, d in out.items()
        if not p.removeprefix("EN/").startswith(skipped) and "/" in p
    }


def is_title(path: str) -> bool:
    """The title pictures have a palette of their own in the original too."""
    return path.rsplit("/", 1)[-1].startswith("TIT")


def quantized(sample: np.ndarray, colours: int) -> np.ndarray:
    width = 1000
    sample = np.resize(sample, (-(-len(sample) // width) * width, 3)).astype(np.uint8)
    image = Image.fromarray(sample.reshape(-1, width, 3))
    image = image.quantize(colours, method=Image.Quantize.MEDIANCUT, kmeans=3)
    return np.array(image.getpalette()[: colours * 3]).reshape(-1, 3)


def palette(images: dict[str, np.ndarray], pinned: dict[int, tuple[int, int, int]]) -> np.ndarray:
    """256 colours for `images`, each of which counts about the same, but
    the map's, which are on the screen all the time, much more."""
    # (black and white have their places already)
    rng = np.random.default_rng(1)
    samples = []
    for path, image in images.items():
        pixels = image.reshape(-1, 3)
        pixels = pixels[(pixels.sum(1) > 0) & (pixels.sum(1) < 765)]
        if not len(pixels):
            continue
        most = 100_000 if path.startswith(MAP) else 6000
        samples.append(pixels[rng.integers(0, len(pixels), min(len(pixels) * 2, most))])
    sample = np.concatenate(samples)
    free = [i for i in range(256) if i not in pinned]
    colours = quantized(sample, len(free))
    out = np.zeros((256, 3), np.int32)
    out[free[: len(colours)]] = colours
    for i, colour in pinned.items():
        out[i] = colour
    return out


def bmp(image: np.ndarray, colours: np.ndarray) -> bytes:
    """`image` as an 8-bit BMP, each pixel the nearest of `colours`; only
    black gets index 0, and only white 255."""
    wide = image.reshape(-1, 3).astype(np.int32)
    keys, where = np.unique((wide[:, 0] << 16) | (wide[:, 1] << 8) | wide[:, 2], return_inverse=True)
    rgb = np.stack([keys >> 16, (keys >> 8) & 255, keys & 255], 1)
    distance = ((rgb[:, None] - colours[None]) ** 2).sum(2)
    distance[:, [0, 255]] = 1 << 30
    index = distance.argmin(1)
    index[keys == 0] = 0
    index[keys == 0xFFFFFF] = 255
    out = Image.fromarray(index[where].astype(np.uint8).reshape(image.shape[:2]), "P")
    out.putpalette(colours.astype(np.uint8).tobytes())
    data = io.BytesIO()
    out.save(data, "BMP")
    return data.getvalue()


def recolour(files: dict[str, bytes]) -> None:
    images = {
        p: np.asarray(Image.open(io.BytesIO(d)).convert("RGB"))
        for p, d in files.items()
        if p.endswith(".BMP")
    }
    shared = palette({p: i for p, i in images.items() if not is_title(p)}, PINNED)
    for path, image in images.items():
        own = palette({path: image}, {i: PINNED[i] for i in (0, 255)}) if is_title(path) else shared
        files[path] = bmp(image, own)


def main() -> None:
    root = Path(__file__).resolve().parents[2]
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--source", type=Path, help="a checkout of holiday-free-data")
    parser.add_argument("--films", choices=["lo", "hi"])
    parser.add_argument("out", nargs="?", type=Path, default=root / FILE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temp:
        source = args.source
        if source is None:
            source = Path(temp)
            fetch(source, args.films)
        files = merge(source, args.films)
        licence = (source / "LICENSE").read_bytes()
    recolour(files)
    files["FREEDATA.TXT"] = README.encode()
    files["LICENSE"] = licence
    with zipfile.ZipFile(args.out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as out:
        for path in sorted(files):
            # (no times: the same files give the same zip)
            info = zipfile.ZipInfo(path)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            out.writestr(info, files[path])
    print(f"{args.out}: {len(files)} files, {args.out.stat().st_size / 1e6:.1f} MB")


if __name__ == "__main__":
    main()
