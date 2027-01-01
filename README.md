<div align="center">
  <img src="assets/repo-mark.svg" width="96" alt="Baby Dragon Video mark">
  <h1>Baby Dragon Video</h1>
  <p>A native, local-first movie player for Vesper Linux.</p>
  <img src="assets/screenshots/main.png" alt="Baby Dragon Video displaying the paused synthetic Vesper Dusk clip" width="960">
</div>

<sub>Actual isolated Wayland capture of a silent synthetic Vesper Dusk demo video.</sub>

## Watch something

The picture is the window. Floating controls reveal on interaction and fade while playing; paused video keeps its controls. The hamburger and open-file icon stay together, and the timeline never changes picture geometry. A focused GPUI window on the shared Baby Dragon interface and theme.
libmpv handles media timing, demuxing, codecs, audio and subtitles; the app
owns the controls, window and rendering.

- Open a local movie (MP4, MKV, WebM, MOV, AVI and other common containers).
- Play/pause, seek on the timeline, skip ten seconds, adjust volume and mute.
- Double-click the picture for fullscreen; playback speed, actual audio tracks and subtitle options live in the hamburger menu.
- External SRT, ASS, SSA and WebVTT selection lives inside Subtitles.
- No accounts, network streaming, history, automatic scanning or media edits.

## Build and try

Use the pinned Baby Dragon sibling checkout (`bd-gui` and its dependencies),
Rust 1.100.1, the GPUI Linux development libraries, and the system **libmpv**
development library (on Arch, provided by `mpv`). See the
[Baby Dragon project](https://github.com/vesper-dynamics/baby-dragon).

```sh
cargo build --locked
./target/debug/bd-video /absolute/path/to/movie.mkv
# Or start with the file chooser:
./target/debug/bd-video
```

Space toggles playback; Left/Right seek, F toggles fullscreen, Esc exits it,
M mutes, and Ctrl+O opens a file. Movies open paused. Both normal and fullscreen views use aspect-preserving letterboxing. Move the mouse to reveal the controls; after a short idle delay while playing, they fade without resizing the movie. Click the picture to play or pause, double-click for fullscreen, or drag the timeline to seek. The wheel changes volume over the picture or volume island, and seeks over the timeline.

The desktop entry and scalable icon are in `assets/`. They may be staged
with the Baby Dragon suite; no installation or default-app change is automatic.
Codec support follows the installed libmpv/FFmpeg build.

## Development

`./scripts/check` runs formatting, strict Clippy, tests, docs and an isolated
synthetic MP4 + subtitle decoding/control smoke test. Optional
`./scripts/visual-smoke` uses bd-testkit with a silent synthetic clip and real pointer, wheel and keyboard input. The README image is a previous paused Vesper Dusk fixture capture.

This is a development checkpoint: the fixed bounded software-rendered
viewport is currently 1280×720; hardware video decode, full-resolution video,
HDR, physical display/audio testing and richer player controls are future work.
No physical desktop settings or media files are written by the player.

[Architecture](docs/architecture.md) · [Roadmap](ROADMAP.md) ·
[Handoff](HANDOFF.md) · [Contributing](CONTRIBUTING.md) · [License](LICENSE)
