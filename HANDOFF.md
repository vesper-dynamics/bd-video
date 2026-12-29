# Development checkpoint · 0.5.0-dev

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
