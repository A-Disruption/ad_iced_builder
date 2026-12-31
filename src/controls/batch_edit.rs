//! What several widgets have in common, edited together.

use super::{
    field_grid, length_choices, length_field, length_for_choice, nothing, note, padding_section,
    section, slider_field,
};
use crate::data_structures::properties::messages::*;
use crate::data_structures::properties::properties::*;
use crate::data_structures::types::type_implementations::*;
use crate::data_structures::widget_hierarchy::WidgetHierarchy;
use crate::design_system::Prop;
use crate::ui::widget::{button, column, pick_list, row, text};
use crate::views::add_widgets::Message;
use crate::views::design_controls::shows_own_control;
use crate::views::theme_and_stylefn_builder::{CustomThemes, ThemePaneEnum};
use iced::Widget as _;
use iced::{Alignment, Element, Length, Padding};

/// What stands under a setting that is not the same for all of them.
const MIXED: &str = "Not the same for all of them.";

pub fn batch_editor_controls<'a>(
    hierarchy: &'a WidgetHierarchy,
    custom_themes: &'a CustomThemes,
) -> Element<'a, Message> {
    let selected = hierarchy.get_selected_widgets();
    let Some(common) = hierarchy.common_properties.as_ref() else { return nothing() };

    // Whatever the design section above already decides for all of them is left
    // to it, the same as for a single widget.
    let own = |prop| {
        selected.iter().any(|widget| shows_own_control(hierarchy.looks(), widget, prop))
    };
    let padding = common.has_padding && (own(Prop::PadY) || own(Prop::PadX));
    let spacing = common.has_spacing && own(Prop::Spacing);
    let text_size = common.has_text_properties && own(Prop::TextSize);

    column![
        note("What all of them have. A change goes to every one."),
        own(Prop::Style).then(|| style(common, custom_themes)).flatten(),
        (common.has_width_height && (own(Prop::Width) || own(Prop::Height))).then(|| {
            section(
                "Size",
                field_grid(vec![
                    if own(Prop::Width) {
                        length("Width", common.uniform_width, common, hierarchy, false)
                    } else {
                        nothing()
                    },
                    if own(Prop::Height) {
                        length("Height", common.uniform_height, common, hierarchy, true)
                    } else {
                        nothing()
                    },
                ]),
            )
        }),
        (spacing || text_size).then(|| {
            section(
                "Layout",
                field_grid(vec![
                    if spacing {
                        slider(
                            "Spacing",
                            0.0..=50.0,
                            common.uniform_spacing,
                            0.0,
                            PropertyChange::Spacing,
                        )
                    } else {
                        nothing()
                    },
                    if text_size {
                        slider(
                            "Text size",
                            8.0..=72.0,
                            common.uniform_text_size,
                            16.0,
                            PropertyChange::TextSize,
                        )
                    } else {
                        nothing()
                    },
                ]),
            )
        }),
        padding.then(|| {
            padding_section(
                common.uniform_padding.unwrap_or(Padding::new(10.0)),
                common.uniform_padding_mode.unwrap_or(PaddingMode::Uniform),
                Message::BatchPropertyChanged,
            )
        }),
    ]
    .spacing(super::MAIN_SPACING)
    .boxed()
}

fn slider<'a>(
    label: &'a str,
    range: std::ops::RangeInclusive<f32>,
    value: Option<f32>,
    otherwise: f32,
    change: fn(f32) -> PropertyChange,
) -> Element<'a, Message> {
    column![
        slider_field(label, range, value.unwrap_or(otherwise), move |value| {
            Message::BatchPropertyChanged(change(value))
        }),
        value.is_none().then(|| note(MIXED)),
    ]
    .boxed()
}

/// The style, for a selection that is all one kind of widget.
///
/// Styles belong to a widget kind — a button style is not a container style —
/// so there is nothing to offer a mixed selection. `None` means no picker:
/// either the kinds differ, the kind has no styles, or none are defined.
fn style<'a>(
    common: &'a CommonProperties,
    custom_themes: &'a CustomThemes,
) -> Option<Element<'a, Message>> {
    let pane = ThemePaneEnum::for_widget(common.shared_widget_type?)?;
    let options = super::style_options_for_widget_type(custom_themes, pane);
    if options.is_empty() {
        return None;
    }
    let set = |style| Message::BatchPropertyChanged(PropertyChange::CustomStyle(style));

    Some(section(
        "Style",
        super::field(
            "Style",
            row![
                pick_list(common.uniform_custom_style.clone(), options, ToString::to_string)
                    .on_select(move |style| set(Some(style)))
                    .placeholder("Mixed or not set")
                    .width(Length::Fill),
                button(text("Clear")).style(button::text).on_press(set(None)),
            ]
            .spacing(super::LABEL_SPACING)
            .align_y(Alignment::Center),
        ),
    ))
}

fn length<'a>(
    label: &'a str,
    current: Option<Length>,
    common: &'a CommonProperties,
    hierarchy: &'a WidgetHierarchy,
    is_height: bool,
) -> Element<'a, Message> {
    // One of them in something that scrolls is enough: they all get the same.
    let can_fill = hierarchy
        .get_selected_widgets()
        .iter()
        .all(|widget| super::scroll_limits(hierarchy, widget.id, is_height).0);
    let set = move |length| {
        Message::BatchPropertyChanged(match is_height {
            true => PropertyChange::Height(length),
            false => PropertyChange::Width(length),
        })
    };

    let Some(current) = current else {
        // They hold several lengths, so there is no one to carry over: what is
        // picked starts from Fit.
        return super::field(
            label,
            pick_list(None::<LengthChoice>, length_choices(can_fill), ToString::to_string)
                .on_select(move |choice| set(length_for_choice(choice, Length::Fit)))
                .placeholder("Mixed")
                .width(Length::Fill),
        );
    };
    let (typed, draft): (_, fn(String) -> PropertyChange) = match (current, is_height) {
        (Length::FillPortion(_), false) => {
            (&common.draft_fill_portion_width, PropertyChange::DraftFillPortionWidth)
        }
        (Length::FillPortion(_), true) => {
            (&common.draft_fill_portion_height, PropertyChange::DraftFillPortionHeight)
        }
        (_, false) => (&common.draft_fixed_width, PropertyChange::DraftFixedWidth),
        (_, true) => (&common.draft_fixed_height, PropertyChange::DraftFixedHeight),
    };
    let draft = move |typed| Message::BatchPropertyChanged(draft(typed));

    column![
        length_field(label, current, can_fill, None, Some((typed.as_str(), draft)), set),
        (!can_fill && LengthChoice::from_length(current).needs_fill()).then(|| {
            text("Some of them are in something that scrolls, which has no end to fill.")
                .size(super::LABEL_SIZE)
                .style(text::warning)
        }),
    ]
    .boxed()
}
