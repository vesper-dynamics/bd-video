//! Video backend. Only the ABI boundary uses unsafe; callers deal in owned data.
mod mpv;
pub(crate) use mpv::{Engine, Event, HEIGHT, WIDTH};
