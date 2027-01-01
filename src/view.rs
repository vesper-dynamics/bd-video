//! Shared native shell around one video surface. Host actions are deliberate.
use bd_gui::{
    ActionAvailability, ButtonVariant, Icon, Role, action_button, col, color, drag_spacer,
    icon_button, keyboard_group, resize_grips, row,
};
use bd_gui::{
    media_controls::{media_island, transport_button},
    motion::ContextChrome,
};
use bd_video::{
    media,
    playback::{Action, AudioTrack, FRAME_HEIGHT, FRAME_WIDTH, Phase, Player, Snapshot},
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum MorePage {
    Main,
    Subtitles,
    Audio,
}

fn audio_label(track: &AudioTrack) -> String {
    let mut label = track
        .title
        .clone()
        .unwrap_or_else(|| format!("Track {}", track.id));
    if let Some(language) = &track.language {
        label.push_str(&format!(" · {language}"));
    }
    if let Some(channels) = track.channels.filter(|channels| *channels > 0) {
        label.push_str(match channels {
            1 => " · Mono",
            2 => " · Stereo",
            6 => " · 5.1",
            8 => " · 7.1",
            _ => return format!("{label} · {channels} ch"),
        });
    }
    label
}

pub struct VideoView {
    player: Player,
    request: u64,
    snapshot: Snapshot,
    image: Option<Arc<RenderImage>>,
    error: Option<String>,
    picker: bool,
    seek_bounds: Rc<Cell<Bounds<Pixels>>>,
    chrome: ContextChrome,
    controls_hovered: bool,
    window_hovered: bool,
    chrome_was_visible: bool,
    seek_preview: Option<f64>,
    seeking: bool,
    volume_bounds: Rc<Cell<Bounds<Pixels>>>,
    pointer: Option<Point<Pixels>>,
    more_open: bool,
    more_page: MorePage,
    movie_click: u64,
    menu_dismissed_at: Option<Instant>,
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
            chrome: ContextChrome::new(Instant::now()),
            controls_hovered: false,
            window_hovered: false,
            chrome_was_visible: true,
            seek_preview: None,
            seeking: false,
            volume_bounds: Default::default(),
            pointer: None,
            more_open: false,
            more_page: MorePage::Main,
            movie_click: 0,
            menu_dismissed_at: None,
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
        let hovered = window.is_window_hovered();
        if self.window_hovered && !hovered {
            self.controls_hovered = false;
            self.seek_preview = None;
            self.seeking = false;
            self.chrome.leave();
        }
        self.window_hovered = hovered;
        let now = Instant::now();
        let chrome_changed = self.chrome.update(
            now,
            Duration::from_millis(2400),
            self.chrome_pinned(),
            cx.reduce_motion(),
        );
        let visible = self.chrome.opacity(now) > 0.;
        if self.chrome_was_visible && !visible {
            window.focus(&self.focus, cx);
        }
        self.chrome_was_visible = visible;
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
    fn chrome_pinned(&self) -> bool {
        !self.frame_ready()
            || self.snapshot.paused
            || self.snapshot.phase == Phase::Ended
            || self.controls_hovered
            || self.picker
            || self.more_open
            || self.seeking
            || self.error.is_some()
            || self.snapshot.error.is_some()
    }
    pub fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.chrome.interact(Instant::now());
        self.seek_preview = None;
        self.seeking = false;
        self.movie_click = self.movie_click.wrapping_add(1);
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
        self.movie_click = self.movie_click.wrapping_add(1);
        self.chrome.interact(Instant::now());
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
    fn motion(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.pointer != Some(event.position) {
            self.pointer = Some(event.position);
            self.chrome.interact(Instant::now());
            cx.notify();
        }
    }
    fn toggle_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.more_open {
            self.menu_dismissed_at = Some(Instant::now());
        }
        self.more_open = false;
        self.more_page = MorePage::Main;
        self.movie_click = self.movie_click.wrapping_add(1);
        window.focus(&self.focus, cx);
        self.chrome.interact(Instant::now());
        window.toggle_fullscreen();
        cx.notify();
    }
    /// Single clicks play/pause; a native double click changes fullscreen only.
    fn click_movie(&mut self, count: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.movie_click = self.movie_click.wrapping_add(1);
        let click = self.movie_click;
        match count {
            1 => {
                // GPUI's Linux double-click interval is 500 ms.
                cx.spawn(async move |weak, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(500))
                        .await;
                    let _ = weak.update(cx, |v, cx| {
                        if v.movie_click == click && !v.more_open {
                            v.action(Action::Toggle, cx);
                        }
                    });
                })
                .detach();
            }
            2 => self.toggle_fullscreen(window, cx),
            _ => {}
        }
    }
    fn wheel_steps(event: &gpui::ScrollEvent) -> f64 {
        let delta = match event.delta {
            gpui::ScrollDelta::Pixels(p) => f32::from(p.y) / 12.,
            gpui::ScrollDelta::Lines(p) => p.y,
        };
        f64::from(delta.clamp(-3., 3.))
    }
    fn wheel_volume(&mut self, event: &gpui::ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = Self::wheel_steps(event);
        if delta.abs() > 0.01 {
            self.action(Action::AdjustVolume(delta * 5.), cx);
            cx.stop_propagation();
        }
    }
    fn key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if window.default_prevented() {
            return;
        }
        let k = &event.keystroke;
        if k.key == "escape" && self.more_open && self.more_page != MorePage::Main {
            self.more_page = MorePage::Main;
        } else if k.key == "escape" && self.more_open {
            self.dismiss_more(window, cx);
        } else if k.modifiers.control && k.key == "o" {
            self.dismiss_more(window, cx);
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
        self.chrome.interact(Instant::now());
        cx.notify();
        window.prevent_default();
        cx.stop_propagation();
    }
    fn seek_at(bounds: Bounds<Pixels>, position: Point<Pixels>, duration: f64) -> Option<f64> {
        let width = f32::from(bounds.size.width);
        (width > 1.).then(|| {
            duration * f64::from(((f32::from(position.x - bounds.origin.x)) / width).clamp(0., 1.))
        })
    }
    fn seek(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let duration = self.snapshot.duration;
        let position = if self.seeking {
            self.seek_preview.unwrap_or(self.snapshot.position)
        } else {
            self.snapshot.position
        };
        let progress = duration.map_or(0., |d| (position / d).clamp(0., 1.) as f32);
        let paint = self.seek_bounds.clone();
        let request = self.request;
        let active = self.seek_preview.is_some();
        let preview = self.seek_preview;
        div()
            .id("seek-video")
            .relative()
            .flex_1()
            .h(px(24.))
            .when(duration.is_some(), |d| d.cursor_pointer())
            .on_scroll(cx.listener(|v, e: &gpui::ScrollEvent, _, cx| {
                let steps = Self::wheel_steps(e);
                if steps.abs() > 0.01 && v.snapshot.duration.is_some() {
                    v.action(Action::SeekRelative(steps * 5.), cx);
                    cx.stop_propagation();
                }
            }))
            .on_hover(cx.listener(|v, over: &bool, _, cx| {
                if !over && !v.seeking {
                    v.seek_preview = None;
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(move |v, e: &MouseMoveEvent, _, cx| {
                if request == v.request
                    && let Some(total) = duration
                {
                    v.seek_preview = Self::seek_at(v.seek_bounds.get(), e.position, total);
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                    if request == v.request
                        && let Some(total) = duration
                    {
                        v.seeking = true;
                        v.seek_preview = Self::seek_at(v.seek_bounds.get(), e.position, total);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |v, e: &gpui::MouseUpEvent, _, cx| {
                    if v.seeking
                        && request == v.request
                        && let Some(total) = duration
                        && let Some(at) = Self::seek_at(v.seek_bounds.get(), e.position, total)
                    {
                        v.action(Action::Seek(at), cx);
                    }
                    v.seeking = false;
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.seeking = false;
                    v.seek_preview = None;
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    move |b, _, _| paint.set(b),
                    move |b, (), w, _| {
                        let height = px(if active { 7. } else { 4. });
                        let y = b.origin.y + (b.size.height - height) * 0.5;
                        w.paint_quad(
                            fill(
                                Bounds::new(point(b.origin.x, y), size(b.size.width, height)),
                                color(Role::Raised),
                            )
                            .corner_radii(height / 2.),
                        );
                        let elapsed = b.size.width * progress;
                        if elapsed > px(0.5) {
                            w.paint_quad(
                                fill(
                                    Bounds::new(point(b.origin.x, y), size(elapsed, height)),
                                    color(Role::Accent),
                                )
                                .corner_radii(height / 2.),
                            );
                        }
                        if active {
                            w.paint_quad(
                                fill(
                                    Bounds::new(
                                        point(b.origin.x + elapsed - px(5.), y - px(2.)),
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
            .when_some(preview, |d, at| {
                d.child(
                    div()
                        .absolute()
                        .right_0()
                        .bottom(px(26.))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(color(Role::Panel))
                        .text_size(px(12.))
                        .child(timestamp(at)),
                )
            })
    }
    fn volume_slider(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let paint = self.volume_bounds.clone();
        let request = self.request;
        let value = self.snapshot.volume.clamp(0., 100.) as f32 / 100.;
        div()
            .id("video-volume")
            .relative()
            .w(px(75.))
            .h(px(22.))
            .cursor_pointer()
            .flex()
            .items_center()
            .child(
                div()
                    .w_full()
                    .h(px(7.))
                    .rounded_full()
                    .bg(color(Role::Raised))
                    .child(
                        div()
                            .h_full()
                            .rounded_full()
                            .w(gpui::relative(value))
                            .bg(color(Role::Accent)),
                    ),
            )
            .child(
                canvas(move |b, _, _| paint.set(b), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                    if request == v.request
                        && let Some(at) = Self::seek_at(v.volume_bounds.get(), e.position, 100.)
                    {
                        v.action(Action::Volume(at), cx);
                    }
                }),
            )
    }
    fn dismiss_more(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.more_open = false;
        self.more_page = MorePage::Main;
        self.movie_click = self.movie_click.wrapping_add(1);
        window.focus(&self.focus, cx);
        self.chrome.interact(Instant::now());
        cx.notify();
    }

    fn header(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let client = !window.is_fullscreen()
            && matches!(
                window.window_decorations(),
                gpui::Decorations::Client { .. }
            );
        row()
            .w_full()
            .h(px(54.))
            .px_3()
            .gap_2()
            .when(self.ready(), |header| {
                header.child(
                    media_island()
                        .child(
                            icon_button("more", Icon::Menu, "More", self.more_open).on_click(
                                cx.listener(|v, _, w, cx| {
                                    if v.more_open {
                                        v.dismiss_more(w, cx);
                                    } else {
                                        v.more_open = true;
                                        w.focus(&v.focus, cx);
                                        cx.notify();
                                    }
                                }),
                            ),
                        )
                        .child(transport_button(
                            "open",
                            Icon::Files,
                            "Open video · Ctrl+O",
                            false,
                            !self.picker,
                            cx.listener(|v, _, w, cx| {
                                v.dismiss_more(w, cx);
                                v.browse(false, cx);
                            }),
                        ))
                        .child(
                            div()
                                .max_w(px(220.))
                                .truncate()
                                .text_size(px(13.))
                                .child(self.snapshot.title.clone()),
                        ),
                )
            })
            .child(drag_spacer(client).flex_1().min_w(px(32.)))
            .when(client, |d| {
                d.child(
                    media_island().child(bd_gui::header_window_buttons(window, |_, w, _| {
                        w.remove_window()
                    })),
                )
            })
    }
    fn more(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ready = self.ready();
        let ghost = ButtonVariant::Ghost;
        let subtitle_value = if self.snapshot.subtitle_track.is_some() {
            "On"
        } else {
            "Off"
        };
        let menu = bd_gui::header_menu_dropdown()
            .id("more-menu")
            .absolute()
            .left(px(8.))
            .top(px(57.))
            .w(px(230.))
            .max_h((window.viewport_size().height - px(92.)).max(px(100.)))
            .overflow_y_scroll()
            .occlude();
        if self.more_page == MorePage::Subtitles {
            return menu
                .child(
                    row()
                        .child(
                            icon_button("subtitles-back", Icon::Back, "Back", false).on_click(
                                cx.listener(|v, _, w, cx| {
                                    v.more_page = MorePage::Main;
                                    w.focus(&v.focus, cx);
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(div().child("Subtitles")),
                )
                .child(bd_gui::menu_value_row(
                    "cycle-sub",
                    "Track",
                    subtitle_value,
                    availability(ready),
                    cx.listener(|v, _, w, cx| {
                        w.focus(&v.focus, cx);
                        v.action(Action::CycleSubtitle, cx);
                    }),
                ))
                .child(action_button(
                    "subtitles",
                    "Open file…",
                    ghost,
                    availability(ready && !self.picker),
                    cx.listener(|v, _, w, cx| {
                        v.dismiss_more(w, cx);
                        v.browse(true, cx)
                    }),
                ));
        }
        if self.more_page == MorePage::Audio {
            return menu
                .child(
                    row()
                        .child(
                            icon_button("audio-back", Icon::Back, "Back", false).on_click(
                                cx.listener(|v, _, w, cx| {
                                    v.more_page = MorePage::Main;
                                    w.focus(&v.focus, cx);
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(div().child("Audio")),
                )
                .children(self.snapshot.audio_tracks.iter().map(|track| {
                    let id = track.id;
                    let label = audio_label(track);
                    bd_gui::list_row(
                        ("audio-track", id as usize),
                        self.snapshot.audio_track == Some(id),
                    )
                    .aria_label(label.clone())
                    .child(div().truncate().child(label))
                    .on_click(cx.listener(move |v, _, w, cx| {
                        v.action(Action::SelectAudio(id), cx);
                        v.dismiss_more(w, cx);
                    }))
                }));
        }
        menu.child(bd_gui::menu_value_row(
            "subtitle-menu",
            "Subtitles",
            subtitle_value,
            availability(ready),
            cx.listener(|v, _, w, cx| {
                v.more_page = MorePage::Subtitles;
                w.focus(&v.focus, cx);
                cx.notify();
            }),
        ))
        .child(bd_gui::menu_value_row(
            "audio",
            "Audio",
            self.snapshot
                .audio_tracks
                .iter()
                .find(|track| Some(track.id) == self.snapshot.audio_track)
                .map_or("None".into(), |track| format!("Track {}", track.id)),
            availability(ready && !self.snapshot.audio_tracks.is_empty()),
            cx.listener(|v, _, w, cx| {
                v.more_page = MorePage::Audio;
                w.focus(&v.focus, cx);
                cx.notify();
            }),
        ))
        .child(bd_gui::menu_value_row(
            "speed",
            "Speed",
            format!("{:.2}×", self.snapshot.speed),
            availability(ready),
            cx.listener(|v, _, w, cx| {
                v.dismiss_more(w, cx);
                let n = if v.snapshot.speed >= 2. {
                    0.75
                } else if v.snapshot.speed < 1. {
                    1.
                } else {
                    v.snapshot.speed + 0.25
                };
                v.action(Action::Speed(n), cx)
            }),
        ))
    }
}
impl gpui::Render for VideoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        self.chrome.update(
            now,
            Duration::from_millis(2400),
            self.chrome_pinned(),
            cx.reduce_motion(),
        );
        if self.chrome.moving(now) && !cx.reduce_motion() {
            window.request_animation_frame();
        }
        let opacity = self.chrome.opacity(now);
        let ready = self.ready();
        let fullscreen = window.is_fullscreen();
        let play = self.snapshot.paused || self.snapshot.phase == Phase::Ended;
        let error = self
            .error
            .as_deref()
            .or(self.snapshot.error.as_deref())
            .map(str::to_owned);
        let status = error.clone().unwrap_or_else(|| {
            match self.snapshot.phase {
                Phase::Loading => "Opening…",
                Phase::Failed => "Could not play this video",
                _ => "",
            }
            .into()
        });
        let viewport = div()
            .id("movie")
            .absolute()
            .inset_0()
            .bg(gpui::rgb(0))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .when_some(self.image.clone(), |d, image| {
                d.child(img(image).size_full().object_fit(gpui::ObjectFit::Contain))
            })
            .when(self.image.is_none(), |d| {
                d.child(
                    col()
                        .items_center()
                        .gap_3()
                        .when(!status.is_empty(), |d| {
                            d.child(div().text_color(gpui::rgb(0xf1f1f1)).child(status.clone()))
                        })
                        .when(self.snapshot.phase != Phase::Loading, |d| {
                            d.child(action_button(
                                "open-empty",
                                "Open",
                                ButtonVariant::Primary,
                                availability(!self.picker),
                                cx.listener(|v, _, _, cx| v.browse(false, cx)),
                            ))
                        }),
                )
            })
            .when(ready, |d| {
                d.cursor_pointer()
                    .on_click(cx.listener(|v, e: &gpui::ClickEvent, w, cx| {
                        let now = Instant::now();
                        let p = e.position();
                        // Absolute sibling chrome can receive the same native pointer
                        // event. Never let a transport/header/menu click reach playback.
                        let on_chrome = v.chrome.opacity(now) > 0.
                            && (p.y < px(56.) || p.y > w.viewport_size().height - px(112.));
                        let dismissed = v.menu_dismissed_at.is_some_and(|t| {
                            now.saturating_duration_since(t) < Duration::from_millis(300)
                        });
                        if !on_chrome && !v.more_open && !dismissed {
                            v.click_movie(e.click_count(), w, cx);
                        }
                    }))
            })
            .on_scroll(cx.listener(Self::wheel_volume));
        let transport = col()
            .gap_2()
            .px_3()
            .pb_3()
            .child(
                media_island()
                    .child(
                        div()
                            .w(px(46.))
                            .text_size(px(12.))
                            .text_color(color(Role::Body))
                            .child(timestamp(self.snapshot.position)),
                    )
                    .child(self.seek(cx))
                    .child(
                        div()
                            .w(px(46.))
                            .text_right()
                            .text_size(px(12.))
                            .text_color(color(Role::Body))
                            .child(self.snapshot.duration.map_or("--:--".into(), timestamp)),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(
                        row().flex_1().min_w(px(0.)).justify_start().child(
                            media_island()
                                .id("volume-island")
                                .on_scroll(cx.listener(Self::wheel_volume))
                                .child(transport_button(
                                    "mute",
                                    if self.snapshot.muted {
                                        Icon::SpeakerMuted
                                    } else {
                                        Icon::Speaker
                                    },
                                    if self.snapshot.muted {
                                        "Unmute · M"
                                    } else {
                                        "Mute · M"
                                    },
                                    false,
                                    ready,
                                    cx.listener(|v, _, _, cx| v.action(Action::Mute, cx)),
                                ))
                                .when(f32::from(window.viewport_size().width) >= 600., |d| {
                                    d.child(self.volume_slider(cx))
                                })
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .child(format!("{:.0}%", self.snapshot.volume)),
                                ),
                        ),
                    )
                    .child(
                        media_island()
                            .child(transport_button(
                                "back",
                                Icon::Replay10,
                                "Back ten seconds",
                                false,
                                ready,
                                cx.listener(|v, _, _, cx| {
                                    v.action(Action::Seek((v.snapshot.position - 10.).max(0.)), cx)
                                }),
                            ))
                            .child(transport_button(
                                "play",
                                if play { Icon::Play } else { Icon::Pause },
                                if play {
                                    "Play · Space"
                                } else {
                                    "Pause · Space"
                                },
                                true,
                                ready,
                                cx.listener(|v, _, _, cx| v.action(Action::Toggle, cx)),
                            ))
                            .child(transport_button(
                                "forward",
                                Icon::Forward10,
                                "Forward ten seconds",
                                false,
                                ready,
                                cx.listener(|v, _, _, cx| {
                                    v.action(Action::Seek(v.snapshot.position + 10.), cx)
                                }),
                            )),
                    )
                    .child(
                        row()
                            .flex_1()
                            .min_w(px(0.))
                            .justify_end()
                            .child(media_island().child(transport_button(
                                "fullscreen",
                                if fullscreen {
                                    Icon::Restore
                                } else {
                                    Icon::Expand
                                },
                                if fullscreen {
                                    "Exit fullscreen · Esc"
                                } else {
                                    "Fullscreen · F"
                                },
                                false,
                                true,
                                cx.listener(|v, _, w, cx| v.toggle_fullscreen(w, cx)),
                            ))),
                    ),
            );
        let header = self.header(window, cx);
        let root = keyboard_group(div())
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .when(
                !fullscreen
                    && !window.is_maximized()
                    && matches!(
                        window.window_decorations(),
                        gpui::Decorations::Client { .. }
                    ),
                |d| d.rounded_xl().overflow_hidden(),
            )
            .bg(gpui::rgb(0))
            .text_color(color(Role::Body))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::motion))
            .child(viewport)
            .when(opacity > 0., |d| {
                d.child(
                    header
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .opacity(opacity)
                        .id("video-header-overlay")
                        .on_hover(cx.listener(|v, over: &bool, _, cx| {
                            v.controls_hovered = *over;
                            v.chrome.interact(Instant::now());
                            cx.notify();
                        })),
                )
                .when(ready, |d| {
                    d.child(
                        transport
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .opacity(opacity)
                            .id("video-controls-overlay")
                            .on_hover(cx.listener(|v, over: &bool, _, cx| {
                                v.controls_hovered = *over;
                                v.chrome.interact(Instant::now());
                                cx.notify();
                            })),
                    )
                })
            })
            .when_some(error.filter(|_| self.image.is_some()), |d, e| {
                d.child(
                    div()
                        .absolute()
                        .top(px(64.))
                        .left_3()
                        .right_3()
                        .p_2()
                        .rounded_md()
                        .bg(color(Role::Panel))
                        .text_color(color(Role::Error))
                        .child(e),
                )
            })
            .when(!fullscreen && opacity > 0., |d| {
                d.children(resize_grips(window))
            });
        root.when(self.more_open, |d| {
            d.child(gpui::deferred(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(54.))
                    .bottom_0()
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, _, w, cx| {
                            v.dismiss_more(w, cx);
                            w.prevent_default();
                            cx.stop_propagation();
                        }),
                    ),
            ))
            .child(gpui::deferred(self.more(window, cx)).with_priority(1))
        })
    }
}
