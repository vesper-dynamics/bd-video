# Development checkpoint · 0.5.0-dev

## Fullscreen correction

The actual fullscreen client fills the output with aspect-preserving letterboxing.
No title bar, toolbar, or transport occupies layout space. Mouse motion reveals
temporary overlay controls; 2.6 seconds idle plus a 250 ms fade removes both
layout and hit targets. The root regains focus before controls disappear.
Private nested Wayland screenshot comparisons verified identical movie pixels
before/after reveal and fade, full output geometry, a real volume-button click,
Escape after the overlay disappeared, windowed restoration, and actual playback.
The ordinary checks and deterministic visibility test passed. Host Plasma and
the running player were left alone.


Real libmpv MP4 decoding verified in an isolated headless process with an
encoded synthetic video, test tone sent to null audio, and external SRT.
Verified decoded image, audio/subtitle tracks, volume, mute, speed, paused seek,
advancing position, pause and replacement of the decoder. Strict formatting,
Clippy, tests, build, docs and desktop entry validation passed.

A separate private nested Wayland session rendered a silent ten-second
Vesper Dusk movie. Actual pointer click on Play changed video pixels between
captures; the README screenshot comes from that run. Neither physical audio
nor native DRM, hardware decode, high-resolution/HDR or full codec coverage
has been verified. No actual media or host session was touched.
