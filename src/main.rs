//! Native application and deliberate local fixture entry points.
mod view;
use bd_gui::ui::{App, AppContext};
use bd_video::playback::Action;
use std::{cell::Cell, path::PathBuf, rc::Rc, time::Duration};

fn main() {
    let mut path = None;
    let mut fixture = false;
    let mut headless = false;
    for arg in std::env::args_os().skip(1) {
        match arg.to_str() {
            Some("--version" | "-V") => {
                println!("bd-video {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            Some("--help" | "-h") => {
                println!(
                    "bd-video [VIDEO]\nLocal movies: Open, Space play/pause, Left/Right seek, Up/Down or wheel volume, M mute, F or double-click fullscreen, Esc exit fullscreen, Ctrl+O open. No downloads or writes."
                );
                return;
            }
            Some("--headless-check") => {
                headless = true;
                fixture = true;
            }
            Some("--private-fixture") => fixture = true,
            Some(a) if a.starts_with('-') => {
                eprintln!("Unknown flag: {a}");
                std::process::exit(2);
            }
            _ if path.is_none() => path = Some(PathBuf::from(arg)),
            _ => {
                eprintln!("Select one local video");
                std::process::exit(2);
            }
        }
    }
    if fixture
        && (std::env::var("BD_VIDEO_TEST").as_deref() != Ok("private")
            || !path.as_ref().is_some_and(|p| {
                p.to_str()
                    .is_some_and(|s| s.starts_with("/tmp/bd-video-smoke."))
            }))
    {
        eprintln!("Private fixture requires explicit synthetic test media");
        std::process::exit(2);
    }
    let passed = Rc::new(Cell::new(false));
    let result = passed.clone();
    bd_gui::runtime::RuntimeApp::new()
        .with_headless(headless)
        .with_shutdown(bd_gui::runtime::ShutdownPolicy::WhenAllWindowsClosed)
        .run(move |cx: &mut App| {
            let spec = bd_gui::AppWindowSpec::standard("org.babydragon.video")
                .unwrap()
                .with_title("Baby Dragon Video");
            let fixture_path = path.clone();
            let opening = bd_gui::runtime::open_window(cx, &spec, move |w, cx| {
                view::VideoView::new(path, fixture, w, cx)
            });
            cx.spawn(async move |cx| {
                let Ok(window) = opening.await else {
                    cx.update(|cx| cx.quit());
                    return;
                };
                cx.update(|cx| cx.activate(true));
                if headless {
                    // Exercise the same worker + native view using a private video.
                    let mut stage = 0;
                    for tick in 0..300 {
                        cx.background_executor()
                            .timer(Duration::from_millis(40))
                            .await;
                        let _ = cx.update(|app| {
                            let update = window.update(app, |v, _, cx| {
                                if stage == 0
                                    && v.frame_ready()
                                    && v.snapshot().duration.is_some()
                                    && v.snapshot().audio_track == Some(1)
                                    && v.snapshot()
                                        .audio_tracks
                                        .iter()
                                        .map(|track| track.id)
                                        .collect::<Vec<_>>()
                                        == [1, 2]
                                {
                                    let source = fixture_path.as_ref().expect("fixture path");
                                    v.action(Action::Subtitle(source.with_extension("srt")), cx);
                                    v.action(Action::SelectAudio(2), cx);
                                    v.action(Action::Volume(42.), cx);
                                    v.action(Action::Mute, cx);
                                    v.action(Action::Speed(1.25), cx);
                                    stage = 1;
                                } else if stage == 1
                                    && v.snapshot().subtitle_track.is_some()
                                    && v.snapshot().audio_track == Some(2)
                                    && (v.snapshot().volume - 42.).abs() < 0.1
                                    && v.snapshot().muted
                                    && (v.snapshot().speed - 1.25).abs() < 0.01
                                {
                                    v.action(Action::Seek(1.0), cx);
                                    stage = 2;
                                } else if stage == 2 && v.snapshot().position >= 0.8 {
                                    v.action(Action::Toggle, cx);
                                    stage = 3;
                                } else if stage == 3
                                    && v.snapshot().position >= 1.3
                                    && !v.snapshot().paused
                                {
                                    v.action(Action::Toggle, cx);
                                    stage = 4;
                                } else if stage == 4 && v.snapshot().paused {
                                    v.open(fixture_path.as_ref().unwrap().clone(), cx);
                                    stage = 5;
                                } else if stage == 5
                                    && v.frame_ready()
                                    && v.snapshot().request == 2
                                    && v.snapshot().paused
                                    && v.snapshot().subtitle_track.is_none()
                                    && v.snapshot().audio_track == Some(1)
                                    && v.snapshot().audio_tracks.len() == 2
                                    && !v.snapshot().muted
                                    && v.snapshot().position < 0.5
                                {
                                    v.open(
                                        fixture_path.as_ref().unwrap().with_file_name("silent.mp4"),
                                        cx,
                                    );
                                    stage = 6;
                                } else if stage == 6
                                    && v.frame_ready()
                                    && v.snapshot().request == 3
                                    && v.snapshot().audio_tracks.is_empty()
                                    && v.snapshot().audio_track.is_none()
                                {
                                    result.set(true);
                                }
                            });
                            if tick % 5 == 0 || result.get() {
                                let _ = app.update_window(window.into(), |_, w, app| {
                                    w.draw(app).clear(app)
                                });
                            }
                            update
                        });
                        if result.get() {
                            break;
                        }
                    }
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    if headless {
        assert!(
            passed.get(),
            "Native playback/seek/pause fixture did not complete"
        );
        println!(
            "PASS native playback, real default/alternate/no-audio tracks, subtitles, volume, mute, speed, seek, pause and replacement"
        );
    }
}
