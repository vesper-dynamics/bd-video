# Work on bd-video

Keep focused modules and shared bd-gui components. Read docs/architecture.md
and HANDOFF.md first. No implicit media writes, URL playback, host session
changes, or real media in tests. Raw libmpv FFI stays in src/backend/mpv.rs.
Run ./scripts/check; use only the isolated visual smoke for visual tests.
Review staged changes; use Agent and Requested-by commit trailers.
