# vcomp

Video compressor CLI. Two modes:

- **`compress` / `decompress`** — bit-exact lossless (zstd). Decompressing returns the *identical* file, byte for byte. Works on any file. On typical MP4s this only saves ~0–5%, because video codecs already compress near the limit; it shines on raw/lightly-compressed video and archiving.
- **`shrink`** — re-encodes to H.265 via FFmpeg. Visually lossless, typically 40–60% smaller on camera/phone footage — but **one-way** (no un-shrink) and each pass loses a generation, so shrink only once, from the original.

Runs on macOS, Linux, Windows.

## Install

Needs [Rust](https://rustup.rs). `shrink` also needs [FFmpeg](https://ffmpeg.org) on PATH (`brew install ffmpeg` / `apt install ffmpeg` / `choco install ffmpeg`).

```bash
cargo install --path .
```

Or just `cargo build --release` and use `./target/release/vcomp`.

## Usage

Quote paths that contain spaces. Output path is optional — the result lands next to the input.

```bash
# lossless compress -> "my video.mp4.vcz"
vcomp compress:max "my video.mp4"

# restore the identical original -> "my video.mp4"
vcomp decompress "my video.mp4.vcz"

# visually-lossless shrink -> "my video.small.mp4"
vcomp shrink:max "my video.mp4"

# explicit output path (second argument)
vcomp compress:fast input.mp4 /backups/input.vcz
```

Levels: `fast`, `balanced` (default), `max`.

| Level | compress (zstd) | shrink (x265 crf/preset) |
|-------|-----------------|--------------------------|
| `fast` | 3 | 20 / fast |
| `balanced` | 12 | 21 / medium |
| `max` | 19 | 23 / slow (smallest, slowest) |

`vcomp compress` (no `:level`) uses `balanced`; `--level max` works too. `shrink` shows a one-line progress display: `43.7% | ETA 0m05s`.

## Which mode do I want?

- Must get the exact original bytes back → `compress`. Safe to round-trip forever.
- Want files ~half the size and can't tell the difference by eye → `shrink`, once per file, keep the original if it's irreplaceable.
- Shrink then compress the result → legal, but the compress step gains ~0.1%; rarely worth it outside cold-storage archiving.

## Test

```bash
cargo test --release
```

One integration test: compresses and decompresses a file (path with spaces, default outputs) and asserts the bytes are identical.
