use iced::Widget as _;
pub mod batch_edit;
pub mod control_styling;
pub mod single_edit;

use crate::code_gen_version_two::events::ViewRefInfo;
use crate::data_structures::properties::messages::*;
use crate::data_structures::properties::properties::*;
use crate::data_structures::types::type_implementations::*;
use crate::data_structures::types::types::*;
use crate::data_structures::widget_hierarchy::WidgetHierarchy;
use crate::enum_builder::{FieldType, TypeSystem};
use crate::design_system::Prop;
use crate::icon;
use crate::icon_lucide;
use crate::ui;
use crate::ui::widget::{
    hint,
    Column, Row, Space, button, checkbox, column, container, pick_list, radio, row, rule, scrollable,
    slider, space, text, text_editor, text_input, toggler, tooltip,
};
use iced::advanced::graphics::core::length::{Bounds, Constraint, Sizing};
use iced::{Alignment, Element, Length, Padding, Theme, padding};
use std::collections::BTreeMap;
use uuid::Uuid;
use widgets::anchor;
use widgets::popover::popover;

use crate::views::design_controls::shows_own_control;
use crate::views::theme_and_stylefn_builder::{CustomThemes, ThemePaneEnum};
use crate::views::widget_tree::Message;
use control_styling::*;

/// Looks up an icon by the family and name stored in a project.
///
/// iced_lucide 0.2 renamed icons from `snake_case` to the upstream
/// `kebab-case`, so a name saved before that migration is normalised before
/// the lookup. Falls back to the replacement glyph when nothing matches.
pub fn stored_icon(family: &str, name: &str) -> icon_lucide::Icon {
    icon::find_in(family, name)
        .or_else(|| icon::find_in(family, &name.replace('_', "-")))
        .unwrap_or(icon_lucide::Icon {
            name: "",
            codepoint: "\u{FFFD}",
            font: iced::Font::DEFAULT,
            family: "",
        })
}

/// The most icons the picker grid draws at once.
///
/// Every family is enabled, which is eighty thousand icons; Nerd Fonts alone is
/// eleven thousand. Building a button for each would stall the frame — so the
/// grid draws a window of this size and *slides* it as you scroll, rather than
/// capping the results and asking for a narrower search. A search matching
/// twenty thousand icons costs the same as one matching sixteen hundred.
const ICON_WINDOW: usize = 1600;

/// How far the window slides each time a scroll reaches one of its ends.
const ICON_STEP: usize = 400;

/// How close to an end counts as asking for the next or previous step.
const ICON_LOAD_MORE_AT: f32 = 0.85;
const ICON_LOAD_BACK_AT: f32 = 0.15;

/// Identifies the grid, so a slide can put the view back where it was.
pub const ICON_GRID_ID: &str = "icon-picker-grid";

/// Reports a slide of one widget's icon grid.
///
/// The same for all three pickers: what moves is the one that is open.
pub fn icon_scroll_handler(
    widget_id: WidgetId,
) -> impl Fn(usize, Option<f32>) -> Message + 'static {
    move |start, snap| Message::IconGridScrolled(widget_id, start, snap)
}

/// Where the window lands after a scroll, and how far to nudge the view back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IconSlide {
    pub start: usize,
    pub snap: Option<f32>,
}

/// Advances or retreats the icon window after a scroll to `offset`.
///
/// Because the window is a fixed size, moving it by `n` icons shifts everything
/// on screen by `n / ICON_WINDOW` of the scrollable's height. Snapping back by
/// that much leaves the icons under the cursor where they were, so a slide
/// reads as ordinary scrolling rather than a jump.
///
/// Separate from the view because a `scrollable::Viewport` cannot be built by
/// hand, and the arithmetic is the part worth testing.
pub fn slide_icon_window(start: usize, total: usize, offset: f32) -> IconSlide {
    if total <= ICON_WINDOW {
        return IconSlide {
            start: 0,
            snap: None,
        };
    }

    let shift = |from: usize, to: usize| {
        let moved = to.abs_diff(from) as f32 / ICON_WINDOW as f32;
        let snapped = if to > from {
            offset - moved
        } else {
            offset + moved
        };

        IconSlide {
            start: to,
            snap: Some(snapped.clamp(0.0, 1.0)),
        }
    };

    let last = total - ICON_WINDOW;

    if offset >= ICON_LOAD_MORE_AT && start < last {
        return shift(start, (start + ICON_STEP).min(last));
    }

    if offset <= ICON_LOAD_BACK_AT && start > 0 {
        return shift(start, start.saturating_sub(ICON_STEP));
    }

    IconSlide { start, snap: None }
}

/// The icon picker: a family selector, a search box, and a grid of hits.
///
/// The three widgets that carry an icon — `text_input`, `combo_box`, and the
/// `icon` widget itself — each have their own property messages, so the two
/// choices a caller owns arrive as closures.
pub fn icon_picker<'a>(
    family: &'a str,
    name: &'a str,
    filter: &'a str,
    window: usize,
    on_family: impl Fn(String) -> Message + 'a,
    on_filter: impl Fn(String) -> Message + 'a,
    on_scroll: impl Fn(usize, Option<f32>) -> Message + 'a,
    on_select: impl Fn(String, String, u32) -> Message + 'a,
) -> Element<'a, Message> {
    let needle = filter.to_lowercase();

    let matches = icon::in_family(family)
        .filter(|icon| needle.is_empty() || icon.name.contains(needle.as_str()));

    let total = matches.clone().count();

    // Clamped rather than trusted: the window is left where it was when the
    // family changes, and the new family may hold fewer icons than that.
    let start = window.min(total.saturating_sub(ICON_WINDOW));

    let icon_buttons: Vec<Element<'a, Message>> = matches
        .skip(start)
        .take(ICON_WINDOW)
        .map(|icon| {
            hint(
                button(icon_lucide::render(*icon))
                    .on_press(on_select(
                        icon.family.to_string(),
                        icon.name.to_string(),
                        icon::codepoint_of(*icon),
                    ))
                    .style(button::text),
                icon.name,
            )
            .position(tooltip::Position::Top)
            .boxed()
        })
        .collect();

    let families: Vec<&'static str> = icon_lucide::FAMILIES
        .iter()
        .map(|family| family.name)
        .collect();

    let selected_family = icon_lucide::FAMILIES
        .iter()
        .find(|candidate| candidate.id == family)
        .map(|family| family.name);

    let family_picker = pick_list(selected_family, families, ToString::to_string)
        .on_select(move |label| {
            let id = icon_lucide::FAMILIES
                .iter()
                .find(|family| family.name == label)
                .map_or("lucide", |family| family.id);

            on_family(id.to_string())
        })
        .width(Length::Fill);

    let search = text_input("Search icons\u{2026}", filter).on_input(on_filter);

    // The window slides rather than capping, so this says where you are in the
    // results rather than what was thrown away.
    let shown = ICON_WINDOW.min(total.saturating_sub(start));

    let tally = if total > ICON_WINDOW {
        format!("{}\u{2013}{} of {total} icons", start + 1, start + shown)
    } else {
        format!("{total} icons")
    };

    let picker_content = column![
        container(column![family_picker, search].spacing(4))
            .padding(padding::horizontal(5.0).top(5.0)),
        container(text(tally).size(LABEL_SIZE)).padding(padding::horizontal(5.0)),
        scrollable(
            Row::with_children(icon_buttons)
                .spacing(4)
                .padding(padding::all(10.0).right(10.0 + SCROLLBAR_GUTTER))
                .wrap(),
        )
        .id(iced::advanced::widget::Id::new(ICON_GRID_ID))
        // Where the window should land is worked out here, because this is
        // where the result count is known — the handler only has the viewport.
        .on_scroll(move |viewport| {
            let slide = slide_icon_window(start, total, viewport.viewport.relative_offset().y);

            on_scroll(slide.start, slide.snap)
        }),
    ]
    .spacing(4);

    let trigger = row![
        icon_lucide::render(stored_icon(family, name)).size(ui::TITLE),
        text(name),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    popover(trigger, container(picker_content).width(650).height(450))
        .side(anchor::Side::Right)
        .align(anchor::Align::Start)
        .gap(5.0)
        .max_width(650.0)
        .dismiss_on_outside_press(true)
        .boxed()
}

pub fn container_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
    view_id: Uuid,
    views: &'a BTreeMap<Uuid, AppView>,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;
    let own = |prop| shows_own_control(h.looks(), widget, prop);

    let content = column![
        if h.looks().moon().is_some() {
            nothing()
        } else {
            custom_style_picker(custom_styles, widget_id, props, ThemePaneEnum::Container, own(Prop::Style))
        },
        if h.looks().moon().is_some() {
            nothing()
        } else {
            conditional_style_section(
                widget_id,
                props,
                theme,
                view_id,
                h.root(),
                views,
                type_system
            )
        },
        section(
            "Alignment",
            column![
                field_grid(vec![
                    pick_field(
                        "Mode",
                        props.container_sizing_mode,
                        vec![
                            ContainerSizingMode::Manual,
                            ContainerSizingMode::CenterX,
                            ContainerSizingMode::CenterY,
                            ContainerSizingMode::Center,
                        ],
                        move |mode| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::ContainerSizingMode(mode),
                        ),
                    ),
                    // The alignment pick lists belong to Manual mode: the
                    // centring modes do this themselves.
                    if matches!(props.container_sizing_mode, ContainerSizingMode::Manual) {
                        pick_field(
                            "Align X",
                            props.align_x,
                            vec![
                                ContainerAlignX::Left,
                                ContainerAlignX::Center,
                                ContainerAlignX::Right,
                            ],
                            move |v| Message::PropertyChanged(
                                widget_id,
                                PropertyChange::AlignX(v)
                            ),
                        )
                    } else {
                        nothing()
                    },
                    if matches!(props.container_sizing_mode, ContainerSizingMode::Manual) {
                        pick_field(
                            "Align Y",
                            props.align_y,
                            vec![
                                ContainerAlignY::Top,
                                ContainerAlignY::Center,
                                ContainerAlignY::Bottom,
                            ],
                            move |v| Message::PropertyChanged(
                                widget_id,
                                PropertyChange::AlignY(v)
                            ),
                        )
                    } else {
                        nothing()
                    },
                ]),
                note(match props.container_sizing_mode {
                    ContainerSizingMode::Manual => "Width, height and alignment are set one by one.",
                    ContainerSizingMode::CenterX => "Centers what is inside from left to right. The height follows it.",
                    ContainerSizingMode::CenterY => "Centers what is inside from top to bottom. The width follows it.",
                    ContainerSizingMode::Center => "Centers what is inside both ways, at one size.",
                }),
            ]
            .spacing(LABEL_SPACING),
        ),
        // Size Controls - conditional based on mode
        match props.container_sizing_mode {
            ContainerSizingMode::Manual => {
                // Regular width/height controls
                size_controls_scrollable_aware(
                    props.width,
                    move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
                    props.height,
                    move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
                    h,
                    widget_id,
                )
            }
            mode => {
                let (label, is_height) = match mode {
                    ContainerSizingMode::CenterX => ("Width", false),
                    ContainerSizingMode::CenterY => ("Height", true),
                    _ => ("Size", false),
                };
                section(
                    "Size",
                    length_picker_scrollable_aware(
                        label,
                        props.container_center_length,
                        move |l| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::ContainerCenterLength(l)
                        ),
                        h,
                        widget_id,
                        is_height,
                    ),
                )
            }
        },
        // Padding Controls
        if own(Prop::PadY) || own(Prop::PadX) {
            padding_controls(props.padding, widget_id, props.padding_mode, theme)
        } else {
            nothing()
        },
        advanced_section_with(widget_id, props, theme, own(Prop::MaxWidth)),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn row_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;
    let own = |prop| shows_own_control(h.looks(), widget, prop);

    let content = column![
        section(
            "Layout",
            field_grid(vec![
                field(
                    "Wrapping",
                    row![
                        toggler(props.is_wrapping_row).on_toggle(move |v| {
                            Message::PropertyChanged(widget_id, PropertyChange::IsWrappingRow(v))
                        }),
                        information(theme, "Items wrap onto a new line when the row runs out"),
                    ]
                    .spacing(LABEL_SPACING)
                    .align_y(Alignment::Center),
                ),
                if own(Prop::Spacing) {
                    slider_field("Spacing", 0.0..=50.0, props.spacing, move |v| {
                        Message::PropertyChanged(widget_id, PropertyChange::Spacing(v))
                    })
                } else {
                    nothing()
                },
                // A wrapping row aligns its lines; a plain one aligns its
                // children across the axis it does not lay out along.
                if props.is_wrapping_row {
                    toggle_field(
                        "Match spacing",
                        props.match_horizontal_spacing,
                        move |use_same| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::WrappingSpacingMatchToggle(use_same),
                        ),
                    )
                } else {
                    nothing()
                },
                if props.is_wrapping_row && props.match_horizontal_spacing {
                    slider_field(
                        "Line spacing",
                        0.0..=50.0,
                        props.wrapping_vertical_spacing,
                        move |v| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::WrappingVerticalSpacing(v),
                        ),
                    )
                } else {
                    nothing()
                },
                if props.is_wrapping_row {
                    pick_field(
                        "Align lines",
                        props.wrapping_align_x,
                        vec![
                            ContainerAlignX::Left,
                            ContainerAlignX::Center,
                            ContainerAlignX::Right,
                        ],
                        move |align| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::WrappingAlignX(align),
                        ),
                    )
                } else if !own(Prop::Align) {
                    nothing()
                } else {
                    pick_field(
                        "Align children",
                        AlignmentXOption::from_alignment(props.align_items),
                        vec![
                            AlignmentXOption::Start,
                            AlignmentXOption::Center,
                            AlignmentXOption::End,
                        ],
                        move |sel| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::AlignItems(sel.to_alignment()),
                        ),
                    )
                },
            ]),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
        padding_controls(props.padding, widget_id, props.padding_mode, theme,),
        advanced_section(widget_id, props, theme),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn column_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;
    let own = |prop| shows_own_control(h.looks(), widget, prop);

    let content = column![
        section(
            "Layout",
            field_grid(vec![
                if own(Prop::Spacing) {
                    slider_field("Spacing", 0.0..=50.0, props.spacing, move |v| {
                        Message::PropertyChanged(widget_id, PropertyChange::Spacing(v))
                    })
                } else {
                    nothing()
                },
                if !own(Prop::Align) { nothing() } else { pick_field(
                    "Align children",
                    AlignmentXOption::from_alignment(props.align_items),
                    vec![
                        AlignmentXOption::Start,
                        AlignmentXOption::Center,
                        AlignmentXOption::End,
                    ],
                    move |sel| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::AlignItems(sel.to_alignment()),
                    ),
                ) },
            ]),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
        padding_controls(props.padding, widget_id, props.padding_mode, theme,),
        advanced_section(widget_id, props, theme),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn button_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
    views: &'a BTreeMap<Uuid, AppView>,
    view_id: Uuid,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;
    let own = |prop| shows_own_control(h.looks(), widget, prop);

    // Determine which handler is currently selected
    let selected_handler = if props.button_on_press_enabled {
        0
    } else if props.button_on_press_with_enabled {
        1
    } else if props.button_on_press_maybe_enabled {
        2
    } else {
        3 // None selected
    };

    let has_child = !widget.children.is_empty();

    let content =
        column![
        section(
            "Button",
            column![
                field_grid(vec![
                    text_field("Text", "Text", &props.text_content, move |v| {
                        Message::PropertyChanged(widget_id, PropertyChange::TextContent(v))
                    }),
                    if own(Prop::TextSize) {
                        slider_field("Text size", 8.0..=72.0, props.text_size, move |v| {
                            Message::PropertyChanged(widget_id, PropertyChange::TextSize(v))
                        })
                    } else {
                        nothing()
                    },
                ]),
                has_child.then(|| note("The widget inside the button is shown instead of the text.")),
            ]
            .spacing(LABEL_SPACING),
        ),
        if h.looks().moon().is_some() {
            nothing()
        } else {
            custom_style_picker(custom_styles, widget_id, props, ThemePaneEnum::Button, own(Prop::Style))
        },
        if h.looks().moon().is_some() {
            nothing()
        } else {
            conditional_style_section(widget_id, props, theme, view_id, h.root(), views, type_system)
        },
        section("Events", column![
            with_event_info(
                radio(
                    "None (button disabled)",
                    3,
                    Some(selected_handler),
                    move |_| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ButtonPressHandler(OnHandler::None)
                    )
                )
                .boxed(),
                theme,
                "Button will not respond to clicks",
            ),
            with_event_info(
                radio("on_press", 0, Some(selected_handler), move |_| {
                    Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ButtonPressHandler(OnHandler::OnAction),
                    )
                })
                .boxed(),
                theme,
                "Direct message dispatch - use when the action is always the same",
            ),
            with_event_info(
                radio("on_press_with", 1, Some(selected_handler), move |_| {
                    Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ButtonPressHandler(OnHandler::OnActionWith),
                    )
                })
                .boxed(),
                theme,
                "Closure returns the action - use when the action depends on runtime data",
            ),
            with_event_info(
                radio("on_press_maybe", 2, Some(selected_handler), move |_| {
                    Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ButtonPressHandler(OnHandler::OnActionMaybe),
                    )
                })
                .boxed(),
                theme,
                "Optional action - use when the button should only be enabled in certain states",
            ),
        ].spacing(LABEL_SPACING)),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
        if own(Prop::PadY) || own(Prop::PadX) {
            padding_controls(props.padding, widget_id, props.padding_mode, theme)
        } else {
            nothing()
        },
        advanced_section(widget_id, props, theme),
    ]
        .spacing(MAIN_SPACING)
        .boxed();

    content
}

pub fn text_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;
    let own = |prop| shows_own_control(h.looks(), widget, prop);
    let around = h.find_parent_id(widget_id).and_then(|id| h.get_widget_by_id(id));
    if around.is_some_and(|around| around.widget_type == WidgetType::RichText) {
        return piece_controls(widget, own(Prop::TextSize), own(Prop::Style));
    }

    let content = column![
        section(
            "Text",
            field_grid(vec![
                text_field("Content", "Total: {self.total}", &props.text_content, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::TextContent(v))
                }),
                if own(Prop::TextSize) {
                    slider_field("Font size", 8.0..=72.0, props.text_size, move |v| {
                        Message::PropertyChanged(widget_id, PropertyChange::TextSize(v))
                    })
                } else {
                    nothing()
                },
                pick_field(
                    "Font",
                    props.font,
                    vec![FontType::Default, FontType::Monospace],
                    move |v| Message::PropertyChanged(widget_id, PropertyChange::Font(v)),
                ),
                if own(Prop::Style) {
                    field(
                        "Color",
                        color_hex_input(&props.draft_text_color, move |c| {
                            Message::PropertyChanged(widget_id, PropertyChange::DraftTextColor(c))
                        }),
                    )
                } else {
                    nothing()
                },
                pick_field(
                    "Wrapping",
                    TextWrapping::from(props.wrap),
                    vec![
                        TextWrapping::None,
                        TextWrapping::Word,
                        TextWrapping::Glyph,
                        TextWrapping::WordOrGlyph,
                    ],
                    move |w| Message::PropertyChanged(widget_id, PropertyChange::TextWrap(w)),
                ),
                pick_field(
                    "Shaping",
                    TextShaping::from(props.shaping),
                    vec![TextShaping::Basic, TextShaping::Advanced, TextShaping::Auto],
                    move |s| Message::PropertyChanged(widget_id, PropertyChange::TextShaping(s)),
                ),
                // Relative line height runs in hundredths, which the shared
                // whole-number readout would round away.
                field(
                    "Line height",
                    row![
                        slider(
                            0.8..=2.0,
                            match props.line_height {
                                text::LineHeight::Relative(v) => v,
                                _ => 1.0,
                            },
                            move |v| Message::PropertyChanged(
                                widget_id,
                                PropertyChange::TextLineHeight(text::LineHeight::Relative(
                                    (v * 100.0).round() / 100.0,
                                )),
                            ),
                        )
                        .step(0.05)
                        .width(Length::Fill),
                        text(match props.line_height {
                            text::LineHeight::Relative(v) => format!("{v:.2}"),
                            _ => "1.00".into(),
                        })
                        .size(LABEL_SIZE)
                        .width(50),
                    ]
                    .spacing(LABEL_SPACING)
                    .align_y(Alignment::Center),
                ),
                pick_field(
                    "Align X",
                    AlignText::from(props.text_align_x),
                    vec![
                        AlignText::Default,
                        AlignText::Left,
                        AlignText::Center,
                        AlignText::Right,
                        AlignText::Justified,
                    ],
                    move |a| Message::PropertyChanged(widget_id, PropertyChange::TextAlignX(a)),
                ),
                pick_field(
                    "Align Y",
                    AlignmentYOption::from(props.text_align_y),
                    vec![
                        AlignmentYOption::Top,
                        AlignmentYOption::Center,
                        AlignmentYOption::Bottom,
                    ],
                    move |a| Message::PropertyChanged(widget_id, PropertyChange::TextAlignY(a)),
                ),
            ]),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn text_input_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    _type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;
    let own = |prop| shows_own_control(h.looks(), widget, prop);

    let content = column![
        if own(Prop::Style) {
            named_style_picker(
                custom_styles,
                widget_id,
                "Style",
                props.custom_style_name.clone(),
                ThemePaneEnum::TextInput,
                PropertyChange::CustomStyle,
            )
        } else {
            nothing()
        },
        section(
            "Field",
            field_grid(vec![
                text_field(
                    "Placeholder",
                    "Placeholder",
                    &props.text_input_placeholder,
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::TextInputPlaceholder(v),
                    ),
                ),
                text_field(
                    "Starts with",
                    "Nothing",
                    &props.text_input_value,
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::TextInputValue(v),
                    ),
                ),
                if own(Prop::TextSize) {
                    slider_field("Font size", 8.0..=32.0, props.text_size, move |v| {
                        Message::PropertyChanged(widget_id, PropertyChange::TextSize(v))
                    })
                } else {
                    nothing()
                },
                pick_field(
                    "Font",
                    props.text_input_font,
                    vec![FontType::Default, FontType::Monospace],
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::TextInputFont(v.into()),
                    ),
                ),
                pick_field(
                    "Align X",
                    props.text_input_alignment,
                    vec![
                        ContainerAlignX::Left,
                        ContainerAlignX::Center,
                        ContainerAlignX::Right,
                    ],
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::TextInputAlignment(v),
                    ),
                ),
                toggle_field("Secure (password)", props.is_secure, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::IsSecure(v))
                }),
            ]),
        ),
        section("Events", column![
            event_name_row(theme, "on_input", "Fires whenever the text value changes"),
            event_checkbox_row(
                theme,
                props.text_input_on_submit,
                "on_submit",
                "Fires when the user submits the field, usually by pressing Enter",
                move |v| Message::PropertyChanged(widget_id, PropertyChange::TextInputOnSubmit(v)),
            ),
            event_checkbox_row(
                theme,
                props.text_input_on_paste,
                "on_paste",
                "Fires when text is pasted into the field",
                move |v| Message::PropertyChanged(widget_id, PropertyChange::TextInputOnPaste(v)),
            ),
        ].spacing(LABEL_SPACING)),
        {
            // Icon section
            let picker = icon_picker(
                &props.text_input_icon_family,
                &props.text_input_icon_name,
                &props.text_input_icon_picker_filter,
                props.icon_picker_window,
                move |family| {
                    Message::PropertyChanged(
                        widget_id,
                        PropertyChange::TextInputIconFamily(family),
                    )
                },
                move |v| {
                    Message::PropertyChanged(
                        widget_id,
                        PropertyChange::TextInputIconPickerFilter(v),
                    )
                },
                icon_scroll_handler(widget_id),
                move |family, name, codepoint| {
                    Message::PropertyChanged(
                        widget_id,
                        PropertyChange::TextInputIconSelected(family, name, codepoint),
                    )
                },
            );

            section(
                "Icon",
                column![
                    checkbox(props.text_input_icon_enabled)
                        .label("Show an icon")
                        .on_toggle(move |v| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::TextInputIconEnabled(v)
                        )),
                    if props.text_input_icon_enabled {
                        field_grid(vec![
                            field("Icon", picker),
                            pick_field(
                                "Side",
                                props.text_input_icon_side,
                                vec![TextInputIconSide::Left, TextInputIconSide::Right],
                                move |v| Message::PropertyChanged(
                                    widget_id,
                                    PropertyChange::TextInputIconSide(v),
                                ),
                            ),
                            // Zero means "take the field's own size", which a
                            // bare number would not say.
                            field(
                                "Size",
                                row![
                                    slider(0.0..=64.0, props.text_input_icon_size, move |v| {
                                        Message::PropertyChanged(
                                            widget_id,
                                            PropertyChange::TextInputIconSize(v),
                                        )
                                    })
                                    .step(1.0)
                                    .width(Length::Fill),
                                    text(if props.text_input_icon_size > 0.0 {
                                        format!("{:.0}", props.text_input_icon_size)
                                    } else {
                                        "auto".to_string()
                                    })
                                    .size(LABEL_SIZE)
                                    .width(50),
                                ]
                                .spacing(LABEL_SPACING)
                                .align_y(Alignment::Center),
                            ),
                            slider_field(
                                "Spacing",
                                0.0..=30.0,
                                props.text_input_icon_spacing,
                                move |v| Message::PropertyChanged(
                                    widget_id,
                                    PropertyChange::TextInputIconSpacing(v),
                                ),
                            ),
                        ])
                    } else {
                        nothing()
                    },
                ]
                .spacing(SECTION_SPACING),
            )
        },
        if own(Prop::PadY) || own(Prop::PadX) {
            padding_controls(props.padding, widget_id, props.padding_mode, theme)
        } else {
            nothing()
        },
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn text_editor_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    _type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
    _views: &'a BTreeMap<Uuid, AppView>,
    _view_id: Uuid,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    let mut editor = text_editor(&props.text_editor_content)
        .placeholder(&props.text_editor_placeholder)
        .on_action(move |action| {
            Message::PropertyChanged(widget_id, PropertyChange::TextEditorContent(action))
        })
        .height(Length::Fixed(180.0))
        .width(350.0)
        .size(props.text_editor_size)
        .padding(props.text_editor_padding)
        .wrapping(props.text_editor_wrapping);

    if props.text_editor_font != FontType::Default {
        editor = editor.font(props.text_editor_font);
    }

    if props.text_editor_line_height != text::LineHeight::default() {
        editor = editor.line_height(props.text_editor_line_height);
    }

    let content = column![
        custom_style_picker(custom_styles, widget_id, props, ThemePaneEnum::TextEditor, true),
        section(
            "Editor",
            column![
                field_grid(vec![
                    text_field(
                        "Placeholder",
                        "Placeholder",
                        &props.text_editor_placeholder,
                        move |value| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::TextEditorPlaceholder(value),
                        ),
                    ),
                    slider_field("Font size", 8.0..=32.0, props.text_editor_size, move |value| {
                        Message::PropertyChanged(widget_id, PropertyChange::TextEditorSize(value))
                    }),
                    slider_field(
                        "Padding",
                        0.0..=30.0,
                        props.text_editor_padding,
                        move |value| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::TextEditorPadding(value),
                        ),
                    ),
                    pick_field(
                        "Font",
                        props.text_editor_font,
                        vec![FontType::Default, FontType::Monospace],
                        move |font| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::TextEditorFont(font),
                        ),
                    ),
                    pick_field(
                        "Wrapping",
                        TextWrapping::from(props.text_editor_wrapping),
                        vec![
                            TextWrapping::None,
                            TextWrapping::Word,
                            TextWrapping::Glyph,
                            TextWrapping::WordOrGlyph,
                        ],
                        move |wrapping| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::TextEditorWrapping(wrapping),
                        ),
                    ),
                    // Relative line height runs in hundredths.
                    field(
                        "Line height",
                        row![
                            slider(
                                0.8..=2.0,
                                match props.text_editor_line_height {
                                    text::LineHeight::Relative(value) => value,
                                    _ => 1.0,
                                },
                                move |value| Message::PropertyChanged(
                                    widget_id,
                                    PropertyChange::TextEditorLineHeight(
                                        text::LineHeight::Relative(
                                            (value * 100.0).round() / 100.0,
                                        ),
                                    ),
                                ),
                            )
                            .step(0.05)
                            .width(Length::Fill),
                            text(match props.text_editor_line_height {
                                text::LineHeight::Relative(value) => format!("{value:.2}"),
                                _ => "1.00".into(),
                            })
                            .size(LABEL_SIZE)
                            .width(50),
                        ]
                        .spacing(LABEL_SPACING)
                        .align_y(Alignment::Center),
                    ),
                ]),
                // The editor itself is full width: it is the content, not a
                // setting, and a grid cell would make it unusable.
                column![text("Content").size(LABEL_SIZE), editor].spacing(LABEL_SPACING),
            ]
            .spacing(SECTION_SPACING),
        ),
        section("Events", column![
            event_name_row(
                theme,
                "on_edit",
                "Fires when the editor content changes and exposes the full text as `text`.",
            ),
        ].spacing(LABEL_SPACING)),
        size_controls_scrollable_aware(
            props.width,
            move |length| Message::PropertyChanged(widget_id, PropertyChange::Width(length)),
            props.height,
            move |length| Message::PropertyChanged(widget_id, PropertyChange::Height(length)),
            h,
            widget_id,
        ),
        advanced_section(widget_id, props, theme),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn checkbox_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
    views: &'a BTreeMap<Uuid, AppView>,
    view_id: Uuid,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;
    let own = |prop| shows_own_control(h.looks(), widget, prop);

    let content = column![
        if h.looks().moon().is_none() {
            custom_style_picker(custom_styles, widget_id, props, ThemePaneEnum::Checkbox, own(Prop::Style))
        } else {
            nothing()
        },
        // One of iced's styles or another, which is not a choice elsewhere.
        if h.looks().moon().is_none() {
            conditional_style_section(
                widget_id,
                props,
                theme,
                view_id,
                h.root(),
                views,
                type_system,
            )
        } else {
            nothing()
        },
        section(
            "Checkbox",
            field_grid(vec![
                text_field("Label", "Label", &props.checkbox_label, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::CheckboxLabel(v))
                }),
                if own(Prop::TextSize) {
                    slider_field("Font size", 8.0..=32.0, props.text_size, move |v| {
                        Message::PropertyChanged(widget_id, PropertyChange::TextSize(v))
                    })
                } else {
                    nothing()
                },
                slider_field("Box size", 12.0..=40.0, props.checkbox_size, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::CheckboxSize(v))
                }),
                slider_field("Label spacing", 0.0..=30.0, props.checkbox_spacing, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::CheckboxSpacing(v))
                }),
                toggle_field("Checked", props.checkbox_checked, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::CheckboxChecked(v))
                }),
            ]),
        ),
        section(
            "Events",
            event_name_row(
                theme,
                "on_toggle",
                "Fires when the checkbox checked state changes",
            ),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn toggler_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
    views: &'a BTreeMap<Uuid, AppView>,
    view_id: Uuid,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    let content = column![
        // Moonveil's own there, with the styles the design section lists.
        if h.looks().moon().is_none() {
            column![
                custom_style_picker(custom_styles, widget_id, props, ThemePaneEnum::Toggler, true),
                conditional_style_section(
                    widget_id,
                    props,
                    theme,
                    view_id,
                    h.root(),
                    views,
                    type_system
                ),
            ]
            .spacing(MAIN_SPACING)
            .boxed()
        } else {
            nothing()
        },
        section(
            "Toggler",
            field_grid(vec![
                text_field("Label", "Label", &props.toggler_label, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::TogglerLabel(v))
                }),
                slider_field("Size", 12.0..=40.0, props.toggler_size, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::TogglerSize(v))
                }),
                slider_field("Label spacing", 0.0..=30.0, props.toggler_spacing, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::TogglerSpacing(v))
                }),
                toggle_field("Active", props.toggler_active, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::TogglerActive(v))
                }),
            ]),
        ),
        section(
            "Events",
            event_name_row(theme, "on_toggle", "Fires when the toggler switches on or off"),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn radio_controls<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
    views: &'a BTreeMap<Uuid, AppView>,
    view_id: Uuid,
) -> Element<'a, Message> {
    let widget = hierarchy.get_widget_by_id(widget_id).unwrap();
    let props = &widget.properties;

    let content = column![
        custom_style_picker(custom_styles, widget_id, props, ThemePaneEnum::Radio, true),
        conditional_style_section(
            widget_id,
            props,
            theme,
            view_id,
            hierarchy.root(),
            views,
            type_system,
        ),
        section(
            "Radio",
            field_grid(vec![
                text_field("Label", "Label", &props.radio_label, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::RadioLabel(v))
                }),
                slider_field("Size", 12.0..=40.0, props.radio_size, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::RadioSize(v))
                }),
                slider_field("Label spacing", 0.0..=30.0, props.radio_spacing, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::RadioSpacing(v))
                }),
            ]),
        ),
        section(
            "Options",
            column![
                options_list(&props.radio_options, true, move |options| {
                    Message::PropertyChanged(widget_id, PropertyChange::RadioOptions(options))
                }),
                field(
                    "Default",
                    pick_list(
                        props.radio_options.get(props.radio_selected_index).cloned(),
                        props.radio_options.clone(),
                        ToString::to_string,
                    )
                    .on_select(move |selected| {
                        let at = props.radio_options.iter().position(|it| *it == selected);
                        Message::PropertyChanged(
                            widget_id,
                            PropertyChange::RadioSelectedIndex(at.unwrap_or(0)),
                        )
                    })
                    .width(Length::Fill),
                ),
            ]
            .spacing(SECTION_SPACING),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            hierarchy,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

/// What a pick list says when its options are typed in.
const OWN_OPTIONS: &str = "A list of its own";
/// What a combo box says when they are an enum's.
const FROM_ENUM: &str = "An enum";

/// Options that are typed in: one to a line, and a way to add another.
fn options_list<'a>(
    options: &'a [String],
    keeps_one: bool,
    on_change: impl Fn(Vec<String>) -> Message + Copy + 'a,
) -> Element<'a, Message> {
    let lines = options.iter().enumerate().map(|(at, option)| {
        let remove = (!keeps_one || options.len() > 1).then(|| {
            let mut left = options.to_vec();
            left.remove(at);
            on_change(left)
        });
        row![
            text_input(format!("Option {}", at + 1), option)
                .on_input(move |typed| {
                    let mut next = options.to_vec();
                    next[at] = typed;
                    on_change(next)
                })
                .width(Length::Fill),
            button(icon::x().size(ui::BODY)).style(button::text).padding(6).on_press_maybe(remove),
        ]
        .spacing(LABEL_SPACING)
        .align_y(Alignment::Center)
        .boxed()
    });
    let mut more = options.to_vec();
    more.push(format!("Option {}", options.len() + 1));

    column(lines)
        .push(
            button(text("Add an option"))
                .style(button::secondary)
                .on_press(on_change(more))
                .boxed(),
        )
        .spacing(FIELD_SPACING)
        .boxed()
}

/// The rows of a table as something to choose from.
fn rows_of(def: &crate::enum_builder::StructDef) -> String {
    format!("Rows of {}", def.name)
}

pub fn picklist_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
    views: &'a BTreeMap<Uuid, AppView>,
    view_id: Uuid,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;
    let own = |prop| shows_own_control(h.looks(), widget, prop);

    let content = column![
        if h.looks().moon().is_none() {
            custom_style_picker(custom_styles, widget_id, props, ThemePaneEnum::Picklist, own(Prop::Style))
        } else {
            nothing()
        },
        // One of iced's styles or another, which is not a choice elsewhere.
        if h.looks().moon().is_none() {
            conditional_style_section(
                widget_id,
                props,
                theme,
                view_id,
                h.root(),
                views,
                type_system,
            )
        } else {
            nothing()
        },
        if h.looks().moon().is_none() {
            named_style_picker(
                custom_styles,
                widget_id,
                "Menu",
                props.menu_style_name.clone(),
                ThemePaneEnum::Menu,
                PropertyChange::MenuStyle,
            )
        } else {
            nothing()
        },
        section(
            "Pick list",
            field_grid(vec![
                text_field(
                    "Placeholder",
                    "Placeholder",
                    &props.picklist_placeholder,
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::PickListPlaceholder(v),
                    ),
                ),
                if own(Prop::TextSize) {
                    slider_field("Font size", 8.0..=32.0, props.text_size, move |v| {
                        Message::PropertyChanged(widget_id, PropertyChange::TextSize(v))
                    })
                } else {
                    nothing()
                },
                field(
                    "Default selection",
                    pick_list(
                        props.picklist_selected.clone(),
                        props.picklist_options(type_system),
                        ToString::to_string,
                    )
                    .on_select(move |selection| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::PickListSelected(Some(selection)),
                    ))
                    .width(Length::Fill),
                ),
            ]),
        ),
        section(
            "Options",
            column![
                pick_field(
                    "Options from",
                    props
                        .referenced_enum
                        .and_then(|id| type_system.get_enum(id))
                        .map(|def| def.name.clone())
                        .or(props.picklist_linked.and_then(|id| type_system.get_struct(id)).map(rows_of))
                        .unwrap_or(OWN_OPTIONS.to_string()),
                    std::iter::once(OWN_OPTIONS.to_string())
                        .chain(type_system.enum_names())
                        .chain(type_system.linked().iter().filter_map(|id| type_system.get_struct(*id)).map(rows_of))
                        .collect::<Vec<_>>(),
                    move |name| {
                        let linked = type_system.linked().into_iter().find(|id| {
                            type_system.get_struct(*id).is_some_and(|def| rows_of(def) == name)
                        });
                        if let Some(id) = linked {
                            return Message::PropertyChanged(widget_id, PropertyChange::PickListLinked(id));
                        }
                        let id = type_system.get_enum_by_name(&name).map(|def| def.id);
                        Message::PropertyChanged(widget_id, PropertyChange::PickListEnum(id))
                    },
                ),
                if props.referenced_enum.is_some() || props.picklist_linked.is_some() {
                    nothing()
                } else {
                    options_list(&props.picklist_options, false, move |options| {
                        Message::PropertyChanged(
                            widget_id,
                            PropertyChange::PickListOptions(options),
                        )
                    })
                },
            ]
            .spacing(SECTION_SPACING),
        ),
        section("Events", column![
            event_name_row(theme, "on_select", "Fires when the user picks an option"),
        ].spacing(LABEL_SPACING)),
        if own(Prop::PadY) || own(Prop::PadX) {
            padding_controls(props.padding, widget_id, props.padding_mode, theme)
        } else {
            nothing()
        },
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn slider_controls<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
    views: &'a BTreeMap<Uuid, AppView>,
    view_id: Uuid,
) -> Element<'a, Message> {
    let widget = hierarchy.get_widget_by_id(widget_id).unwrap();
    let props = &widget.properties;

    let min_str = format!("{:.3}", props.slider_min);
    let max_str = format!("{:.3}", props.slider_max);
    let step_str = format!("{:.3}", props.slider_step);
    let slider_height = format!("{:.0}", props.slider_height);

    let content = column![
        // Moonveil's own there, with the styles the design section lists.
        if hierarchy.looks().moon().is_none() {
            column![
                custom_style_picker(custom_styles, widget_id, props, ThemePaneEnum::Slider, true),
                conditional_style_section(
                    widget_id,
                    props,
                    theme,
                    view_id,
                    hierarchy.root(),
                    views,
                    type_system,
                ),
            ]
            .spacing(MAIN_SPACING)
            .boxed()
        } else {
            nothing()
        },
        section(
            "Range",
            field_grid(vec![
                text_field("Min", "min", min_str, move |s| {
                    let v = parse_f32(&s, props.slider_min);
                    Message::PropertyChanged(widget_id, PropertyChange::SliderMin(v))
                }),
                text_field("Max", "max", max_str, move |s| {
                    let v = parse_f32(&s, props.slider_max);
                    Message::PropertyChanged(widget_id, PropertyChange::SliderMax(v))
                }),
                text_field("Step", "step", step_str, move |s| {
                    let v = parse_f32(&s, props.slider_step.max(0.000_001));
                    Message::PropertyChanged(
                        widget_id,
                        PropertyChange::SliderStep(v.max(0.000_001)),
                    )
                }),
                // Not `slider_field`: the range and step are the project's, and
                // a value of 0.001 wants more than the whole numbers that
                // readout shows.
                field(
                    "Value",
                    row![
                        slider(
                            props.slider_min..=props.slider_max,
                            props.slider_value,
                            move |val| Message::PropertyChanged(
                                widget_id,
                                PropertyChange::SliderValue(val)
                            ),
                        )
                        .step(props.slider_step.max(0.000_001))
                        .width(Length::Fill),
                        text(format!("{:.3}", props.slider_value))
                            .size(LABEL_SIZE)
                            .width(50),
                    ]
                    .spacing(LABEL_SPACING)
                    .align_y(Alignment::Center),
                ),
            ]),
        ),
        section(
            "Events",
            event_name_row(theme, "on_change", "Fires whenever the slider value changes"),
        ),
        section(
            "Size",
            column![
                length_picker_scrollable_aware(
                    "Width (Length)",
                    props.width,
                    move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
                    hierarchy,
                    widget_id,
                    false
                ),
                field_grid(vec![text_field(
                    "Height (thickness)",
                    "px",
                    slider_height,
                    move |s| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::SliderHeight(parse_f32(&s, props.slider_height)),
                    ),
                )]),
            ]
            .spacing(SECTION_SPACING),
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn vertical_slider_controls<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
    views: &'a BTreeMap<Uuid, AppView>,
    view_id: Uuid,
) -> Element<'a, Message> {
    let widget = hierarchy.get_widget_by_id(widget_id).unwrap();
    let props = &widget.properties;

    let min_str = format!("{:.3}", props.slider_min);
    let max_str = format!("{:.3}", props.slider_max);
    let step_str = format!("{:.3}", props.slider_step);
    let slider_width = format!("{:.0}", props.slider_width);

    let content = column![
        // Moonveil's own there, with the styles the design section lists.
        if hierarchy.looks().moon().is_none() {
            column![
                custom_style_picker(custom_styles, widget_id, props, ThemePaneEnum::Slider, true),
                conditional_style_section(
                    widget_id,
                    props,
                    theme,
                    view_id,
                    hierarchy.root(),
                    views,
                    type_system,
                ),
            ]
            .spacing(MAIN_SPACING)
            .boxed()
        } else {
            nothing()
        },
        section(
            "Range",
            field_grid(vec![
                text_field("Min", "min", min_str, move |s| {
                    let v = parse_f32(&s, props.slider_min);
                    Message::PropertyChanged(widget_id, PropertyChange::SliderMin(v))
                }),
                text_field("Max", "max", max_str, move |s| {
                    let v = parse_f32(&s, props.slider_max);
                    Message::PropertyChanged(widget_id, PropertyChange::SliderMax(v))
                }),
                text_field("Step", "step", step_str, move |s| {
                    let v = parse_f32(&s, props.slider_step.max(0.000_001));
                    Message::PropertyChanged(
                        widget_id,
                        PropertyChange::SliderStep(v.max(0.000_001)),
                    )
                }),
                field(
                    "Value",
                    row![
                        slider(
                            props.slider_min..=props.slider_max,
                            props.slider_value,
                            move |val| Message::PropertyChanged(
                                widget_id,
                                PropertyChange::SliderValue(val)
                            ),
                        )
                        .step(props.slider_step.max(0.000_001))
                        .width(Length::Fill),
                        text(format!("{:.3}", props.slider_value))
                            .size(LABEL_SIZE)
                            .width(50),
                    ]
                    .spacing(LABEL_SPACING)
                    .align_y(Alignment::Center),
                ),
            ]),
        ),
        section(
            "Events",
            event_name_row(theme, "on_change", "Fires whenever the slider value changes"),
        ),
        section(
            "Size",
            column![
                length_picker_scrollable_aware(
                    "Height (Length)",
                    props.height,
                    move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
                    hierarchy,
                    widget_id,
                    true
                ),
                field_grid(vec![text_field(
                    "Width (thickness)",
                    "px",
                    slider_width,
                    move |s| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::SliderWidth(parse_f32(&s, props.slider_width)),
                    ),
                )]),
            ]
            .spacing(SECTION_SPACING),
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn rule_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).unwrap();
    let p = &widget.properties;
    let own = |prop| shows_own_control(h.looks(), widget, prop);

    let content = column![
        if own(Prop::Style) {
            custom_style_picker(custom_styles, widget_id, p, ThemePaneEnum::Rule, true)
        } else {
            nothing()
        },
        section(
            "Rule",
            column![
                field_grid(vec![
                    pick_field(
                        "Orientation",
                        p.orientation,
                        vec![Orientation::Horizontal, Orientation::Vertical],
                        move |o| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::Orientation(o)
                        ),
                    ),
                    // Half-pixel steps, so the shared whole-number readout of
                    // `slider_field` would not say enough.
                    if !own(Prop::Thickness) { nothing() } else { field(
                        "Thickness",
                        row![
                            slider(0.5..=20.0, p.rule_thickness, move |v| {
                                Message::PropertyChanged(
                                    widget_id,
                                    PropertyChange::RuleThickness(v),
                                )
                            })
                            .step(0.5)
                            .width(Length::Fill),
                            text(format!("{:.1}", p.rule_thickness))
                                .size(LABEL_SIZE)
                                .width(50),
                        ]
                        .spacing(LABEL_SPACING)
                        .align_y(Alignment::Center),
                    ) },
                ]),
                if !own(Prop::Thickness) { nothing() } else { column![
                    row([1.0_f32, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0]
                        .into_iter()
                        .map(|px| {
                            button(text(format!("{px}px")))
                                .on_press(Message::PropertyChanged(
                                    widget_id,
                                    PropertyChange::RuleThickness(px),
                                ))
                                .style(button::secondary)
                                .padding([2, 8])
                                .boxed()
                        })
                        .collect::<Vec<_>>())
                    .spacing(LABEL_SPACING)
                    .wrap(),
                ]
                .spacing(LABEL_SPACING)
                .boxed() },
            ]
            .spacing(SECTION_SPACING),
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn scrollable_controls<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    _type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = hierarchy.get_widget_by_id(widget_id).unwrap();
    let props = &widget.properties;
    let own = |prop| shows_own_control(hierarchy.looks(), widget, prop);

    let content = column![
        // It has a container's styles, and only one at a time.
        if hierarchy.looks().moon().is_none() && own(Prop::Style) {
            let names = style_options_for_widget_type(custom_styles, ThemePaneEnum::Container);
            let style = pick_list(props.custom_style_name.clone(), names, ToString::to_string)
                .on_select(move |name| {
                    Message::PropertyChanged(widget_id, PropertyChange::CustomStyle(Some(name)))
                })
                .placeholder("Default")
                .width(Length::Fill);
            section("Style", field("Style", style))
        } else {
            nothing()
        },
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            hierarchy,
            widget_id,
        ),
        section(
            "Bounds",
            field_grid(vec![
                match own(Prop::MaxWidth) {
                    true => max_width_control(widget_id, props.max_width),
                    false => nothing(),
                },
                max_height_control(widget_id, props.max_height),
            ]),
        ),
        if own(Prop::PadY) || own(Prop::PadX) {
            padding_controls(props.padding, widget_id, props.padding_mode, theme)
        } else {
            nothing()
        },
        section(
            "Scrolling",
            field_grid(vec![
                pick_field(
                    "Direction",
                    DirChoice::to_choice(props.scroll_dir),
                    vec![DirChoice::Vertical, DirChoice::Horizontal, DirChoice::Both],
                    move |c| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ScrollableDirection(DirChoice::from_choice(c)),
                    ),
                ),
                pick_field(
                    "Anchor X",
                    AnchorChoice::from(props.anchor_x),
                    vec![AnchorChoice::Start, AnchorChoice::End],
                    move |a| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ScrollableAnchorX(AnchorChoice::from_anchor(a)),
                    ),
                ),
                pick_field(
                    "Anchor Y",
                    AnchorChoice::from(props.anchor_y),
                    vec![AnchorChoice::Start, AnchorChoice::End],
                    move |a| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ScrollableAnchorY(AnchorChoice::from_anchor(a)),
                    ),
                ),
            ]),
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn space_controls<'a>(
    hierarchy: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = hierarchy.get_widget_by_id(widget_id).unwrap();
    let props = &widget.properties;

    let content = column![
        section(
            "Space",
            field_grid(vec![pick_field(
                "Orientation",
                props.orientation,
                vec![Orientation::Horizontal, Orientation::Vertical],
                move |o| Message::PropertyChanged(widget_id, PropertyChange::Orientation(o)),
            )]),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            hierarchy,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn progress_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
    views: &'a BTreeMap<Uuid, AppView>,
    view_id: Uuid,
) -> Element<'a, Message> {
    let w = h.get_widget_by_id(widget_id).unwrap();
    let p = &w.properties;
    let girth_str = format!("{:.0}", p.progress_girth);

    let clamp_step = ((p.progress_max - p.progress_min) / 100.0).abs().max(0.001);

    let content = column![
        custom_style_picker(custom_styles, widget_id, p, ThemePaneEnum::Progressbar, true),
        conditional_style_section(widget_id, p, theme, view_id, h.root(), views, type_system),
        section(
            "Bar",
            column![
                field_grid(vec![
                    toggle_field("Vertical", p.progress_vertical, move |vertical| {
                        Message::PropertyChanged(
                            widget_id,
                            PropertyChange::ProgressVertical(vertical),
                        )
                    }),
                    // Girth is the axis the bar does *not* run along, so which
                    // dimension it is follows the orientation.
                    text_field(
                        if p.progress_vertical {
                            "Girth (width)"
                        } else {
                            "Girth (height)"
                        },
                        "px",
                        girth_str,
                        move |s| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::ProgressGirth(parse_f32(&s, p.progress_girth)),
                        ),
                    ),
                ]),
                length_picker_scrollable_aware(
                    "Length",
                    p.progress_length,
                    move |len| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ProgressLength(len)
                    ),
                    h,
                    widget_id,
                    p.progress_vertical,
                ),
            ]
            .spacing(SECTION_SPACING),
        ),
        section(
            "Range",
            field_grid(vec![
                text_field("Min", "min", format!("{}", p.progress_min), move |s| {
                    let v = s.trim().parse::<f32>().unwrap_or(p.progress_min);
                    Message::PropertyChanged(widget_id, PropertyChange::ProgressMin(v))
                }),
                text_field("Max", "max", format!("{}", p.progress_max), move |s| {
                    let v = s.trim().parse::<f32>().unwrap_or(p.progress_max);
                    Message::PropertyChanged(widget_id, PropertyChange::ProgressMax(v))
                }),
                field(
                    "Value",
                    row![
                        slider(p.progress_min..=p.progress_max, p.progress_value, move |v| {
                            Message::PropertyChanged(widget_id, PropertyChange::ProgressValue(v))
                        })
                        .step(clamp_step)
                        .width(Length::Fill),
                        text(format!("{:.02}", p.progress_value))
                            .size(LABEL_SIZE)
                            .width(50),
                    ]
                    .spacing(LABEL_SPACING)
                    .align_y(Alignment::Center),
                ),
            ]),
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

/// A text that is one piece of a rich text.
fn piece_controls<'a>(widget: &'a Widget, sized: bool, colored: bool) -> Element<'a, Message> {
    let id = widget.id;
    let props = &widget.properties;
    let change = move |change| Message::PropertyChanged(id, change);

    let mut fields = vec![text_field("Content", "Total: {self.total}", &props.text_content, move |v| {
        change(PropertyChange::TextContent(v))
    })];
    if sized {
        fields.push(slider_field("Font size", 8.0..=72.0, props.text_size, move |v| {
            change(PropertyChange::TextSize(v))
        }));
    }
    fields.push(pick_field(
        "Font",
        props.font,
        vec![FontType::Default, FontType::Monospace],
        move |v| change(PropertyChange::Font(v)),
    ));
    if colored {
        fields.push(field(
            "Color",
            color_hex_input(&props.draft_text_color, move |c| change(PropertyChange::DraftTextColor(c))),
        ));
    }
    fields.extend([
        toggle_field("Italic", props.italic, move |on| change(PropertyChange::Italic(on))),
        toggle_field("Underline", props.underline, move |on| change(PropertyChange::Underline(on))),
        toggle_field("Strikethrough", props.strikethrough, move |on| {
            change(PropertyChange::Strikethrough(on))
        }),
        text_field("Link", "None", &props.link, move |link| change(PropertyChange::Link(link))),
    ]);

    section(
        "Piece of a rich text",
        column![field_grid(fields), note("A press on a link starts the flow for on_link of the rich text.")]
            .spacing(LABEL_SPACING),
    )
}

pub fn rich_text_controls<'a>(h: &'a WidgetHierarchy, widget_id: WidgetId) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    let pieces = widget.children.iter().enumerate().map(|(at, piece)| {
        let id = piece.id;
        let mark = |name: &str, on: bool, change: fn(bool) -> PropertyChange| {
            button(icon::by_name("lucide", name).size(ui::BODY))
                .style(if on { button::primary } else { button::text })
                .padding(6)
                .on_press(Message::PropertyChanged(id, change(!on)))
        };
        let own = &piece.properties;
        row![
            text_input(format!("Piece {}", at + 1), &own.text_content)
                .on_input(move |typed| {
                    Message::PropertyChanged(id, PropertyChange::TextContent(typed))
                })
                .width(Length::Fill),
            mark("italic", own.italic, PropertyChange::Italic),
            mark("underline", own.underline, PropertyChange::Underline),
            button(icon::x().size(ui::BODY))
                .style(button::text)
                .padding(6)
                .on_press(Message::DeleteWidget(id)),
        ]
        .spacing(LABEL_SPACING)
        .align_y(Alignment::Center)
        .boxed()
    });

    column![
        section(
            "Pieces",
            column(pieces)
                .push(
                    button(text("Add a piece"))
                        .style(button::secondary)
                        .on_press(Message::AddPiece(widget_id))
                        .boxed(),
                )
                .push(note("Select a piece in the tree for its size, color, weight and link.").boxed())
                .spacing(FIELD_SPACING),
        ),
        section(
            "Text",
            field_grid(vec![
                pick_field(
                    "Wrapping",
                    TextWrapping::from(props.wrap),
                    vec![
                        TextWrapping::None,
                        TextWrapping::Word,
                        TextWrapping::Glyph,
                        TextWrapping::WordOrGlyph,
                    ],
                    move |w| Message::PropertyChanged(widget_id, PropertyChange::TextWrap(w)),
                ),
                pick_field(
                    "Align X",
                    AlignText::from(props.text_align_x),
                    vec![
                        AlignText::Default,
                        AlignText::Left,
                        AlignText::Center,
                        AlignText::Right,
                        AlignText::Justified,
                    ],
                    move |a| Message::PropertyChanged(widget_id, PropertyChange::TextAlignX(a)),
                ),
            ]),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed()
}

pub fn image_viewer_controls<'a>(h: &'a WidgetHierarchy, widget_id: WidgetId) -> Element<'a, Message> {
    let props = &h.get_widget_by_id(widget_id).expect("widget exists").properties;
    let change = move |change| Message::PropertyChanged(widget_id, change);
    let percent = |scale: f32| (scale * 100.0).round();

    column![
        section(
            "Image",
            field_grid(vec![
                text_field("Path", "assets/pic.png", &props.image_path, move |s| {
                    change(PropertyChange::ImagePath(s))
                }),
                pick_field("Fit", props.image_fit, ContentFitChoice::ALL, move |v| {
                    change(PropertyChange::ImageFit(v))
                }),
            ]),
        ),
        section(
            "Zoom",
            column![
                field_grid(vec![
                    slider_field("Smallest, %", 5.0..=100.0, percent(props.viewer_min_scale), move |v| {
                        change(PropertyChange::ViewerMinScale(v / 100.0))
                    }),
                    slider_field("Largest, %", 100.0..=2000.0, percent(props.viewer_max_scale), move |v| {
                        change(PropertyChange::ViewerMaxScale(v / 100.0))
                    }),
                    slider_field("Step, %", 1.0..=100.0, percent(props.viewer_scale_step), move |v| {
                        change(PropertyChange::ViewerScaleStep(v / 100.0))
                    }),
                    slider_field("Padding", 0.0..=100.0, props.viewer_padding, move |v| {
                        change(PropertyChange::ViewerPadding(v))
                    }),
                ]),
                note("The mouse wheel zooms, and dragging moves the picture."),
            ]
            .spacing(LABEL_SPACING),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| change(PropertyChange::Width(l)),
            props.height,
            move |l| change(PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed()
}

pub fn opaque_controls<'a>(h: &'a WidgetHierarchy, widget_id: WidgetId) -> Element<'a, Message> {
    let props = &h.get_widget_by_id(widget_id).expect("widget exists").properties;
    section(
        "Opaque",
        column![
            field_grid(vec![toggle_field("Stops scrolling", props.opaque_capture_scroll, move |on| {
                Message::PropertyChanged(widget_id, PropertyChange::OpaqueCaptureScroll(on))
            })]),
            note("Presses on its child do not reach what is below it, as in a stack."),
        ]
        .spacing(LABEL_SPACING),
    )
}

pub fn badge_controls<'a>(h: &'a WidgetHierarchy, widget_id: WidgetId) -> Element<'a, Message> {
    let props = &h.get_widget_by_id(widget_id).expect("widget exists").properties;
    let change = move |change| Message::PropertyChanged(widget_id, change);

    section(
        "Badge",
        column![
            field_grid(vec![
                text_field("Content", "{self.total} new", &props.text_content, move |v| {
                    change(PropertyChange::TextContent(v))
                }),
                pick_field("Size", props.badge_size, MoonSize::ALL, move |v| {
                    change(PropertyChange::BadgeSize(v))
                }),
                toggle_field("Round ends", props.badge_pill, move |on| {
                    change(PropertyChange::BadgePill(on))
                }),
            ]),
            width_picker(h, widget_id, props.width),
            only_on_moonveil(h),
        ]
        .spacing(LABEL_SPACING),
    )
}

pub fn alert_controls<'a>(h: &'a WidgetHierarchy, widget_id: WidgetId) -> Element<'a, Message> {
    let props = &h.get_widget_by_id(widget_id).expect("widget exists").properties;
    let change = move |change| Message::PropertyChanged(widget_id, change);

    section(
        "Alert",
        column![
            text_field("Title", "Could not save", &props.text_content, move |v| {
                change(PropertyChange::TextContent(v))
            }),
            text_field("Description", "{self.problem}", &props.alert_description, move |v| {
                change(PropertyChange::AlertDescription(v))
            }),
            field_grid(vec![
                toggle_field("Shown at the start", props.alert_shown, move |on| {
                    change(PropertyChange::AlertShown(on))
                }),
                toggle_field("Can be dismissed", props.alert_dismissible, move |on| {
                    change(PropertyChange::AlertDismissible(on))
                }),
            ]),
            note("A flow shows it by setting its state to true."),
            width_picker(h, widget_id, props.width),
            only_on_moonveil(h),
        ]
        .spacing(LABEL_SPACING),
    )
}

pub fn spinner_controls<'a>(h: &'a WidgetHierarchy, widget_id: WidgetId) -> Element<'a, Message> {
    let props = &h.get_widget_by_id(widget_id).expect("widget exists").properties;
    let change = move |change| Message::PropertyChanged(widget_id, change);

    section(
        "Progress spinner",
        column![
            field_grid(vec![
                pick_field("Shape", props.spinner_shape, SpinnerShape::ALL, move |v| {
                    change(PropertyChange::SpinnerShape(v))
                }),
                pick_field("Size", props.spinner_size, MoonSize::ALL, move |v| {
                    change(PropertyChange::SpinnerSize(v))
                }),
            ]),
            width_picker(h, widget_id, props.width),
            only_on_moonveil(h),
        ]
        .spacing(LABEL_SPACING),
    )
}

pub fn over_page_controls<'a>(h: &'a WidgetHierarchy, widget_id: WidgetId) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;
    let change = move |change| Message::PropertyChanged(widget_id, change);
    let is_drawer = widget.widget_type == WidgetType::Drawer;
    let name = if is_drawer { "Drawer" } else { "Dialog" };

    let mut fields = vec![
        toggle_field("Start open", props.overlay_initially_open, move |on| {
            change(PropertyChange::OverlayInitiallyOpen(on))
        }),
        toggle_field("Animate", props.overlay_animate, move |on| {
            change(PropertyChange::OverlayAnimate(on))
        }),
        toggle_field("Click outside closes", props.overlay_close_on_click_outside, move |on| {
            change(PropertyChange::OverlayCloseOnClickOutside(on))
        }),
        toggle_field("Escape closes", props.layer_dismiss_on_escape, move |on| {
            change(PropertyChange::LayerDismissOnEscape(on))
        }),
    ];
    if is_drawer {
        fields.insert(
            0,
            pick_field(
                "Side",
                props.drawer_side,
                [OverlayPosition::Left, OverlayPosition::Right, OverlayPosition::Top, OverlayPosition::Bottom],
                move |side| change(PropertyChange::DrawerSide(side)),
            ),
        );
        fields.push(toggle_field("Close button", !props.overlay_hide_close_button, move |on| {
            change(PropertyChange::OverlayHideCloseButton(!on))
        }));
    }
    let size = match crate::logic::parts::is_wide(widget) {
        true => length_picker_scrollable_aware(
            "Height",
            props.height,
            move |height| change(PropertyChange::Height(height)),
            h,
            widget_id,
            true,
        ),
        false => width_picker(h, widget_id, props.width),
    };

    section(
        name,
        column![
            note("The first child is the page behind it, the second is what it shows, and any others are its buttons. It fills the room it is in, so put it around the whole page."),
            text_field("Title", name, &props.overlay_title, move |v| {
                change(PropertyChange::OverlayTitle(v))
            }),
            field_grid(fields),
            size,
            note("A flow opens it by setting its state to true, and closes it with false."),
            only_on_moonveil(h),
        ]
        .spacing(LABEL_SPACING),
    )
}

pub fn snackbar_controls<'a>(h: &'a WidgetHierarchy, widget_id: WidgetId) -> Element<'a, Message> {
    let props = &h.get_widget_by_id(widget_id).expect("widget exists").properties;
    let change = move |change| Message::PropertyChanged(widget_id, change);

    section(
        "Snackbar",
        column![
            note("Its child is the page behind it. It fills the room it is in, so put it around the whole page."),
            field_grid(vec![
                pick_field("Corner", props.snackbar_corner, SnackbarCorner::ALL, move |corner| {
                    change(PropertyChange::SnackbarCorner(corner))
                }),
                field(
                    "Width",
                    float_input(props.snackbar_width, move |width| {
                        change(PropertyChange::SnackbarWidth(width))
                    }),
                ),
                text_field("Button", "Undo", &props.snackbar_action, move |v| {
                    change(PropertyChange::SnackbarAction(v))
                }),
            ]),
            field(
                "Messages at the start",
                options_list(&props.snackbar_messages, false, move |messages| {
                    change(PropertyChange::SnackbarMessages(messages))
                }),
            ),
            note("A flow shows a message by adding a text to its list. It stays until someone dismisses it or a flow removes it."),
            only_on_moonveil(h),
        ]
        .spacing(LABEL_SPACING),
    )
}

pub fn tab_bar_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    type_system: &'a TypeSystem,
) -> Element<'a, Message> {
    let props = &h.get_widget_by_id(widget_id).expect("widget exists").properties;
    let change = move |change| Message::PropertyChanged(widget_id, change);
    let source = props.referenced_enum.and_then(|id| type_system.get_enum(id));
    let all = props.picklist_options(type_system);
    let chosen = props.picklist_selected.clone().or_else(|| all.first().cloned()).unwrap_or_default();

    column![
        section(
            "Tab bar",
            column![
                field_grid(vec![
                    pick_field("Chosen at the start", chosen, all, move |tab| {
                        change(PropertyChange::PickListSelected(Some(tab)))
                    }),
                    field(
                        "Space between",
                        float_input(props.spacing, move |v| change(PropertyChange::Spacing(v))),
                    ),
                ]),
                width_picker(h, widget_id, props.width),
                only_on_moonveil(h),
            ]
            .spacing(LABEL_SPACING),
        ),
        section(
            "Tabs",
            column![
                pick_field(
                    "Tabs from",
                    source.map_or(OWN_OPTIONS.to_string(), |def| def.name.clone()),
                    std::iter::once(OWN_OPTIONS.to_string())
                        .chain(type_system.enum_names())
                        .collect::<Vec<_>>(),
                    move |name| {
                        let id = type_system.get_enum_by_name(&name).map(|def| def.id);
                        change(PropertyChange::PickListEnum(id))
                    },
                ),
                source.is_none().then(|| {
                    options_list(&props.picklist_options, true, move |tabs| {
                        change(PropertyChange::PickListOptions(tabs))
                    })
                }),
                note("A flow shows what goes with a tab when one is chosen."),
            ]
            .spacing(SECTION_SPACING),
        ),
        padding_controls(props.padding, widget_id, props.padding_mode, theme),
    ]
    .spacing(SECTION_SPACING)
    .boxed()
}

fn width_picker<'a>(h: &'a WidgetHierarchy, widget_id: WidgetId, width: Length) -> Element<'a, Message> {
    let change = move |width| Message::PropertyChanged(widget_id, PropertyChange::Width(width));
    length_picker_scrollable_aware("Width", width, change, h, widget_id, false)
}

fn only_on_moonveil<'a>(h: &WidgetHierarchy) -> Option<iced::widget::Text<'a>> {
    h.looks().moon().is_none().then(|| {
        note("Only Moonveil has this widget. This project is on iced, so a plain one takes its place.")
    })
}

/// For a widget with nothing to set.
pub fn wrapper_note<'a>(words: &'a str) -> Element<'a, Message> {
    note(words).boxed()
}

pub fn image_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let w = h.get_widget_by_id(widget_id).unwrap();
    let props = &w.properties;

    let content = column![
        section(
            "Image",
            field_grid(vec![
                text_field("Path", "assets/pic.png", &props.image_path, move |s| {
                    Message::PropertyChanged(widget_id, PropertyChange::ImagePath(s))
                }),
                pick_field("Fit", props.image_fit, ContentFitChoice::ALL, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::ImageFit(v))
                }),
            ]),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn svg_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).unwrap();
    let props = &widget.properties;

    let content = column![
        section(
            "SVG",
            field_grid(vec![
                text_field("Path", "assets/icon.svg", &props.svg_path, move |s| {
                    Message::PropertyChanged(widget_id, PropertyChange::SvgPath(s))
                }),
                pick_field("Fit", props.svg_fit, ContentFitChoice::ALL, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::SvgFit(v))
                }),
            ]),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn tooltip_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let w = h.get_widget_by_id(widget_id).unwrap();
    let p = &w.properties;

    let content = column![
        section(
            "Tooltip",
            column![
                field_grid(vec![
                    text_field("Text", "Tooltip text", &p.tooltip_text, move |s| {
                        Message::PropertyChanged(widget_id, PropertyChange::TooltipText(s))
                    }),
                    pick_field(
                        "Position",
                        p.tooltip_position,
                        vec![
                            TooltipPosition::Top,
                            TooltipPosition::Bottom,
                            TooltipPosition::Left,
                            TooltipPosition::Right,
                        ],
                        move |pos| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::TooltipPosition(pos)
                        ),
                    ),
                ]),
                text(
                    "Tooltip wraps two children, added under it in the tree: the first is what you hover, the second is what it shows."
                )
                .size(LABEL_SIZE)
                .style(text::secondary),
            ]
            .spacing(LABEL_SPACING),
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn combobox_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    let content = column![
        [ThemePaneEnum::Combobox, ThemePaneEnum::Menu]
            .into_iter()
            .any(|kind| !style_options_for_widget_type(custom_styles, kind).is_empty())
            .then(|| section("Style", column![
            named_style_picker(
                custom_styles,
                widget_id,
                "Style",
                props.custom_style_name.clone(),
                ThemePaneEnum::Combobox,
                PropertyChange::CustomStyle,
            ),
            named_style_picker(
                custom_styles,
                widget_id,
                "Menu",
                props.menu_style_name.clone(),
                ThemePaneEnum::Menu,
                PropertyChange::MenuStyle,
            ),
        ]
        .spacing(FIELD_SPACING))),
        section(
            "Combo box",
            field_grid(vec![
                text_field(
                    "Placeholder",
                    "Placeholder",
                    &props.combobox_placeholder,
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ComboBoxPlaceholder(v),
                    ),
                ),
                slider_field("Font size", 8.0..=32.0, props.combobox_size, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::ComboBoxSize(v))
                }),
            ]),
        ),
        section(
            "Options",
            column![
                pick_field(
                    "Options from",
                    match props.radio_selected_index {
                        1 => FROM_ENUM,
                        _ => OWN_OPTIONS,
                    },
                    vec![OWN_OPTIONS, FROM_ENUM],
                    move |from| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::RadioSelectedIndex(usize::from(from == FROM_ENUM).into())
                    ),
                ),
                if props.radio_selected_index != 1 {
                    options_list(&props.combobox_options, true, move |options| {
                        Message::PropertyChanged(widget_id, PropertyChange::ComboBoxState(options))
                    })
                } else if type_system.enums.is_empty() {
                    row![
                        text("There are no enums yet.").style(text::warning).width(Length::Fill),
                        button(text("Create an enum"))
                            .style(button::secondary)
                            .on_press(Message::OpenEnumEditor),
                    ]
                    .align_y(Alignment::Center)
                    .boxed()
                } else {
                    let chosen = props.referenced_enum.and_then(|id| type_system.get_enum(id));
                    let variants = chosen.map(|def| {
                        let names: Vec<_> = def.variants.iter().map(|it| it.name.as_str()).collect();
                        note(names.join(", "))
                    });
                    column![
                        field(
                            "Enum",
                            pick_list(
                                chosen.map(|def| def.name.clone()),
                                type_system.enum_names(),
                                ToString::to_string,
                            )
                            .on_select(move |name| {
                                let id = type_system.get_enum_by_name(&name).map(|def| def.id);
                                Message::PropertyChanged(widget_id, PropertyChange::ComboBoxEnumId(id))
                            })
                            .placeholder("Choose an enum\u{2026}")
                            .width(Length::Fill),
                        ),
                        variants,
                    ]
                    .spacing(LABEL_SPACING)
                    .boxed()
                },
            ]
            .spacing(SECTION_SPACING),
        ),
        section("Events", column![
            column![
                event_checkbox_row(
                    theme,
                    props.combobox_use_on_input,
                    "on_input",
                    "Fires when the user types into the combo box search input",
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ComboBoxUseOnInput(v)
                    ),
                ),
                event_checkbox_row(
                    theme,
                    props.combobox_use_on_option_hovered,
                    "on_option_hovered",
                    "Fires when an option is highlighted by hover or keyboard navigation",
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ComboBoxUseOnOptionHovered(v)
                    ),
                ),
                event_checkbox_row(
                    theme,
                    props.combobox_use_on_open,
                    "on_open",
                    "Fires when the dropdown opens",
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ComboBoxUseOnOpen(v)
                    ),
                ),
                event_checkbox_row(
                    theme,
                    props.combobox_use_on_close,
                    "on_close",
                    "Fires when the dropdown closes",
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ComboBoxUseOnClose(v)
                    ),
                ),
            ]
            .spacing(LABEL_SPACING)
        ].spacing(LABEL_SPACING)),
        {
            // ComboBox icon section
            let picker = icon_picker(
                &props.combobox_icon_family,
                &props.combobox_icon_name,
                &props.combobox_icon_picker_filter,
                props.icon_picker_window,
                move |family| {
                    Message::PropertyChanged(widget_id, PropertyChange::ComboBoxIconFamily(family))
                },
                move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::ComboBoxIconPickerFilter(v))
                },
                icon_scroll_handler(widget_id),
                move |family, name, codepoint| {
                    Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ComboBoxIconSelected(family, name, codepoint),
                    )
                },
            );

            section(
                "Icon",
                column![
                    checkbox(props.combobox_icon_enabled)
                        .label("Show an icon")
                        .on_toggle(move |v| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::ComboBoxIconEnabled(v)
                        )),
                    if props.combobox_icon_enabled {
                        field_grid(vec![
                            field("Icon", picker),
                            pick_field(
                                "Side",
                                props.combobox_icon_side,
                                vec![TextInputIconSide::Left, TextInputIconSide::Right],
                                move |v| Message::PropertyChanged(
                                    widget_id,
                                    PropertyChange::ComboBoxIconSide(v),
                                ),
                            ),
                            // Zero means "take the field's own size", which a
                            // bare number would not say.
                            field(
                                "Size",
                                row![
                                    slider(0.0..=64.0, props.combobox_icon_size, move |v| {
                                        Message::PropertyChanged(
                                            widget_id,
                                            PropertyChange::ComboBoxIconSize(v),
                                        )
                                    })
                                    .step(1.0)
                                    .width(Length::Fill),
                                    text(if props.combobox_icon_size > 0.0 {
                                        format!("{:.0}", props.combobox_icon_size)
                                    } else {
                                        "auto".to_string()
                                    })
                                    .size(LABEL_SIZE)
                                    .width(50),
                                ]
                                .spacing(LABEL_SPACING)
                                .align_y(Alignment::Center),
                            ),
                            slider_field(
                                "Spacing",
                                0.0..=30.0,
                                props.combobox_icon_spacing,
                                move |v| Message::PropertyChanged(
                                    widget_id,
                                    PropertyChange::ComboBoxIconSpacing(v),
                                ),
                            ),
                        ])
                    } else {
                        nothing()
                    },
                ]
                .spacing(SECTION_SPACING),
            )
        },
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn markdown_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    let content = column![
        section(
            "Markdown",
            column![
                text_editor(&props.markdown_source)
                    .placeholder("Markdown text here")
                    .on_action(move |act| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::MarkdownContent(act)
                    ))
                    .height(Length::Fixed(180.0)),
                slider_field("Text size", 8.0..=32.0, props.markdown_text_size, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::MarkdownTextSize(v))
                }),
            ]
            .spacing(SECTION_SPACING),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn qrcode_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    let content = column![
        section(
            "QR Code",
            field_grid(vec![
                text_field("Data", "Data", &props.qrcode_link, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::QRCodeData(v))
                }),
                slider_field("Cell size", 1.0..=20.0, props.qrcode_cell_size, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::QRCodeCellSize(v))
                }),
            ]),
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn stack_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    let content = column![
        section(
            "Stack",
            text(
                "Stack overlays its children on top of each other: the first child is at the bottom, the last is on top."
            )
            .size(LABEL_SIZE)
            .style(text::secondary),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

/// The name of the widgets crate's Material Design 3 style.
///
/// Behind that crate's `m3_theme` feature, which the builder turns on. Unlike
/// the swatch presets beside it, an M3 style maps every field of the widget's
/// `Style` onto a *role*, so it tracks the user's seed colour and light/dark
/// mode rather than one palette entry.
pub(crate) const MATERIAL_STYLE: &str = "Material";

fn collapsible_style_options() -> Vec<String> {
    [
        "Default",
        "Primary",
        "Success",
        "Danger",
        "Warning",
        MATERIAL_STYLE,
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn overlay_style_options() -> Vec<String> {
    ["Primary", "Success", "Danger", "Warning", "Blank", MATERIAL_STYLE]
        .into_iter()
        .map(str::to_string)
        .collect()
}

pub fn collapsible_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
    views: &'a BTreeMap<Uuid, AppView>,
    view_id: Uuid,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;
    let style_options = style_options_for_widget_type(custom_styles, ThemePaneEnum::Collapsible);

    if h.looks().moon().is_some() {
        // An accordion's section, whose measures are Moonveil's.
        return column![
            section(
                "Header",
                field_grid(vec![
                    text_field("Title", "Collapsible", &props.collapsible_title, move |value| {
                        Message::PropertyChanged(widget_id, PropertyChange::CollapsibleTitle(value))
                    }),
                    toggle_field("Start expanded", props.collapsible_expanded, move |value| {
                        Message::PropertyChanged(widget_id, PropertyChange::CollapsibleExpanded(value))
                    }),
                ]),
            ),
            section(
                "Size",
                length_picker_scrollable_aware(
                    "Width",
                    props.width,
                    move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
                    h,
                    widget_id,
                    false,
                ),
            ),
        ]
        .spacing(MAIN_SPACING)
        .boxed();
    }

    let content = column![
        text(
            "Collapsible uses the real custom widget and renders a single expandable content child."
        )
        .size(LABEL_SIZE)
        .style(text::secondary),
        section(
            "Header",
            field_grid(vec![
                text_field("Title", "Collapsible", &props.collapsible_title, move |value| {
                    Message::PropertyChanged(widget_id, PropertyChange::CollapsibleTitle(value))
                }),
                slider_field(
                    "Height",
                    24.0..=80.0,
                    props.collapsible_header_height,
                    move |value| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::CollapsibleHeaderHeight(value),
                    ),
                ),
                pick_field(
                    "Title alignment",
                    props.align_x,
                    vec![
                        ContainerAlignX::Left,
                        ContainerAlignX::Center,
                        ContainerAlignX::Right,
                    ],
                    move |value| Message::PropertyChanged(widget_id, PropertyChange::AlignX(value)),
                ),
                slider_field("Title size", 8.0..=32.0, props.text_size, move |value| {
                    Message::PropertyChanged(widget_id, PropertyChange::TextSize(value))
                }),
                pick_field(
                    "Title font",
                    props.font,
                    vec![FontType::Default, FontType::Monospace],
                    move |value| Message::PropertyChanged(widget_id, PropertyChange::Font(value)),
                ),
                toggle_field(
                    "Header clickable",
                    props.collapsible_header_clickable,
                    move |value| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::CollapsibleHeaderClickable(value),
                    ),
                ),
                toggle_field("Start expanded", props.collapsible_expanded, move |value| {
                    Message::PropertyChanged(
                        widget_id,
                        PropertyChange::CollapsibleExpanded(value),
                    )
                }),
            ]),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
        padding_controls(props.padding, widget_id, props.padding_mode, theme,),
        section(
            "Style",
            field_grid(vec![
                field(
                    "Style",
                    pick_list(
                        props.custom_style_name.clone(),
                        style_options.clone(),
                        ToString::to_string,
                    )
                    .on_select(move |selection| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::CustomStyle(Some(selection)),
                    ))
                    .placeholder("Default")
                    .width(Length::Fill),
                ),
                field(
                    "Alternate style",
                    pick_list(
                        props.active_style_name.clone(),
                        style_options,
                        ToString::to_string,
                    )
                    .on_select(move |selection| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ActiveStyle(Some(selection)),
                    ))
                    .placeholder("None")
                    .width(Length::Fill),
                ),
            ]),
        ),
        conditional_style_section(
            widget_id,
            props,
            theme,
            view_id,
            h.root(),
            views,
            type_system
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn collapsible_group_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    let content = column![
        section(
            "Group",
            column![
                text(
                    "An accordion of Collapsible children; it accepts no other kind of child."
                )
                .size(LABEL_SIZE)
                .style(text::secondary),
                field_grid(vec![slider_field(
                    "Spacing",
                    0.0..=32.0,
                    props.spacing,
                    move |value| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::Spacing(value)
                    ),
                )]),
            ]
            .spacing(LABEL_SPACING),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn overlay_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
    views: &'a BTreeMap<Uuid, AppView>,
    view_id: Uuid,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    // The four widgets that replaced `generic_overlay` share this panel, but
    // not its shape: each composes its own sections below, grouped the way that
    // widget reads rather than forced into one common set. A Layer in
    // particular has a title bar, a backdrop and drag/resize handles that the
    // others have nothing to do with.
    let kind = widget.widget_type;
    let is_popover = kind == WidgetType::Popover;
    let is_menu = kind == WidgetType::Menu;
    let is_layer = kind == WidgetType::Layer;
    let is_toast = kind == WidgetType::Toast;
    let is_anchored = is_popover || is_menu;
    // Moonveil's own, which decides more by itself.
    let is_moonveils =
        h.looks().moon().is_some() && crate::logic::parts::is_moonveils(widget, &h.pressed);
    let has_trigger_child = widget.children.first().is_some();

    let blurb = match kind {
        WidgetType::Popover => "Child 1 is the trigger, child 2 is the panel it opens.",
        WidgetType::Menu => "The first child opens it, and each one after that is a row. A button is a row to press; a checkbox or toggler is one to tick.",
        WidgetType::Layer => "The single child is the panel content. A layer is positioned against \
             the window rather than a trigger, so the application decides when it \
             is open.",
        _ => "Each child is one notification. The stack draws over the window, so \
             the application decides when it is showing.",
    };

    // ── Header, with the preset picker ───────────────────────────────────────
    let presets = OverlayPreset::all_for(kind);

    let preset_picker: Element<'a, Message> = if presets.is_empty() {
        nothing()
    } else {
        field(
            "Start from",
            pick_list(None::<OverlayPreset>, presets, ToString::to_string)
                .on_select(move |preset| {
                    Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ApplyOverlayPreset(preset),
                    )
                })
                .placeholder("A preset\u{2026}")
                .width(Length::Fill),
        )
    };

    let add_row: Element<'a, Message> = match is_menu {
        true => button(text("Add a row"))
            .style(button::secondary)
            .on_press(Message::AddPiece(widget_id))
            .boxed(),
        false => nothing(),
    };
    let header = section(
        "About",
        field_grid(vec![
            note(blurb).boxed(),
            add_row,
            preset_picker,
            // All four take an `id`, and the generated code emits one when it is
            // set, so the panel has to be able to set it.
            widget_id_control(widget_id, props.widget_id.clone(), theme),
        ]),
    );

    // ── Appearance, shared by all four ───────────────────────────────────────
    // A toast's style is per-variant, so the swatch presets cannot apply to
    // it — one colour for every toast would flatten error, success and
    // warning into each other. Only the M3 style, which keeps them apart,
    // is offered.
    let presets = if is_toast {
        vec![MATERIAL_STYLE.to_string()]
    } else {
        overlay_style_options()
    };
    let pane = match widget.widget_type {
        WidgetType::Popover => ThemePaneEnum::Popover,
        WidgetType::Menu => ThemePaneEnum::MenuWidget,
        WidgetType::Layer => ThemePaneEnum::Layer,
        _ => ThemePaneEnum::Toast,
    };
    let mut style_options = style_options_for_widget_type(custom_styles, pane);
    style_options.extend(presets);

    let padding = field(
        "Padding",
        float_input(props.overlay_padding, move |value| {
            Message::PropertyChanged(widget_id, PropertyChange::OverlayPadding(value))
        }),
    );
    let mut appearance = if is_moonveils { vec![padding] } else { vec![
        field(
            "Panel style",
            pick_list(
                props.overlay_style_name.clone(),
                style_options,
                ToString::to_string,
            )
            .on_select(move |selection| {
                Message::PropertyChanged(widget_id, PropertyChange::OverlayStyle(Some(selection)))
            })
            .placeholder("Default")
            .width(Length::Fill),
        ),
        padding,
        field(
            "Corner radius",
            float_input(props.overlay_radius, move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::OverlayRadius(value))
            }),
        ),
    ] };

    // ── Size ─────────────────────────────────────────────────────────────────
    // A toast stack gives every toast in it one fixed width; the other three
    // size themselves to their contents between bounds.
    let mut size = Vec::new();

    if is_toast {
        appearance.push(field(
            "Toast width",
            float_input(props.toast_width, move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::ToastWidth(value))
            }),
        ));
    } else {
        if !is_moonveils {
            size.push(field(
                "Min width",
                float_input(props.overlay_min_width, move |value| {
                    Message::PropertyChanged(widget_id, PropertyChange::OverlayMinWidth(value))
                }),
            ));
        }
        size.push(toggle_field(
            "Limit width",
            props.overlay_max_width.is_some(),
            move |value| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::OverlayMaxWidthEnabled(value),
                )
            },
        ));

        if let Some(max) = props.overlay_max_width {
            size.push(field(
                "Max width",
                float_input(max, move |value| {
                    Message::PropertyChanged(widget_id, PropertyChange::OverlayMaxWidth(value))
                }),
            ));
        }

        if is_layer {
            size.push(field(
                "Min height",
                float_input(props.layer_min_height, move |value| {
                    Message::PropertyChanged(widget_id, PropertyChange::LayerMinHeight(value))
                }),
            ));
        }
    }

    // ── Placement ────────────────────────────────────────────────────────────
    let mut placement: Vec<Element<'a, Message>> = Vec::new();

    if is_anchored {
        placement.push(field(
            "Side",
            pick_list(
                Some(props.overlay_hover_position),
                vec![
                    OverlayPosition::Top,
                    OverlayPosition::Bottom,
                    OverlayPosition::Left,
                    OverlayPosition::Right,
                ],
                ToString::to_string,
            )
            .on_select(move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::OverlayHoverPosition(value))
            })
            .width(Length::Fill),
        ));
        placement.push(field(
            "Align",
            pick_list(
                Some(props.overlay_hover_alignment),
                vec![
                    ContainerAlignX::Left,
                    ContainerAlignX::Center,
                    ContainerAlignX::Right,
                ],
                ToString::to_string,
            )
            .on_select(move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::OverlayHoverAlignment(value))
            })
            .width(Length::Fill),
        ));
        placement.push(field(
            "Gap",
            float_input(props.overlay_hover_gap, move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::OverlayHoverGap(value))
            }),
        ));
    }

    if is_anchored && !is_moonveils {
        placement.push(field(
            "Overlap",
            pick_list(
                Some(props.overlay_hover_mode),
                vec![OverlayPositionMode::Outside, OverlayPositionMode::Inside],
                ToString::to_string,
            )
            .on_select(move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::OverlayHoverMode(value))
            })
            .width(Length::Fill),
        ));
        placement.push(toggle_field(
            "Flip to fit",
            props.overlay_hover_snap,
            move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::OverlayHoverSnap(value))
            },
        ));
    }

    if is_layer {
        // An exact point overrides the anchor, so the two are never both live.
        if props.layer_position_enabled {
            placement.push(field(
                "X",
                float_input(props.layer_position_x, move |value| {
                    Message::PropertyChanged(widget_id, PropertyChange::LayerPositionX(value))
                }),
            ));
            placement.push(field(
                "Y",
                float_input(props.layer_position_y, move |value| {
                    Message::PropertyChanged(widget_id, PropertyChange::LayerPositionY(value))
                }),
            ));
        } else {
            placement.push(field(
                "Anchor",
                pick_list(
                    Some(props.layer_anchor),
                    OverlayAnchor::ALL,
                    ToString::to_string,
                )
                .on_select(move |value| {
                    Message::PropertyChanged(widget_id, PropertyChange::LayerAnchor(value))
                })
                .width(Length::Fill),
            ));
            placement.push(field(
                "Margin",
                float_input(props.overlay_hover_gap, move |value| {
                    Message::PropertyChanged(widget_id, PropertyChange::OverlayHoverGap(value))
                }),
            ));
            placement.push(toggle_field(
                "Stretch to edge",
                props.layer_stretch,
                move |value| {
                    Message::PropertyChanged(widget_id, PropertyChange::LayerStretch(value))
                },
            ));
        }

        placement.push(toggle_field(
            "Exact point",
            props.layer_position_enabled,
            move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::LayerPositionEnabled(value))
            },
        ));
    }

    if is_toast {
        placement.push(field(
            "Corner",
            pick_list(
                Some(props.toast_anchor),
                OverlayAnchor::ALL,
                ToString::to_string,
            )
            .on_select(move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::ToastAnchor(value))
            })
            .width(Length::Fill),
        ));
        placement.push(field(
            "Margin",
            float_input(props.toast_margin, move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::ToastMargin(value))
            }),
        ));
        placement.push(field(
            "Gap between",
            float_input(props.toast_spacing, move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::ToastSpacing(value))
            }),
        ));
    }

    // ── Window chrome, Layer only ────────────────────────────────────────────
    // The title bar, the handles you move and resize it by: the things that
    // make a layer feel like a window rather than a panel.
    let mut window = Vec::new();

    if is_layer {
        window.push(toggle_field(
            "Title bar",
            !props.overlay_hide_header,
            move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::OverlayHideHeader(!value))
            },
        ));

        // Nothing else in this group exists without the bar itself.
        if !props.overlay_hide_header {
            window.push(field(
                "Title",
                text_input("Overlay", &props.overlay_title)
                    .on_input(move |value| {
                        Message::PropertyChanged(widget_id, PropertyChange::OverlayTitle(value))
                    })
                    .width(Length::Fill),
            ));
            window.push(toggle_field(
                "Close button",
                !props.overlay_hide_close_button,
                move |value| {
                    Message::PropertyChanged(
                        widget_id,
                        PropertyChange::OverlayHideCloseButton(!value),
                    )
                },
            ));
        }

        window.push(toggle_field(
            "Draggable",
            !props.overlay_block_dragging,
            move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::OverlayBlockDragging(!value))
            },
        ));
        window.push(field(
            "Resize",
            pick_list(
                Some(props.overlay_resizable),
                vec![
                    OverlayResizeMode::None,
                    OverlayResizeMode::Always,
                    OverlayResizeMode::WithCtrl,
                ],
                ToString::to_string,
            )
            .on_select(move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::OverlayResizable(value))
            })
            .width(Length::Fill),
        ));
    }

    // ── Backdrop and dismissal ───────────────────────────────────────────────
    let mut dismissal = Vec::new();

    if is_layer {
        dismissal.push(toggle_field(
            "Dim the page",
            props.overlay_opaque,
            move |value| Message::PropertyChanged(widget_id, PropertyChange::OverlayOpaque(value)),
        ));

        // The alpha only reaches the screen when there is a backdrop for it.
        if props.overlay_opaque {
            dismissal.push(field(
                "Dim amount",
                slider(0.1..=1.0, props.overlay_opaque_alpha, move |value| {
                    Message::PropertyChanged(widget_id, PropertyChange::OverlayOpaqueAlpha(value))
                })
                .step(0.05)
                .width(Length::Fill),
            ));
        }

        dismissal.push(toggle_field(
            "Close on backdrop",
            props.overlay_close_on_click_outside,
            move |value| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::OverlayCloseOnClickOutside(value),
                )
            },
        ));
        dismissal.push(toggle_field(
            "Close on Escape",
            props.layer_dismiss_on_escape,
            move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::LayerDismissOnEscape(value))
            },
        ));
    } else if is_popover && !is_moonveils {
        dismissal.push(toggle_field(
            "Close on outside press",
            props.overlay_close_on_click_outside,
            move |value| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::OverlayCloseOnClickOutside(value),
                )
            },
        ));
    }

    // ── Menu panel ───────────────────────────────────────────────────────────
    let menu_panel: Element<'a, Message> = if is_menu {
        section(
            "Rows",
            column![
                field_grid(vec![
                    field(
                        "Submenu gap",
                        float_input(props.menu_submenu_gap, move |value| {
                            Message::PropertyChanged(
                                widget_id,
                                PropertyChange::MenuSubmenuGap(value),
                            )
                        }),
                    ),
                    field(
                        "Gutter spacing",
                        float_input(props.menu_gutter_spacing, move |value| {
                            Message::PropertyChanged(
                                widget_id,
                                PropertyChange::MenuGutterSpacing(value),
                            )
                        }),
                    ),
                    field(
                        "Check side",
                        pick_list(
                            Some(props.menu_check_side),
                            MenuCheckSide::ALL,
                            ToString::to_string
                        )
                        .on_select(move |value| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::MenuCheckSide(value)
                        ))
                        .width(Length::Fill),
                    ),
                ]),
                padding_field("Row padding", props.menu_item_padding, move |padding| {
                    Message::PropertyChanged(widget_id, PropertyChange::MenuItemPadding(padding))
                }),
            ]
            .spacing(SECTION_SPACING),
        )
    } else {
        nothing()
    };

    // ── Trigger ──────────────────────────────────────────────────────────────
    // Without a trigger child the widget draws a plain button in its place, and
    // the widget's own size, padding and style describe that button.
    let trigger: Element<'a, Message> = if !is_anchored {
        nothing()
    } else {
        let mut behaviour = Vec::new();

        if is_popover {
            behaviour.push(toggle_field(
                "Open on hover",
                props.overlay_on_hover,
                move |value| {
                    Message::PropertyChanged(widget_id, PropertyChange::OverlayOnHover(value))
                },
            ));

            // The corridor is the forgiving path between trigger and surface,
            // so it only means anything when hovering is what opens it.
            if props.overlay_on_hover {
                behaviour.push(toggle_field(
                    "Safe corridor",
                    props.overlay_safe_triangle,
                    move |value| {
                        Message::PropertyChanged(
                            widget_id,
                            PropertyChange::OverlaySafeTriangle(value),
                        )
                    },
                ));
            }
        }

        // A button always goes without a surface around it.
        let is_button = crate::logic::parts::has_button_trigger(widget);
        if is_menu && !is_button {
            behaviour.push(toggle_field(
                "Plain trigger",
                props.menu_plain_trigger,
                move |value| {
                    Message::PropertyChanged(widget_id, PropertyChange::MenuPlainTrigger(value))
                },
            ));
        }

        let body: Element<'a, Message> = if has_trigger_child {
            let mut rows = column![
                note(match (is_menu, is_button) {
                    (true, true) => "The first child opens it. The menu takes the press, so the button's own does nothing.",
                    (true, false) => "The first child opens it, on a surface that lights up unless it is plain.",
                    _ if is_moonveils => "The button opens it, so it reports nothing itself. Give its press a flow, or open on hover, and this is drawn as the builder's own popover instead of Moonveil's.",
                    _ => "The first child opens it, and otherwise works as usual.",
                }),
            ]
            .spacing(SECTION_SPACING);

            if !behaviour.is_empty() {
                rows = rows.push(field_grid(behaviour));
            }

            if is_menu && !is_button && !props.menu_plain_trigger {
                rows = rows.push(padding_field(
                    "Trigger padding",
                    props.menu_trigger_padding,
                    move |padding| {
                        Message::PropertyChanged(
                            widget_id,
                            PropertyChange::MenuTriggerPadding(padding),
                        )
                    },
                ));
            }

            rows.boxed()
        } else {
            column![
                text("No trigger child, so the widget draws a button in its place.")
                    .size(LABEL_SIZE)
                    .style(text::secondary),
                field_grid(behaviour),
                if is_moonveils {
                    nothing()
                } else {
                    column![
                        custom_style_picker(custom_styles, widget_id, props, ThemePaneEnum::Button, true),
                        conditional_style_section(
                            widget_id,
                            props,
                            theme,
                            view_id,
                            h.root(),
                            views,
                            type_system
                        ),
                    ]
                    .spacing(SECTION_SPACING)
                    .boxed()
                },
                size_controls_scrollable_aware(
                    props.width,
                    move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
                    props.height,
                    move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
                    h,
                    widget_id,
                ),
                padding_controls(props.padding, widget_id, props.padding_mode, theme),
            ]
            .spacing(SECTION_SPACING)
            .boxed()
        };

        section("Trigger", body)
    };

    // ── Animation and visibility ─────────────────────────────────────────────
    let mut animation = Vec::new();
    if !is_moonveils {
        animation.push(toggle_field(
            "Animate",
            props.overlay_animate,
            move |value| Message::PropertyChanged(widget_id, PropertyChange::OverlayAnimate(value)),
        ));
    }

    if props.overlay_animate && !is_moonveils {
        animation.push(field(
            "Speed",
            pick_list(
                Some(props.overlay_animation_preset),
                vec![
                    OverlayAnimationPreset::Default,
                    OverlayAnimationPreset::Quick,
                    OverlayAnimationPreset::Slow,
                ],
                ToString::to_string,
            )
            .on_select(move |value| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::OverlayAnimationPreset(value),
                )
            })
            .width(Length::Fill),
        ));
    }

    // A menu owns its own open state, so there is nothing to start open.
    if !is_menu {
        animation.push(toggle_field(
            "Start open",
            props.overlay_initially_open,
            move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::OverlayInitiallyOpen(value))
            },
        ));
    }

    // ── Assembly, in the order each widget reads ─────────────────────────────
    let mut sections: Vec<Element<'a, Message>> = vec![header.boxed()];

    let mut push = |title: &'a str, fields: Vec<Element<'a, Message>>| {
        if !fields.is_empty() {
            sections.push(section(title, field_grid(fields)));
        }
    };

    if is_layer {
        push("Window", window);
        push("Placement", placement);
        push("Size", size);
        push("Backdrop", dismissal);
        push("Appearance", appearance);
        push("Animation", animation);
    } else {
        push("Placement", placement);
        push("Size", size);
        push("Appearance", appearance);
        push("Behavior", dismissal);
        push(if is_moonveils { "Visibility" } else { "Animation" }, animation);
    }

    if is_menu {
        sections.push(menu_panel);
    }

    if is_anchored {
        sections.push(trigger);
    }

    let content = Column::with_children(sections)
        .spacing(MAIN_SPACING)
        .boxed();

    content
}

pub fn date_picker_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
    views: &'a BTreeMap<Uuid, AppView>,
    view_id: Uuid,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    // Single mode has one date; range mode has two.
    let initial_selection_fields: Vec<Element<'a, Message>> = match props.date_picker_mode {
        DatePickerSelectionMode::Single => vec![text_field(
            "Initial date",
            "YYYY-MM-DD",
            &props.date_picker_initial_single_date,
            move |value| Message::PropertyChanged(
                widget_id,
                PropertyChange::DatePickerInitialSingleDate(value),
            ),
        )],
        DatePickerSelectionMode::Range => vec![
            text_field(
                "Range start",
                "YYYY-MM-DD",
                &props.date_picker_initial_range_start,
                move |value| Message::PropertyChanged(
                    widget_id,
                    PropertyChange::DatePickerInitialRangeStart(value),
                ),
            ),
            text_field(
                "Range end",
                "YYYY-MM-DD",
                &props.date_picker_initial_range_end,
                move |value| Message::PropertyChanged(
                    widget_id,
                    PropertyChange::DatePickerInitialRangeEnd(value),
                ),
            ),
        ],
    };

    let time_controls: Element<'a, Message> = if props.date_picker_show_time {
        section(
            "Initial time",
            field_grid(vec![
                slider_field(
                    "Hour",
                    0.0..=23.0,
                    props.date_picker_initial_hour as f32,
                    move |value| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::DatePickerInitialHour(value.round() as u32),
                    ),
                ),
                slider_field(
                    "Minute",
                    0.0..=59.0,
                    props.date_picker_initial_minute as f32,
                    move |value| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::DatePickerInitialMinute(value.round() as u32),
                    ),
                ),
            ]),
        )
    } else {
        nothing()
    };
    let content = column![
        custom_style_picker(custom_styles, widget_id, props, ThemePaneEnum::Button, true),
        conditional_style_section(
            widget_id,
            props,
            theme,
            view_id,
            h.root(),
            views,
            type_system
        ),
        section(
            "Picker",
            column![
                field_grid(
                    [
                        vec![
                            text_field(
                                "Trigger text",
                                "Select a date",
                                &props.text_content,
                                move |value| Message::PropertyChanged(
                                    widget_id,
                                    PropertyChange::TextContent(value),
                                ),
                            ),
                            pick_field(
                                "Mode",
                                props.date_picker_mode,
                                vec![
                                    DatePickerSelectionMode::Single,
                                    DatePickerSelectionMode::Range,
                                ],
                                move |value| Message::PropertyChanged(
                                    widget_id,
                                    PropertyChange::DatePickerSelectionMode(value),
                                ),
                            ),
                        ],
                        initial_selection_fields,
                        vec![
                            toggle_field(
                                "Include time",
                                props.date_picker_show_time,
                                move |value| Message::PropertyChanged(
                                    widget_id,
                                    PropertyChange::DatePickerShowTime(value),
                                ),
                            ),
                            toggle_field(
                                "Start open",
                                props.date_picker_initially_open,
                                move |value| Message::PropertyChanged(
                                    widget_id,
                                    PropertyChange::DatePickerInitiallyOpen(value),
                                ),
                            ),
                        ],
                    ]
                    .into_iter()
                    .flatten()
                    .collect()
                ),
                text("The trigger text is used until the picker has a selected date.")
                    .size(LABEL_SIZE - 1.0)
                    .style(text::secondary),
            ]
            .spacing(LABEL_SPACING),
        ),
        time_controls,
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
        padding_controls(props.padding, widget_id, props.padding_mode, theme,),
        advanced_section(widget_id, props, theme),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn pane_grid_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    _type_system: &'a TypeSystem,
    custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;
    let own = |prop| shows_own_control(h.looks(), widget, prop);
    let change = move |change| Message::PropertyChanged(widget_id, change);

    let titles = widget.children.iter().map(|child| {
        let id = child.id;
        field(
            match child.properties.widget_name.is_empty() {
                true => child.name.as_str(),
                false => child.properties.widget_name.as_str(),
            },
            text_input("No title", &child.properties.pane_title)
                .on_input(move |title| {
                    Message::PropertyChanged(id, PropertyChange::PaneTitle(title))
                })
                .width(Length::Fill),
        )
    });
    let titles: Vec<_> = titles.collect();
    let hint = match titles.is_empty() {
        true => "Every widget in here is a pane. Add some first.",
        false => "A pane is dragged by its title. If one has a title, all get a bar for it.",
    };
    let mut layout = vec![pick_field(
        "Starts as",
        props.pane_layout,
        crate::panes::PaneLayout::ALL.to_vec(),
        move |layout| change(PropertyChange::PaneLayout(layout)),
    )];
    if props.pane_layout.has_share() {
        layout.push(slider_field(
            "First pane, %",
            5.0..=95.0,
            (props.pane_first_share * 100.0).round(),
            move |value| change(PropertyChange::PaneFirstShare(value / 100.0)),
        ));
    }
    layout.extend([
        slider_field("Smallest pane", 0.0..=400.0, props.pane_min_size, move |value| {
            change(PropertyChange::PaneMinSize(value))
        }),
        toggle_field("Resizable", props.pane_resizable, move |on| {
            change(PropertyChange::PaneResizable(on))
        }),
        toggle_field("Draggable", props.pane_draggable, move |on| {
            change(PropertyChange::PaneDraggable(on))
        }),
    ]);
    let mut look = Vec::new();
    if own(Prop::Spacing) {
        look.push(slider_field("Between panes", 0.0..=50.0, props.spacing, move |value| {
            change(PropertyChange::Spacing(value))
        }));
    }
    if own(Prop::TextSize) {
        look.push(slider_field("Title size", 8.0..=40.0, props.text_size, move |value| {
            change(PropertyChange::TextSize(value))
        }));
    }

    column![
        section("Panes", field_grid(layout)),
        section("Titles", column![field_grid(titles), note(hint)].spacing(LABEL_SPACING)),
        if h.looks().moon().is_none() {
            custom_style_picker(
                custom_styles,
                widget_id,
                props,
                ThemePaneEnum::Panegrid,
                own(Prop::Style),
            )
        } else {
            nothing()
        },
        if look.is_empty() { nothing() } else { section("Look", field_grid(look)) },
        if own(Prop::PadY) || own(Prop::PadX) {
            padding_controls(props.padding, widget_id, props.padding_mode, theme)
        } else {
            nothing()
        },
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
        section(
            "Bounds",
            field_grid(vec![
                max_width_control(widget_id, props.max_width),
                max_height_control(widget_id, props.max_height),
            ]),
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed()
}

pub fn split_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;
    let pane_hint = match props.orientation {
        Orientation::Vertical => "Child 1 is the left pane and child 2 is the right pane.",
        Orientation::Horizontal => "Child 1 is the top pane and child 2 is the bottom pane.",
    };
    let position_label = match props.split_strategy {
        SplitStrategy::Relative => "Split position",
        SplitStrategy::Start => "Start Pane Size",
        SplitStrategy::End => "End Pane Size",
    };

    // Relative splits run 0..1 and want two decimals; the pixel strategies
    // run to the pane size and want none.
    let position_field: Element<'a, Message> = match props.split_strategy {
        SplitStrategy::Relative => field(
            position_label,
            row![
                slider(0.0..=1.0, props.split_at, move |value| {
                    Message::PropertyChanged(widget_id, PropertyChange::SplitAt(value))
                })
                .step(0.01)
                .width(Length::Fill),
                text(format!("{:.2}", props.split_at))
                    .size(LABEL_SIZE)
                    .width(50),
            ]
            .spacing(LABEL_SPACING)
            .align_y(Alignment::Center),
        ),
        SplitStrategy::Start | SplitStrategy::End => slider_field(
            position_label,
            0.0..=props.split_at.max(800.0).ceil(),
            props.split_at,
            move |value| Message::PropertyChanged(widget_id, PropertyChange::SplitAt(value)),
        ),
    };

    let content = column![
        section(
            "Split",
            column![
                text(format!(
                    "Split lays out exactly two child panes with a draggable \
                     divider. {pane_hint}"
                ))
                .size(LABEL_SIZE)
                .style(text::secondary),
                field_grid(vec![
                    pick_field(
                        "Orientation",
                        props.orientation,
                        vec![Orientation::Vertical, Orientation::Horizontal],
                        move |value| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::Orientation(value),
                        ),
                    ),
                    pick_field(
                        "Sizing",
                        props.split_strategy,
                        vec![
                            SplitStrategy::Relative,
                            SplitStrategy::Start,
                            SplitStrategy::End,
                        ],
                        move |value| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::SplitStrategy(value),
                        ),
                    ),
                    position_field,
                    // Each of Moonveil's styles has a width of its own.
                    if h.looks().moon().is_some() {
                        nothing()
                    } else { slider_field(
                        "Handle width",
                        1.0..=32.0,
                        props.split_handle_width,
                        move |value| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::SplitHandleWidth(value),
                        ),
                    ) },
                ]),
            ]
            .spacing(LABEL_SPACING),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
        advanced_section(widget_id, props, _theme),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn float_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    let content = column![
        section(
            "Float",
            column![
                text("Float renders its child as an overlay when you scale or offset it.")
                    .size(LABEL_SIZE)
                    .style(text::secondary),
                field_grid(vec![
                    // Scale is a multiplier in twentieths, so it keeps its own
                    // two-decimal readout.
                    field(
                        "Scale",
                        row![
                            slider(0.25..=3.0, props.float_scale, move |value| {
                                Message::PropertyChanged(
                                    widget_id,
                                    PropertyChange::FloatScale(value),
                                )
                            })
                            .step(0.05)
                            .width(Length::Fill),
                            text(format!("{:.2}x", props.float_scale))
                                .size(LABEL_SIZE)
                                .width(50),
                        ]
                        .spacing(LABEL_SPACING)
                        .align_y(Alignment::Center),
                    ),
                    slider_field(
                        "Translate X",
                        -400.0..=400.0,
                        props.float_translate_x,
                        move |value| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::FloatTranslateX(value),
                        ),
                    ),
                    slider_field(
                        "Translate Y",
                        -400.0..=400.0,
                        props.float_translate_y,
                        move |value| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::FloatTranslateY(value),
                        ),
                    ),
                ]),
            ]
            .spacing(LABEL_SPACING),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
        advanced_section(widget_id, props, theme),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn responsive_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    let content = column![
        section(
            "Responsive",
            column![
                text(
                    "Child 1 is shown at or below the breakpoint width; child 2 is shown above it."
                )
                .size(LABEL_SIZE)
                .style(text::secondary),
                field_grid(vec![slider_field(
                    "Breakpoint",
                    240.0..=1600.0,
                    props.responsive_breakpoint,
                    move |value| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::ResponsiveBreakpoint(value),
                    ),
                )]),
            ]
            .spacing(LABEL_SPACING),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
        advanced_section(widget_id, props, theme),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn sensor_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &'a CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    let content = column![
        note("Says when what is inside comes into view, changes size or leaves."),
        section("Events", column![
            column![
                event_checkbox_row(
                    theme,
                    props.sensor_on_show,
                    "on_show",
                    "Fires when the widget enters the viewport and provides width and height",
                    move |value| Message::PropertyChanged(widget_id, PropertyChange::SensorOnShow(value)),
                ),
                event_checkbox_row(
                    theme,
                    props.sensor_on_resize,
                    "on_resize",
                    "Fires when the widget changes size while visible and provides width and height",
                    move |value| Message::PropertyChanged(widget_id, PropertyChange::SensorOnResize(value)),
                ),
                event_checkbox_row(
                    theme,
                    props.sensor_on_hide,
                    "on_hide",
                    "Fires when the widget leaves the viewport",
                    move |value| Message::PropertyChanged(widget_id, PropertyChange::SensorOnHide(value)),
                ),
            ]
            .spacing(LABEL_SPACING),
        ].spacing(LABEL_SPACING)),
        section(
            "Sensor",
            field_grid(vec![
                slider_field(
                    "Anticipate",
                    0.0..=600.0,
                    props.sensor_anticipate,
                    move |value| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::SensorAnticipate(value),
                    ),
                ),
                slider_field(
                    "Delay (ms)",
                    0.0..=5000.0,
                    props.sensor_delay_ms as f32,
                    move |value| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::SensorDelayMs(value.round() as u64),
                    ),
                ),
            ]),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
        advanced_section(widget_id, props, theme),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn mousearea_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    let content = column![
        note("Says what the mouse does over what is inside."),
        section("Events", column![
            column![
                note("Left button"),
                event_checkbox_row(
                    theme,
                    props.mousearea_on_press,
                    "on_press",
                    "Fires when the left mouse button is pressed over the widget",
                    move |v| Message::PropertyChanged(widget_id, PropertyChange::MouseAreaOnPress(v)),
                ),
                event_checkbox_row(
                    theme,
                    props.mousearea_on_release,
                    "on_release",
                    "Fires when the left mouse button is released over the widget",
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::MouseAreaOnRelease(v)
                    ),
                ),
                event_checkbox_row(
                    theme,
                    props.mousearea_on_double_click,
                    "on_double_click",
                    "Fires when the widget is double-clicked with the left mouse button",
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::MouseAreaOnDoubleClick(v)
                    ),
                ),
            ]
            .spacing(LABEL_SPACING),
            column![
                note("Right button"),
                event_checkbox_row(
                    theme,
                    props.mousearea_on_right_press,
                    "on_right_press",
                    "Fires when the right mouse button is pressed over the widget",
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::MouseAreaOnRightPress(v)
                    ),
                ),
                event_checkbox_row(
                    theme,
                    props.mousearea_on_right_release,
                    "on_right_release",
                    "Fires when the right mouse button is released over the widget",
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::MouseAreaOnRightRelease(v)
                    ),
                ),
            ]
            .spacing(LABEL_SPACING),
            column![
                note("Middle button"),
                event_checkbox_row(
                    theme,
                    props.mousearea_on_middle_press,
                    "on_middle_press",
                    "Fires when the middle mouse button is pressed over the widget",
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::MouseAreaOnMiddlePress(v)
                    ),
                ),
                event_checkbox_row(
                    theme,
                    props.mousearea_on_middle_release,
                    "on_middle_release",
                    "Fires when the middle mouse button is released over the widget",
                    move |v| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::MouseAreaOnMiddleRelease(v)
                    ),
                ),
            ]
            .spacing(LABEL_SPACING),
            column![
                note("Pointer and wheel"),
                event_checkbox_row(
                    theme,
                    props.mousearea_on_scroll,
                    "on_scroll",
                    "Fires when the user scrolls over the widget and provides the scroll delta",
                    move |v| Message::PropertyChanged(widget_id, PropertyChange::MouseAreaOnScroll(v)),
                ),
                event_checkbox_row(
                    theme,
                    props.mousearea_on_enter,
                    "on_enter",
                    "Fires when the pointer enters the widget bounds",
                    move |v| Message::PropertyChanged(widget_id, PropertyChange::MouseAreaOnEnter(v)),
                ),
                event_checkbox_row(
                    theme,
                    props.mousearea_on_move,
                    "on_move",
                    "Fires when the pointer moves over the widget and provides the pointer position",
                    move |v| Message::PropertyChanged(widget_id, PropertyChange::MouseAreaOnMove(v)),
                ),
                event_checkbox_row(
                    theme,
                    props.mousearea_on_exit,
                    "on_exit",
                    "Fires when the pointer leaves the widget bounds",
                    move |v| Message::PropertyChanged(widget_id, PropertyChange::MouseAreaOnExit(v)),
                ),
            ]
            .spacing(LABEL_SPACING),
        ]
        .spacing(SECTION_SPACING)),
        section(
            "Pointer",
            field(
                "Shape",
                pick_list(
                    props.mousearea_interaction,
                    MouseInteraction::ALL,
                    ToString::to_string,
                )
                .on_select(move |v| Message::PropertyChanged(
                    widget_id,
                    PropertyChange::MouseAreaInteraction(Some(v))
                ))
                .placeholder("Default")
                .width(Length::Fill),
            ),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn themer_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    let content = column![
        section(
            "Themer",
            column![
                field_grid(vec![field(
                    "Theme",
                    pick_list(props.themer_theme.clone(), Theme::ALL, ToString::to_string)
                        .on_select(move |theme| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::ThemerTheme(Some(theme)),
                        ))
                        .placeholder("Inherit from parent")
                        .width(Length::Fill),
                )]),
                text("Themer applies a theme to all its children.")
                    .size(LABEL_SIZE)
                    .style(text::secondary),
            ]
            .spacing(LABEL_SPACING),
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn grid_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    let columns_str = props.grid_columns.to_string();
    let spacing_str = format!("{}", props.grid_spacing);
    let fixed_width_str = match props.grid_fixed_width {
        Some(w) => format!("{}", w),
        None => String::new(),
    };
    let fluid_max_str = format!("{}", props.grid_fluid_max_width);

    let content = column![
        section(
            "Grid",
            column![
                text("Grid distributes children in a uniform column layout.")
                    .size(LABEL_SIZE)
                    .style(text::secondary),
                field_grid(vec![
                    toggle_field("Fluid columns", props.grid_use_fluid, move |v| {
                        Message::PropertyChanged(widget_id, PropertyChange::GridUseFluid(v))
                    }),
                    // Fluid mode derives the column count from a maximum
                    // column width; fixed mode is told the count outright.
                    if props.grid_use_fluid {
                        text_field("Max column width", "200", fluid_max_str, move |s| {
                            let v = parse_f32(&s, props.grid_fluid_max_width);
                            Message::PropertyChanged(
                                widget_id,
                                PropertyChange::GridFluidMaxWidth(v),
                            )
                        })
                    } else {
                        text_field("Columns", "3", columns_str, move |s| {
                            let v = s
                                .trim()
                                .parse::<usize>()
                                .unwrap_or(props.grid_columns)
                                .max(1);
                            Message::PropertyChanged(widget_id, PropertyChange::GridColumns(v))
                        })
                    },
                    text_field("Spacing", "0", spacing_str, move |s| {
                        let v = parse_f32(&s, props.grid_spacing);
                        Message::PropertyChanged(widget_id, PropertyChange::GridSpacing(v))
                    }),
                    text_field("Fixed width", "fill", fixed_width_str, move |s| {
                        let v = if s.trim().is_empty() {
                            None
                        } else {
                            parse_f32(&s, props.grid_fixed_width.unwrap_or(0.0)).into()
                        };
                        Message::PropertyChanged(widget_id, PropertyChange::GridFixedWidth(v))
                    }),
                ]),
                text(if props.grid_use_fluid {
                    "Columns fill the available space up to the maximum width. \
                     Fixed width sizes the whole grid; leave it empty to fill."
                } else {
                    "Fixed width sizes the whole grid; leave it empty to fill."
                })
                .size(LABEL_SIZE - 1.0)
                .style(text::secondary),
            ]
            .spacing(LABEL_SPACING),
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn pin_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let w = h.get_widget_by_id(widget_id).unwrap();
    let props = &w.properties;

    let x_str = if props.draft_pin_x.is_empty() {
        format!("{}", props.pin_point.x)
    } else {
        props.draft_pin_x.clone()
    };
    let y_str = if props.draft_pin_y.is_empty() {
        format!("{}", props.pin_point.y)
    } else {
        props.draft_pin_y.clone()
    };

    let content = column![
        section(
            "Position",
            field_grid(vec![
                text_field("X", "0", x_str, move |s| {
                    let v = parse_f32(&s, props.pin_point.x);
                    Message::PropertyChanged(widget_id, PropertyChange::PinX(v))
                }),
                text_field("Y", "0", y_str, move |s| {
                    let v = parse_f32(&s, props.pin_point.y);
                    Message::PropertyChanged(widget_id, PropertyChange::PinY(v))
                }),
            ]),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}


/// Which list of the view's state a table shows. Nothing if there is none to
/// choose.
fn rows_field<'a>(h: &'a WidgetHierarchy, widget: &Widget) -> Element<'a, Message> {
    let id = widget.id;
    let code = widget.properties.rows_from.clone();
    if h.lists.is_empty() && code.is_empty() {
        return text("To show rows from your state, add a list of a struct to it on the Data page.")
            .size(LABEL_SIZE)
            .style(text::secondary)
            .boxed();
    }
    let selected = h.lists.iter().find(|list| list.code == code).cloned();
    let gone = format!("{code} (gone)");
    field(
        "Rows",
        pick_list(selected, &h.lists[..], ToString::to_string)
            .on_select(move |list| {
                Message::PropertyChanged(id, PropertyChange::RowsFrom(list.code, list.item))
            })
            .placeholder(if code.is_empty() { "A list of its own".to_string() } else { gone })
            .width(Length::Fill),
    )
}

/// The `advanced-table` data grid.
///
/// Distinct from [`table_controls`], which is iced's own `table`: a static
/// layout with no scrolling, sorting or selection of its own. Everything here
/// that reports something back adds a field to the generated app and a message
/// that writes it — the widget holds no state, by design.
pub fn data_table_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    theme: &Theme,
    type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;
    let own = |prop| shows_own_control(h.looks(), widget, prop);

    let struct_names: Vec<String> = type_system
        .all_structs()
        .iter()
        .map(|def| def.name.clone())
        .collect();

    let selected_struct = props
        .data_table_referenced_struct
        .and_then(|id| type_system.get_struct(id))
        .map(|def| def.name.clone());

    // ── Data source ──────────────────────────────────────────────────────────
    let source: Element<'a, Message> = if struct_names.is_empty() {
        text("Define a struct in the type editor first — its fields become the columns.")
            .size(LABEL_SIZE)
            .style(text::warning)
            .boxed()
    } else {
        field(
            "Struct",
            pick_list(selected_struct, struct_names, ToString::to_string)
                .on_select(move |name| {
                    let id = type_system.get_struct_by_name(&name).map(|def| def.id);

                    Message::PropertyChanged(widget_id, PropertyChange::DataTableStruct(id))
                })
                .placeholder("Choose a struct\u{2026}")
                .width(Length::Fill),
        )
    };

    let mut sections = vec![
        section("Data source", column![rows_field(h, widget), source].spacing(FIELD_SPACING)),
    ];

    // Everything below is per-column, so there is nothing to show until the
    // columns exist.
    if !props.data_table_columns.is_empty() {
        sections.push(section(
            "Columns",
            column(
                props
                    .data_table_columns
                    .iter()
                    .enumerate()
                    .map(|(index, spec)| {
                        data_table_column_row(widget_id, index, spec, props)
                    })
                    .collect::<Vec<_>>(),
            )
            .spacing(SECTION_SPACING),
        ));

        sections.push(section(
            "Header groups",
            column![
                text(
                    "A group is a header cell spanning the columns assigned to it. \
                     Joining one moves the column beside the group's others, since \
                     a group needs an unbroken run to draw its label across."
                )
                .size(LABEL_SIZE)
                .style(text::secondary),
                column(
                    props
                        .data_table_groups
                        .iter()
                        .enumerate()
                        .map(|(index, group)| data_table_group_row(widget_id, index, group))
                        .collect::<Vec<_>>(),
                )
                .spacing(LABEL_SPACING),
                button(text("+ group").size(LABEL_SIZE))
                    .on_press(Message::PropertyChanged(
                        widget_id,
                        PropertyChange::DataTableGroupAdded
                    ))
                    .style(button::secondary),
            ]
            .spacing(LABEL_SPACING),
        ));
    }

    sections.push(section(
        "Appearance",
        field_grid(vec![
            float_field("Row spacing", props.data_table_spacing, move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::DataTableSpacing(value))
            }),
            if own(Prop::TextSize) {
                slider_field("Font size", 8.0..=32.0, props.text_size, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::TextSize(v))
                })
            } else {
                nothing()
            },
            float_field(
                "Min row height",
                props.data_table_min_row_height,
                move |value| Message::PropertyChanged(
                    widget_id,
                    PropertyChange::DataTableMinRowHeight(value)
                ),
            ),
            toggle_field("Bold headers", props.data_table_bold_headers, move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::DataTableBoldHeaders(value))
            }),
        ]),
    ));

    // ── Columns and fit ──────────────────────────────────────────────────────
    let mut fit = vec![
        pick_field(
            "When columns overflow",
            props.data_table_overflow,
            DataTableOverflow::ALL,
            move |value| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::DataTableOverflowMode(value),
                )
            },
        ),
        toggle_field("Resizable columns", props.data_table_resizable, move |value| {
            Message::PropertyChanged(widget_id, PropertyChange::DataTableResizable(value))
        }),
    ];

    if props.data_table_resizable {
        fit.push(float_field(
            "Min column width",
            props.data_table_min_column_width,
            move |value| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::DataTableMinColumnWidth(value),
                )
            },
        ));
    }

    fit.push(toggle_field(
        "Measure every row",
        props.data_table_measure_all,
        move |value| {
            Message::PropertyChanged(widget_id, PropertyChange::DataTableMeasureAll(value))
        },
    ));

    // Measuring every row is exact and costs a pass over all of them; the
    // sample is the alternative, so the two are never both offered.
    if !props.data_table_measure_all {
        fit.push(float_field(
            "Rows measured",
            props.data_table_measure_sample,
            move |value| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::DataTableMeasureSample(value),
                )
            },
        ));
    }

    sections.push(section("Column fit", field_grid(fit)));

    // ── Scrolling ────────────────────────────────────────────────────────────
    sections.push(section(
        "Scrolling",
        column![
            text(
                "The body scrolls under the sticky header only when the table has a \
                 bounded height — Fill, a fixed height, or a sized container. Same \
                 rule as `scrollable`."
            )
            .size(LABEL_SIZE)
            .style(text::secondary),
            field_grid(vec![
                pick_field(
                    "Vertical",
                    props.data_table_vertical_scroll,
                    DataTableScrollPolicy::ALL,
                    move |value| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::DataTableVerticalScroll(value)
                    ),
                ),
                pick_field(
                    "Horizontal",
                    props.data_table_horizontal_scroll,
                    DataTableScrollPolicy::ALL,
                    move |value| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::DataTableHorizontalScroll(value)
                    ),
                ),
                float_field(
                    "Scrollbar width",
                    props.data_table_scrollbar_width,
                    move |value| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::DataTableScrollbarWidth(value)
                    ),
                ),
            ]),
        ]
        .spacing(LABEL_SPACING),
    ));

    // ── Selection and interaction ────────────────────────────────────────────
    let mut interaction = vec![
        pick_field(
            "Rows",
            props.data_table_row_selection,
            DataTableSelection::ALL,
            move |value| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::DataTableRowSelection(value),
                )
            },
        ),
        pick_field(
            "Columns",
            props.data_table_column_selection,
            DataTableSelection::ALL,
            move |value| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::DataTableColumnSelection(value),
                )
            },
        ),
        pick_field(
            "Cells",
            props.data_table_cell_selection,
            DataTableSelection::ALL,
            move |value| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::DataTableCellSelection(value),
                )
            },
        ),
    ];

    // With cell selection on, a body click means "this cell" — the gutter is
    // then the only place a click still means "this row", which is the whole
    // reason it exists.
    if props.data_table_cell_selection.is_on() && props.data_table_row_selection.is_on() {
        interaction.push(float_field(
            "Row gutter",
            props.data_table_gutter,
            move |value| {
                Message::PropertyChanged(widget_id, PropertyChange::DataTableGutter(value))
            },
        ));
    }

    interaction.push(toggle_field(
        "Sortable columns",
        props.data_table_sorting,
        move |value| Message::PropertyChanged(widget_id, PropertyChange::DataTableSorting(value)),
    ));

    interaction.push(toggle_field(
        "Drag to reorder",
        props.data_table_reorderable,
        move |value| {
            Message::PropertyChanged(widget_id, PropertyChange::DataTableReorderable(value))
        },
    ));

    interaction.push(toggle_field(
        "Report Ctrl+C",
        props.data_table_on_copy,
        move |value| Message::PropertyChanged(widget_id, PropertyChange::DataTableOnCopy(value)),
    ));

    interaction.push(toggle_field(
        "Report right-click",
        props.data_table_on_right_click,
        move |value| {
            Message::PropertyChanged(widget_id, PropertyChange::DataTableOnRightClick(value))
        },
    ));

    let sorting_note: Element<'a, Message> = if props.data_table_sorting {
        text(
            "The table draws the control and reports the click — it does not \
             reorder the rows. Sort your own data in update() and hand them \
             back in the new order."
        )
        .size(LABEL_SIZE)
        .style(text::secondary)
        .boxed()
    } else {
        nothing()
    };

    sections.push(section(
        "Selection",
        column![field_grid(interaction), sorting_note].spacing(LABEL_SPACING),
    ));

    if own(Prop::PadY) || own(Prop::PadX) {
        sections.push(padding_controls(props.padding, widget_id, props.padding_mode, theme));
    }

    sections.push(size_controls_scrollable_aware(
        props.width,
        move |length| Message::PropertyChanged(widget_id, PropertyChange::Width(length)),
        props.height,
        move |length| Message::PropertyChanged(widget_id, PropertyChange::Height(length)),
        h,
        widget_id,
    ));
    sections.push(advanced_section(widget_id, props, theme));

    column(sections).spacing(SECTION_SPACING).boxed()
}

/// One column: what it shows, how wide it is, and where it sits.
fn data_table_column_row<'a>(
    widget_id: WidgetId,
    index: usize,
    spec: &'a DataTableColumn,
    props: &'a Properties,
) -> Element<'a, Message> {
    let mut fields = vec![
        text_field(
            "Header",
            &spec.field,
            spec.header.clone(),
            move |value| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::DataTableColumnHeader(index, value),
                )
            },
        ),
        pick_field(
            "Width",
            spec.sizing,
            DataTableSizing::ALL,
            move |value| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::DataTableColumnSizing(index, value),
                )
            },
        ),
    ];

    // Each sizing mode reads a different pair of numbers, so only its own are
    // offered.
    match spec.sizing {
        DataTableSizing::Fixed => fields.push(float_field("Exactly", spec.width, move |value| {
            Message::PropertyChanged(
                widget_id,
                PropertyChange::DataTableColumnWidth(index, value),
            )
        })),
        DataTableSizing::Fit => {
            fields.push(float_field("At least", spec.min_width, move |value| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::DataTableColumnMinWidth(index, value),
                )
            }));
            fields.push(float_field(
                "At most (0 = no cap)",
                spec.max_width,
                move |value| {
                    Message::PropertyChanged(
                        widget_id,
                        PropertyChange::DataTableColumnMaxWidth(index, value),
                    )
                },
            ));
        }
        DataTableSizing::Fill => {
            fields.push(float_field("Share", f32::from(spec.weight), move |value| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::DataTableColumnWeight(index, value),
                )
            }));
            fields.push(float_field("Shrink floor", spec.min_width, move |value| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::DataTableColumnMinWidth(index, value),
                )
            }));
        }
    }

    fields.push(pick_field(
        "Align",
        spec.align,
        vec![
            ContainerAlignX::Left,
            ContainerAlignX::Center,
            ContainerAlignX::Right,
        ],
        move |value| {
            Message::PropertyChanged(
                widget_id,
                PropertyChange::DataTableColumnAlign(index, value),
            )
        },
    ));

    // Only offered when the table reports sort clicks at all; a sort control
    // nothing listens to would draw and do nothing.
    if props.data_table_sorting {
        fields.push(toggle_field("Sortable", spec.sortable, move |value| {
            Message::PropertyChanged(
                widget_id,
                PropertyChange::DataTableColumnSortable(index, value),
            )
        }));
    }

    // A grouped column takes its stickiness from the group — that is what
    // keeps a group from being split by the frozen boundary.
    if spec.group.is_none() {
        fields.push(toggle_field("Frozen", spec.sticky, move |value| {
            Message::PropertyChanged(
                widget_id,
                PropertyChange::DataTableColumnSticky(index, value),
            )
        }));
    }

    if !props.data_table_groups.is_empty() {
        let groups: Vec<String> = std::iter::once("—".to_string())
            .chain(
                props
                    .data_table_groups
                    .iter()
                    .enumerate()
                    .map(|(position, group)| data_table_group_label(position, group)),
            )
            .collect();

        let selected = spec
            .group
            .and_then(|group| props.data_table_groups.get(group).map(|def| (group, def)))
            .map(|(group, def)| data_table_group_label(group, def))
            .unwrap_or_else(|| "—".to_string());

        let labels = groups.clone();

        fields.push(field(
            "Group",
            pick_list(Some(selected), groups, ToString::to_string)
                .on_select(move |choice: String| {
                    // Position in the list, less the leading "no group".
                    let group = labels
                        .iter()
                        .position(|label| *label == choice)
                        .filter(|position| *position > 0)
                        .map(|position| position - 1);

                    Message::PropertyChanged(
                        widget_id,
                        PropertyChange::DataTableColumnGroup(index, group),
                    )
                })
                .width(Length::Fill),
        ));
    }

    let order = row![
        button(text("\u{2191}").size(LABEL_SIZE))
            .on_press(Message::PropertyChanged(
                widget_id,
                PropertyChange::DataTableColumnMoved(index, true)
            ))
            .style(button::secondary),
        button(text("\u{2193}").size(LABEL_SIZE))
            .on_press(Message::PropertyChanged(
                widget_id,
                PropertyChange::DataTableColumnMoved(index, false)
            ))
            .style(button::secondary),
    ]
    .spacing(LABEL_SPACING);

    container(
        column![
            row![
                text(format!("{}. {}", index + 1, spec.field)).size(LABEL_SIZE),
                space::horizontal(),
                order,
            ]
            .align_y(Alignment::Center),
            field_grid(fields),
        ]
        .spacing(LABEL_SPACING),
    )
    .padding(6)
    .style(container::floating)
    .boxed()
}

/// One header group: its label, and whether it and its columns are frozen.
fn data_table_group_row<'a>(
    widget_id: WidgetId,
    index: usize,
    group: &'a DataTableGroup,
) -> Element<'a, Message> {
    row![
        text_field("Header", "Group", group.header.clone(), move |value| {
            Message::PropertyChanged(
                widget_id,
                PropertyChange::DataTableGroupHeader(index, value),
            )
        }),
        toggle_field("Frozen", group.sticky, move |value| {
            Message::PropertyChanged(
                widget_id,
                PropertyChange::DataTableGroupSticky(index, value),
            )
        }),
        button(text("\u{2715}").size(LABEL_SIZE))
            .on_press(Message::PropertyChanged(
                widget_id,
                PropertyChange::DataTableGroupRemoved(index)
            ))
            .style(button::danger),
    ]
    .spacing(SECTION_SPACING)
    .align_y(Alignment::End)
    .boxed()
}

/// A group as it reads in a picker — numbered, since two groups may share a
/// label and the picker matches on the text.
fn data_table_group_label(index: usize, group: &DataTableGroup) -> String {
    if group.header.trim().is_empty() {
        format!("{}. (unnamed)", index + 1)
    } else {
        format!("{}. {}", index + 1, group.header.trim())
    }
}
pub fn table_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let w = h.get_widget_by_id(widget_id).unwrap();
    let props = &w.properties;

    let chosen = props.table_referenced_struct.and_then(|id| type_system.get_struct(id));
    let struct_names: Vec<String> =
        type_system.all_structs().iter().map(|def| def.name.clone()).collect();

    let content = column![
        section(
            "Rows",
            column![
                rows_field(h, w),
                if struct_names.is_empty() {
                    text("There are no structs yet.").style(text::warning).boxed()
                } else {
                    field(
                        "Struct",
                        pick_list(
                            chosen.map(|def| def.name.clone()),
                            struct_names,
                            ToString::to_string,
                        )
                        .on_select(move |name| {
                            let id = type_system.get_struct_by_name(&name).map(|def| def.id);
                            Message::PropertyChanged(
                                widget_id,
                                PropertyChange::TableReferencedStruct(id),
                            )
                        })
                        .placeholder("Choose a struct\u{2026}")
                        .width(Length::Fill),
                    )
                },
                chosen.map(|def| {
                    let columns = def.fields.iter().map(|field| {
                        note(format!("{}: {}", field.name, field.field_type.label(type_system)))
                            .boxed()
                    });
                    row![
                        container(note("Columns")).width(LABEL_COLUMN),
                        column(columns).spacing(2).width(Length::Fill),
                    ]
                    .spacing(LABEL_SPACING)
                }),
            ]
            .spacing(LABEL_SPACING),
        ),
        section(
            "Table",
            field_grid(vec![
                slider_field("Padding X", 0.0..=30.0, props.table_padding_x, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::TablePaddingX(v))
                }),
                slider_field("Padding Y", 0.0..=30.0, props.table_padding_y, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::TablePaddingY(v))
                }),
                // Separators move in half pixels, so they keep a readout with
                // a decimal rather than the shared whole-number one.
                field(
                    "Separator X",
                    row![
                        slider(0.0..=10.0, props.table_separator_x, move |v| {
                            Message::PropertyChanged(widget_id, PropertyChange::TableSeparatorX(v))
                        })
                        .step(0.5)
                        .width(Length::Fill),
                        text(format!("{:.1}", props.table_separator_x))
                            .size(LABEL_SIZE)
                            .width(40),
                    ]
                    .spacing(LABEL_SPACING)
                    .align_y(Alignment::Center),
                ),
                field(
                    "Separator Y",
                    row![
                        slider(0.0..=10.0, props.table_separator_y, move |v| {
                            Message::PropertyChanged(widget_id, PropertyChange::TableSeparatorY(v))
                        })
                        .step(0.5)
                        .width(Length::Fill),
                        text(format!("{:.1}", props.table_separator_y))
                            .size(LABEL_SIZE)
                            .width(40),
                    ]
                    .spacing(LABEL_SPACING)
                    .align_y(Alignment::Center),
                ),
                toggle_field("Bold headers", props.table_bold_headers, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::TableBoldHeaders(v))
                }),
            ]),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn view_reference_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    views: &'a BTreeMap<Uuid, AppView>,
    view_id: Uuid,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    // Not the view this is in, nor one that shows it: it would be inside
    // itself. By ID, because two views can have the same name.
    let mut possible: Vec<&AppView> = views
        .values()
        .filter(|view| !crate::schema::is_in(views, view.id, view_id))
        .collect();
    possible.sort_by_key(|view| view.order);
    let possible: Vec<Uuid> = possible.into_iter().map(|view| view.id).collect();
    let held: Vec<Uuid> =
        props.referenced_view_id.iter().chain(&props.extra_view_ids).copied().collect();
    // Each once, and what is chosen already where it is chosen.
    let free = move |here: Option<Uuid>| -> Vec<Uuid> {
        let is_free = |id: &Uuid| Some(*id) == here || !held.contains(id);
        possible.iter().copied().filter(is_free).collect()
    };
    let name_of = move |id: &Uuid| views.get(id).map(|view| view.name.clone()).unwrap_or_default();
    let known = move |id: Uuid| views.contains_key(&id).then_some(id);
    let next = free(None).first().copied().filter(|_| props.referenced_view_id.is_some());

    let content = column![
        section(
            "View",
            column![
                field(
                    "Shows",
                    pick_list(
                        props.referenced_view_id.and_then(known),
                        free(props.referenced_view_id),
                        name_of,
                    )
                    .on_select(move |id| {
                        let change = PropertyChange::ViewReferenceId(Some(id), name_of(&id));
                        Message::PropertyChanged(widget_id, change)
                    })
                    .placeholder("Choose a view\u{2026}")
                    .width(Length::Fill),
                ),
                props
                    .referenced_view_id
                    .filter(|id| !views.contains_key(id))
                    .map(|_| text("That view no longer exists.").style(text::danger)),
            ]
            .spacing(LABEL_SPACING),
        ),
        section(
            "Views to switch to",
            column(props.extra_view_ids.iter().enumerate().map(|(at, extra)| {
                row![
                    pick_list(known(*extra), free(Some(*extra)), name_of)
                        .on_select(move |id| {
                            Message::PropertyChanged(widget_id, PropertyChange::SetExtraViewRef(at, id))
                        })
                    .placeholder("Choose a view\u{2026}")
                    .width(Length::Fill),
                    button(icon::x().size(ui::BODY)).style(button::text).padding(6).on_press(
                        Message::PropertyChanged(widget_id, PropertyChange::RemoveExtraViewRef(at))
                    ),
                ]
                .spacing(LABEL_SPACING)
                .align_y(Alignment::Center)
                .boxed()
            }))
            .push(
                button(text("Add a view"))
                    .style(button::secondary)
                    .on_press_maybe(next.map(|id| {
                        Message::PropertyChanged(widget_id, PropertyChange::AddExtraViewRef(id))
                    }))
                    .boxed(),
            )
            .extend((!props.extra_view_ids.is_empty()).then(|| {
                button(text("Add the pages these lead to"))
                    .style(button::secondary)
                    .on_press(Message::PropertyChanged(widget_id, PropertyChange::BringPages))
                    .boxed()
            }))
            .extend((!props.extra_view_ids.is_empty()).then(|| {
                note("Which one is shown is kept in the state, where a flow can change it.").boxed()
            }))
            .spacing(LABEL_SPACING),
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

pub fn icon_controls<'a>(
    h: &'a WidgetHierarchy,
    widget_id: WidgetId,
    _theme: &Theme,
    _type_system: &'a TypeSystem,
    _custom_styles: &CustomThemes,
    _preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    let widget = h.get_widget_by_id(widget_id).expect("widget exists");
    let props = &widget.properties;

    let picker = icon_picker(
        &props.icon_family,
        &props.icon_name,
        &props.icon_picker_filter,
                props.icon_picker_window,
        move |family| Message::PropertyChanged(widget_id, PropertyChange::IconFamily(family)),
        move |v| Message::PropertyChanged(widget_id, PropertyChange::IconPickerFilter(v)),
        icon_scroll_handler(widget_id),
        move |family, name, codepoint| {
            Message::PropertyChanged(
                widget_id,
                PropertyChange::IconSelected(family, name, codepoint),
            )
        },
    );

    let content = column![
        section(
            "Icon",
            field_grid(vec![
                field("Icon", picker),
                slider_field("Size", 8.0..=128.0, props.icon_size, move |v| {
                    Message::PropertyChanged(widget_id, PropertyChange::IconSize(v))
                }),
            ]),
        ),
        size_controls_scrollable_aware(
            props.width,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Width(l)),
            props.height,
            move |l| Message::PropertyChanged(widget_id, PropertyChange::Height(l)),
            h,
            widget_id,
        ),
    ]
    .spacing(MAIN_SPACING)
    .boxed();

    content
}

fn parse_f32(s: &str, default: f32) -> f32 {
    s.trim().parse::<f32>().unwrap_or(default)
}

fn color_hex_input<'a, F>(current: &'a str, on_change: F) -> Element<'a, Message>
where
    F: Fn(String) -> Message + 'a + Copy,
{
    text_input("#RRGGBB or #RRGGBBAA", current).on_input(on_change).width(Length::Fill).boxed()
}

/// Helper for scrollable-aware size controls
pub fn size_controls_scrollable_aware<'a>(
    width_now: Length,
    on_width: impl Fn(Length) -> Message + 'a + Copy,
    height_now: Length,
    on_height: impl Fn(Length) -> Message + 'a + Copy,
    hierarchy: &'a WidgetHierarchy,
    widget_id: WidgetId,
) -> Element<'a, Message> {
    let widget = hierarchy.get_widget_by_id(widget_id);
    let props = widget.map(|w| &w.properties);
    let own = |prop| {
        widget.is_none_or(|widget| shows_own_control(hierarchy.looks(), widget, prop))
    };

    if !own(Prop::Width) && !own(Prop::Height) {
        return nothing();
    }
    let length = |is_height: bool, now: Length| {
        let (can_fill, was) = scroll_limits(hierarchy, widget_id, is_height);
        let draft = props.map(|p| match (now, is_height) {
            (Length::FillPortion(_), false) => p.draft_fill_portion_width.as_str(),
            (Length::FillPortion(_), true) => p.draft_fill_portion_height.as_str(),
            (_, false) => p.draft_fixed_width.as_str(),
            (_, true) => p.draft_fixed_height.as_str(),
        });
        let on_draft = move |typed| {
            Message::PropertyChanged(
                widget_id,
                match (now, is_height) {
                    (Length::Fixed(_), false) => PropertyChange::DraftFixedWidth(typed),
                    (Length::Fixed(_), true) => PropertyChange::DraftFixedHeight(typed),
                    (Length::FillPortion(_), false) => PropertyChange::DraftFillPortionWidth(typed),
                    (Length::FillPortion(_), true) => PropertyChange::DraftFillPortionHeight(typed),
                    _ => PropertyChange::Noop,
                },
            )
        };
        let label = if is_height { "Height" } else { "Width" };
        let draft = draft.unwrap_or_default();
        match is_height {
            true => length_field(label, now, can_fill, was, Some((draft, on_draft)), on_height),
            false => length_field(label, now, can_fill, was, Some((draft, on_draft)), on_width),
        }
    };

    section(
        "Size",
        field_grid(vec![
            if own(Prop::Width) { length(false, width_now) } else { nothing() },
            if own(Prop::Height) { length(true, height_now) } else { nothing() },
        ]),
    )
}

/// The pixel value a length picker reaches for when it has none of its own.
const DEFAULT_LENGTH_PX: f32 = 120.0;
const DEFAULT_LENGTH_PORTION: u16 = 1;
const DEFAULT_LENGTH_MIN: f32 = 0.0;
const DEFAULT_LENGTH_MAX: f32 = 400.0;

/// Pulls a bounded length apart into the values its editors each own.
///
/// A length that is not bounded still answers, with defaults — that is what
/// makes switching *to* `Bounded` land somewhere sensible.
fn bounded_parts(current: Length) -> (SizingChoice, u16, BoundsChoice, f32, f32) {
    let Length::Bounded { bounds, sizing } = current else {
        let sizing = match current {
            Length::Fill => SizingChoice::Fill,
            Length::FillPortion(_) => SizingChoice::FillPortion,
            Length::Shrink => SizingChoice::Shrink,
            _ => SizingChoice::Fit,
        };

        let portion = match current {
            Length::FillPortion(portion) => portion,
            _ => DEFAULT_LENGTH_PORTION,
        };

        return (
            sizing,
            portion,
            BoundsChoice::Max,
            DEFAULT_LENGTH_MIN,
            DEFAULT_LENGTH_MAX,
        );
    };

    let portion = match sizing {
        Sizing::Fill(portion) => portion,
        _ => DEFAULT_LENGTH_PORTION,
    };

    let (min, max) = match bounds {
        Bounds::Min(min) => (min, DEFAULT_LENGTH_MAX.max(min)),
        Bounds::Max(max) => (DEFAULT_LENGTH_MIN, max),
        Bounds::Both { min, max } => (min, max),
    };

    (
        SizingChoice::from_sizing(sizing),
        portion,
        BoundsChoice::from_bounds(bounds),
        min,
        max,
    )
}

/// A labelled number that keeps its value while it is being typed into.
///
/// These edit a `Length` straight through, so there is nowhere to park a
/// half-typed string: an unparseable field reads as "unchanged" rather than
/// snapping the widget to zero on the way to `12`.
fn pixel_field<'a, M: Clone + 'a>(
    label: &'a str,
    value: f32,
    on_change: impl Fn(f32) -> M + 'a,
) -> Element<'a, M> {
    text_field(label, "120", format!("{value}"), move |input| {
        on_change(input.trim().parse::<f32>().unwrap_or(value))
    })
}

fn portion_of(typed: &str, now: u16) -> u16 {
    typed.trim().parse::<u16>().map_or(now, |portion| portion.max(1))
}

/// A length: its kind, the number that goes with it beside it, and whatever
/// else that kind takes on the lines below.
///
/// `draft` is what has been typed so far, for a caller that keeps it: it lets
/// the number sit empty on the way to another one.
pub fn length_field<'a, M: Clone + 'a>(
    label: &'a str,
    current: Length,
    can_fill: bool,
    was: Option<Length>,
    draft: Option<(&'a str, impl Fn(String) -> M + 'a)>,
    on_change: impl Fn(Length) -> M + 'a + Copy,
) -> Element<'a, M> {
    let kind = pick_list(
        Some(LengthChoice::from_length(current)),
        length_choices(can_fill),
        ToString::to_string,
    )
    .on_select(move |choice| on_change(length_for_choice(choice, current)))
    .width(Length::Fill);

    let committed = match current {
        Length::Fixed(pixels) => Some(format!("{pixels}")),
        Length::FillPortion(portion) if can_fill => Some(portion.to_string()),
        _ => None,
    };
    let number = committed.map(|committed| {
        match draft {
            Some((typed, on_draft)) => text_input(committed, typed).on_input(on_draft),
            None => text_input("", committed).on_input(move |typed| {
                on_change(match current {
                    Length::FillPortion(now) => Length::FillPortion(portion_of(&typed, now)),
                    Length::Fixed(now) => Length::Fixed(typed.trim().parse().unwrap_or(now)),
                    other => other,
                })
            }),
        }
        .width(72)
    });
    let unit = match current {
        Length::Fixed(_) => Some(note("px").width(Length::Fit)),
        _ => None,
    };

    column![field(
        label,
        row![kind, number, unit].spacing(LABEL_SPACING).align_y(Alignment::Center),
    )]
    .extend(length_details(current, can_fill, on_change))
    .extend(was.filter(|_| !can_fill).map(|was| {
        note(format!(
            "What scrolls has no end to fill, so this is no longer {}.",
            length_to_string(was)
        ))
        .boxed()
    }))
    .spacing(FIELD_SPACING)
    .boxed()
}

/// What a bounded or a fluid length takes besides its kind.
fn length_details<'a, M: Clone + 'a>(
    current: Length,
    can_fill: bool,
    on_change: impl Fn(Length) -> M + 'a + Copy,
) -> Vec<Element<'a, M>> {
    match current {
        Length::Bounded { .. } => {
            let (sizing, portion, bounds, min, max) = bounded_parts(current);
            let rebuild = move |sizing: SizingChoice, portion, bounds: BoundsChoice, min, max| {
                on_change(Length::Bounded {
                    bounds: bounds.to_bounds(min, max),
                    sizing: sizing.to_sizing(portion),
                })
            };
            let sizings: Vec<SizingChoice> = SizingChoice::ALL
                .iter()
                .copied()
                .filter(|choice| {
                    can_fill || !matches!(choice, SizingChoice::Fill | SizingChoice::FillPortion)
                })
                .collect();

            let mut fields = vec![pick_field("Grows by", sizing, sizings, move |sizing| {
                rebuild(sizing, portion, bounds, min, max)
            })];
            if sizing == SizingChoice::FillPortion {
                fields.push(text_field("Portion", "1", portion.to_string(), move |typed| {
                    rebuild(sizing, portion_of(&typed, portion), bounds, min, max)
                }));
            }
            fields.push(pick_field(
                "Bounded at",
                bounds,
                BoundsChoice::ALL.to_vec(),
                move |bounds| rebuild(sizing, portion, bounds, min, max),
            ));
            if bounds != BoundsChoice::Max {
                fields.push(pixel_field("Minimum", min, move |min| {
                    rebuild(sizing, portion, bounds, min, max)
                }));
            }
            if bounds != BoundsChoice::Min {
                fields.push(pixel_field("Maximum", max, move |max| {
                    rebuild(sizing, portion, bounds, min, max)
                }));
            }
            fields
        }

        Length::Fluid(constraint) => {
            let min = match constraint {
                Constraint::Min(min) => min,
                Constraint::Max => DEFAULT_LENGTH_MIN,
            };
            let mut fields = vec![pick_field(
                "Limit",
                ConstraintChoice::from_constraint(constraint),
                ConstraintChoice::ALL.to_vec(),
                move |choice| on_change(Length::Fluid(choice.to_constraint(min))),
            )];
            if matches!(constraint, Constraint::Min(_)) {
                fields.push(pixel_field("Minimum", min, move |min| {
                    on_change(Length::Fluid(Constraint::Min(min)))
                }));
            }
            fields
        }

        _ => Vec::new(),
    }
}

/// Turns a chosen kind into a length, keeping whatever the current one can
/// lend it.
fn length_for_choice(choice: LengthChoice, current: Length) -> Length {
    let (sizing, portion, bounds, min, max) = bounded_parts(current);

    match choice {
        LengthChoice::Fill => Length::Fill,
        LengthChoice::FillPortion => match current {
            Length::FillPortion(portion) => Length::FillPortion(portion),
            _ => Length::FillPortion(DEFAULT_LENGTH_PORTION),
        },
        LengthChoice::Fit => Length::Fit,
        LengthChoice::Shrink => Length::Shrink,
        LengthChoice::Fixed => match current {
            Length::Fixed(pixels) => Length::Fixed(pixels),
            _ => Length::Fixed(DEFAULT_LENGTH_PX),
        },
        LengthChoice::Bounded => Length::Bounded {
            bounds: bounds.to_bounds(min, max),
            sizing: sizing.to_sizing(portion),
        },
        LengthChoice::Fluid => match current {
            Length::Fluid(constraint) => Length::Fluid(constraint),
            _ => Length::Fluid(Constraint::Max),
        },
    }
}

/// The kinds a length may take here.
///
/// A scrollable gives its child an unbounded axis to scroll through, so
/// nothing that fills can be measured against it.
fn length_choices(can_fill: bool) -> Vec<LengthChoice> {
    LengthChoice::ALL
        .iter()
        .copied()
        .filter(|choice| can_fill || !choice.needs_fill())
        .collect()
}

/// Whether a widget may fill along an axis, and what it was before something
/// that scrolls took that away.
fn scroll_limits(
    hierarchy: &WidgetHierarchy,
    widget_id: WidgetId,
    is_height: bool,
) -> (bool, Option<Length>) {
    use iced::widget::scrollable::Direction;

    let blocked = hierarchy.get_scrollable_ancestor_info(widget_id).is_some_and(|(_, direction)| {
        match direction {
            Direction::Vertical(_) => is_height,
            Direction::Horizontal(_) => !is_height,
            Direction::Both { .. } => true,
        }
    });
    let was = hierarchy.get_widget_by_id(widget_id).filter(|_| blocked).and_then(|widget| {
        match is_height {
            true => widget.properties.saved_height_before_scrollable,
            false => widget.properties.saved_width_before_scrollable,
        }
    });
    (!blocked, was)
}

pub fn length_picker_scrollable_aware<'a>(
    label: &'a str,
    current: Length,
    on_change: impl Fn(Length) -> Message + 'a + Copy,
    hierarchy: &WidgetHierarchy,
    widget_id: WidgetId,
    is_height: bool, // true for height, false for width
) -> Element<'a, Message> {
    let (can_fill, was) = scroll_limits(hierarchy, widget_id, is_height);
    let draft = None::<(&str, fn(String) -> Message)>;
    length_field(label, current, can_fill, was, draft, on_change)
}

pub fn padding_controls<'a>(
    padding: Padding,
    widget_id: WidgetId,
    mode: PaddingMode,
    _theme: &Theme,
) -> Element<'a, Message> {
    padding_section(padding, mode, move |change| Message::PropertyChanged(widget_id, change))
}

/// The room inside a widget: all around, in pairs, or side by side.
pub fn padding_section<'a, M: Clone + 'a>(
    padding: Padding,
    mode: PaddingMode,
    on_change: impl Fn(PropertyChange) -> M + Copy + 'a,
) -> Element<'a, M> {
    use PropertyChange as Change;

    let side = move |label: &'a str, value: f32, change: fn(f32) -> Change| {
        slider_field(label, 0.0..=50.0, value, move |value| on_change(change(value)))
    };
    let mut fields = vec![pick_field(
        "Sides",
        mode,
        vec![PaddingMode::Uniform, PaddingMode::Symmetric, PaddingMode::Individual],
        move |mode| on_change(Change::PaddingMode(mode)),
    )];
    match mode {
        PaddingMode::Uniform => fields.push(side("All", padding.top, Change::PaddingUniform)),
        PaddingMode::Symmetric => fields.extend([
            side("Vertical", padding.top, Change::PaddingVertical),
            side("Horizontal", padding.left, Change::PaddingHorizontal),
        ]),
        PaddingMode::Individual => fields.extend([
            side("Top", padding.top, Change::PaddingTop),
            side("Right", padding.right, Change::PaddingRight),
            side("Bottom", padding.bottom, Change::PaddingBottom),
            side("Left", padding.left, Change::PaddingLeft),
        ]),
    }
    section("Padding", field_grid(fields))
}

pub fn information<'a>(_theme: &Theme, info: &'a str) -> Element<'a, Message> {
    hint(icon::info().center().size(ui::BODY).style(text::secondary), info)
        .position(tooltip::Position::Top)
        .boxed()
}

fn with_event_info<'a>(
    control: Element<'a, Message>,
    theme: &Theme,
    info: &'a str,
) -> Element<'a, Message> {
    row![control, information(theme, info)]
        .spacing(LABEL_SPACING)
        .align_y(Alignment::Center)
        .boxed()
}

fn event_name_row<'a>(theme: &Theme, name: &'a str, info: &'a str) -> Element<'a, Message> {
    with_event_info(text(name).size(LABEL_SIZE).boxed(), theme, info)
}

fn event_checkbox_row<'a, F>(
    theme: &Theme,
    enabled: bool,
    name: &'a str,
    info: &'a str,
    on_toggle: F,
) -> Element<'a, Message>
where
    F: 'a + Fn(bool) -> Message,
{
    with_event_info(
        checkbox(enabled).label(name).on_toggle(on_toggle).boxed(),
        theme,
        info,
    )
}

pub fn clip_control<'a>(widget_id: WidgetId, clipped: bool, theme: &Theme) -> Element<'a, Message> {
    field(
        "Clipping",
        row![
            checkbox(clipped)
                .on_toggle(move |v| Message::PropertyChanged(widget_id, PropertyChange::Clip(v))),
            information(theme, "Child content beyond the bounds is cut off"),
        ]
        .spacing(LABEL_SPACING)
        .align_y(Alignment::Center),
    )
}

pub fn max_width_control<'a>(widget_id: WidgetId, max_width: Option<f32>) -> Element<'a, Message> {
    bounded_field("Max width", max_width, move |value| {
        Message::PropertyChanged(widget_id, PropertyChange::MaxWidth(value))
    })
}

pub fn max_height_control<'a>(
    widget_id: WidgetId,
    max_height: Option<f32>,
) -> Element<'a, Message> {
    bounded_field("Max height", max_height, move |value| {
        Message::PropertyChanged(widget_id, PropertyChange::MaxHeight(value))
    })
}

/// An optional pixel bound: a switch that turns it on, and an entry for it.
///
/// Turning it on starts at a size rather than zero, so the widget does not
/// vanish the moment the box is ticked.
fn bounded_field<'a>(
    label: &'a str,
    value: Option<f32>,
    on_change: impl Fn(Option<f32>) -> Message + 'a + Copy,
) -> Element<'a, Message> {
    const DEFAULT: f32 = 800.0;

    let control: Element<'a, Message> = match value {
        Some(value) => text_input("px", format!("{value}"))
            .on_input(move |raw| on_change(Some(raw.trim().parse().unwrap_or(value))))
            .width(Length::Fill)
            .boxed(),
        None => note("Off").boxed(),
    };

    field(
        label,
        row![
            checkbox(value.is_some()).on_toggle(move |on| on_change(on.then_some(DEFAULT))),
            control,
        ]
        .spacing(LABEL_SPACING)
        .align_y(Alignment::Center),
    )
}

/// The settings every container-ish widget carries: an id, bounds, clipping.
///
/// They are the same four everywhere they appear, and none of them is what
/// anyone opens the panel for, so they travel together at the end.
pub fn advanced_section<'a>(
    widget_id: WidgetId,
    props: &'a Properties,
    theme: &Theme,
) -> Element<'a, Message> {
    advanced_section_with(widget_id, props, theme, true)
}

fn advanced_section_with<'a>(
    widget_id: WidgetId,
    props: &'a Properties,
    theme: &Theme,
    show_max_width: bool,
) -> Element<'a, Message> {
    section(
        "Advanced",
        field_grid(vec![
            widget_id_control(widget_id, props.widget_id.clone(), theme),
            if show_max_width {
                max_width_control(widget_id, props.max_width)
            } else {
                nothing()
            },
            max_height_control(widget_id, props.max_height),
            clip_control(widget_id, props.clip, theme),
        ]),
    )
}

pub fn widget_id_control<'a>(
    widget_id: WidgetId,
    id: Option<String>,
    theme: &Theme,
) -> Element<'a, Message> {
    let is_set = id.is_some();

    let control: Element<'a, Message> = match id {
        Some(id) => text_input("widget_id", id)
            .on_input(move |v| {
                Message::PropertyChanged(widget_id, PropertyChange::WidgetId(Some(v)))
            })
            .width(Length::Fill)
            .boxed(),
        // With no id to edit there is room for the explanation instead.
        None => information(theme, "Use for programmatic access via widget::Id"),
    };

    field(
        "Widget id",
        row![
            checkbox(is_set).on_toggle(move |enabled| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::WidgetId(enabled.then(String::new)),
                )
            }),
            control,
        ]
        .spacing(LABEL_SPACING)
        .align_y(Alignment::Center),
    )
}

/// The widget's name, for the inspector's header.
///
/// It used to be a labelled field at the top of every property panel, under a
/// title that said the type — three lines to carry one string. In the header it
/// is the title: the type is the placeholder, so an unnamed widget reads as its
/// type and naming it replaces that in place.
pub fn widget_name<'a>(
    widget_id: WidgetId,
    name: &'a str,
    placeholder: &'a str,
) -> Element<'a, Message> {
    text_input(placeholder, name)
        .on_input(move |v| Message::PropertyChanged(widget_id, PropertyChange::WidgetName(v)))
        .size(ui::TITLE)
        .padding(padding::left(4).right(4).top(2).bottom(2))
        .style(text_input::in_place)
        .width(Length::Fill)
        .boxed()
}

/// Collects state fields available for conditional style: (display_label, field_path, variants).
/// `variants` is non-empty for enum/bool fields (use a pick_list), empty means use text_input.
fn collect_condition_fields(
    root: &Widget,
    view_id: Uuid,
    views: &BTreeMap<Uuid, AppView>,
    type_system: &TypeSystem,
) -> Vec<(String, String, Vec<String>)> {
    let mut out = Vec::new();
    if let Some(view) = views.get(&view_id) {
        for field in &view.custom_state {
            out.push((
                format!("{} ({})", field.name, field.field_type.label(type_system)),
                field.name.clone(),
                condition_variants_for_custom_field(&field.field_type, type_system),
            ));
        }
    }
    collect_condition_fields_rec(root, views, &mut out);
    out
}

fn collect_condition_fields_rec(
    widget: &Widget,
    views: &BTreeMap<Uuid, AppView>,
    out: &mut Vec<(String, String, Vec<String>)>,
) {
    if let Some(switcher) = ViewRefInfo::of(widget, views).filter(ViewRefInfo::is_multi) {
        let (field, name) = (format!("{}_selection", switcher.field_name), switcher.selection_type());
        let pages = switcher.held().filter_map(|(page, _)| switcher.selection(page));
        let pages = pages.map(|page| format!("{name}::{page}")).collect();
        out.push((format!("{field} ({name})"), field, pages));
    }
    for child in &widget.children {
        collect_condition_fields_rec(child, views, out);
    }
}

fn conditional_style_section<'a>(
    widget_id: WidgetId,
    props: &'a Properties,
    theme: &Theme,
    view_id: Uuid,
    root: &Widget,
    views: &'a BTreeMap<Uuid, AppView>,
    type_system: &TypeSystem,
) -> Element<'a, Message> {
    if props.active_style_name.is_none() {
        return nothing();
    }

    let fields = collect_condition_fields(root, view_id, views, type_system);
    let field_options: Vec<String> = fields.iter().map(|(d, _, _)| d.clone()).collect();

    // Find which field is currently selected
    let selected_field_display: Option<String> =
        props.style_condition_field.as_ref().and_then(|f| {
            fields
                .iter()
                .find(|(_, path, _)| path == f)
                .map(|(d, _, _)| d.clone())
        });

    // Get value options for the selected field
    let value_variants: Vec<String> = props
        .style_condition_field
        .as_ref()
        .and_then(|f| fields.iter().find(|(_, path, _)| path == f))
        .map(|(_, _, v)| v.clone())
        .unwrap_or_default();

    let chosen = props.style_condition_field.is_some();
    let on_value = move |value: String| {
        let value = Some(value).filter(|value| !value.is_empty());
        Message::PropertyChanged(widget_id, PropertyChange::StyleConditionValue(value))
    };
    let mut lines = vec![field(
        "By state",
        row![
            checkbox(chosen).on_toggle(move |on| {
                Message::PropertyChanged(
                    widget_id,
                    PropertyChange::StyleConditionField(on.then(String::new)),
                )
            }),
            information(theme, "Shows the alternate style while something in the state has a value. A flow can change it"),
        ]
        .spacing(LABEL_SPACING)
        .align_y(Alignment::Center),
    )];
    if chosen {
        lines.push(if field_options.is_empty() {
            let typed = props.style_condition_field.as_deref().unwrap_or_default();
            text_field("Field", "self.field_name", typed, move |typed| {
                let typed = Some(typed).filter(|typed| !typed.is_empty());
                Message::PropertyChanged(widget_id, PropertyChange::StyleConditionField(typed))
            })
        } else {
            field(
                "Field",
                pick_list(selected_field_display, field_options, ToString::to_string)
                    .on_select(move |label: String| {
                        let path = fields.iter().find(|(it, _, _)| *it == label);
                        let path = path.map_or(label.clone(), |(_, path, _)| path.clone());
                        Message::PropertyChanged(
                            widget_id,
                            PropertyChange::StyleConditionField(Some(path)),
                        )
                    })
                    .placeholder("Choose a field\u{2026}")
                    .width(Length::Fill),
            )
        });
        lines.push(if value_variants.is_empty() {
            let typed = props.style_condition_value.as_deref().unwrap_or_default();
            text_field("Equals", "value", typed, on_value)
        } else {
            field(
                "Equals",
                pick_list(
                    props.style_condition_value.clone(),
                    value_variants,
                    ToString::to_string,
                )
                .on_select(on_value)
                .placeholder("Choose a value\u{2026}")
                .width(Length::Fill),
            )
        });
    }

    section("Alternate style", field_grid(lines))
}

fn custom_style_picker<'a>(
    custom_themes: &'a CustomThemes,
    widget_id: WidgetId,
    props: &'a Properties,
    widget_type_enum: ThemePaneEnum,
    // Off while the design section is what picks the style.
    show_base: bool,
) -> Element<'a, Message> {
    let style_options = style_options_for_widget_type(custom_themes, widget_type_enum);
    let supports_active_style = matches!(
        widget_type_enum,
        ThemePaneEnum::Container
            | ThemePaneEnum::Button
            | ThemePaneEnum::Checkbox
            | ThemePaneEnum::Picklist
            | ThemePaneEnum::Progressbar
            | ThemePaneEnum::Radio
            | ThemePaneEnum::Slider
            | ThemePaneEnum::Toggler
    );

    if style_options.len() < 1 {
        // Don't show picker if there are no styles
        return nothing();
    }

    let pick = |label, chosen: &Option<String>, none, change: fn(Option<String>) -> PropertyChange| {
        field(
            label,
            pick_list(chosen.clone(), style_options.clone(), ToString::to_string)
                .on_select(move |name| Message::PropertyChanged(widget_id, change(Some(name))))
                .placeholder(none)
                .width(Length::Fill),
        )
    };
    let mut fields = Vec::new();
    if show_base {
        fields.push(pick("Style", &props.custom_style_name, "Default", PropertyChange::CustomStyle));
    }
    if supports_active_style {
        fields.push(pick("Alternate", &props.active_style_name, "None", PropertyChange::ActiveStyle));
    }
    if fields.is_empty() {
        return nothing();
    }
    section("Style", field_grid(fields))
}

fn condition_variants_for_custom_field(
    field_type: &FieldType,
    type_system: &TypeSystem,
) -> Vec<String> {
    match field_type {
        FieldType::Bool => vec!["true".to_string(), "false".to_string()],
        FieldType::CustomEnum(id) => type_system
            .get_enum(*id)
            .map(|enum_def| {
                enum_def
                    .variants
                    .iter()
                    .map(|variant| format!("{}::{}", enum_def.name, variant.name))
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

pub(crate) fn style_options_for_widget_type(
    custom_themes: &CustomThemes,
    widget_type_enum: ThemePaneEnum,
) -> Vec<String> {
    let mut style_options: Vec<String> = custom_themes
        .styles()
        .get(&widget_type_enum)
        .map(|styles| styles.keys().cloned().collect())
        .unwrap_or_default();
    let push_style_option = |style_options: &mut Vec<String>, name: &str| {
        if !style_options.iter().any(|existing| existing == name) {
            style_options.push(name.to_string());
        }
    };

    match widget_type_enum {
        ThemePaneEnum::Container | ThemePaneEnum::Panegrid => {
            for name in ContainerStyleType::all() {
                push_style_option(&mut style_options, &name);
            }
        }
        // Its field takes a text input's style as well.
        ThemePaneEnum::Combobox => {
            let inputs = custom_themes.styles().get(&ThemePaneEnum::TextInput);
            for name in inputs.into_iter().flat_map(|styles| styles.keys()) {
                push_style_option(&mut style_options, name);
            }
        }
        ThemePaneEnum::Button => {
            for name in ButtonStyleType::all() {
                push_style_option(&mut style_options, &name);
            }
        }
        ThemePaneEnum::Checkbox => {
            for name in ["Primary", "Secondary", "Success", "Danger"] {
                push_style_option(&mut style_options, name);
            }
        }
        ThemePaneEnum::Picklist
        | ThemePaneEnum::Slider
        | ThemePaneEnum::Radio
        | ThemePaneEnum::Toggler => {
            push_style_option(&mut style_options, "Default");
        }
        ThemePaneEnum::Collapsible => {
            for name in collapsible_style_options() {
                push_style_option(&mut style_options, &name);
            }
        }
        ThemePaneEnum::Rule => {
            for name in ["Default", "Weak"] {
                push_style_option(&mut style_options, name);
            }
        }
        ThemePaneEnum::Progressbar => {
            for name in ["Primary", "Secondary", "Success", "Warning", "Danger"] {
                push_style_option(&mut style_options, name);
            }
        }
        _ => {}
    }

    style_options
}

fn named_style_picker<'a>(
    custom_themes: &'a CustomThemes,
    widget_id: WidgetId,
    label: &'a str,
    selected_style: Option<String>,
    widget_type_enum: ThemePaneEnum,
    change: fn(Option<String>) -> PropertyChange,
) -> Element<'a, Message> {
    let style_options = style_options_for_widget_type(custom_themes, widget_type_enum);

    if style_options.is_empty() {
        return nothing();
    }

    field(
        label,
        pick_list(selected_style, style_options, ToString::to_string)
            .on_select(move |selection| Message::PropertyChanged(widget_id, change(Some(selection))))
            .placeholder("Default")
            .width(Length::Fill),
    )
}

/// The generated code for the selected widget, syntax-highlighted.
///
/// This used to be glued onto the bottom of every `*_controls` panel, along
/// with a scrollable and a 400px-tall box around the properties — three nested
/// scrollables by the time the inspector had wrapped the result in its own.
/// The panel is now just the properties; [`crate::views::inspector`] decides
/// what sits underneath them and how much room it gets.
pub fn widget_code_view<'a>(
    preview_content: &'a text_editor::Content,
) -> Element<'a, Message> {
    use std::sync::Arc;
    use tree_sitter_highlighter::{
        TreeSitterIcedHighlighter, TsSettings,
    };

    let settings = TsSettings {
        text: Arc::<str>::from(preview_content.text().as_str()),
    };

    text_editor(preview_content)
        .highlight_with::<TreeSitterIcedHighlighter>(
            settings,
            ui::code,
        )
        .on_action(Message::WidgetPreviewEdit)
        .style(text_editor::code)
        .font(ui::CODE)
        .size(ui::BODY)
        .height(Length::Fill)
        .boxed()
}

/// The role a widget plays inside an overlay parent, if any.
///
/// A row of a Menu or an item in a Toast carries settings that belong to that
/// role rather than to the widget's own type — any widget at all can be a menu
/// row. The trigger, which is a Menu's first child, is not a row.
pub fn overlay_child_role(h: &WidgetHierarchy, widget_id: WidgetId) -> Option<WidgetType> {
    let parent_id = h.find_parent_id(widget_id)?;
    let parent = h.get_widget_by_id(parent_id)?;

    match parent.widget_type {
        WidgetType::Toast => Some(WidgetType::Toast),
        WidgetType::Menu => {
            let is_trigger = parent
                .children
                .first()
                .is_some_and(|first| first.id == widget_id);

            (!is_trigger).then_some(WidgetType::Menu)
        }
        // A submenu's own children are rows of that submenu.
        WidgetType::Popover | WidgetType::Layer => None,
        _ => {
            let grandparent_is_menu = h
                .find_parent_id(parent_id)
                .and_then(|id| h.get_widget_by_id(id))
                .is_some_and(|w| w.widget_type == WidgetType::Menu);

            (grandparent_is_menu && parent.properties.menu_item_kind == MenuItemKind::Submenu)
                .then_some(WidgetType::Menu)
        }
    }
}

/// The settings a widget has by virtue of sitting inside a Menu or a Toast.
pub fn overlay_child_controls<'a>(
    role: WidgetType,
    widget: &'a Widget,
) -> Element<'a, Message> {
    let (widget_id, props) = (widget.id, &*widget.properties);
    match role {
        WidgetType::Menu => {
            let kind = props.menu_item_kind;
            let is_ticked = matches!(widget.widget_type, WidgetType::Checkbox | WidgetType::Toggler);
            let about = match (widget.widget_type, kind) {
                (_, MenuItemKind::Separator) => "A line between rows.",
                (WidgetType::Button, MenuItemKind::Submenu) => {
                    "Its text is the row, and what is in it are the rows of the menu it opens."
                }
                (WidgetType::Button, _) => {
                    "Its text is the row, and its press is the row's. The menu draws the rest, so its style, \
                     size and padding do not show here."
                }
                (_, MenuItemKind::Entry | MenuItemKind::Toggle) if is_ticked => {
                    "A row to tick. The menu draws it, so its style and size do not show here."
                }
                _ => "This is only drawn on the row. For a row that does something, use a button, checkbox or toggler.",
            };
            let more: Element<'a, Message> =
                match widget.widget_type == WidgetType::Button && kind == MenuItemKind::Submenu {
                    true => button(text("Add a row"))
                        .style(button::secondary)
                        .on_press(Message::AddPiece(widget_id))
                        .boxed(),
                    false => nothing(),
                };

            let checked: Element<'a, Message> = if kind == MenuItemKind::Toggle && !is_ticked {
                checkbox(props.menu_item_checked)
                    .label("Checked")
                    .on_toggle(move |value| {
                        Message::PropertyChanged(widget_id, PropertyChange::MenuItemChecked(value))
                    })
                    .boxed()
            } else {
                Space::new().boxed()
            };

            // A separator has no content, so it has no gutter icon either.
            let icon: Element<'a, Message> = if kind == MenuItemKind::Separator {
                Space::new().boxed()
            } else {
                let picker = icon_picker(
                    &props.menu_item_icon_family,
                    &props.menu_item_icon_name,
                    &props.menu_item_icon_picker_filter,
                    props.icon_picker_window,
                    move |family| {
                        Message::PropertyChanged(
                            widget_id,
                            PropertyChange::MenuItemIconFamily(family),
                        )
                    },
                    move |value| {
                        Message::PropertyChanged(
                            widget_id,
                            PropertyChange::MenuItemIconPickerFilter(value),
                        )
                    },
                    icon_scroll_handler(widget_id),
                    move |family, name, codepoint| {
                        Message::PropertyChanged(
                            widget_id,
                            PropertyChange::MenuItemIconSelected(family, name, codepoint),
                        )
                    },
                );

                column![
                    checkbox(props.menu_item_icon_enabled)
                        .label("Gutter icon")
                        .on_toggle(move |value| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::MenuItemIconEnabled(value)
                        )),
                    if props.menu_item_icon_enabled {
                        field_grid(vec![
                            field("Icon", picker),
                            float_field(
                                "Size (0 keeps the font's)",
                                props.menu_item_icon_size,
                                move |value| Message::PropertyChanged(
                                    widget_id,
                                    PropertyChange::MenuItemIconSize(value)
                                ),
                            ),
                        ])
                    } else {
                        nothing()
                    },
                ]
                .spacing(LABEL_SPACING)
                .boxed()
            };

            section("Menu row", column![
                note(about),
                column![
                    text("Row kind").size(LABEL_SIZE),
                    pick_list(Some(kind), MenuItemKind::ALL, ToString::to_string)
                        .on_select(move |value| Message::PropertyChanged(
                            widget_id,
                            PropertyChange::MenuItemKind(value)
                        ))
                        .width(180),
                ]
                .spacing(LABEL_SPACING),
                more,
                checked,
                checkbox(props.menu_item_enabled)
                    .label("Enabled")
                    .on_toggle(move |value| Message::PropertyChanged(
                        widget_id,
                        PropertyChange::MenuItemEnabled(value)
                    )),
                icon,
                rule::horizontal(1),
            ].spacing(LABEL_SPACING))
            .boxed()
        }
        _ => section("Toast", column![
            column![
                text("Variant").size(LABEL_SIZE),
                pick_list(
                    Some(props.toast_variant),
                    ToastVariant::ALL,
                    ToString::to_string
                )
                .on_select(move |value| Message::PropertyChanged(
                    widget_id,
                    PropertyChange::ToastVariant(value)
                ))
                .width(180),
            ]
            .spacing(LABEL_SPACING),
            checkbox(props.toast_without_icon)
                .label("Hide status icon")
                .on_toggle(move |value| Message::PropertyChanged(
                    widget_id,
                    PropertyChange::ToastWithoutIcon(value)
                )),
            float_field(
                "Dismiss after (seconds, 0 keeps it)",
                props.toast_timeout_secs,
                move |value| Message::PropertyChanged(
                    widget_id,
                    PropertyChange::ToastTimeoutSecs(value)
                ),
            ),
            rule::horizontal(1),
        ].spacing(LABEL_SPACING))
        .boxed(),
    }
}

/// A labelled numeric field.
///
/// The overlay widgets take most of their measurements as plain pixel values,
/// and a text field keeps an exact number enterable where a slider would not.
pub fn float_field<'a>(
    label: &'a str,
    value: f32,
    on_change: impl Fn(f32) -> Message + 'a,
) -> Element<'a, Message> {
    // Through `field` like every other labelled control: this used to build its
    // own column at a different width, so a numeric entry never lined up with
    // the pick list beside it.
    field(
        label,
        text_input("0", format!("{value}"))
            .on_input(move |raw| on_change(raw.trim().parse::<f32>().unwrap_or(0.0)))
            .width(Length::Fill),
    )
}

/// Four numeric fields for the sides of a `Padding`.
///
/// The menu takes padding for its rows and its trigger separately from the
/// panel's own, and neither goes through the shared padding control, which is
/// tied to a widget's single `padding` property and its mode.
pub fn padding_field<'a>(
    label: &'a str,
    padding: Padding,
    on_change: impl Fn(Padding) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    // Four narrow entries on one line: a padding is one setting, so it reads
    // better as a single row than as four fields in the wrapping grid.
    let side = move |value: f32, set: fn(&mut Padding, f32)| {
        let on_change = on_change.clone();

        text_input("0", format!("{value}"))
            .on_input(move |raw| {
                let mut next = padding;
                set(&mut next, raw.trim().parse::<f32>().unwrap_or(0.0));
                on_change(next)
            })
            .width(Length::Fill)
    };

    field(
        label,
        hint(
            row![
                side(padding.top, |p, v| p.top = v),
                side(padding.right, |p, v| p.right = v),
                side(padding.bottom, |p, v| p.bottom = v),
                side(padding.left, |p, v| p.left = v),
            ]
            .spacing(LABEL_SPACING),
            "Top, right, bottom, left",
        ),
    )
}

// ── Property grid ────────────────────────────────────────────────────────────
//
// The overlay panels carry enough settings that a single column of full-width
// rows runs to several screens. These lay small controls out in a wrapping row
// instead, so the editor's width is actually used and related settings sit
// beside each other.

/// How wide the label column is, down the left of every field.
///
/// Fixed, because a column that each field sized for itself would not be a
/// column. Wide enough for "Align children" and "Line spacing" at
/// `LABEL_SIZE`; anything longer wraps rather than pushing the controls out of
/// line.
pub const LABEL_COLUMN: f32 = 104.0;

/// The gap between one field and the next.
///
/// Tighter than `SECTION_SPACING`: fields within a section are a list, and the
/// card's own edge already says where the section stops.
pub const FIELD_SPACING: f32 = 4.0;

/// The height of one control in the property grid.
///
/// A pick list, a text entry and a checkbox are all different heights on their
/// own, which left a wrapped row looking ragged. Boxing each to the same height
/// keeps the rows level whatever mix of controls lands on them.
pub const CONTROL_HEIGHT: f32 = 32.0;

/// A line of explanation, under the setting it is about.
pub fn note<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(LABEL_SIZE).style(text::secondary).width(Length::Fill)
}

/// A labelled control, sized to the property grid.
pub fn field<'a, M: 'a>(
    label: &'a str,
    control: impl iced::Widget<M> + 'a,
) -> Element<'a, M> {
    row![
        container(text(label).size(LABEL_SIZE).style(text::secondary))
            .width(LABEL_COLUMN)
            .height(CONTROL_HEIGHT)
            .align_y(Alignment::Center),
        container(control.boxed())
            .width(Length::Fill)
            .height(CONTROL_HEIGHT)
            .align_y(Alignment::Center),
    ]
    .spacing(LABEL_SPACING)
    .boxed()
}

/// Lays fields out one to a line, labels lined up down the left.
///
/// These used to be a wrapping row of fixed-width columns, which in a pane
/// narrow enough for two of them left a ragged edge of dead space, and which
/// put each label above its own control — a line of vertical space per field,
/// and no column for the eye to run down. One field per line is what a settings
/// panel is for.
pub fn field_grid<'a, M: 'a>(fields: Vec<Element<'a, M>>) -> Element<'a, M> {
    Column::with_children(fields)
        .spacing(FIELD_SPACING)
        .width(Length::Fill)
        .boxed()
}

/// A titled group of controls, as a card.
///
/// The title is set small and upper-case rather than as a heading: it marks
/// where a group begins, and it should not compete with the widget's name in
/// the inspector's header. The card's own edge does the separating that a
/// hairline rule used to be asked to do on its own.
pub fn section<'a, M: 'a>(
    title: &'a str,
    body: impl iced::Widget<M> + 'a,
) -> Element<'a, M> {
    container(
        column![
            text(title.to_uppercase())
                .size(LABEL_SIZE - 1.0)
                .style(text::secondary),
            body.boxed(),
        ]
        .spacing(SECTION_SPACING),
    )
    .style(container::card)
    .padding(SECTION_PADDING)
    .width(Length::Fill)
    .boxed()
}

/// Nothing at all, for a section that does not apply to this widget.
pub fn nothing<'a, M: 'a>() -> Element<'a, M> {
    None::<Space>.boxed()
}

/// The room a vertical scrollbar needs beside the content it scrolls.
///
/// iced draws the bar inside the scrollable's own bounds and over whatever is
/// beneath it, so anything running to the full width ends up underneath it.
/// The bar is 10px wide by default; the rest is breathing room.
pub const SCROLLBAR_GUTTER: f32 = 14.0;

/// A vertical scrollable that leaves room for its own scrollbar.
///
/// Prefer this over a bare `scrollable` anywhere the content fills the width.
pub fn scroll_y<'a, M>(
    content: impl iced::Widget<M> + 'a,
) -> iced::widget::Scrollable<'a, M>
where
    M: 'a,
{
    scrollable(container(content.boxed()).padding(padding::right(SCROLLBAR_GUTTER)).boxed())
}

/// A numeric entry sized for the property grid.
pub fn float_input<'a, M: Clone + 'a>(
    value: f32,
    on_change: impl Fn(f32) -> M + 'a,
) -> Element<'a, M> {
    text_input("0", format!("{value}"))
        .on_input(move |raw| on_change(raw.trim().parse::<f32>().unwrap_or(0.0)))
        .width(Length::Fill)
        .boxed()
}

/// A labelled text entry sized for the property grid.
pub fn text_field<'a, M: Clone + 'a>(
    label: &'a str,
    placeholder: &'a str,
    value: impl iced::advanced::text::IntoFragment<'a>,
    on_change: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    field(
        label,
        text_input(placeholder, value)
            .on_input(on_change)
            .width(Length::Fill),
    )
}

/// A labelled pick list sized for the property grid.
pub fn pick_field<'a, T, L, M>(
    label: &'a str,
    selected: T,
    options: L,
    on_select: impl Fn(T) -> M + 'a,
) -> Element<'a, M>
where
    T: ToString + PartialEq + Clone + 'a,
    L: std::borrow::Borrow<[T]> + 'a,
    M: Clone + 'a,
{
    field(
        label,
        pick_list(Some(selected), options, ToString::to_string)
            .on_select(on_select)
            .width(Length::Fill),
    )
}

/// A labelled slider with its value beside it, sized for the property grid.
///
/// The readout is what makes a slider worth having over a number entry, so it
/// travels with it rather than being written out at each call.
pub fn slider_field<'a, M: Clone + 'a>(
    label: &'a str,
    range: std::ops::RangeInclusive<f32>,
    value: f32,
    on_change: impl Fn(f32) -> M + 'a,
) -> Element<'a, M> {
    // The readout is fixed-width so a row of sliders lines up whatever the
    // numbers happen to be.
    const READOUT_WIDTH: f32 = 38.0;

    field(
        label,
        row![
            slider(range, value, on_change)
                .step(1.0)
                .width(Length::Fill),
            text(format!("{value:.0}"))
                .size(LABEL_SIZE)
                .width(READOUT_WIDTH),
        ]
        .spacing(LABEL_SPACING)
        .align_y(Alignment::Center),
    )
}

/// A checkbox in the control column, with its name in the label column.
///
/// The checkbox used to carry its own label, because the fields around it put
/// theirs above the control and a checkbox has nowhere to put one. With the
/// label in a column of its own there is somewhere, and a toggle that names
/// itself in a different place from everything else is the sort of thing that
/// makes a panel feel unplanned.
pub fn toggle_field<'a, M: Clone + 'a>(
    label: &'a str,
    checked: bool,
    on_toggle: impl Fn(bool) -> M + 'a,
) -> Element<'a, M> {
    field(label, checkbox(checked).on_toggle(on_toggle))
}

#[cfg(test)]
mod icon_window {
    use super::*;

    /// Everything fits, so there is nothing to slide.
    #[test]
    fn a_short_result_set_stays_at_the_top() {
        assert_eq!(
            slide_icon_window(0, ICON_WINDOW, 1.0),
            IconSlide {
                start: 0,
                snap: None
            }
        );
    }

    /// Scrolling around the middle is ordinary scrolling.
    #[test]
    fn the_window_only_moves_at_the_ends() {
        let total = ICON_WINDOW * 10;

        assert_eq!(
            slide_icon_window(ICON_WINDOW, total, 0.5),
            IconSlide {
                start: ICON_WINDOW,
                snap: None
            }
        );
    }

    /// A slide is compensated by exactly as much as it moved the icons, so it
    /// lands short of the edge that triggered it and cannot fire again at once.
    #[test]
    fn sliding_forward_nudges_the_view_back() {
        let total = ICON_WINDOW * 10;
        let slide = slide_icon_window(0, total, 0.9);

        assert_eq!(slide.start, ICON_STEP);

        let snap = slide.snap.expect("a slide snaps");
        let moved = ICON_STEP as f32 / ICON_WINDOW as f32;

        assert!((snap - (0.9 - moved)).abs() < f32::EPSILON);
        assert!(snap < ICON_LOAD_MORE_AT, "it would slide again immediately");
    }

    #[test]
    fn sliding_back_nudges_the_view_forward() {
        let total = ICON_WINDOW * 10;
        let slide = slide_icon_window(ICON_STEP, total, 0.1);

        assert_eq!(slide.start, 0);
        assert!(slide.snap.expect("a slide snaps") > ICON_LOAD_BACK_AT);
    }

    /// The window stops with its end against the end of the results.
    #[test]
    fn the_window_does_not_run_off_the_end() {
        let total = ICON_WINDOW * 2;
        let last = total - ICON_WINDOW;

        assert_eq!(slide_icon_window(last, total, 1.0).start, last);
        assert!(slide_icon_window(last - 1, total, 1.0).start <= last);
    }
}
