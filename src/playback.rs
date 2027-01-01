//! Playback worker: bounded commands, one replaceable decoder session, one
//! latest frame, and snapshots independent of GPUI.
pub const FRAME_WIDTH: usize = crate::backend::WIDTH;
pub const FRAME_HEIGHT: usize = crate::backend::HEIGHT;
use crate::{
    backend::{Engine, Event},
    media,
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Empty,
    Loading,
    Ready,
    Ended,
    Failed,
}
/// A real audio stream reported by the current media decoder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioTrack {
    pub id: i64,
    pub title: Option<String>,
    pub language: Option<String>,
    pub channels: Option<u32>,
    pub default: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub request: u64,
    pub title: String,
    pub phase: Phase,
    pub paused: bool,
    pub duration: Option<f64>,
    pub position: f64,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    pub subtitle_track: Option<i64>,
    pub audio_track: Option<i64>,
    pub audio_tracks: Vec<AudioTrack>,
    pub error: Option<String>,
}
impl Default for Snapshot {
    fn default() -> Self {
        Self {
            request: 0,
            title: "No video selected".into(),
            phase: Phase::Empty,
            paused: true,
            duration: None,
            position: 0.,
            volume: 70.,
            muted: false,
            speed: 1.,
            subtitle_track: None,
            audio_track: None,
            audio_tracks: Vec::new(),
            error: None,
        }
    }
}
pub enum Action {
    Toggle,
    Seek(f64),
    SeekRelative(f64),
    Volume(f64),
    AdjustVolume(f64),
    Mute,
    Speed(f64),
    Subtitle(PathBuf),
    CycleSubtitle,
    SelectAudio(i64),
}
enum Message {
    Open(u64, PathBuf),
    Action(u64, Action),
}
struct Shared {
    snapshot: Snapshot,
    frame: Option<(u64, Vec<u8>)>,
}
pub struct Player {
    next: u64,
    tx: SyncSender<Message>,
    state: Arc<Mutex<Shared>>,
    worker: Option<JoinHandle<()>>,
    stop: Arc<AtomicBool>,
}
impl Player {
    pub fn new(silent_fixture: bool) -> Self {
        let state = Arc::new(Mutex::new(Shared {
            snapshot: Snapshot::default(),
            frame: None,
        }));
        let (tx, rx) = mpsc::sync_channel(16);
        let inner = state.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_worker = stop.clone();
        let worker = thread::Builder::new()
            .name("bd-video-playback".into())
            .spawn(move || work(rx, inner, stop_worker, silent_fixture))
            .expect("playback worker");
        Self {
            next: 0,
            tx,
            state,
            worker: Some(worker),
            stop,
        }
    }
    fn send(&self, msg: Message) -> Result<(), String> {
        self.tx.try_send(msg).map_err(|e| match e {
            TrySendError::Full(_) => "Playback busy; try again".into(),
            TrySendError::Disconnected(_) => "Playback worker is unavailable".into(),
        })
    }
    pub fn open(&mut self, path: PathBuf) -> Result<u64, String> {
        let path = media::video(&path)?;
        let next = self
            .next
            .checked_add(1)
            .ok_or("Too many playback sessions")?;
        self.send(Message::Open(next, path))?;
        self.next = next;
        Ok(next)
    }
    pub fn action(&self, request: u64, action: Action) -> Result<(), String> {
        self.send(Message::Action(request, action))
    }
    pub fn read(&self) -> (Snapshot, Option<(u64, Vec<u8>)>) {
        let mut state = self.state.lock().unwrap();
        (state.snapshot.clone(), state.frame.take())
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        // Shutdown only this worker/decoder. Queue may be full; closing sender
        // is also a shutdown signal, so never wait on a stuck queue here.
        self.stop.store(true, Ordering::Release);
        let (sender, _) = mpsc::sync_channel(1);
        drop(std::mem::replace(&mut self.tx, sender));
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn update(engine: &Engine, action: Action, state: &Snapshot) -> Result<(), String> {
    match action {
        Action::Toggle if state.phase == Phase::Ended => {
            engine.command(&["seek", "0", "absolute", "exact"])?;
            engine.command(&["set", "pause", "no"])
        }
        Action::Toggle => engine.command(&["cycle", "pause"]),
        Action::Seek(seconds) if seconds.is_finite() && seconds >= 0. => {
            let total = state.duration.ok_or("Duration unavailable")?;
            engine.command(&["seek", &seconds.min(total).to_string(), "absolute", "exact"])
        }
        Action::SeekRelative(seconds) if seconds.is_finite() && state.duration.is_some() => {
            engine.command(&["seek", &seconds.to_string(), "relative", "exact"])
        }
        Action::AdjustVolume(delta) if delta.is_finite() => {
            engine.command(&["add", "volume", &delta.to_string()])
        }
        Action::Volume(value) if value.is_finite() => {
            engine.command(&["set", "volume", &value.clamp(0., 100.).to_string()])
        }
        Action::Mute => engine.command(&["cycle", "mute"]),
        Action::Speed(value) if value.is_finite() && (0.25..=4.).contains(&value) => {
            engine.command(&["set", "speed", &value.to_string()])
        }
        Action::Subtitle(path) => engine.subtitle(&media::subtitle(&path)?),
        Action::CycleSubtitle => engine.command(&["cycle", "sid"]),
        Action::SelectAudio(id) if state.audio_tracks.iter().any(|track| track.id == id) => {
            engine.command(&["set", "aid", &id.to_string()])
        }
        _ => Err("Invalid playback action".into()),
    }
}
fn refresh_audio(engine: &Engine, snapshot: &mut Snapshot) {
    snapshot.audio_tracks = engine.audio_tracks();
    snapshot.audio_track = engine
        .selected_audio()
        .filter(|id| snapshot.audio_tracks.iter().any(|track| track.id == *id));
}

fn work(
    rx: Receiver<Message>,
    state: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    silent_fixture: bool,
) {
    let mut engine: Option<Engine> = None;
    let mut snap = Snapshot::default();
    let mut quit = false;
    while !quit && !stop.load(Ordering::Acquire) {
        match rx.recv_timeout(Duration::from_millis(8)) {
            Ok(Message::Open(request, path)) => {
                engine = None; // decoder and queued events from older file are destroyed first
                snap = Snapshot {
                    request,
                    title: media::name(&path),
                    phase: Phase::Loading,
                    ..Snapshot::default()
                };
                {
                    let mut shared = state.lock().unwrap();
                    shared.frame = None;
                    shared.snapshot = snap.clone();
                }
                match Engine::new(silent_fixture).and_then(|e| {
                    e.open(&path)?;
                    Ok(e)
                }) {
                    Ok(e) => engine = Some(e),
                    Err(e) => {
                        snap.phase = Phase::Failed;
                        snap.error = Some(e);
                    }
                }
            }
            Ok(Message::Action(id, action))
                if id == snap.request && matches!(snap.phase, Phase::Ready | Phase::Ended) =>
            {
                if let Some(e) = &engine
                    && let Err(reason) = update(e, action, &snap)
                {
                    snap.error = Some(reason);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => quit = true,
            _ => {}
        }
        if quit {
            break;
        }
        let mut frame = None;
        if let Some(e) = &mut engine {
            for _ in 0..128 {
                let Some(ev) = e.event() else {
                    break;
                };
                match ev {
                    Event::Loaded => {
                        snap.phase = Phase::Ready;
                        snap.error = None;
                        refresh_audio(e, &mut snap);
                        // Prefer the decoder's real selection; recover a disabled
                        // audio selection using the file's default or first stream.
                        if snap.audio_track.is_none()
                            && let Some(track) = snap
                                .audio_tracks
                                .iter()
                                .find(|track| track.default)
                                .or(snap.audio_tracks.first())
                            && let Err(reason) = e.command(&["set", "aid", &track.id.to_string()])
                        {
                            snap.error = Some(reason);
                        }
                    }
                    Event::AudioTracksChanged => refresh_audio(e, &mut snap),
                    Event::Ended => {
                        snap.phase = Phase::Ended;
                        snap.paused = true;
                    }
                    Event::Problem(reason) => {
                        if snap.phase == Phase::Loading {
                            snap.phase = Phase::Failed;
                        }
                        snap.error = Some(reason);
                    }
                    Event::Number(1, Some(n)) => snap.position = n.max(0.),
                    Event::Number(2, n) => snap.duration = n.filter(|n| *n > 0.),
                    Event::Number(4, Some(n)) => snap.volume = n,
                    Event::Number(7, Some(n)) => snap.speed = n,
                    Event::Integer(8, track) => snap.subtitle_track = track.filter(|id| *id > 0),
                    Event::Integer(9, track) => {
                        snap.audio_track =
                            track.filter(|id| snap.audio_tracks.iter().any(|t| t.id == *id));
                    }
                    Event::Flag(3, Some(v)) => snap.paused = v,
                    Event::Flag(5, Some(v)) => snap.muted = v,
                    Event::Flag(6, Some(v)) => {
                        if v {
                            snap.phase = Phase::Ended;
                            snap.paused = true;
                        } else if snap.phase == Phase::Ended {
                            snap.phase = Phase::Ready;
                        }
                    }
                    _ => {}
                }
            }
            match e.frame() {
                Ok(v) => frame = v,
                Err(reason) => {
                    snap.error = Some(reason);
                    snap.phase = Phase::Failed;
                }
            }
        }
        if snap.phase == Phase::Failed {
            engine = None;
        }
        let mut shared = state.lock().unwrap();
        shared.snapshot = snap.clone();
        if let Some(pixels) = frame {
            shared.frame = Some((snap.request, pixels));
        }
    }
}
