# Architecture

- `media.rs`: accepts an explicitly selected, nonempty, regular local movie
  or subtitle with a supported extension; passes canonical paths.
- `playback.rs`: bounded commands, request generation, latest-frame mailbox,
  observed playback state and an owned worker that shuts down on drop.
- `backend/mpv.rs`: the sole unsafe FFI boundary; libmpv lifecycle, asynchronous
  commands, property/event handling and software rendering. Disables automatic
  config/scripts, network references, playlists and playback-state writes.
- Shared `bd_gui::motion::ContextChrome`: side-effect-free contextual overlay visibility,
  interruptible entry/exit and reduced motion; view restores focus before hiding.
- `view.rs`: shared native GUI, controls, timeline, status and GPU presentation
  of bounded decoded CPU frames. Old GPUI image resources are released.
- `main.rs`: explicit startup argument or selection, app lifecycle, isolated
  headless smoke.

A new open owns a fresh decoder. Frame and state generations prevent late
events from one movie from appearing in another. No application persistence,
media modification, automatic folder traversal or external network lookup.
libmpv and the platform audio stack are system dependencies, not bundled codecs.
