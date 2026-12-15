# Emoji data

Embedded in `lumen-core` by `src/emoji/mod.rs` for the emoji grid (`emoji` + Tab).

- `emoji.txt`: one line per emoji, in Unicode's order: the emoji, its group (0-8, Unicode's
  groups), its Emoji version and, when it has skin tones, its five toned forms. From
  [`unicode-emoji-json`](https://github.com/muan/unicode-emoji-json) 0.9.0 (MIT, see
  `LICENSE-unicode-emoji-json`), which follows Unicode's `emoji-test.txt` (Emoji 17.0).
- `<lang>.deflate`: for each of the 24 interface languages, raw DEFLATE of one line per emoji
  of `emoji.txt` (its name, then its keywords, tab-separated; empty when CLDR has none) and
  then the names of the five skin tones. From CLDR 49 annotations
  ([`cldr-annotations-full`](https://www.npmjs.com/package/cldr-annotations-full) and
  `cldr-annotations-derived-full`), © Unicode, Inc., Unicode License v3 (see
  `LICENSE-UNICODE`).

To update: download the three npm packages, unpack each into a folder named
`<package>-<version>` under one directory, then run
`python3 generate.py <that directory> crates/lumen-core/data/emoji` (adjust the versions in the
script).
