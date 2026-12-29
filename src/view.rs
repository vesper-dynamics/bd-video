//! Shared native shell around one video surface. Host actions are deliberate.
use crate::fullscreen::Controls;
use bd_gui::{
    ActionAvailability, ButtonVariant, Icon, Role, action_button, col, color, drag_spacer,
    icon_button, keyboard_group, resize_grips, row, titlebar_shell,
};
use bd_video::{
    media,
    playback::{Action, FRAME_HEIGHT, FRAME_WIDTH, Phase, Player, Snapshot},
};
use gpui::{
    Bounds, Context, Div, FocusHandle, MouseButton, MouseMoveEvent, PathPromptOptions, Pixels,
    Point, RenderImage, Stateful, Window, canvas, div, fill, img, point, prelude::*, px, size,
};
use image::{Frame, RgbaImage};
use std::{
    cell::Cell,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

fn availability(ready: bool) -> ActionAvailability {
    if ready {
        ActionAvailability::Ready
    } else {
        ActionAvailability::Disabled
    }
}
fn timestamp(seconds: f64) -> String {
    let elapsed = seconds.clamp(0., 3600000.) as u64;
    if elapsed >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            elapsed / 3600,
            (elapsed / 60) % 60,
            elapsed % 60
        )
    } else {
        format!("{:02}:{:02}", elapsed / 60, elapsed % 60)
    }
}

pub struct VideoView {
    player: Player,
    request: u64,
    snapshot: Snapshot,
    image: Option<Arc<RenderImage>>,
    error: Option<String>,
    picker: bool,
    seek_bounds: Rc<Cell<Bounds<Pixels>>>,
    fullscreen: Controls,
    pointer: Option<Point<Pixels>>,
    focus: FocusHandle,
}
impl VideoView {
    pub fn new(
        path: Option<PathBuf>,
        silent_fixture: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut view = Self {
            player: Player::new(silent_fixture),
            request: 0,
            snapshot: Snapshot::default(),
            image: None,
            error: None,
            picker: false,
            seek_bounds: Rc::new(Cell::new(Bounds::default())),
            fullscreen: Controls::default(),
            pointer: None,
            focus,
        };
        if let Some(path) = path {
            view.open(path, cx);
        }
        cx.spawn_in(window, async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(30))
                    .await;
                if weak
                    .update_in(cx, |view, window, cx| view.poll(window, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        view
    }
    fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chrome_changed = self.fullscreen.tick(Instant::now());
        // Restore focus before the transient controls disappear from the tree;
        // otherwise a clicked button can strand keyboard focus on a removed
        // element and the Escape shortcut will no longer reach the player.
        if chrome_changed
            && self.fullscreen.opacity() == 0.
            && window.is_fullscreen()
            && self.image.is_some()
            && self.error.is_none()
            && !self.picker
        {
            window.focus(&self.focus, cx);
        }
        let (snapshot, frame) = self.player.read();
        if snapshot.request != self.request {
            if chrome_changed {
                cx.notify();
            }
            return;
        }
        let mut changed = chrome_changed || self.snapshot != snapshot;
        self.snapshot = snapshot;
        if let Some((request, bytes)) = frame
            && request == self.request
            && let Some(buffer) =
                RgbaImage::from_raw(FRAME_WIDTH as u32, FRAME_HEIGHT as u32, bytes)
        {
            let rendered = Arc::new(RenderImage::new(vec![Frame::new(buffer)]));
            if let Some(old) = self.image.replace(rendered) {
                cx.drop_image(old, None);
            }
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }
    pub fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        match self.player.open(path.clone()) {
            Ok(id) => {
                self.request = id;
                self.snapshot = Snapshot {
                    request: id,
                    title: media::name(&path),
                    phase: Phase::Loading,
                    ..Snapshot::default()
                };
                if let Some(old) = self.image.take() {
                    cx.drop_image(old, None);
                }
                self.error = None;
            }
            Err(reason) => self.error = Some(reason),
        }
        cx.notify();
    }
    pub fn action(&mut self, action: Action, cx: &mut Context<Self>) {
        if !self.ready() {
            return;
        }
        self.error = self.player.action(self.request, action).err();
        cx.notify();
    }
    pub fn ready(&self) -> bool {
        matches!(self.snapshot.phase, Phase::Ready | Phase::Ended)
    }
    pub fn frame_ready(&self) -> bool {
        self.image.is_some() && self.ready()
    }
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }
    fn browse(&mut self, subtitles: bool, cx: &mut Context<Self>) {
        if self.picker {
            return;
        }
        self.picker = true;
        let request = self.request;
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                if subtitles {
                    "Open local subtitles"
                } else {
                    "Open a local video"
                }
                .into(),
            ),
        });
        cx.spawn(async move |weak, cx| {
            let result = picker.await;
            let _ = weak.update(cx, |v, cx| {
                v.picker = false;
                if let Ok(Ok(Some(paths))) = result
                    && let Some(path) = paths.into_iter().next()
                {
                    if subtitles {
                        if v.request == request {
                            v.action(Action::Subtitle(path), cx);
                        }
                    } else {
                        v.open(path, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn motion(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_fullscreen() && self.pointer != Some(event.position) {
            self.pointer = Some(event.position);
            self.fullscreen.reveal(Instant::now());
            cx.notify();
        }
    }
    fn toggle_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        window.toggle_fullscreen();
        cx.notify();
    }
    fn key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if window.default_prevented() {
            return;
        }
        let k = &event.keystroke;
        if k.modifiers.control && k.key == "o" {
            self.browse(false, cx);
        } else if k.modifiers.control
            || k.modifiers.alt
            || k.modifiers.platform
            || k.modifiers.function
        {
            return;
        } else {
            match k.key.as_str() {
                "space" => self.action(Action::Toggle, cx),
                "left" => self.action(Action::Seek((self.snapshot.position - 5.).max(0.)), cx),
                "right" => self.action(Action::Seek(self.snapshot.position + 5.), cx),
                "up" => self.action(Action::Volume(self.snapshot.volume + 5.), cx),
                "down" => self.action(Action::Volume(self.snapshot.volume - 5.), cx),
                "m" => self.action(Action::Mute, cx),
                "f" => self.toggle_fullscreen(window, cx),
                "escape" if window.is_fullscreen() => self.toggle_fullscreen(window, cx),
                _ => return,
            }
        }
        window.prevent_default();
        cx.stop_propagation();
    }
    fn seek(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let duration = self.snapshot.duration;
        let progress = duration.map_or(0., |d| (self.snapshot.position / d).clamp(0., 1.) as f32);
        let bounds = self.seek_bounds.clone();
        let paint = self.seek_bounds.clone();
        let request = self.request;
        div()
            .id("seek-video")
            .flex_1()
            .h(px(20.))
            .when(duration.is_some(), |d| d.cursor_pointer())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, e: &gpui::MouseDownEvent, _, cx| {
                    if request != view.request {
                        return;
                    }
                    let Some(total) = duration else {
                        return;
                    };
                    let b = bounds.get();
                    let w = f32::from(b.size.width);
                    if w > 1. {
                        let fraction =
                            ((f32::from(e.position.x) - f32::from(b.origin.x)) / w).clamp(0., 1.);
                        view.action(Action::Seek(total * f64::from(fraction)), cx);
                    }
                }),
            )
            .child(
                canvas(
                    move |b, _, _| paint.set(b),
                    move |b, (), w, _| {
                        let y = b.origin.y + (b.size.height - px(6.)) * 0.5;
                        let track = Bounds::new(point(b.origin.x, y), size(b.size.width, px(6.)));
                        w.paint_quad(fill(track, color(Role::Raised)).corner_radii(px(3.)));
                        let width = b.size.width * progress;
                        if width > px(0.5) {
                            w.paint_quad(
                                fill(
                                    Bounds::new(point(b.origin.x, y), size(width, px(6.))),
                                    color(Role::Accent),
                                )
                                .corner_radii(px(3.)),
                            );
                        }
                        if duration.is_some() {
                            w.paint_quad(
                                fill(
                                    Bounds::new(
                                        point(b.origin.x + width - px(5.), y - px(2.)),
                                        size(px(10.), px(10.)),
                                    ),
                                    color(Role::Accent),
                                )
                                .corner_radii(px(5.)),
                            );
                        }
                    },
                )
                .size_full(),
            )
    }
    fn chrome(&self, window: &Window) -> Div {
        let client = matches!(
            window.window_decorations(),
            gpui::Decorations::Client { .. }
        );
        let controls = window.window_controls();
        titlebar_shell()
            .child(
                div()
                    .text_color(color(Role::Body))
                    .child("Baby Dragon Video"),
            )
            .child(drag_spacer(client))
            .when(client, |d| {
                d.when(controls.minimize, |d| {
                    d.child(
                        icon_button("min", Icon::Minimize, "Minimize", false)
                            .on_click(|_, w, _| w.minimize_window()),
                    )
                })
                .when(controls.maximize, |d| {
                    d.child(
                        icon_button(
                            "max",
                            if window.is_maximized() {
                                Icon::Restore
                            } else {
                                Icon::Maximize
                            },
                            "Maximize or restore",
                            false,
                        )
                        .on_click(|_, w, _| w.zoom_window()),
                    )
                })
                .child(
                    icon_button("close", Icon::Close, "Close", false)
                        .on_click(|_, w, _| w.remove_window()),
                )
            })
    }
}
impl gpui::Render for VideoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ready = self.ready();
        let secondary = ButtonVariant::Secondary;
        let status = self
            .error
            .as_deref()
            .or(self.snapshot.error.as_deref())
            .unwrap_or(match self.snapshot.phase {
                Phase::Empty => "Open a local movie to begin.",
                Phase::Loading => "Loading video…",
                Phase::Ready => {
                    if self.snapshot.paused {
                        "Paused"
                    } else {
                        "Playing"
                    }
                }
                Phase::Ended => "End of video",
                Phase::Failed => "Could not play this video.",
            })
            .to_owned();
        let label = if self.snapshot.phase == Phase::Ended {
            "Replay"
        } else if self.snapshot.paused {
            "Play"
        } else {
            "Pause"
        };
        let fullscreen = window.is_fullscreen();
        self.fullscreen.sync(fullscreen);
        // Preserve a usable Open/Exit button if no movie has been rendered.
        let opacity = if fullscreen && self.image.is_some() && self.error.is_none() {
            self.fullscreen.opacity()
        } else {
            1.
        };
        let toolbar = row()
            .p_2()
            .gap_2()
            .bg(color(Role::Panel))
            .child(action_button(
                "open",
                "Open video…",
                ButtonVariant::Primary,
                availability(!self.picker),
                cx.listener(|v, _, _, cx| v.browse(false, cx)),
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .child(self.snapshot.title.clone()),
            )
            .child(action_button(
                "fullscreen",
                if window.is_fullscreen() {
                    "Exit fullscreen"
                } else {
                    "Fullscreen"
                },
                secondary,
                ActionAvailability::Ready,
                cx.listener(|v, _, w, cx| v.toggle_fullscreen(w, cx)),
            ));
        let viewport = div()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_hidden()
            .bg(gpui::rgb(0x000000))
            .flex()
            .justify_center()
            .items_center()
            .when_some(self.image.clone(), |d, image| {
                d.child(img(image).size_full().object_fit(gpui::ObjectFit::Contain))
            })
            .when(self.image.is_none(), |d| {
                d.child(
                    col()
                        .items_center()
                        .gap_2()
                        .child(div().text_size(px(22.)).child("Baby Dragon Video"))
                        .child(div().text_color(color(Role::Muted)).child(status.clone())),
                )
            });
        let transport = col()
            .p_3()
            .gap_2()
            .bg(color(Role::Panel))
            .child(
                row()
                    .gap_3()
                    .child(timestamp(self.snapshot.position))
                    .child(self.seek(cx))
                    .child(self.snapshot.duration.map_or("--:--".into(), timestamp)),
            )
            .child(
                row()
                    .gap_2()
                    .child(action_button(
                        "play",
                        label,
                        ButtonVariant::Primary,
                        availability(ready),
                        cx.listener(|v, _, _, cx| v.action(Action::Toggle, cx)),
                    ))
                    .child(action_button(
                        "back",
                        "−10 s",
                        secondary,
                        availability(ready),
                        cx.listener(|v, _, _, cx| {
                            v.action(Action::Seek((v.snapshot.position - 10.).max(0.)), cx)
                        }),
                    ))
                    .child(action_button(
                        "next",
                        "+10 s",
                        secondary,
                        availability(ready),
                        cx.listener(|v, _, _, cx| {
                            v.action(Action::Seek(v.snapshot.position + 10.), cx)
                        }),
                    ))
                    .child(div().flex_1())
                    .child(action_button(
                        "subtitles",
                        "Subtitles…",
                        secondary,
                        availability(ready && !self.picker),
                        cx.listener(|v, _, _, cx| v.browse(true, cx)),
                    ))
                    .child(action_button(
                        "cycle-sub",
                        if self.snapshot.subtitle_track.is_some() {
                            "CC on"
                        } else {
                            "CC off"
                        },
                        secondary,
                        availability(ready),
                        cx.listener(|v, _, _, cx| v.action(Action::CycleSubtitle, cx)),
                    ))
                    .child(action_button(
                        "audio",
                        self.snapshot
                            .audio_track
                            .map_or("Audio track".into(), |id| format!("Audio {id}")),
                        secondary,
                        availability(ready),
                        cx.listener(|v, _, _, cx| v.action(Action::CycleAudio, cx)),
                    ))
                    .child(action_button(
                        "speed",
                        format!("{:.2}×", self.snapshot.speed),
                        secondary,
                        availability(ready),
                        cx.listener(|v, _, _, cx| {
                            let n = if v.snapshot.speed >= 2. {
                                0.75
                            } else if v.snapshot.speed < 1. {
                                1.
                            } else {
                                v.snapshot.speed + 0.25
                            };
                            v.action(Action::Speed(n), cx)
                        }),
                    )),
            )
            .child(
                row()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_color(color(Role::Muted))
                            .child(status),
                    )
                    .child(action_button(
                        "mute",
                        if self.snapshot.muted {
                            "Unmute"
                        } else {
                            "Mute"
                        },
                        secondary,
                        availability(ready),
                        cx.listener(|v, _, _, cx| v.action(Action::Mute, cx)),
                    ))
                    .child(action_button(
                        "volume-down",
                        "−",
                        secondary,
                        availability(ready),
                        cx.listener(|v, _, _, cx| {
                            v.action(Action::Volume(v.snapshot.volume - 5.), cx)
                        }),
                    ))
                    .child(format!("{:.0}%", self.snapshot.volume))
                    .child(action_button(
                        "volume-up",
                        "+",
                        secondary,
                        availability(ready),
                        cx.listener(|v, _, _, cx| {
                            v.action(Action::Volume(v.snapshot.volume + 5.), cx)
                        }),
                    )),
            );

        // Both fullscreen bars are overlays: the image never changes size as
        // they appear or fade away. At zero opacity they do not exist, so there
        // are no invisible hit targets.
        let root = keyboard_group(col())
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .bg(if fullscreen {
                gpui::rgb(0).into()
            } else {
                bd_gui::canvas_bg()
            })
            .text_color(color(Role::Body))
            .gap(px(0.))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::motion));
        if fullscreen {
            root.child(viewport).when(opacity > 0., |d| {
                d.child(
                    toolbar
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .opacity(opacity)
                        .on_mouse_move(cx.listener(Self::motion)),
                )
                .child(
                    transport
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .opacity(opacity)
                        .on_mouse_move(cx.listener(Self::motion)),
                )
            })
        } else {
            root.child(self.chrome(window))
                .child(toolbar)
                .child(viewport)
                .child(transport)
                .children(resize_grips(window))
        }
    }
}
