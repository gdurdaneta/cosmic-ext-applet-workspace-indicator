use cctk::{
    sctk::reexports::{
        calloop::channel::SyncSender,
        protocols::ext::workspace::v1::client::ext_workspace_handle_v1::{
            self, ExtWorkspaceHandleV1,
        },
    },
    workspace::Workspace,
};
use cosmic::{
    Element, Task, Theme, app,
    applet::cosmic_panel_config::PanelAnchor,
    iced::{
        Alignment,
        Event::Mouse,
        Length, Limits, Subscription, event,
        mouse::{self, ScrollDelta},
        widget::{button, column, row, text},
    },
    iced_core::{Background, Border, Color},
    iced_runtime::core::window,
    scroll::DiscreteScrollState,
    surface,
    surface::action::{app_popup, destroy_popup},
    widget::{Id, autosize, container, list_column, settings},
};

use crate::{
    config::{ColorPreset, Config},
    wayland::WorkspaceEvent,
    wayland_subscription::{WorkspacesUpdate, workspaces},
};

use std::{process::Command as ShellCommand, sync::LazyLock, time::{Duration, Instant}};

pub const APP_ID: &str = "dev.Gera.CosmicWorkspaceIndicator";

static AUTOSIZE_MAIN_ID: LazyLock<Id> = LazyLock::new(|| Id::new("autosize-main"));

const SCROLL_RATE_LIMIT: Duration = Duration::from_millis(200);
const DOT_SPACING: f32 = 4.0;
const ANIM_DURATION: Duration = Duration::from_millis(250);
const ANIM_TICK: Duration = Duration::from_millis(16);

pub fn run() -> cosmic::iced::Result {
    cosmic::applet::run::<WorkspaceIndicatorApplet>(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Row,
    Column,
}

struct AnimState {
    from_idx: usize,
    to_idx: usize,
    start: Instant,
}

pub struct WorkspaceIndicatorApplet {
    core: cosmic::app::Core,
    config: Config,
    popup: Option<window::Id>,
    workspaces: Vec<Workspace>,
    workspace_tx: Option<SyncSender<WorkspaceEvent>>,
    layout: Layout,
    scroll: DiscreteScrollState,
    active_idx: Option<usize>,
    anim: Option<AnimState>,
}

#[derive(Debug, Clone)]
pub enum Message {
    WorkspaceUpdate(WorkspacesUpdate),
    WorkspacePressed(ExtWorkspaceHandleV1),
    WheelScrolled(ScrollDelta),
    WorkspaceOverview,
    TogglePopup,
    PopupClosed(window::Id),
    SetColor(ColorPreset),
    AnimTick,
    Surface(surface::Action),
}

fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl WorkspaceIndicatorApplet {
    fn persist_config(&self) {
        self.config.save();
    }

    fn resolve_active_color(&self, theme: &Theme) -> Color {
        let preset = self.config.active_color;
        if preset.is_accent() {
            theme.cosmic().accent.base.into()
        } else {
            let [r, g, b, a] = preset.to_rgba();
            Color::from_rgba(r, g, b, a)
        }
    }

    fn popup_view(&self) -> Element<'_, Message> {
        let current = self.config.active_color;

        let color_buttons: Vec<Element<_>> = ColorPreset::ALL
            .iter()
            .map(|&preset| {
                let is_selected = preset == current;
                let [r, g, b, _] = preset.to_rgba();
                let swatch_color = if preset.is_accent() {
                    Color::from_rgba(0.0, 0.85, 0.87, 1.0)
                } else {
                    Color::from_rgba(r, g, b, 1.0)
                };

                let swatch = container(cosmic::widget::Space::new(
                    Length::Fixed(18.0),
                    Length::Fixed(18.0),
                ))
                .style(move |_theme: &Theme| container::Style {
                    background: Some(Background::Color(swatch_color)),
                    border: Border {
                        radius: 100.0.into(),
                        width: if is_selected { 2.0 } else { 0.0 },
                        color: Color::WHITE,
                    },
                    ..Default::default()
                });

                let label = text(preset.label()).size(13);

                let content = row![swatch, label]
                    .spacing(8)
                    .align_y(Alignment::Center);

                let btn = button(content)
                    .padding([4, 8])
                    .on_press(Message::SetColor(preset))
                    .class(if is_selected {
                        cosmic::theme::iced::Button::Primary
                    } else {
                        cosmic::theme::iced::Button::Text
                    });

                btn.into()
            })
            .collect();

        let colors_col = column(color_buttons).spacing(2);

        let overview_btn = button(
            row![
                text("Workspace Overview").size(13),
            ]
            .align_y(Alignment::Center),
        )
        .padding([6, 12])
        .width(Length::Fill)
        .on_press(Message::WorkspaceOverview)
        .class(cosmic::theme::iced::Button::Text);

        let content = list_column()
            .padding(8)
            .spacing(0)
            .add(settings::item("Color activo", colors_col))
            .add(cosmic::widget::divider::horizontal::default())
            .add(overview_btn);

        self.core.applet.popup_container(content).into()
    }
}

impl cosmic::Application for WorkspaceIndicatorApplet {
    type Message = Message;
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    const APP_ID: &'static str = APP_ID;

    fn init(core: cosmic::app::Core, _flags: Self::Flags) -> (Self, app::Task<Self::Message>) {
        let config = Config::load();

        (
            Self {
                layout: match &core.applet.anchor {
                    PanelAnchor::Left | PanelAnchor::Right => Layout::Column,
                    PanelAnchor::Top | PanelAnchor::Bottom => Layout::Row,
                },
                core,
                config,
                popup: None,
                workspaces: Vec::new(),
                workspace_tx: None,
                scroll: DiscreteScrollState::default().rate_limit(Some(SCROLL_RATE_LIMIT)),
                active_idx: None,
                anim: None,
            },
            Task::none(),
        )
    }

    fn core(&self) -> &cosmic::app::Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut cosmic::app::Core {
        &mut self.core
    }

    fn update(&mut self, message: Self::Message) -> app::Task<Self::Message> {
        match message {
            Message::WorkspaceUpdate(msg) => match msg {
                WorkspacesUpdate::Workspaces(mut list) => {
                    list.retain(|w| !w.state.contains(ext_workspace_handle_v1::State::Hidden));
                    list.sort_by(|a, b| a.coordinates.cmp(&b.coordinates));
                    self.workspaces = list;

                    let new_active = self
                        .workspaces
                        .iter()
                        .position(|w| w.state.contains(ext_workspace_handle_v1::State::Active));

                    if let Some(new_idx) = new_active {
                        if let Some(old_idx) = self.active_idx {
                            if old_idx != new_idx {
                                self.anim = Some(AnimState {
                                    from_idx: old_idx,
                                    to_idx: new_idx,
                                    start: Instant::now(),
                                });
                            }
                        }
                        self.active_idx = Some(new_idx);
                    }
                }
                WorkspacesUpdate::Started(tx) => {
                    self.workspace_tx.replace(tx);
                }
                WorkspacesUpdate::Errored => {
                    tracing::error!("Workspace subscription errored");
                }
            },
            Message::WorkspacePressed(handle) => {
                if let Some(tx) = self.workspace_tx.as_mut() {
                    let _ = tx.try_send(WorkspaceEvent::Activate(handle));
                }
            }
            Message::WheelScrolled(delta) => {
                let discrete_delta = self.scroll.update(delta);
                if discrete_delta.y != 0 {
                    if let Some(active_idx) = self.active_idx {
                        let target = (active_idx as isize - discrete_delta.y)
                            .rem_euclid(self.workspaces.len() as isize)
                            as usize;

                        if let Some(tx) = self.workspace_tx.as_mut() {
                            let _ = tx.try_send(WorkspaceEvent::Activate(
                                self.workspaces[target].handle.clone(),
                            ));
                        }
                    }
                }
            }
            Message::WorkspaceOverview => {
                let _ = ShellCommand::new("cosmic-workspaces").spawn();
            }
            Message::TogglePopup => {
                if let Some(id) = self.popup.take() {
                    return cosmic::task::message(cosmic::Action::Cosmic(
                        cosmic::app::Action::Surface(destroy_popup(id)),
                    ));
                }

                return cosmic::task::message(cosmic::Action::Cosmic(
                    cosmic::app::Action::Surface(
                        app_popup::<WorkspaceIndicatorApplet>(
                            move |state: &mut WorkspaceIndicatorApplet| {
                                let new_id = window::Id::unique();
                                state.popup = Some(new_id);
                                let mut popup_settings = state.core.applet.get_popup_settings(
                                    state.core.main_window_id().unwrap_or(window::Id::NONE),
                                    new_id,
                                    None,
                                    None,
                                    None,
                                );
                                popup_settings.positioner.reactive = true;
                                popup_settings
                            },
                            Some(Box::new(|state: &WorkspaceIndicatorApplet| {
                                state.popup_view().map(cosmic::Action::App)
                            })),
                        ),
                    ),
                ));
            }
            Message::PopupClosed(id) => {
                if self.popup.as_ref() == Some(&id) {
                    self.popup = None;
                }
            }
            Message::SetColor(preset) => {
                self.config.active_color = preset;
                self.persist_config();
            }
            Message::AnimTick => {
                if let Some(anim) = &self.anim {
                    if anim.start.elapsed() >= ANIM_DURATION {
                        self.anim = None;
                    }
                }
            }
            Message::Surface(a) => {
                return cosmic::task::message(cosmic::Action::Cosmic(
                    cosmic::app::Action::Surface(a),
                ));
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        if self.workspaces.is_empty() {
            let empty = button(row![].padding(8))
                .padding(0)
                .on_press(Message::TogglePopup)
                .class(transparent_button());
            return self.core.applet.autosize_window(empty).into();
        }

        let panel_size = self.core.applet.suggested_size(true).0 as f32;
        let active_w = (panel_size * 0.85).max(16.0);
        let active_h = (panel_size * 0.38).max(8.0);
        let inactive_size = (panel_size * 0.28).max(6.0);
        let cell_h = active_h + 6.0;

        let anim_progress = self.anim.as_ref().map(|a| {
            let elapsed = a.start.elapsed().as_secs_f32();
            let duration = ANIM_DURATION.as_secs_f32();
            let raw = (elapsed / duration).min(1.0);
            (a.from_idx, a.to_idx, ease_out_cubic(raw))
        });

        let active_color = self.resolve_active_color(&cosmic::theme::active());
        let inactive_opacity = self.config.inactive_opacity;

        let dots: Vec<Element<_>> = self
            .workspaces
            .iter()
            .enumerate()
            .map(|(idx, w)| {
                let is_active = w.state.contains(ext_workspace_handle_v1::State::Active);
                let is_urgent = w.state.contains(ext_workspace_handle_v1::State::Urgent);

                let (dot_w, dot_h, alpha) = if let Some((from, to, t)) = anim_progress {
                    if idx == to {
                        (
                            lerp(inactive_size, active_w, t),
                            lerp(inactive_size, active_h, t),
                            lerp(inactive_opacity, 1.0, t),
                        )
                    } else if idx == from {
                        (
                            lerp(active_w, inactive_size, t),
                            lerp(active_h, inactive_size, t),
                            lerp(1.0, inactive_opacity, t),
                        )
                    } else {
                        (inactive_size, inactive_size, inactive_opacity)
                    }
                } else if is_active {
                    (active_w, active_h, 1.0)
                } else {
                    (inactive_size, inactive_size, inactive_opacity)
                };

                let is_becoming_active = anim_progress.is_some_and(|(_, to, _)| idx == to);

                let dot = container(cosmic::widget::Space::new(
                    Length::Fixed(dot_w),
                    Length::Fixed(dot_h),
                ))
                .style(move |theme: &Theme| {
                    pill_style(theme, active_color, is_active || is_becoming_active, is_urgent, alpha)
                });

                let cell_w = if is_active && anim_progress.is_none() {
                    active_w + 6.0
                } else if let Some((from, to, t)) = anim_progress {
                    if idx == to {
                        lerp(inactive_size + 6.0, active_w + 6.0, t)
                    } else if idx == from {
                        lerp(active_w + 6.0, inactive_size + 6.0, t)
                    } else {
                        inactive_size + 6.0
                    }
                } else {
                    inactive_size + 6.0
                };

                let cell = container(dot)
                    .width(Length::Fixed(cell_w))
                    .height(Length::Fixed(cell_h))
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center);

                button(cell)
                    .padding(0)
                    .on_press(if is_active {
                        Message::TogglePopup
                    } else {
                        Message::WorkspacePressed(w.handle.clone())
                    })
                    .class(transparent_button())
                    .into()
            })
            .collect();

        let layout_section: Element<_> = match self.layout {
            Layout::Row => row(dots).spacing(DOT_SPACING).align_y(Alignment::Center).into(),
            Layout::Column => column(dots).spacing(DOT_SPACING).align_x(Alignment::Center).into(),
        };

        let padded = container(layout_section)
            .padding([2, 6])
            .align_x(Alignment::Center)
            .align_y(Alignment::Center);

        let mut limits = Limits::NONE.min_width(1.).min_height(1.);
        if let Some(b) = self.core.applet.suggested_bounds {
            if b.width as i32 > 0 {
                limits = limits.max_width(b.width);
            }
            if b.height as i32 > 0 {
                limits = limits.max_height(b.height);
            }
        }

        autosize::autosize(padded, AUTOSIZE_MAIN_ID.clone())
            .limits(limits)
            .into()
    }

    fn view_window(&self, _id: window::Id) -> Element<'_, Message> {
        cosmic::widget::text("").into()
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        let mut subs = vec![
            workspaces().map(Message::WorkspaceUpdate),
            event::listen_with(|e, _, _| match e {
                Mouse(mouse::Event::WheelScrolled { delta }) => {
                    Some(Message::WheelScrolled(delta))
                }
                _ => None,
            }),
        ];

        if self.anim.is_some() {
            subs.push(
                cosmic::iced::time::every(ANIM_TICK).map(|_| Message::AnimTick),
            );
        }

        Subscription::batch(subs)
    }

    fn style(&self) -> Option<cosmic::iced_runtime::Appearance> {
        Some(cosmic::applet::style())
    }
}

fn pill_style(
    theme: &Theme,
    active_color: Color,
    is_active: bool,
    is_urgent: bool,
    alpha: f32,
) -> container::Style {
    let cosmic = theme.cosmic();

    let base_color: Color = if is_urgent {
        cosmic.destructive_button.base.into()
    } else if is_active {
        active_color
    } else {
        theme.current_container().component.on.into()
    };

    let color = Color {
        a: base_color.a * alpha,
        ..base_color
    };

    container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            radius: 100.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn transparent_button() -> cosmic::theme::iced::Button {
    cosmic::theme::iced::Button::Custom(Box::new(|theme, status| {
        let hover_bg = match status {
            button::Status::Hovered => {
                let mut c: Color = theme.current_container().component.hover.into();
                c.a = 0.15;
                Some(Background::Color(c))
            }
            _ => None,
        };
        button::Style {
            background: hover_bg,
            border: Border {
                radius: 100.0.into(),
                ..Default::default()
            },
            text_color: Color::TRANSPARENT,
            ..Default::default()
        }
    }))
}
