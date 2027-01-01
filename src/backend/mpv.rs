//! Small libmpv 2.x client/software-render boundary. All handles belong to
//! one worker thread, and event data is copied before the next wait call.
#![allow(unsafe_code)]

use crate::playback::AudioTrack;
use std::{
    ffi::{CStr, CString, c_char, c_double, c_int, c_void},
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr,
};

pub const WIDTH: usize = 1280;
pub const HEIGHT: usize = 720;
const API_TYPE: c_int = 1;
const SW_SIZE: c_int = 17;
const SW_FORMAT: c_int = 18;
const SW_STRIDE: c_int = 19;
const SW_POINTER: c_int = 20;
const FORMAT_NONE: c_int = 0;
const FORMAT_FLAG: c_int = 3;
const FORMAT_DOUBLE: c_int = 5;
const FORMAT_INT64: c_int = 4;
const UPDATE_FRAME: u64 = 1;

#[repr(C)]
struct Param {
    kind: c_int,
    data: *mut c_void,
}
impl Param {
    fn new<T>(kind: c_int, value: &mut T) -> Self {
        Self {
            kind,
            data: ptr::from_mut(value).cast(),
        }
    }
    fn string(kind: c_int, value: &CStr) -> Self {
        Self {
            kind,
            data: value.as_ptr().cast_mut().cast(),
        }
    }
    fn end() -> Self {
        Self {
            kind: 0,
            data: ptr::null_mut(),
        }
    }
}
#[repr(C)]
struct MpvEvent {
    id: c_int,
    error: c_int,
    serial: u64,
    data: *mut c_void,
}
#[repr(C)]
struct Property {
    name: *const c_char,
    format: c_int,
    data: *const c_void,
}
#[repr(C)]
struct EndFile {
    reason: c_int,
    error: c_int,
}
#[link(name = "mpv")]
unsafe extern "C" {
    fn mpv_create() -> *mut c_void;
    fn mpv_initialize(handle: *mut c_void) -> c_int;
    fn mpv_terminate_destroy(handle: *mut c_void);
    fn mpv_set_option_string(
        handle: *mut c_void,
        name: *const c_char,
        value: *const c_char,
    ) -> c_int;
    fn mpv_command_async(handle: *mut c_void, serial: u64, args: *const *const c_char) -> c_int;
    fn mpv_observe_property(
        handle: *mut c_void,
        serial: u64,
        name: *const c_char,
        format: c_int,
    ) -> c_int;
    fn mpv_get_property_string(handle: *mut c_void, name: *const c_char) -> *mut c_char;
    fn mpv_free(data: *mut c_void);
    fn mpv_wait_event(handle: *mut c_void, timeout: c_double) -> *const MpvEvent;
    fn mpv_error_string(error: c_int) -> *const c_char;
    fn mpv_render_context_create(
        ctx: *mut *mut c_void,
        handle: *mut c_void,
        params: *mut Param,
    ) -> c_int;
    fn mpv_render_context_update(ctx: *mut c_void) -> u64;
    fn mpv_render_context_render(ctx: *mut c_void, params: *mut Param) -> c_int;
    fn mpv_render_context_free(ctx: *mut c_void);
}

fn check(result: c_int, operation: &str) -> Result<(), String> {
    if result >= 0 {
        return Ok(());
    }
    // SAFETY: mpv_error_string returns a static NUL-terminated message.
    let message = unsafe { CStr::from_ptr(mpv_error_string(result)) }.to_string_lossy();
    Err(format!("{operation}: {message}"))
}

#[derive(Debug)]
pub(crate) enum Event {
    Loaded,
    AudioTracksChanged,
    Ended,
    Problem(String),
    Number(u64, Option<f64>),
    Flag(u64, Option<bool>),
    Integer(u64, Option<i64>),
    Other,
}

/// Both pointers are private, created/destroyed on the worker thread.
pub(crate) struct Engine {
    handle: *mut c_void,
    render: *mut c_void,
    pixels: Vec<u32>,
}
impl Engine {
    pub fn new(silent_fixture: bool) -> Result<Self, String> {
        // SAFETY: mpv_create either returns a fresh handle or NULL.
        let handle = unsafe { mpv_create() };
        if handle.is_null() {
            return Err("libmpv could not initialize".into());
        }
        let mut engine = Self {
            handle,
            render: ptr::null_mut(),
            pixels: vec![0; WIDTH * HEIGHT],
        };
        // No external config/scripts, watch-later writes, playlist expansion,
        // URL helpers or automatic external media discovery.
        for (name, value) in [
            (c"config", c"no"),
            (c"load-scripts", c"no"),
            (c"ytdl", c"no"),
            (c"access-references", c"no"),
            (c"load-unsafe-playlists", c"no"),
            (c"autoload-files", c"no"),
            (c"sub-auto", c"no"),
            (c"audio-file-auto", c"no"),
            (c"resume-playback", c"no"),
            (c"save-position-on-quit", c"no"),
            (c"input-default-bindings", c"no"),
            (c"osc", c"no"),
            (c"audio-display", c"no"),
            (c"vo", c"libmpv"),
            (c"hwdec", c"no"),
            (c"pause", c"yes"),
            (c"aid", c"auto"),
            (c"keep-open", c"yes"),
            (c"volume", c"70"),
            (c"volume-max", c"100"),
            (c"demuxer-lavf-o", c"protocol_whitelist=file"),
        ] {
            // SAFETY: both static strings and the initialized allocation are valid.
            check(
                unsafe { mpv_set_option_string(handle, name.as_ptr(), value.as_ptr()) },
                &name.to_string_lossy(),
            )?;
        }
        if silent_fixture {
            check(
                unsafe { mpv_set_option_string(handle, c"ao".as_ptr(), c"null".as_ptr()) },
                "fixture audio sink",
            )?;
        }
        // SAFETY: handle allocated above, no render context yet.
        check(unsafe { mpv_initialize(handle) }, "initialize")?;
        let mut params = [Param::string(API_TYPE, c"sw"), Param::end()];
        // SAFETY: valid initialized handle and terminated parameter array; this
        // software context needs no external GL context.
        check(
            unsafe { mpv_render_context_create(&mut engine.render, handle, params.as_mut_ptr()) },
            "software video renderer",
        )?;
        for (id, name, format) in [
            (1, c"time-pos", FORMAT_DOUBLE),
            (2, c"duration", FORMAT_DOUBLE),
            (3, c"pause", FORMAT_FLAG),
            (4, c"volume", FORMAT_DOUBLE),
            (5, c"mute", FORMAT_FLAG),
            (6, c"eof-reached", FORMAT_FLAG),
            (7, c"speed", FORMAT_DOUBLE),
            (8, c"sid", FORMAT_INT64),
            (9, c"current-tracks/audio/id", FORMAT_INT64),
            (10, c"track-list", FORMAT_NONE),
        ] {
            // SAFETY: handle lives for Engine, static property strings.
            check(
                unsafe { mpv_observe_property(handle, id, name.as_ptr(), format) },
                "observe playback",
            )?;
        }
        Ok(engine)
    }
    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        let strings: Vec<CString> = args
            .iter()
            .map(|s| CString::new(*s))
            .collect::<Result<_, _>>()
            .map_err(|_| "Invalid command")?;
        self.command_owned(&strings)
    }
    fn command_owned(&self, strings: &[CString]) -> Result<(), String> {
        let args: Vec<*const c_char> = strings
            .iter()
            .map(|s| s.as_ptr())
            .chain([ptr::null()])
            .collect();
        // SAFETY: libmpv copies the NUL-terminated argument list for async requests.
        check(
            unsafe { mpv_command_async(self.handle, 0, args.as_ptr()) },
            "playback command",
        )
    }
    pub fn open(&self, path: &Path) -> Result<(), String> {
        let path = CString::new(path.as_os_str().as_bytes()).map_err(|_| "Invalid local path")?;
        self.command_owned(&[c"loadfile".to_owned(), path, c"replace".to_owned()])
    }
    pub fn subtitle(&self, path: &Path) -> Result<(), String> {
        let path =
            CString::new(path.as_os_str().as_bytes()).map_err(|_| "Invalid subtitle path")?;
        self.command_owned(&[c"sub-add".to_owned(), path, c"select".to_owned()])
    }

    fn property(&self, name: &str) -> Option<String> {
        let name = CString::new(name).ok()?;
        // SAFETY: libmpv owns the returned allocation until mpv_free. Copy
        // the property's string before freeing it on the same worker.
        unsafe {
            let result = mpv_get_property_string(self.handle, name.as_ptr());
            if result.is_null() {
                return None;
            }
            let value = CStr::from_ptr(result).to_string_lossy().into_owned();
            mpv_free(result.cast());
            Some(value)
        }
    }

    pub fn selected_audio(&self) -> Option<i64> {
        self.property("current-tracks/audio/id")?.parse().ok()
    }

    pub fn audio_tracks(&self) -> Vec<AudioTrack> {
        let count = self
            .property("track-list/count")
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(0);
        (0..count)
            .filter_map(|index| {
                let value = |key: &str| self.property(&format!("track-list/{index}/{key}"));
                if value("type")?.as_str() != "audio" {
                    return None;
                }
                Some(AudioTrack {
                    id: value("id")?.parse().ok()?,
                    title: value("title").filter(|value| !value.is_empty()),
                    language: value("lang").filter(|value| !value.is_empty()),
                    channels: value("demux-channel-count").and_then(|value| value.parse().ok()),
                    default: value("default").as_deref() == Some("yes"),
                })
            })
            .collect()
    }

    pub fn event(&self) -> Option<Event> {
        // SAFETY: event data belongs to this handle until the next wait;
        // copy numeric properties and error codes immediately.
        unsafe {
            let event = mpv_wait_event(self.handle, 0.0).as_ref()?;
            match event.id {
                0 => None,
                1 => Some(Event::Problem("Playback engine stopped".into())),
                5 if event.error < 0 => Some(Event::Problem(
                    check(event.error, "playback command").unwrap_err(),
                )),
                7 => {
                    let end = event.data.cast::<EndFile>().as_ref();
                    match end {
                        Some(end) if end.error < 0 => {
                            Some(Event::Problem(check(end.error, "open video").unwrap_err()))
                        }
                        Some(end) if end.reason == 0 => Some(Event::Ended),
                        Some(end) if end.reason == 5 => Some(Event::Problem(
                            "Indirect playlists are not supported".into(),
                        )),
                        _ => Some(Event::Other),
                    }
                }
                8 => Some(Event::Loaded),
                22 => {
                    let p = event.data.cast::<Property>().as_ref()?;
                    match event.serial {
                        1 | 2 | 4 | 7 => Some(Event::Number(
                            event.serial,
                            if p.format == FORMAT_DOUBLE {
                                p.data
                                    .cast::<f64>()
                                    .as_ref()
                                    .copied()
                                    .filter(|n| n.is_finite())
                            } else {
                                None
                            },
                        )),
                        3 | 5 | 6 => Some(Event::Flag(
                            event.serial,
                            if p.format == FORMAT_FLAG {
                                p.data.cast::<c_int>().as_ref().map(|n| *n != 0)
                            } else {
                                None
                            },
                        )),
                        8 | 9 => Some(Event::Integer(
                            event.serial,
                            if p.format == FORMAT_INT64 {
                                p.data.cast::<i64>().as_ref().copied()
                            } else {
                                None
                            },
                        )),
                        10 => Some(Event::AudioTracksChanged),
                        _ => Some(Event::Other),
                    }
                }
                _ => Some(Event::Other),
            }
        }
    }

    /// Bounded BGRA frame accepted by GPUI's RenderImage, or no new frame.
    pub fn frame(&mut self) -> Result<Option<Vec<u8>>, String> {
        // SAFETY: render context is valid and used exclusively in this worker.
        if unsafe { mpv_render_context_update(self.render) } & UPDATE_FRAME == 0 {
            return Ok(None);
        }
        let mut dimensions = [WIDTH as c_int, HEIGHT as c_int];
        let mut stride = WIDTH * 4;
        let mut params = [
            Param::new(SW_SIZE, &mut dimensions),
            Param::string(SW_FORMAT, c"bgr0"),
            Param::new(SW_STRIDE, &mut stride),
            Param {
                kind: SW_POINTER,
                data: self.pixels.as_mut_ptr().cast(),
            },
            Param::end(),
        ];
        // SAFETY: Vec<u32> is 4-byte aligned and has exactly stride*height
        // writable bytes, including final row. mpv's call is synchronous.
        check(
            unsafe { mpv_render_context_render(self.render, params.as_mut_ptr()) },
            "render video",
        )?;
        let mut bytes = Vec::with_capacity(WIDTH * HEIGHT * 4);
        for pixel in &self.pixels {
            let [b, g, r, _] = pixel.to_ne_bytes();
            bytes.extend_from_slice(&[b, g, r, 255]);
        }
        Ok(Some(bytes))
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: context must be freed before the associated handle.
        unsafe {
            if !self.render.is_null() {
                mpv_render_context_free(self.render);
            }
            mpv_terminate_destroy(self.handle);
        }
    }
}
