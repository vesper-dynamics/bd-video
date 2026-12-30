# Development checkpoint · 0.5.0-dev

## Calm unified header
Open and the movie title share the 42px window header with Fullscreen, More
and native window controls. The movie gains the space previously consumed by
an extra toolbar and status row. Secondary subtitle/audio/speed commands are
available in the anchored menu, while the timeline, playback, skips and
volume remain directly accessible. Actual private Wayland hamburger
open/dismiss, fullscreen overlay geometry/idle fade, volume click, Escape
and playing-frame checks pass. The new README capture is the silent Dusk
fixture, not personal media.

## Previous gallery screenshot (historical)

The README now shows an actual paused player capture of the park scene from
*Good Will Hunting* (1997), at the user’s request. The original movie was
opened through a private read-only bind mount with a neutral filename, null
audio output, and isolated Wayland compositor. Only the single interface
screenshot is included; the movie file, original path, soundtrack and other
frames are not distributed. The film image is not part of the MIT license.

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
captures; the original synthetic README screenshot came from that run. Neither physical audio
nor native DRM, hardware decode, high-resolution/HDR or full codec coverage
has been verified. No actual media or host session was touched.

## 2026-12-30 · Picture-first media chrome

Normal and fullscreen windows now use the same content-first view: a left
anchored compact menu/open-file capsule, a real drag handle and native window
controls, a contextual timeline and floating volume, transport and fullscreen
islands. Shared `bd-gui` controls and ContextChrome supply gentle timed motion,
reduced-motion snapping and labelled icon actions. Paused/empty/error/menu/drag
states hold controls open; playing idle fades them and removes hit targets.
The timeline previews while scrubbing and commits the seek on release.
Strict check and native null-output audio-track/decode smoke passed; private
Wayland verified menu dismissal without playing, fullscreen placement, volume,
pause, playback, idle hide, reveal and Escape. The capture is generated silent
Vesper Dusk media. Physical sound and hardware media decoding are unverified.
