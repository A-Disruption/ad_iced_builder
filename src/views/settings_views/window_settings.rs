use iced::Widget as _;
use crate::{Window, WindowEnum};
use crate::data_structures::types::types::AppView;
use crate::controls::control_styling::{LABEL_SPACING, MAIN_SPACING, SECTION_SPACING};
use crate::controls::{
    field, field_grid, float_input, note, nothing, pick_field, scroll_y, section, text_field,
    toggle_field,
};
use crate::data_structures::types::types::NativeFrameSettings;
use crate::icon;
use crate::ui::Look;
use crate::ui;
use crate::ui::widget::{button, column, container, hint, pick_list, row, text, text_input};
use iced::{
    Alignment, Element, Length, Point, Task,
    window::{self, Level, Position},
};
use std::collections::BTreeMap;
use uuid::Uuid;

// Message for updating window config
#[derive(Clone, Debug)]
pub enum Message {
    // Basic Settings
    Title(window::Id, String),
    AssignView(window::Id, Option<Uuid>),
    UpdateTheme(iced::Theme),
    UpdateLook(Look),

    // Size Settings
    Preset4K(window::Id),
    Preset1440p(window::Id),
    Preset1080p(window::Id),
    Width(window::Id, String),
    Height(window::Id, String),
    MinWidth(window::Id, String),
    MinHeight(window::Id, String),
    MaxWidth(window::Id, String),
    MaxHeight(window::Id, String),
    ClearMinSize(window::Id),
    ClearMaxSize(window::Id),

    // Position Settings
    PositionX(window::Id, String),
    PositionY(window::Id, String),
    PositionCentered(window::Id),
    PositionDefault(window::Id),

    // Boolean Flags
    Maximized(window::Id, bool),
    Fullscreen(window::Id, bool),
    Visible(window::Id, bool),
    Resizable(window::Id, bool),
    Decorations(window::Id, bool),
    Transparent(window::Id, bool),
    ExitOnCloseRequest(window::Id, bool),
    /// Whether the generated app draws its own title bar with `iced-native-frame`.
    UseNativeFrame(window::Id, bool),
    /// One field of the custom title bar's appearance.
    NativeFrameSetting(window::Id, FrameSetting),
    /// The view rendered into the title bar's application-owned row.
    TitleBarView(window::Id, Option<Uuid>),

    // Window Level
    SetLevel(window::Id, Level),
    // Icon & PlatformSpecific?
}

/// One field of [`NativeFrameSettings`].
///
/// Sixteen `Message` variants that all do the same thing would drown the enum,
/// so the field travels with its new value instead.
#[derive(Clone, Debug)]
pub enum FrameSetting {
    TitleBarHeight(f32),
    CaptionButtonWidth(f32),
    CaptionButtons(bool),
    ResizeBorder(f32),
    Resizable(bool),
    CornerRadius(f32),
    FrameBorder(bool),
    ClientShadow(bool),
    OuterPadding(f32),
    NativeRounding(bool),
    NativeShadow(bool),
    WindowIconSize(f32),
    TitleSpacing(f32),
    TitlePadding(f32),
    LeadingInset(f32),
    ShowTitle(bool),
}

impl FrameSetting {
    fn apply(self, frame: &mut NativeFrameSettings) {
        match self {
            Self::TitleBarHeight(value) => frame.title_bar_height = value,
            Self::CaptionButtonWidth(value) => frame.caption_button_width = value,
            Self::CaptionButtons(value) => frame.caption_buttons = value,
            Self::ResizeBorder(value) => frame.resize_border = value,
            Self::Resizable(value) => frame.resizable = value,
            Self::CornerRadius(value) => frame.corner_radius = value,
            Self::FrameBorder(value) => frame.frame_border = value,
            Self::ClientShadow(value) => {
                frame.client_shadow = value;

                // The shadow is drawn in the transparent padding around the
                // surface, so turning it on with none reserved draws nothing.
                if value && frame.outer_padding <= 0.0 {
                    frame.outer_padding = 12.0;
                }
            }
            Self::OuterPadding(value) => frame.outer_padding = value,
            Self::NativeRounding(value) => frame.native_rounding = value,
            Self::NativeShadow(value) => frame.native_shadow = value,
            Self::WindowIconSize(value) => frame.window_icon_size = value,
            Self::TitleSpacing(value) => frame.title_spacing = value,
            Self::TitlePadding(value) => frame.title_padding = value,
            Self::LeadingInset(value) => frame.leading_inset = value,
            Self::ShowTitle(value) => frame.show_title = value,
        }
    }
}

/// Whether a message changes something the previewed title bar is built from.
///
/// The Visualizer's frame is rebuilt from the project's settings, and doing
/// that on every keystroke in the width field would be wasteful.
pub fn touches_frame(message: &Message) -> bool {
    matches!(
        message,
        Message::UseNativeFrame(..) | Message::NativeFrameSetting(..)
    )
}

pub fn update(windows: &mut BTreeMap<window::Id, Window>, message: Message) -> Task<Message> {
    match message {
        // Updated in main
        Message::UpdateTheme(_) | Message::UpdateLook(_) => {}

        // Basic Settings
        Message::Title(id, title) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.title = title;
            }
        }
        Message::AssignView(id, view_id) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.assigned_view_id = view_id;
            }
        }

        // Size Settings
        Message::Preset4K(id) => {
            if let Some(window) = windows.get_mut(&id) {
                let size = iced::Size::new(3840.0, 2160.0);
                window.config.draft_width = "3840.0".to_string();
                window.config.draft_height = "2160.0".to_string();
                window.config.settings.size = size;
                return iced::window::resize(id, size);
            }
        }
        Message::Preset1440p(id) => {
            if let Some(window) = windows.get_mut(&id) {
                let size = iced::Size::new(2560.0, 1440.0);
                window.config.draft_width = "2560.0".to_string();
                window.config.draft_height = "1440.0".to_string();
                window.config.settings.size = size;
                return iced::window::resize(id, size);
            }
        }
        Message::Preset1080p(id) => {
            if let Some(window) = windows.get_mut(&id) {
                let size = iced::Size::new(1920.0, 1080.0);
                window.config.draft_width = "1920.0".to_string();
                window.config.draft_height = "1080.0".to_string();
                window.config.settings.size = size;
                return iced::window::resize(id, size);
            }
        }
        Message::Width(id, w) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.draft_width = w;
                if let Ok(width) = window.config.draft_width.parse::<f32>() {
                    if width > 0.0 {
                        window.config.settings.size.width = width;
                        return iced::window::resize(id, window.config.settings.size);
                    }
                }
            }
        }
        Message::Height(id, h) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.draft_height = h;
                if let Ok(height) = window.config.draft_height.parse::<f32>() {
                    if height > 0.0 {
                        window.config.settings.size.height = height;
                        return iced::window::resize(id, window.config.settings.size);
                    }
                }
            }
        }
        Message::MinWidth(id, w) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.draft_min_width = w;

                if window.config.draft_min_width.len() == 0
                    && window.config.settings.min_size.is_some()
                {
                    if let Some(min_size) = window.config.settings.min_size {
                        if min_size.height == 100.0 && window.config.draft_min_height.len() == 0 {
                            window.config.settings.min_size = None;
                            return iced::window::set_min_size(id, None);
                        } else {
                            window.config.settings.min_size =
                                Some(iced::Size::new(100.0, min_size.height));
                            return iced::window::set_min_size(id, window.config.settings.min_size);
                        }
                    }
                }

                if let Ok(width) = window.config.draft_min_width.parse::<f32>() {
                    if width > 0.0 {
                        let height = window
                            .config
                            .settings
                            .min_size
                            .map(|s| s.height)
                            .unwrap_or(100.0);
                        window.config.settings.min_size = Some(iced::Size::new(width, height));
                        return iced::window::set_min_size(id, window.config.settings.min_size);
                    }
                }
            }
        }
        Message::MinHeight(id, h) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.draft_min_height = h;

                if window.config.draft_min_height.len() == 0
                    && window.config.settings.min_size.is_some()
                {
                    if let Some(min_size) = window.config.settings.min_size {
                        if min_size.width == 100.0 && window.config.draft_min_width.len() == 0 {
                            window.config.settings.min_size = None;
                            return iced::window::set_min_size(id, None);
                        } else {
                            window.config.settings.min_size =
                                Some(iced::Size::new(min_size.width, 100.0));
                            return iced::window::set_min_size(id, window.config.settings.min_size);
                        }
                    }
                }

                if let Ok(height) = window.config.draft_min_height.parse::<f32>() {
                    if height > 0.0 {
                        let width = window
                            .config
                            .settings
                            .min_size
                            .map(|s| s.width)
                            .unwrap_or(100.0);
                        window.config.settings.min_size = Some(iced::Size::new(width, height));
                        return iced::window::set_min_size(id, window.config.settings.min_size);
                    }
                }
            }
        }
        Message::MaxWidth(id, w) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.draft_max_width = w;

                if window.config.draft_max_width.len() == 0
                    && window.config.settings.max_size.is_some()
                {
                    if let Some(max_size) = window.config.settings.max_size {
                        if max_size.height == 2000.0 && window.config.draft_max_height.len() == 0 {
                            window.config.settings.max_size = None;
                            return iced::window::set_max_size(id, None);
                        } else {
                            window.config.settings.max_size =
                                Some(iced::Size::new(2000.0, max_size.height));
                            return iced::window::set_max_size(id, window.config.settings.max_size);
                        }
                    }
                }

                if let Ok(width) = window.config.draft_max_width.parse::<f32>() {
                    if width > 0.0 {
                        let height = window
                            .config
                            .settings
                            .max_size
                            .map(|s| s.height)
                            .unwrap_or(2000.0);
                        window.config.settings.max_size = Some(iced::Size::new(width, height));
                        return iced::window::set_max_size(id, window.config.settings.max_size);
                    }
                }
            }
        }
        Message::MaxHeight(id, h) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.draft_max_height = h;

                if window.config.draft_max_height.len() == 0
                    && window.config.settings.max_size.is_some()
                {
                    if let Some(max_size) = window.config.settings.max_size {
                        if max_size.width == 2000.0 && window.config.draft_max_width.len() == 0 {
                            window.config.settings.max_size = None;
                            return iced::window::set_max_size(id, None);
                        } else {
                            window.config.settings.max_size =
                                Some(iced::Size::new(max_size.width, 2000.0));
                            return iced::window::set_max_size(id, window.config.settings.max_size);
                        }
                    }
                }

                if let Ok(height) = window.config.draft_max_height.parse::<f32>() {
                    if height > 0.0 {
                        let width = window
                            .config
                            .settings
                            .max_size
                            .map(|s| s.width)
                            .unwrap_or(2000.0);
                        window.config.settings.max_size = Some(iced::Size::new(width, height));
                        return iced::window::set_max_size(id, window.config.settings.max_size);
                    }
                }
            }
        }
        Message::ClearMinSize(id) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.settings.min_size = None;

                window.config.draft_min_width = String::new();
                window.config.draft_min_height = String::new();
            }
        }
        Message::ClearMaxSize(id) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.settings.max_size = None;

                window.config.draft_max_width = String::new();
                window.config.draft_max_height = String::new();
            }
        }

        // Position Settings
        Message::PositionX(id, x) => {
            if let Some(window) = windows.get_mut(&id) {
                if let Ok(x_pos) = x.parse::<f32>() {
                    let y = match window.config.settings.position {
                        Position::Specific(point) => point.y,
                        _ => 0.0,
                    };
                    window.config.settings.position = Position::Specific(Point::new(x_pos, y));
                }
            }
        }
        Message::PositionY(id, y) => {
            if let Some(window) = windows.get_mut(&id) {
                if let Ok(y_pos) = y.parse::<f32>() {
                    let x = match window.config.settings.position {
                        Position::Specific(point) => point.x,
                        _ => 0.0,
                    };
                    window.config.settings.position = Position::Specific(Point::new(x, y_pos));
                }
            }
        }
        Message::PositionCentered(id) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.settings.position = Position::Centered;
            }
        }
        Message::PositionDefault(id) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.settings.position = Position::Default;
            }
        }

        // Boolean Flags
        Message::Maximized(id, value) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.settings.maximized = value;
                return iced::window::toggle_maximize(id);
            }
        }
        Message::Fullscreen(id, value) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.settings.fullscreen = value;
                if !window.config.settings.fullscreen {
                    return iced::window::set_mode(id, iced::window::Mode::Fullscreen);
                } else {
                    return iced::window::set_mode(id, iced::window::Mode::Windowed);
                }
            }
        }
        Message::Visible(id, value) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.settings.visible = value;
                if !window.config.settings.visible {
                    return iced::window::set_mode(id, iced::window::Mode::Hidden);
                } else {
                    return iced::window::set_mode(id, iced::window::Mode::Windowed);
                }
            }
        }
        Message::Resizable(id, value) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.settings.resizable = value;
                return iced::window::set_resizable(id, value);
            }
        }
        Message::Decorations(id, value) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.settings.decorations = value;
                return iced::window::toggle_decorations(id);
            }
        }
        Message::Transparent(id, value) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.settings.transparent = value;
            }
        }
        Message::UseNativeFrame(id, value) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.use_native_frame = value;
            }
        }
        Message::NativeFrameSetting(id, setting) => {
            if let Some(window) = windows.get_mut(&id) {
                setting.apply(&mut window.config.native_frame);
            }
        }
        Message::TitleBarView(id, view_id) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.title_bar_view_id = view_id;
            }
        }
        Message::ExitOnCloseRequest(id, value) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.settings.exit_on_close_request = value;
            }
        }

        // Window Level
        Message::SetLevel(id, level) => {
            if let Some(window) = windows.get_mut(&id) {
                window.config.settings.level = level;
                return iced::window::set_level(id, level);
            }
        }
    }
    Task::none()
}

pub fn view<'a>(
    windows: &'a BTreeMap<window::Id, Window>,
    views: &'a BTreeMap<Uuid, AppView>,
    theme: &'a iced::Theme,
    look: Look,
) -> Element<'a, Message> {
    let builder = section(
        "Builder",
        field_grid(vec![pick_field("Look", look, Look::ALL, Message::UpdateLook)]),
    );
    let project = section(
        "Project",
        field_grid(vec![pick_field(
            "Theme",
            theme.clone(),
            iced::Theme::ALL,
            Message::UpdateTheme,
        )]),
    );
    // The builder's own window is not the project's to set.
    let windows = windows
        .iter()
        .filter(|(_, window)| window.windowtype != WindowEnum::Editor)
        .flat_map(|(id, window)| window_cards(*id, window, views));

    scroll_y(
        container(
            container(column![builder, project].extend(windows).spacing(MAIN_SPACING))
                .width(Length::Fill.max(720))
                .padding(10),
        )
        .center_x(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

/// Everything about the window the project opens in.
fn window_cards<'a>(
    id: window::Id,
    window: &'a Window,
    views: &'a BTreeMap<Uuid, AppView>,
) -> [Element<'a, Message>; 5] {
    let config = &window.config;
    let settings = &config.settings;
    let preset = |label, message| {
        button(text(label).size(ui::SMALL)).on_press(message).style(button::secondary)
    };

    let main = section(
        "Window",
        field_grid(vec![
            text_field("Title", "", &config.title, move |title| Message::Title(id, title)),
            view_field("View", views, config.assigned_view_id, move |view| {
                Message::AssignView(id, view)
            }),
        ]),
    );
    let size = section(
        "Size",
        field_grid(vec![
            field(
                "Preset",
                row![
                    preset("4K", Message::Preset4K(id)),
                    preset("1440p", Message::Preset1440p(id)),
                    preset("1080p", Message::Preset1080p(id)),
                ]
                .spacing(LABEL_SPACING),
            ),
            pair_field(
                "Size",
                ["Width", "Height"],
                (&config.draft_width, move |width| Message::Width(id, width)),
                (&config.draft_height, move |height| Message::Height(id, height)),
                None,
            ),
            pair_field(
                "Smallest",
                ["Any width", "Any height"],
                (&config.draft_min_width, move |width| Message::MinWidth(id, width)),
                (&config.draft_min_height, move |height| Message::MinHeight(id, height)),
                Some(Message::ClearMinSize(id)),
            ),
            pair_field(
                "Largest",
                ["Any width", "Any height"],
                (&config.draft_max_width, move |width| Message::MaxWidth(id, width)),
                (&config.draft_max_height, move |height| Message::MaxHeight(id, height)),
                Some(Message::ClearMaxSize(id)),
            ),
            note("In pixels.").boxed(),
        ]),
    );
    let place = |label, on, message| {
        button(text(label).size(ui::SMALL)).on_press(message).style(button::choice(on))
    };
    let position = section(
        "Position",
        field_grid(vec![
            field(
                "Place",
                row![
                    place(
                        "Default",
                        matches!(settings.position, Position::Default),
                        Message::PositionDefault(id),
                    ),
                    place(
                        "Centered",
                        matches!(settings.position, Position::Centered),
                        Message::PositionCentered(id),
                    ),
                ]
                .spacing(LABEL_SPACING),
            ),
            pair_field(
                "Exact",
                ["From the left", "From the top"],
                (&config.draft_pos_x, move |x| Message::PositionX(id, x)),
                (&config.draft_pos_y, move |y| Message::PositionY(id, y)),
                None,
            ),
            note("In pixels, on the screen.").boxed(),
        ]),
    );
    let behavior = section(
        "Behavior",
        field_grid(vec![
            pick_field(
                "Level",
                LevelChoice::from(settings.level),
                LevelChoice::ALL,
                move |level| Message::SetLevel(id, level.into()),
            ),
            toggle_field("Maximized", settings.maximized, move |on| Message::Maximized(id, on)),
            toggle_field("Fullscreen", settings.fullscreen, move |on| {
                Message::Fullscreen(id, on)
            }),
            toggle_field("Visible", settings.visible, move |on| Message::Visible(id, on)),
            toggle_field("Resizable", settings.resizable, move |on| Message::Resizable(id, on)),
            toggle_field("Decorations", settings.decorations, move |on| {
                Message::Decorations(id, on)
            }),
            toggle_field("Transparent", settings.transparent, move |on| {
                Message::Transparent(id, on)
            }),
            toggle_field("Closing exits", settings.exit_on_close_request, move |on| {
                Message::ExitOnCloseRequest(id, on)
            }),
        ]),
    );
    let bar = section("Title bar", native_frame_controls(id, window, views));

    [main, size, position, behavior, bar]
}

/// The custom title bar: whether to draw one, and what it looks like.
///
/// Everything below the switch is hidden while it is off — none of it does
/// anything to a platform-decorated window.
fn native_frame_controls<'a>(
    id: window::Id,
    window: &'a Window,
    views: &'a BTreeMap<Uuid, AppView>,
) -> Element<'a, Message> {
    let enable = column![
        toggle_field("Custom", window.config.use_native_frame, move |on| {
            Message::UseNativeFrame(id, on)
        }),
        note(
            "The window draws its own title bar, and still snaps, drags and resizes like any \
             other. The preview shows it.",
        ),
    ]
    .spacing(LABEL_SPACING);

    if !window.config.use_native_frame {
        return enable.boxed();
    }

    let frame = window.config.native_frame;
    let set = move |setting: FrameSetting| Message::NativeFrameSetting(id, setting);

    // The view drawn into the row between the title and the caption controls.
    // Anything with a `view` can go there, so every view in the project is
    // offered; "None" leaves the space empty.
    let title_bar_views: Vec<ViewChoice> = std::iter::once(ViewChoice::none())
        .chain(
            views
                .values()
                .map(|view| ViewChoice::view(view.id, &view.name)),
        )
        .collect();

    let selected_title_bar = title_bar_views
        .iter()
        .find(|choice| choice.id == window.config.title_bar_view_id)
        .copied();

    let content = field_grid(vec![
        field(
            "Contents",
            pick_list(selected_title_bar, title_bar_views, ToString::to_string)
                .on_select(move |choice| Message::TitleBarView(id, choice.id))
                .width(Length::Fill),
        ),
        toggle_field("Show title", frame.show_title, move |on| {
            set(FrameSetting::ShowTitle(on))
        }),
        toggle_field("Caption buttons", frame.caption_buttons, move |on| {
            set(FrameSetting::CaptionButtons(on))
        }),
        field(
            "Bar height",
            float_input(frame.title_bar_height, move |value| {
                set(FrameSetting::TitleBarHeight(value))
            }),
        ),
        field(
            "Caption width",
            float_input(frame.caption_button_width, move |value| {
                set(FrameSetting::CaptionButtonWidth(value))
            }),
        ),
        field(
            "Icon size",
            float_input(frame.window_icon_size, move |value| {
                set(FrameSetting::WindowIconSize(value))
            }),
        ),
        field(
            "Title spacing",
            float_input(frame.title_spacing, move |value| {
                set(FrameSetting::TitleSpacing(value))
            }),
        ),
        field(
            "Title padding",
            float_input(frame.title_padding, move |value| {
                set(FrameSetting::TitlePadding(value))
            }),
        ),
        field(
            "Leading inset",
            float_input(frame.leading_inset, move |value| {
                set(FrameSetting::LeadingInset(value))
            }),
        ),
        toggle_field("Resizable", frame.resizable, move |on| {
            set(FrameSetting::Resizable(on))
        }),
        field(
            "Resize border",
            float_input(frame.resize_border, move |value| {
                set(FrameSetting::ResizeBorder(value))
            }),
        ),
        field(
            "Corner radius",
            float_input(frame.corner_radius, move |value| {
                set(FrameSetting::CornerRadius(value))
            }),
        ),
        toggle_field("Frame border", frame.frame_border, move |on| {
            set(FrameSetting::FrameBorder(on))
        }),
        toggle_field("Client shadow", frame.client_shadow, move |on| {
            set(FrameSetting::ClientShadow(on))
        }),
        // Only the client-side shadow is drawn in this padding, and on Wayland
        // it leaks into tiled and maximized geometry — so it is not offered
        // unless something is using it.
        if frame.client_shadow {
            field(
                "Outer padding",
                float_input(frame.outer_padding, move |value| {
                    set(FrameSetting::OuterPadding(value))
                }),
            )
        } else {
            nothing()
        },
        toggle_field("Native rounding", frame.native_rounding, move |on| {
            set(FrameSetting::NativeRounding(on))
        }),
        toggle_field("Native shadow", frame.native_shadow, move |on| {
            set(FrameSetting::NativeShadow(on))
        }),
    ]);

    column![enable, content].spacing(SECTION_SPACING).boxed()
}

/// A view to pick, or none.
///
/// A pick list needs `Display`, and `Option<Uuid>` has none that reads as a
/// view name, so the name travels with the id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ViewChoice<'a> {
    id: Option<Uuid>,
    name: &'a str,
}

impl<'a> ViewChoice<'a> {
    fn none() -> Self {
        Self {
            id: None,
            name: "None",
        }
    }

    fn view(id: Uuid, name: &'a str) -> Self {
        Self {
            id: Some(id),
            name,
        }
    }
}

impl std::fmt::Display for ViewChoice<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

/// Two numbers that belong together, and a way to have neither.
fn pair_field<'a>(
    label: &'a str,
    hints: [&'a str; 2],
    (first, on_first): (&'a str, impl Fn(String) -> Message + 'a),
    (second, on_second): (&'a str, impl Fn(String) -> Message + 'a),
    clear: Option<Message>,
) -> Element<'a, Message> {
    let clear = clear.map(|message| {
        hint(
            button(icon::x().size(ui::BODY)).style(button::text).padding(6).on_press(message),
            "No limit",
        )
        .boxed()
    });
    field(
        label,
        row![
            text_input(hints[0], first).on_input(on_first).width(Length::Fill),
            text_input(hints[1], second).on_input(on_second).width(Length::Fill),
        ]
        .extend(clear)
        .spacing(LABEL_SPACING)
        .align_y(Alignment::Center),
    )
}

fn view_field<'a>(
    label: &'a str,
    views: &'a BTreeMap<Uuid, AppView>,
    selected: Option<Uuid>,
    on_select: impl Fn(Option<Uuid>) -> Message + 'a,
) -> Element<'a, Message> {
    let options: Vec<_> = std::iter::once(ViewChoice::none())
        .chain(views.values().map(|view| ViewChoice::view(view.id, &view.name)))
        .collect();
    let selected = options.iter().find(|choice| choice.id == selected).copied();
    let selected = selected.unwrap_or(ViewChoice::none());
    pick_field(label, selected, options, move |choice| on_select(choice.id))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelChoice {
    Normal,
    AlwaysOnBottom,
    AlwaysOnTop,
}
impl LevelChoice {
    pub const ALL: &'static [Self] = &[Self::Normal, Self::AlwaysOnBottom, Self::AlwaysOnTop];
}
impl std::fmt::Display for LevelChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LevelChoice::Normal => write!(f, "Normal"),
            LevelChoice::AlwaysOnBottom => write!(f, "Always on Bottom"),
            LevelChoice::AlwaysOnTop => write!(f, "Always on Top"),
        }
    }
}

impl From<LevelChoice> for Level {
    fn from(a: LevelChoice) -> Self {
        match a {
            LevelChoice::Normal => Self::Normal,
            LevelChoice::AlwaysOnBottom => Self::AlwaysOnBottom,
            LevelChoice::AlwaysOnTop => Self::AlwaysOnTop,
        }
    }
}
impl From<Level> for LevelChoice {
    fn from(a: Level) -> Self {
        match a {
            Level::Normal => Self::Normal,
            Level::AlwaysOnBottom => Self::AlwaysOnBottom,
            Level::AlwaysOnTop => Self::AlwaysOnTop,
        }
    }
}
