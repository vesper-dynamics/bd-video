# Working on bd-video

Play local movies.

Follow the [shared rules](../baby-dragon/AGENTS.md). [HANDOFF.md](HANDOFF.md) says what is true now.

**Start in** [docs/architecture.md](docs/architecture.md).

**Rules here**

- Raw libmpv FFI stays in `src/backend/mpv.rs`.
- No implicit media writes, URL playback or real media in tests.
- Shared media controls come from bd-gui.
