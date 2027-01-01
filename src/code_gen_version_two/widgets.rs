use super::builder::{CodeBuilder, format_length, to_pascal_case, to_snake_case};
use super::helpers::style_fn_name;
use super::events::ViewRefInfo;
use crate::data_structures::types::type_implementations::*;
use crate::data_structures::properties::properties::Properties;
use crate::data_structures::types::types::{Widget, WidgetId, WidgetType};
use crate::design_system::resolve::Looks;
use crate::design_system::{Weight, moonveil};
use crate::enum_builder::TypeSystem;
use crate::views::theme_and_stylefn_builder::{CustomThemes, ThemePaneEnum};
use iced::widget::text::LineHeight;
use iced::{Alignment, Length, Padding, Point, Theme};
use std::collections::HashMap;

pub mod moon;

pub fn generate_widget_code(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    use_self: bool,
    custom_styles: &CustomThemes,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let mut generate = |b: &mut CodeBuilder, is_moonveils: bool| {
        if is_moonveils {
            let source = moon::Source { names, use_self, custom_styles, type_system, view_refs };
            return moon::generate(b, widget, source);
        }
        generate_bare_widget_code(
            b,
            widget,
            names,
            use_self,
            custom_styles,
            type_system,
            view_refs,
        )
    };

    // On Moonveil, two themes share the tree: anything with no Moonveil look
    // of its own is drawn in an iced theme made from Moonveil's colors, and
    // whatever is inside it switches back.
    let is_moonveils =
        b.looks.moon().is_some() && crate::logic::parts::is_moonveils(widget, &b.pressed);
    let wants_host = match widget.widget_type {
        _ if is_moonveils => false,
        WidgetType::Container
        | WidgetType::Scrollable
        | WidgetType::Row
        | WidgetType::Column
        | WidgetType::Text
        | WidgetType::Button
        | WidgetType::PickList
        | WidgetType::Checkbox
        | WidgetType::Rule
        | WidgetType::Space
        | WidgetType::Hover
        | WidgetType::Sticky
        | WidgetType::Opaque
        | WidgetType::ViewReference => false,
        // The icon beside one is colored from iced's theme.
        WidgetType::TextInput => widget.properties.text_input_icon_enabled,
        _ => true,
    };
    let is_hosted = b.hosted;

    if b.looks.moon().is_none() || wants_host == is_hosted {
        generate(b, is_moonveils);
        return;
    }

    b.indent();
    b.push(if wants_host {
        "crate::moonveil_theme::hosted("
    } else {
        "crate::moonveil_theme::native("
    });
    b.newline();
    b.increase_indent();
    b.hosted = wants_host;
    generate(b, is_moonveils);
    b.hosted = is_hosted;
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
}

fn generate_bare_widget_code(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    use_self: bool,
    custom_styles: &CustomThemes,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    match widget.widget_type {
        WidgetType::Button => generate_button(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Checkbox => generate_checkbox(b, widget, names, custom_styles, use_self),
        WidgetType::Collapsible => generate_collapsible(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::CollapsibleGroup => generate_collapsible_group(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Popover => generate_popover(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Menu => generate_menu(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Layer => generate_layer(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Toast => generate_toast(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::DatePicker => generate_date_picker(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Split => generate_split(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::PaneGrid => generate_pane_grid(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Float => generate_float(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Responsive => generate_responsive(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Sensor => generate_sensor(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Column => generate_column(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::ComboBox => generate_combobox(b, widget, names, custom_styles, use_self),
        WidgetType::Container => generate_container(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Image => generate_image(b, widget),
        WidgetType::ImageViewer => generate_image_viewer(b, widget),
        WidgetType::RichText => generate_rich_text(b, widget, names, use_self),
        WidgetType::Hover | WidgetType::Sticky | WidgetType::Opaque => generate_plain_wrapper(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Markdown => generate_markdown(b, widget, names, use_self),
        WidgetType::Badge
        | WidgetType::Alert
        | WidgetType::Spinner
        | WidgetType::Dialog
        | WidgetType::Drawer
        | WidgetType::Snackbar
        | WidgetType::TabBar => {
            let source = moon::Source { names, use_self, custom_styles, type_system, view_refs };
            moon::plain(b, widget, source)
        }
        WidgetType::MouseArea => generate_mousearea(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::PickList => generate_picklist(b, widget, type_system, names, custom_styles, use_self),
        WidgetType::Pin => generate_pin(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::ProgressBar => generate_progressbar(b, widget, custom_styles),
        WidgetType::QRCode => generate_qrcode(b, widget),
        WidgetType::Radio => generate_radio(b, widget, names, custom_styles, use_self),
        WidgetType::Row => generate_row(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Rule => generate_rule(b, widget, custom_styles),
        WidgetType::Scrollable => generate_scrollable(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Slider => generate_slider(b, widget, names, custom_styles, use_self),
        WidgetType::Space => generate_space(b, widget),
        WidgetType::Stack => generate_stack(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Svg => generate_svg(b, widget),
        WidgetType::Text => generate_text(b, widget),
        WidgetType::TextEditor => generate_text_editor(b, widget, names, custom_styles, use_self),
        WidgetType::TextInput => generate_textinput(b, widget, names, custom_styles, use_self),
        WidgetType::Table => generate_table(b, widget, names, use_self, type_system),
        WidgetType::DataTable => generate_data_table(b, widget, names, use_self, type_system),
        WidgetType::Themer => generate_themer(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Grid => generate_grid(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::Toggler => generate_toggler(b, widget, names, custom_styles, use_self),
        WidgetType::Tooltip => generate_tooltip(
            b,
            widget,
            names,
            custom_styles,
            use_self,
            type_system,
            view_refs,
        ),
        WidgetType::VerticalSlider => {
            generate_verticalslider(b, widget, names, custom_styles, use_self)
        }
        WidgetType::Icon => generate_icon(b, widget),
        WidgetType::ViewReference => generate_view_reference(b, widget, view_refs),
    }
}

/// What `text` is given for a widget's content: the text itself, or one with
/// values from the state in it.
fn text_argument(b: &CodeBuilder, content: &str) -> String {
    use crate::logic::parts::{Piece, pieces};

    let pieces = pieces(content);
    let known = |piece: &Piece| match piece {
        Piece::Value(code) => b.shown.get(code),
        Piece::Text(_) => None,
    };
    match &pieces[..] {
        [value] if known(value).is_some() => return known(value).cloned().unwrap_or_default(),
        _ if !pieces.iter().any(|piece| known(piece).is_some()) => {
            // Doubled braces stand for one, with or without values around.
            let text: String = pieces
                .iter()
                .map(|piece| match piece {
                    Piece::Text(text) => text.clone(),
                    Piece::Value(code) => format!("{{{code}}}"),
                })
                .collect();
            return format!("\"{}\"", escape_string_literal(&text));
        }
        _ => {}
    }
    let mut values = Vec::new();
    let text: String = pieces
        .iter()
        .map(|piece| match (piece, known(piece)) {
            (_, Some(value)) => {
                values.push(value.as_str());
                "{}".to_string()
            }
            (Piece::Text(text) | Piece::Value(text), None) => {
                escape_string_literal(text).replace('{', "{{").replace('}', "}}")
            }
        })
        .collect();
    format!("format!(\"{text}\", {})", values.join(", "))
}

fn generate_text(b: &mut CodeBuilder, widget: &Widget) {
    let props = &widget.properties;
    let look = b.looks.look(widget);

    b.indent();
    b.push(&format!("text({})", text_argument(b, &props.text_content)));
    b.increase_indent();

    if look.text_size != 16.0 {
        b.add_size(look.text_size);
    }

    if look.weight != Weight::Normal {
        let family = match props.font {
            FontType::Monospace => "MONOSPACE",
            FontType::Default => "DEFAULT",
        };
        b.dot_method(
            "font",
            &format!(
                "iced::Font {{ weight: iced::font::Weight::{:?}, ..iced::Font::{family} }}",
                look.weight
            ),
        );
    } else if props.font != FontType::Default {
        b.add_font(props.font);
    }

    if b.looks.moon().is_some() {
        if let Some(class) = moonveil::class_code(widget.widget_type, look.style.as_deref()) {
            b.dot_method("class", &class);
        }
    } else if let Some(style) = look.style.as_deref().and_then(resolve_text_style_fn) {
        b.dot_method("style", style);
    }

    // Transparent means "no color chosen": the text takes the color of
    // whatever it sits in, as it does in the preview.
    if look.text_color.a > 0.0 {
        b.dot_method(
            "color",
            &format!(
                "iced::{}",
                super::helpers::format_color_with_source(look.text_color, &None)
            ),
        );
    }

    if props.line_height != LineHeight::default() {
        b.add_lineheight(&props.line_height);
    }

    if props.wrap != iced::widget::text::Wrapping::default() {
        b.dot_method("wrapping", wrapping_code(props.wrap));
    }

    if props.shaping != iced::widget::text::Shaping::default() {
        b.dot_method("shaping", &format!("text::Shaping::{:?}", props.shaping));
    }

    if props.text_align_x != iced::widget::text::Alignment::default() {
        b.dot_method(
            "align_x",
            &format!("text::Alignment::{:?}", props.text_align_x),
        );
    }

    if props.text_align_y != iced::alignment::Vertical::Top {
        b.dot_method(
            "align_y",
            &format!("iced::alignment::Vertical::{:?}", props.text_align_y),
        );
    }

    if !matches!(props.width, Length::Shrink) {
        b.add_width(props.width);
    }

    if !matches!(props.height, Length::Shrink) {
        b.add_height(props.height);
    }

    b.decrease_indent();
}

/// One of iced's named text colors. The default one takes the color of whatever
/// the text sits in, which is what writing nothing does.
fn resolve_text_style_fn(style_name: &str) -> Option<&'static str> {
    Some(match style_name {
        "Primary" => "text::primary",
        "Secondary" => "text::secondary",
        "Success" => "text::success",
        "Warning" => "text::warning",
        "Danger" => "text::danger",
        _ => return None,
    })
}

/// A `Wrapping` spelled in full, so no generated file has to import it.
fn wrapping_code(wrapping: iced::widget::text::Wrapping) -> &'static str {
    use iced::widget::text::Wrapping;

    match wrapping {
        Wrapping::None => "iced::widget::text::Wrapping::None",
        Wrapping::Word => "iced::widget::text::Wrapping::Word",
        Wrapping::Glyph => "iced::widget::text::Wrapping::Glyph",
        Wrapping::WordOrGlyph => "iced::widget::text::Wrapping::WordOrGlyph",
    }
}

/// Folds an optional upper bound into a length, as the preview does.
///
/// iced has no `max_width` or `max_height` on its widgets any more: the bound
/// is part of the length.
fn bound_max(length: Length, max: Option<f32>) -> Length {
    match max {
        Some(max) => length.max(max),
        None => length,
    }
}

/// Writes `.width(..)` and `.height(..)`, each with its upper bound, leaving
/// out whichever matches the widget's own default.
fn add_bounded_size(
    b: &mut CodeBuilder,
    props: &Properties,
    default_width: Length,
    default_height: Length,
) {
    let width = bound_max(props.width, props.max_width);
    let height = bound_max(props.height, props.max_height);

    if width != default_width {
        b.add_width(width);
    }
    if height != default_height {
        b.add_height(height);
    }
}

fn generate_space(b: &mut CodeBuilder, widget: &Widget) {
    let props = &widget.properties;

    b.indent();
    match props.orientation {
        Orientation::Horizontal => {
            b.push("space::horizontal()");
            if !matches!(props.width, Length::Fill) {
                b.add_width(props.width);
            }
            if !matches!(props.height, Length::Shrink) {
                b.add_height(props.height);
            }
        }
        Orientation::Vertical => {
            b.push("space::vertical()");
            if !matches!(props.width, Length::Shrink) {
                b.add_width(props.width);
            }
            if !matches!(props.height, Length::Fill) {
                b.add_height(props.height);
            }
        }
    }
}

fn generate_rule(b: &mut CodeBuilder, widget: &Widget, custom_styles: &CustomThemes) {
    let props = &widget.properties;
    let look = b.looks.look(widget);

    b.indent();
    match props.orientation {
        Orientation::Horizontal => b.push("rule::horizontal"),
        Orientation::Vertical => b.push("rule::vertical"),
    }
    b.push(&format!("({})", look.thickness));

    b.increase_indent();

    if !moon_class(b, widget, look.style.as_deref())
        && let Some(style_name) = look.style.as_deref()
    {
        if has_custom_style(custom_styles, ThemePaneEnum::Rule, style_name) {
            b.add_style("styles::rule", &style_fn_name(style_name));
        } else if style_name == "Weak" {
            b.dot_method("style", "rule::weak");
        }
    }

    b.decrease_indent();
}

/// Names Moonveil's own style for a widget. False while the project is not on
/// Moonveil, where the caller has a style of iced's to write.
fn moon_class(b: &mut CodeBuilder, widget: &Widget, style: Option<&str>) -> bool {
    if b.looks.moon().is_none() {
        return false;
    }

    if let Some(class) = moonveil::class_code(widget.widget_type, style) {
        b.dot_method("class", &class);
    }

    true
}

fn has_custom_style(custom_styles: &CustomThemes, pane: ThemePaneEnum, style_name: &str) -> bool {
    custom_styles
        .styles()
        .get(&pane)
        .map(|styles| styles.contains_key(style_name))
        .unwrap_or(false)
}

fn resolve_custom_style_fn(
    custom_styles: &CustomThemes,
    pane: ThemePaneEnum,
    module: &str,
    style_name: &str,
) -> Option<String> {
    has_custom_style(custom_styles, pane, style_name)
        .then(|| format!("{}::{}", module, style_fn_name(style_name)))
}

fn resolve_container_style_fn(custom_styles: &CustomThemes, style: &str) -> Option<String> {
    if has_custom_style(custom_styles, ThemePaneEnum::Container, style) {
        return Some(format!("styles::container::{}", style_fn_name(style)));
    }
    Some(match ContainerStyleType::get(style)? {
        // The one that takes a color rather than the theme.
        ContainerStyleType::Background => {
            "|theme: &Theme| container::background(theme.palette().background.base.color)"
                .to_string()
        }
        _ => format!("container::{}", to_snake_case(style)),
    })
}

fn resolve_checkbox_style_fn(custom_styles: &CustomThemes, style_name: &str) -> Option<String> {
    resolve_custom_style_fn(
        custom_styles,
        ThemePaneEnum::Checkbox,
        "styles::checkbox",
        style_name,
    )
    .or_else(|| match style_name {
        "Primary" => Some("checkbox::primary".to_string()),
        "Secondary" => Some("checkbox::secondary".to_string()),
        "Success" => Some("checkbox::success".to_string()),
        "Danger" => Some("checkbox::danger".to_string()),
        _ => None,
    })
}

fn resolve_slider_style_fn(custom_styles: &CustomThemes, style_name: &str) -> Option<String> {
    resolve_custom_style_fn(
        custom_styles,
        ThemePaneEnum::Slider,
        "styles::slider",
        style_name,
    )
    .or_else(|| match style_name {
        "Default" => Some("slider::default".to_string()),
        _ => None,
    })
}

fn resolve_progress_bar_style_fn(custom_styles: &CustomThemes, style_name: &str) -> Option<String> {
    resolve_custom_style_fn(
        custom_styles,
        ThemePaneEnum::Progressbar,
        "styles::progress_bar",
        style_name,
    )
    .or_else(|| match style_name {
        "Primary" => Some("progress_bar::primary".to_string()),
        "Secondary" => Some("progress_bar::secondary".to_string()),
        "Success" => Some("progress_bar::success".to_string()),
        "Warning" => Some("progress_bar::warning".to_string()),
        "Danger" => Some("progress_bar::danger".to_string()),
        _ => None,
    })
}

fn resolve_radio_style_fn(custom_styles: &CustomThemes, style_name: &str) -> Option<String> {
    resolve_custom_style_fn(
        custom_styles,
        ThemePaneEnum::Radio,
        "styles::radio",
        style_name,
    )
    .or_else(|| match style_name {
        "Default" => Some("radio::default".to_string()),
        _ => None,
    })
}

fn resolve_toggler_style_fn(custom_styles: &CustomThemes, style_name: &str) -> Option<String> {
    resolve_custom_style_fn(
        custom_styles,
        ThemePaneEnum::Toggler,
        "styles::toggler",
        style_name,
    )
    .or_else(|| match style_name {
        "Default" => Some("toggler::default".to_string()),
        _ => None,
    })
}

fn resolve_pick_list_style_fn(custom_styles: &CustomThemes, style_name: &str) -> Option<String> {
    resolve_custom_style_fn(
        custom_styles,
        ThemePaneEnum::Picklist,
        "styles::pick_list",
        style_name,
    )
    .or_else(|| match style_name {
        "Default" => Some("pick_list::default".to_string()),
        _ => None,
    })
}

fn resolve_text_editor_style_fn(custom_styles: &CustomThemes, style_name: &str) -> Option<String> {
    resolve_custom_style_fn(
        custom_styles,
        ThemePaneEnum::TextEditor,
        "styles::text_editor",
        style_name,
    )
}

fn resolve_collapsible_style_fn(custom_styles: &CustomThemes, style_name: &str) -> Option<String> {
    let own = own_style_fn(custom_styles, ThemePaneEnum::Collapsible, style_name);
    own.or_else(|| match style_name {
        "Default" => Some("widgets::collapsible::default".to_string()),
        "Primary" => Some("widgets::collapsible::primary".to_string()),
        "Success" => Some("widgets::collapsible::success".to_string()),
        "Danger" => Some("widgets::collapsible::danger".to_string()),
        "Warning" => Some("widgets::collapsible::warning".to_string()),
        crate::controls::MATERIAL_STYLE => {
            Some("widgets::m3::collapsible::material".to_string())
        }
        _ => None,
    })
}

/// A saved style of a widget that is not iced's own, or of the pane grid.
fn own_style_fn(custom_styles: &CustomThemes, pane: ThemePaneEnum, name: &str) -> Option<String> {
    let module = crate::styles::more::styles_module(pane)?;
    has_custom_style(custom_styles, pane, name)
        .then(|| format!("styles::{module}::{}", style_fn_name(name)))
}

/// A style closure for one of the overlay widgets, from a preset name.
///
/// The widgets crate dropped `generic_overlay`'s named `primary` / `success` /
/// `danger` / `warning` / `blank` helpers when it split that widget in three,
/// so the generated code builds the same five over the widget's own default,
/// the way the preview does.
fn resolve_overlay_style_fn(
    custom_styles: &CustomThemes,
    pane: ThemePaneEnum,
    style_name: &str,
) -> Option<String> {
    if let Some(own) = own_style_fn(custom_styles, pane, style_name) {
        return Some(own);
    }
    let module = crate::styles::more::page(pane)?.module;
    // The M3 styles are real functions in the widgets crate rather than
    // something built here, so they are named rather than derived.
    if style_name == crate::controls::MATERIAL_STYLE {
        return Some(format!("widgets::m3::{module}::material"));
    }

    let swatch = match style_name {
        "Primary" => "primary",
        "Success" => "success",
        "Danger" => "danger",
        "Warning" => "warning",
        "Blank" => "background",
        _ => return None,
    };

    Some(format!(
        "|theme: &Theme| {{ let palette = theme.palette(); \
         widgets::{module}::Style {{ \
         background: iced::Background::Color(palette.{swatch}.base.color), \
         text_color: palette.{swatch}.base.text, \
         ..widgets::{module}::default(theme) }} }}"
    ))
}

fn resolve_overlay_trigger_style_fn(
    custom_styles: &CustomThemes,
    style_name: &str,
) -> Option<String> {
    let is_custom = custom_styles
        .styles()
        .get(&ThemePaneEnum::Button)
        .map(|styles| styles.contains_key(style_name))
        .unwrap_or(false);

    if is_custom {
        return Some(format!("styles::button::{}", style_fn_name(style_name)));
    }

    ButtonStyleType::get(style_name).map(|style| match style {
        ButtonStyleType::Primary => "iced::widget::button::primary".to_string(),
        ButtonStyleType::Secondary => "iced::widget::button::secondary".to_string(),
        ButtonStyleType::Success => "iced::widget::button::success".to_string(),
        ButtonStyleType::Danger => "iced::widget::button::danger".to_string(),
        ButtonStyleType::Text => "iced::widget::button::text".to_string(),
        ButtonStyleType::Background => "iced::widget::button::background".to_string(),
        ButtonStyleType::Subtle => "iced::widget::button::subtle".to_string(),
    })
}

/// The side of the trigger an anchored overlay opens on.
fn overlay_position_code(position: OverlayPosition) -> &'static str {
    match position {
        OverlayPosition::Top => "widgets::anchor::Side::Top",
        OverlayPosition::Bottom => "widgets::anchor::Side::Bottom",
        OverlayPosition::Left => "widgets::anchor::Side::Left",
        OverlayPosition::Right => "widgets::anchor::Side::Right",
    }
}

fn overlay_alignment_code(alignment: ContainerAlignX) -> &'static str {
    match alignment {
        ContainerAlignX::Left => "widgets::anchor::Align::Start",
        ContainerAlignX::Center => "widgets::anchor::Align::Center",
        ContainerAlignX::Right => "widgets::anchor::Align::End",
    }
}

fn style_condition_code(widget: &Widget) -> (bool, Option<String>) {
    let uses_condition = widget.properties.style_condition_field.is_some();
    let condition = crate::logic::script::condition(widget);

    (uses_condition, condition)
}

/// The same for a style of Moonveil.
fn moon_class_code(widget: &Widget, style: Option<&str>) -> Option<String> {
    let class = |name: Option<&str>| moonveil::class_code(widget.widget_type, name);
    let usual = class(style);
    let Some(active) = class(widget.properties.active_style_name.as_deref()) else { return usual };
    match style_condition_code(widget) {
        (false, _) => Some(active),
        (true, None) => usual,
        (true, Some(condition)) => {
            let usual = usual.unwrap_or_else(|| "Default::default()".to_string());
            Some(format!("if {condition} {{ {active} }} else {{ {usual} }}"))
        }
    }
}

fn escape_string_literal(value: &str) -> String {
    super::app::escape_rust_string_literal(value)
}

fn generate_progressbar(b: &mut CodeBuilder, widget: &Widget, custom_styles: &CustomThemes) {
    let props = &widget.properties;

    b.indent();
    b.push(&format!(
        "progress_bar({:.1}..={:.1}, {:.2})",
        props.progress_min, props.progress_max, props.progress_value
    ));

    b.increase_indent();
    if !matches!(props.progress_length, Length::Fill) {
        b.add_length(props.progress_length);
    }

    if props.progress_girth != iced::widget::progress_bar::ProgressBar::<Theme>::DEFAULT_GIRTH {
        b.dot_method("girth", &format!("{}", props.progress_girth));
    }

    if props.progress_vertical {
        b.dot_method_no_args("vertical");
    }

    let default_style = props
        .custom_style_name
        .as_deref()
        .and_then(|style_name| resolve_progress_bar_style_fn(custom_styles, style_name));
    let alternate_style = props
        .active_style_name
        .as_deref()
        .and_then(|style_name| resolve_progress_bar_style_fn(custom_styles, style_name));
    let (uses_condition, condition) = style_condition_code(widget);

    match (&default_style, &alternate_style, &condition, uses_condition) {
        (_, Some(alternate_fn), Some(cond), true) => {
            let default_fn = default_style.as_deref().unwrap_or("progress_bar::primary");
            b.dot_method("style", &format!(
                "{{ let _use_alternate = {}; move |theme: &Theme| if _use_alternate {{ {}(theme) }} else {{ {}(theme) }} }}",
                cond, alternate_fn, default_fn
            ));
        }
        (_, Some(alternate_fn), _, false) => {
            b.dot_method("style", alternate_fn);
        }
        (Some(default_fn), _, _, _) => {
            b.dot_method("style", default_fn);
        }
        _ => {}
    }
    b.decrease_indent();
}

fn generate_image(b: &mut CodeBuilder, widget: &Widget) {
    let props = &widget.properties;

    b.indent();
    if props.image_path.is_empty() {
        b.push("image(\"path/to/image.png\")");
    } else {
        b.push(&format!("image(r\"{}\")", props.image_path));
    }

    if !matches!(props.image_fit, ContentFitChoice::Contain) {
        b.add_content_fit(&props.image_fit);
    }

    if !matches!(props.width, Length::Shrink) {
        b.add_width(props.width);
    }

    if !matches!(props.height, Length::Shrink) {
        b.add_height(props.height);
    }
}

fn generate_image_viewer(b: &mut CodeBuilder, widget: &Widget) {
    let props = &widget.properties;
    let path = match props.image_path.is_empty() {
        true => "path/to/image.png",
        false => &props.image_path,
    };

    b.indent();
    b.push(&format!("image::viewer(image::Handle::from_path(r\"{path}\"))"));
    b.increase_indent();
    if !matches!(props.image_fit, ContentFitChoice::Contain) {
        b.add_content_fit(&props.image_fit);
    }
    for (method, value, default) in [
        ("min_scale", props.viewer_min_scale, 0.25),
        ("max_scale", props.viewer_max_scale, 10.0),
        ("scale_step", props.viewer_scale_step, 0.1),
        ("padding", props.viewer_padding, 0.0),
    ] {
        if value != default {
            b.dot_method(method, &format!("{value:?}"));
        }
    }
    if !matches!(props.width, Length::Shrink) {
        b.add_width(props.width);
    }
    if !matches!(props.height, Length::Shrink) {
        b.add_height(props.height);
    }
    b.decrease_indent();
}

/// Widgets that go around others and have next to nothing to set.
fn generate_plain_wrapper(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let (name, placeholders): (_, &[&str]) = match widget.widget_type {
        WidgetType::Hover => ("hover", &HOVER_PLACEHOLDERS),
        WidgetType::Sticky => ("sticky", &["Sticky content"]),
        _ => ("opaque", &["Opaque content"]),
    };

    b.indent();
    b.push(&format!("{name}("));
    b.newline();
    b.increase_indent();
    for (at, placeholder) in placeholders.iter().enumerate() {
        match widget.children.get(at) {
            Some(child) => {
                generate_widget_code(b, child, names, use_self, custom_styles, type_system, view_refs)
            }
            None => {
                b.indent();
                b.push(&format!("text(\"{placeholder}\")"));
            }
        }
        b.push(",");
        b.newline();
    }
    b.decrease_indent();
    b.indent();
    b.push(")");
    if widget.widget_type == WidgetType::Opaque && widget.properties.opaque_capture_scroll {
        b.push(".capture_scroll(true)");
    }
}

/// What is shown while a hover widget lacks one of its two children.
pub const HOVER_PLACEHOLDERS: [&str; 2] = ["Hover over this", "Shown on hover"];

/// Its children are the pieces, each a text.
fn generate_rich_text(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    use_self: bool,
) {
    let props = &widget.properties;

    b.indent();
    b.push("rich_text([");
    b.newline();
    b.increase_indent();
    if widget.children.is_empty() {
        b.line("span(\"Rich text\"),");
    }
    for piece in &widget.children {
        generate_span(b, piece);
        b.push(",");
        b.newline();
    }
    b.decrease_indent();
    b.indent();
    b.push("])");
    b.increase_indent();

    let has_links = widget.children.iter().any(|piece| !piece.properties.link.is_empty());
    match names.get(&widget.id) {
        Some(name) if has_links && use_self => {
            b.dot_method("on_link_click", &format!("Message::{}LinkClicked", to_pascal_case(name)));
        }
        _ => b.dot_method("on_link_click", "iced::never"),
    }
    if props.line_height != LineHeight::default() {
        b.add_lineheight(&props.line_height);
    }
    if props.wrap != iced::widget::text::Wrapping::default() {
        b.dot_method("wrapping", wrapping_code(props.wrap));
    }
    if props.text_align_x != iced::widget::text::Alignment::default() {
        b.dot_method(
            "align_x",
            &format!("iced::widget::text::Alignment::{:?}", props.text_align_x),
        );
    }
    if !matches!(props.width, Length::Shrink) {
        b.add_width(props.width);
    }
    if !matches!(props.height, Length::Shrink) {
        b.add_height(props.height);
    }
    b.decrease_indent();
}

fn generate_span(b: &mut CodeBuilder, piece: &Widget) {
    let props = &piece.properties;
    let look = b.looks.look(piece);

    b.indent();
    b.push(&format!("span({})", text_argument(b, &props.text_content)));
    b.increase_indent();
    if look.text_size != 16.0 {
        b.add_size(look.text_size);
    }
    if look.weight != Weight::Normal || props.italic || props.font != FontType::Default {
        let family = match props.font {
            FontType::Monospace => "MONOSPACE",
            FontType::Default => "DEFAULT",
        };
        let mut set = String::new();
        if look.weight != Weight::Normal {
            set += &format!("weight: iced::font::Weight::{:?}, ", look.weight);
        }
        if props.italic {
            set += "style: iced::font::Style::Italic, ";
        }
        b.dot_method("font", &match set.is_empty() {
            true => format!("iced::Font::{family}"),
            false => format!("iced::Font {{ {set}..iced::Font::{family} }}"),
        });
    }

    let style = match b.looks.moon() {
        Some(_) => moonveil::class_code(piece.widget_type, look.style.as_deref()).map(|class| {
            format!("moonveil::widget::text::appearance(&crate::moonveil_theme::theme(), {class})")
        }),
        None => look
            .style
            .as_deref()
            .and_then(resolve_text_style_fn)
            .map(|style| format!("iced::widget::{style}(&{})", b.theme_code)),
    };
    if look.text_color.a > 0.0 {
        let color = super::helpers::format_color_with_source(look.text_color, &None);
        b.dot_method("color", &format!("iced::{color}"));
    } else if let Some(style) = style {
        b.dot_method("color_maybe", &format!("{style}.color"));
    }
    for (method, on) in [("underline", props.underline), ("strikethrough", props.strikethrough)] {
        if on {
            b.dot_method(method, "true");
        }
    }
    if !props.link.is_empty() {
        b.dot_method("link", &format!("\"{}\".to_string()", escape_string_literal(&props.link)));
    }
    b.decrease_indent();
}

fn generate_svg(b: &mut CodeBuilder, widget: &Widget) {
    let props = &widget.properties;

    b.indent();
    if props.svg_path.is_empty() {
        b.push("svg(svg::Handle::from_path(\"path/to/icon.svg\"))");
    } else {
        b.push(&format!(
            "svg(svg::Handle::from_path(r\"{}\"))",
            props.svg_path
        ));
    }

    if !matches!(props.svg_fit, ContentFitChoice::Contain) {
        b.add_content_fit(&props.svg_fit);
    }

    if !matches!(props.width, Length::Shrink) {
        b.add_width(props.width);
    }

    if !matches!(props.height, Length::Shrink) {
        b.add_height(props.height);
    }
}

/// The icon element that sits beside a `text_input` or `combo_box`.
///
/// iced master removed `text_input::Icon`, which drew a glyph inside the
/// field's border. Composing a row is what replaces it: the icon sits outside
/// the border rather than within it, which is a visual change, but it is the
/// only shape the current API supports.
/// An icon glyph, sized when a size was set.
///
/// No colour: an icon with none inherits the one around it, which is what a
/// menu row or a button label wants.
fn icon_expr(family: &str, name: &str, size: f32) -> String {
    let call = format!("icon::{}()", super::icon_fn_name(family, name));

    if size > 0.0 {
        format!("{call}.size({size:.1})")
    } else {
        call
    }
}

/// The icon composed beside an input.
///
/// Unlike [`icon_expr`], this one is coloured — the input's style says what
/// the icon inside the field looks like, and there is nothing around it to
/// inherit from. It goes through the style closure rather than `.color(..)`
/// so it can read the theme, which `view` has none of.
fn input_icon_expr(family: &str, name: &str, size: f32, color_fn: Option<&str>) -> String {
    let call = icon_expr(family, name, size);

    // With no style to read, iced 0.14's own default for the `text_input`
    // field it removed.
    let color = match color_fn {
        Some(path) => format!("{path}(theme)"),
        None => "theme.palette().background.weak.text".to_string(),
    };

    format!(
        "{call}.style(|theme: &Theme| iced::widget::text::Style {{ color: Some({color}), ..Default::default() }})"
    )
}

/// The style's icon-colour companion, if the input has a style that carries
/// one.
///
/// iced master dropped `text_input::Style::icon`, so the colour a style
/// defines for the icon lives in a function beside the style rather than in
/// it. See `styles::input_icon_color_fn`.
fn input_icon_color_fn(
    custom_styles: &CustomThemes,
    kinds: &[ThemePaneEnum],
    style_name: Option<&str>,
) -> Option<String> {
    let style_name = style_name?;

    let name = style_fn_name(style_name);
    kinds.iter().find(|kind| has_custom_style(custom_styles, **kind, style_name)).map(|kind| {
        match kind {
            ThemePaneEnum::Combobox => format!("styles::combo_box::{name}_input_style_icon"),
            _ => format!("styles::text_input::{name}_icon"),
        }
    })
}

/// Opens the `row!` an input's icon is composed into, emitting the icon first
/// when it belongs on the left.
fn open_input_icon_row(b: &mut CodeBuilder, icon: &str, side: TextInputIconSide) {
    b.line("row![");
    b.increase_indent();

    if side == TextInputIconSide::Left {
        b.line(&format!("{icon},"));
    }

    b.indent();
}

/// Closes that `row!`, emitting the icon last when it belongs on the right.
fn close_input_icon_row(b: &mut CodeBuilder, icon: &str, side: TextInputIconSide, spacing: f32) {
    b.push(",");
    b.newline();

    if side == TextInputIconSide::Right {
        b.line(&format!("{icon},"));
    }

    b.decrease_indent();
    b.indent();
    b.push("]");
    b.increase_indent();
    b.dot_method("spacing", &format!("{spacing:.1}"));
    b.dot_method("align_y", "iced::Alignment::Center");
    b.decrease_indent();
}

fn generate_icon(b: &mut CodeBuilder, widget: &Widget) {
    let props = &widget.properties;

    b.indent();
    b.push(&format!(
        "icon::{}()",
        super::icon_fn_name(&props.icon_family, &props.icon_name)
    ));
    b.increase_indent();

    if props.icon_size != 24.0 {
        b.add_size(props.icon_size);
    }

    if !matches!(props.width, Length::Shrink) {
        b.add_width(props.width);
    }

    if !matches!(props.height, Length::Shrink) {
        b.add_height(props.height);
    }

    b.decrease_indent();
}

fn generate_button(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let has_custom_name = !widget.properties.widget_name.trim().is_empty();

    let look = b.looks.look(widget);

    b.indent();
    b.push("button(");
    b.newline();
    b.increase_indent();

    if widget.children.is_empty() {
        // No child widget — use the text_content property
        b.indent();
        b.push(&format!("text({})", text_argument(b, &widget.properties.text_content)));
        if look.text_size != 16.0 {
            b.push(&format!(".size({})", look.text_size));
        }
    } else {
        // Recurse into the single child element
        generate_widget_code(
            b,
            &widget.children[0],
            names,
            use_self,
            custom_styles,
            type_system,
            view_refs,
        );
    }

    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");

    b.increase_indent();
    let opens = b.press.clone().filter(|(id, _)| *id == widget.id);
    if let Some((_, message)) = &opens {
        b.dot_method("on_press", message);
    } else if widget.properties.button_on_press_enabled {
        let variant = CodeBuilder::msg_variant(&name, "Pressed", has_custom_name);
        b.dot_method("on_press", &format!("Message::{}", variant));
    }

    if widget.properties.button_on_press_with_enabled && opens.is_none() {
        let variant = CodeBuilder::msg_variant(&name, "Pressed", has_custom_name);
        b.newline();
        b.indent();
        b.push(&format!(".on_press_with(|| Message::{})", variant));
    }

    if widget.properties.button_on_press_maybe_enabled && opens.is_none() {
        let variant = CodeBuilder::msg_variant(&name, "Pressed", has_custom_name);
        b.newline();
        b.indent();
        b.push(&format!(".on_press_maybe(Some(Message::{}))", variant));
    }

    let resolve_btn_style = |style: &str| -> Option<String> {
        let is_custom = custom_styles
            .styles()
            .get(&ThemePaneEnum::Button)
            .map(|m| m.contains_key(style))
            .unwrap_or(false);
        if is_custom {
            Some(format!("styles::button::{}", style_fn_name(style)))
        } else if let Some(bst) = ButtonStyleType::get(style) {
            match bst {
                ButtonStyleType::Secondary => Some("button::secondary".to_string()),
                ButtonStyleType::Success => Some("button::success".to_string()),
                ButtonStyleType::Danger => Some("button::danger".to_string()),
                ButtonStyleType::Text => Some("button::text".to_string()),
                ButtonStyleType::Background => Some("button::background".to_string()),
                ButtonStyleType::Subtle => Some("button::subtle".to_string()),
                ButtonStyleType::Primary => None,
            }
        } else {
            None
        }
    };

    let default_style = look
        .style
        .as_deref()
        .and_then(resolve_btn_style);
    let active_style = widget
        .properties
        .active_style_name
        .as_deref()
        // The one that needs no saying is one that can be switched to.
        .and_then(|name| match name {
            "Primary" => Some("button::primary".to_string()),
            name => resolve_btn_style(name),
        });
    let uses_condition = widget.properties.style_condition_field.is_some();
    let condition = crate::logic::script::condition(widget);

    let moon_class = b
        .looks
        .moon()
        .and_then(|_| moon_class_code(widget, look.style.as_deref()));

    match (&default_style, &active_style, &condition, uses_condition) {
        _ if b.looks.moon().is_some() => {
            if let Some(class) = moon_class {
                b.dot_method("class", &class);
            }
        }
        (_, Some(active_fn), Some(cond), true) => {
            // Conditional style: if condition use active, else use default (or built-in primary)
            let default_fn = default_style.as_deref().unwrap_or("button::primary");
            b.dot_method("style", &format!(
                "{{ let _is_active = {}; move |theme: &Theme, status: button::Status| if _is_active {{ {}(theme, status) }} else {{ {}(theme, status) }} }}",
                cond, active_fn, default_fn
            ));
        }
        (_, Some(active_fn), _, false) => {
            // Alternate style always applied when no condition is configured.
            b.dot_method("style", active_fn);
        }
        (Some(default_fn), _, _, _) => {
            b.dot_method("style", default_fn);
        }
        _ => {}
    }

    if look.width != Length::Shrink {
        b.add_width(look.width);
    }

    if widget.properties.height != Length::Shrink {
        b.add_height(widget.properties.height);
    }

    if look.padding
        != (Padding {
            top: 5.0,
            bottom: 5.0,
            right: 10.0,
            left: 10.0,
        })
    {
        b.add_padding(&look.padding, look.padding_mode);
    }

    if widget.properties.clip {
        b.add_clip();
    }
    b.decrease_indent();
}

fn generate_checkbox(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
) {
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let look = b.looks.look(widget);
    let has_custom_name = !widget.properties.widget_name.trim().is_empty();

    b.indent();
    if use_self {
        b.push(&format!("checkbox(self.{}_checked)", to_snake_case(&name)));
    } else {
        b.push(&format!(
            "checkbox({})",
            if widget.properties.checkbox_checked {
                "true"
            } else {
                "false"
            }
        ));
    }
    b.increase_indent();

    b.dot_method(
        "label",
        &format!("\"{}\"", escape_string_literal(&widget.properties.checkbox_label)),
    );
    let toggle_variant = CodeBuilder::msg_variant(&name, "Toggled", has_custom_name);
    b.dot_method("on_toggle", &format!("Message::{}", toggle_variant));

    if widget.properties.checkbox_size != 16.0 {
        b.add_size(widget.properties.checkbox_size);
    }

    if widget.properties.checkbox_spacing != 8.0 {
        b.add_spacing(widget.properties.checkbox_spacing);
    }

    if look.text_size != 16.0 {
        b.dot_method("text_size", &format!("{}", look.text_size));
    }

    if widget.properties.width != Length::Shrink {
        b.add_width(widget.properties.width);
    }

    if moon_class(b, widget, look.style.as_deref()) {
        b.decrease_indent();
        return;
    }

    let default_style = look
        .style
        .as_deref()
        .and_then(|style_name| resolve_checkbox_style_fn(custom_styles, style_name));
    let alternate_style = widget
        .properties
        .active_style_name
        .as_deref()
        .and_then(|style_name| resolve_checkbox_style_fn(custom_styles, style_name));
    let (uses_condition, condition) = style_condition_code(widget);

    match (&default_style, &alternate_style, &condition, uses_condition) {
        (_, Some(alternate_fn), Some(cond), true) => {
            let default_fn = default_style.as_deref().unwrap_or("checkbox::primary");
            b.dot_method("style", &format!(
                "{{ let _use_alternate = {}; move |theme: &Theme, status: checkbox::Status| if _use_alternate {{ {}(theme, status) }} else {{ {}(theme, status) }} }}",
                cond, alternate_fn, default_fn
            ));
        }
        (_, Some(alternate_fn), _, false) => {
            b.dot_method("style", alternate_fn);
        }
        (Some(default_fn), _, _, _) => {
            b.dot_method("style", default_fn);
        }
        _ => {}
    }

    b.decrease_indent();
}

fn generate_toggler(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let has_custom_name = !widget.properties.widget_name.trim().is_empty();

    b.indent();
    if use_self {
        b.push(&format!("toggler(self.{}_active)", to_snake_case(&name)));
    } else {
        b.push(&format!(
            "toggler({})",
            if props.toggler_active {
                "true"
            } else {
                "false"
            }
        ));
    }
    b.newline();
    b.increase_indent();

    b.indent();
    if use_self {
        let variant = CodeBuilder::msg_variant(&name, "Toggled", has_custom_name);
        b.push(&format!(".on_toggle(Message::{})", variant));
    } else {
        b.push(".on_toggle(|_| Message::Noop)");
    }

    if props.toggler_size != iced::widget::toggler::Toggler::<Theme>::DEFAULT_SIZE {
        b.add_size(props.toggler_size);
    }

    if props.toggler_spacing != iced::widget::toggler::Toggler::<Theme>::DEFAULT_SIZE / 2.0 {
        b.add_spacing(props.toggler_spacing);
    }

    if !props.toggler_label.is_empty() {
        b.dot_method("label", &format!("\"{}\"", escape_string_literal(&props.toggler_label)));
    }

    if !matches!(props.width, Length::Shrink) {
        b.add_width(props.width);
    }

    let default_style = props
        .custom_style_name
        .as_deref()
        .and_then(|style_name| resolve_toggler_style_fn(custom_styles, style_name));
    let alternate_style = props
        .active_style_name
        .as_deref()
        .and_then(|style_name| resolve_toggler_style_fn(custom_styles, style_name));
    let (uses_condition, condition) = style_condition_code(widget);

    match (&default_style, &alternate_style, &condition, uses_condition) {
        (_, Some(alternate_fn), Some(cond), true) => {
            let default_fn = default_style.as_deref().unwrap_or("toggler::default");
            b.dot_method("style", &format!(
                "{{ let _use_alternate = {}; move |theme: &Theme, status: toggler::Status| if _use_alternate {{ {}(theme, status) }} else {{ {}(theme, status) }} }}",
                cond, alternate_fn, default_fn
            ));
        }
        (_, Some(alternate_fn), _, false) => {
            b.dot_method("style", alternate_fn);
        }
        (Some(default_fn), _, _, _) => {
            b.dot_method("style", default_fn);
        }
        _ => {}
    }

    b.decrease_indent();
}

fn generate_slider(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let has_custom_name = !widget.properties.widget_name.trim().is_empty();

    b.indent();
    let value = if use_self {
        format!("self.{}_value", to_snake_case(&name))
    } else {
        format!("{}", props.slider_value)
    };
    let handler = if use_self {
        format!(
            "Message::{}",
            CodeBuilder::msg_variant(&name, "Changed", has_custom_name)
        )
    } else {
        "|_| Message::Noop".to_string()
    };
    b.push(&format!(
        "slider({:.1}..={:.1}, {}, {})",
        props.slider_min, props.slider_max, value, handler
    ));

    b.increase_indent();
    if props.slider_step != 1.0 {
        b.add_step(props.slider_step);
    }

    if !matches!(
        props.slider_height,
        iced::widget::slider::Slider::<f32, Theme>::DEFAULT_HEIGHT
    ) {
        b.add_height(Length::Fixed(props.slider_height));
    }

    let default_style = props
        .custom_style_name
        .as_deref()
        .and_then(|style_name| resolve_slider_style_fn(custom_styles, style_name));
    let alternate_style = props
        .active_style_name
        .as_deref()
        .and_then(|style_name| resolve_slider_style_fn(custom_styles, style_name));
    let (uses_condition, condition) = style_condition_code(widget);

    match (&default_style, &alternate_style, &condition, uses_condition) {
        (_, Some(alternate_fn), Some(cond), true) => {
            let default_fn = default_style.as_deref().unwrap_or("slider::default");
            b.dot_method("style", &format!(
                "{{ let _use_alternate = {}; move |theme: &Theme, status: slider::Status| if _use_alternate {{ {}(theme, status) }} else {{ {}(theme, status) }} }}",
                cond, alternate_fn, default_fn
            ));
        }
        (_, Some(alternate_fn), _, false) => {
            b.dot_method("style", alternate_fn);
        }
        (Some(default_fn), _, _, _) => {
            b.dot_method("style", default_fn);
        }
        _ => {}
    }

    b.decrease_indent();
}

fn generate_verticalslider(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let has_custom_name = !widget.properties.widget_name.trim().is_empty();

    b.indent();
    let value = if use_self {
        format!("self.{}_value", to_snake_case(&name))
    } else {
        format!("{}", props.slider_value)
    };
    let handler = if use_self {
        format!(
            "Message::{}",
            CodeBuilder::msg_variant(&name, "Changed", has_custom_name)
        )
    } else {
        "|_| Message::Noop".to_string()
    };
    b.push(&format!(
        "vertical_slider({:.1}..={:.1}, {}, {})",
        props.slider_min, props.slider_max, value, handler
    ));

    if props.slider_step != 1.0 {
        b.add_step(props.slider_step);
    }

    if !matches!(
        props.slider_width,
        iced::widget::vertical_slider::VerticalSlider::<f32, Theme>::DEFAULT_WIDTH
    ) {
        b.add_width(Length::Fixed(props.slider_width));
    }
    if props.height != Length::Fill {
        b.add_height(props.height);
    }

    let default_style = props
        .custom_style_name
        .as_deref()
        .and_then(|style_name| resolve_slider_style_fn(custom_styles, style_name));
    let alternate_style = props
        .active_style_name
        .as_deref()
        .and_then(|style_name| resolve_slider_style_fn(custom_styles, style_name));
    let (uses_condition, condition) = style_condition_code(widget);

    match (&default_style, &alternate_style, &condition, uses_condition) {
        (_, Some(alternate_fn), Some(cond), true) => {
            let default_fn = default_style.as_deref().unwrap_or("slider::default");
            b.dot_method("style", &format!(
                "{{ let _use_alternate = {}; move |theme: &Theme, status: slider::Status| if _use_alternate {{ {}(theme, status) }} else {{ {}(theme, status) }} }}",
                cond, alternate_fn, default_fn
            ));
        }
        (_, Some(alternate_fn), _, false) => {
            b.dot_method("style", alternate_fn);
        }
        (Some(default_fn), _, _, _) => {
            b.dot_method("style", default_fn);
        }
        _ => {}
    }
}

fn generate_radio(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let has_custom_name = !widget.properties.widget_name.trim().is_empty();
    let default_style = props
        .custom_style_name
        .as_deref()
        .and_then(|style_name| resolve_radio_style_fn(custom_styles, style_name));
    let alternate_style = props
        .active_style_name
        .as_deref()
        .and_then(|style_name| resolve_radio_style_fn(custom_styles, style_name));
    let (uses_condition, condition) = style_condition_code(widget);

    b.indent();
    b.push("column![");
    b.newline();
    b.increase_indent();

    for (i, option) in props.radio_options.iter().enumerate() {
        b.indent();
        let selected = if use_self {
            format!("Some(self.{}_selected)", to_snake_case(&name))
        } else {
            format!("Some({})", props.radio_selected_index)
        };
        let handler = if use_self {
            format!(
                "Message::{}",
                CodeBuilder::msg_variant(&name, "Selected", has_custom_name)
            )
        } else {
            "|_| Message::Noop".to_string()
        };
        b.push(&format!(
            "radio(\"{}\", {}, {}, {})",
            escape_string_literal(option), i, selected, handler
        ));

        if props.radio_size != 16.0 {
            b.add_size(props.radio_size);
        }
        match (&default_style, &alternate_style, &condition, uses_condition) {
            (_, Some(alternate_fn), Some(cond), true) => {
                let default_fn = default_style.as_deref().unwrap_or("radio::default");
                b.dot_method("style", &format!(
                    "{{ let _use_alternate = {}; move |theme: &Theme, status: radio::Status| if _use_alternate {{ {}(theme, status) }} else {{ {}(theme, status) }} }}",
                    cond, alternate_fn, default_fn
                ));
            }
            (_, Some(alternate_fn), _, false) => {
                b.dot_method("style", alternate_fn);
            }
            (Some(default_fn), _, _, _) => {
                b.dot_method("style", default_fn);
            }
            _ => {}
        }
        if props.width != Length::Shrink {
            b.add_width(props.width);
        }
        if i < props.radio_options.len() - 1 {
            b.push(",");
        }
        b.newline();
    }

    b.decrease_indent();
    b.indent();
    b.push("]");
}

fn generate_picklist(
    b: &mut CodeBuilder,
    widget: &Widget,
    type_system: &TypeSystem,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
) {
    let props = &widget.properties;
    let look = b.looks.look(widget);
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let has_custom_name = !widget.properties.widget_name.trim().is_empty();

    b.indent();
    b.push("pick_list(");
    b.newline();
    b.increase_indent();

    b.indent();
    if use_self {
        b.push(&format!("self.{}_selected.clone(),", to_snake_case(&name)));
    } else if let Some(ref selected) = props.picklist_selected {
        b.push(&format!("Some(\"{}\".to_string()),", escape_string_literal(selected)));
    } else {
        b.push("None,");
    }
    b.newline();

    // Options
    b.indent();
    let def = props.referenced_enum.and_then(|id| type_system.get_enum(id)).filter(|_| use_self);
    let linked = props.linked_table(type_system).filter(|_| use_self);
    if let Some(table) = &linked {
        b.push(&format!("crate::store::keys({table:?}),"));
    } else if let Some(def) = def {
        b.push(&format!("{}::all(),", def.name));
    } else {
        b.push("vec![");
        for (i, option) in props.picklist_options.iter().enumerate() {
            b.push(&format!("\"{}\".to_string()", escape_string_literal(option)));
            if i < props.picklist_options.len() - 1 {
                b.push(", ");
            }
        }
        b.push("],");
    }
    b.newline();

    match &linked {
        // What is chosen is the key of the row.
        Some(table) => {
            b.line(&format!("|key: &String| crate::store::name_of({table:?}, key),"));
        }
        None => b.line("ToString::to_string,"),
    }

    b.decrease_indent();
    b.indent();
    b.push(")");

    if use_self {
        let variant = CodeBuilder::msg_variant(&name, "Selected", has_custom_name);
        b.dot_method("on_select", &format!("Message::{}", variant));
    } else {
        b.dot_method("on_select", "|_| Message::Noop");
    }

    if !props.picklist_placeholder.is_empty() && props.picklist_placeholder != "Choose an option..."
    {
        b.add_placeholder(&props.picklist_placeholder);
    }

    if !matches!(look.width, Length::Shrink) {
        b.add_width(look.width);
    }

    if look.text_size != 16.0 {
        b.dot_method("text_size", &format!("{}", look.text_size));
    }

    if look.padding
        != (Padding {
            top: 5.0,
            bottom: 5.0,
            right: 10.0,
            left: 10.0,
        })
    {
        b.add_padding(&look.padding, look.padding_mode);
    }

    if moon_class(b, widget, look.style.as_deref()) {
        return;
    }

    let default_style = look
        .style
        .as_deref()
        .and_then(|style_name| resolve_pick_list_style_fn(custom_styles, style_name));
    let alternate_style = props
        .active_style_name
        .as_deref()
        .and_then(|style_name| resolve_pick_list_style_fn(custom_styles, style_name));
    let (uses_condition, condition) = style_condition_code(widget);

    match (&default_style, &alternate_style, &condition, uses_condition) {
        (_, Some(alternate_fn), Some(cond), true) => {
            let default_fn = default_style.as_deref().unwrap_or("pick_list::default");
            b.dot_method("style", &format!(
                "{{ let _use_alternate = {}; move |theme: &Theme, status: pick_list::Status| if _use_alternate {{ {}(theme, status) }} else {{ {}(theme, status) }} }}",
                cond, alternate_fn, default_fn
            ));
        }
        (_, Some(alternate_fn), _, false) => {
            b.dot_method("style", alternate_fn);
        }
        (Some(default_fn), _, _, _) => {
            b.dot_method("style", default_fn);
        }
        _ => {}
    }

    // The style of a pick list is for its menu too, and a menu's own goes first.
    let has = |pane, name: &&str| has_custom_style(custom_styles, pane, name);
    let menu = props.menu_style_name.as_deref().filter(|name| has(ThemePaneEnum::Menu, name));
    let whole = look.style.as_deref().filter(|name| has(ThemePaneEnum::Picklist, name));
    if let Some(name) = menu {
        b.add_menu_style("styles::menu", &style_fn_name(name));
    } else if let Some(name) = whole {
        b.add_menu_style("styles::pick_list", &format!("{}_menu", style_fn_name(name)));
    }
}

fn generate_text_editor(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let has_custom_name = !props.widget_name.trim().is_empty();
    let sname = to_snake_case(&name);

    b.indent();
    b.push("container(");
    b.newline();
    b.increase_indent();
    b.indent();
    if use_self {
        b.push(&format!("text_editor(&self.{}_content)", sname));
    } else {
        let source_text =
            escape_string_literal(&props.text_editor_content.text());
        b.push(&format!(
            "text_editor(&text_editor::Content::with_text(\"{}\"))",
            source_text
        ));
    }
    b.increase_indent();
    b.dot_method(
        "placeholder",
        &format!(
            "\"{}\"",
            escape_string_literal(&props.text_editor_placeholder)
        ),
    );
    b.dot_method("height", &format_length(props.height));
    if use_self {
        let variant = CodeBuilder::msg_variant(&name, "Edited", has_custom_name);
        b.dot_method("on_action", &format!("Message::{}", variant));
    }
    if props.text_editor_font != FontType::Default {
        b.add_font(props.text_editor_font);
    }
    if props.text_editor_size != 16.0 {
        b.add_size(props.text_editor_size);
    }
    if props.text_editor_line_height != LineHeight::default() {
        b.add_lineheight(&props.text_editor_line_height);
    }
    if props.text_editor_padding != 5.0 {
        b.dot_method("padding", &format!("{:.1}", props.text_editor_padding));
    }
    if props.text_editor_wrapping != iced::widget::text::Wrapping::default() {
        b.dot_method("wrapping", wrapping_code(props.text_editor_wrapping));
    }
    if let Some(style_name) = props.custom_style_name.as_deref() {
        if let Some(style_fn) = resolve_text_editor_style_fn(custom_styles, style_name) {
            b.dot_method("style", &style_fn);
        }
    }
    b.decrease_indent();
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();
    add_bounded_size(b, props, Length::Fill, Length::Shrink);
    if props.clip {
        b.add_clip();
    }
    b.decrease_indent();
}

fn generate_textinput(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
) {
    let props = &widget.properties;
    let look = b.looks.look(widget);
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let has_custom_name = !widget.properties.widget_name.trim().is_empty();

    let icon = props.text_input_icon_enabled.then(|| {
        let color_fn = input_icon_color_fn(custom_styles, &[ThemePaneEnum::TextInput], look.style.as_deref());

        input_icon_expr(
            &props.text_input_icon_family,
            &props.text_input_icon_name,
            props.text_input_icon_size,
            color_fn.as_deref(),
        )
    });

    match &icon {
        Some(icon) => open_input_icon_row(b, icon, props.text_input_icon_side),
        None => b.indent(),
    }

    // With an icon the pair is drawn in iced's theme, but the field itself is
    // still Moonveil's.
    let is_native = icon.is_some() && b.looks.moon().is_some();
    if is_native {
        b.push("crate::moonveil_theme::native(");
    }

    let value_arg = if use_self {
        format!("&self.{}_value", to_snake_case(&name))
    } else {
        "\"\"".to_string()
    };
    b.push(&format!(
        "text_input(\"{}\", {})",
        escape_string_literal(&props.text_input_placeholder), value_arg
    ));
    b.increase_indent();

    let input_variant = CodeBuilder::msg_variant(&name, "OnInput", has_custom_name);
    b.dot_method("on_input", &format!("Message::{}", input_variant));

    if props.text_input_on_submit {
        b.on_submit(&name);
    }

    if props.text_input_on_paste {
        b.on_paste(&name);
    }

    if props.is_secure {
        b.dot_method("secure", "true");
    }

    if props.text_input_font != FontType::Default {
        b.add_font(props.text_input_font);
    }

    b.add_size(look.text_size);

    b.add_padding(&look.padding, look.padding_mode);

    if props.text_input_line_height != LineHeight::default() {
        b.add_lineheight(&props.text_input_line_height);
    }

    if props.text_input_alignment != ContainerAlignX::Left {
        b.add_align_x(props.text_input_alignment.into());
    }

    if !matches!(look.width, Length::Fill) {
        b.add_width(look.width);
    }

    if !moon_class(b, widget, look.style.as_deref())
        && let Some(style_name) = look.style.as_deref()
        && has_custom_style(custom_styles, ThemePaneEnum::TextInput, style_name)
    {
        b.add_style("styles::text_input", &style_fn_name(style_name));
    }

    b.decrease_indent();

    if is_native {
        b.push(")");
    }

    if let Some(icon) = &icon {
        close_input_icon_row(
            b,
            icon,
            props.text_input_icon_side,
            props.text_input_icon_spacing,
        );
    }
}

fn generate_combobox(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let has_custom_name = !widget.properties.widget_name.trim().is_empty();

    let icon = props.combobox_icon_enabled.then(|| {
        let color_fn = input_icon_color_fn(
            custom_styles,
            &[ThemePaneEnum::Combobox, ThemePaneEnum::TextInput],
            props.custom_style_name.as_deref(),
        );

        input_icon_expr(
            &props.combobox_icon_family,
            &props.combobox_icon_name,
            props.combobox_icon_size,
            color_fn.as_deref(),
        )
    });

    match &icon {
        Some(icon) => open_input_icon_row(b, icon, props.combobox_icon_side),
        None => b.indent(),
    }

    b.push("combo_box(");
    b.newline();
    b.increase_indent();

    b.indent();
    if use_self {
        b.push(&format!("&self.{}_state,", to_snake_case(&name)));
    } else {
        b.push("&state,");
    }
    b.newline();

    b.indent();
    b.push(&format!("\"{}\",", escape_string_literal(&props.combobox_placeholder)));
    b.newline();

    b.indent();
    if use_self {
        b.push(&format!("Some(&self.{}_value),", to_snake_case(&name)));
    } else {
        if let Some(ref val) = props.combobox_selected {
            b.push(&format!("Some(\"{}\"),", escape_string_literal(val)));
        } else {
            b.push("None,");
        }
    }
    b.newline();

    b.indent();
    if use_self {
        let variant = CodeBuilder::msg_variant(&name, "Selected", has_custom_name);
        b.push(&format!("Message::{}", variant));
    } else {
        b.push("|_| Message::Noop");
    }
    b.newline();

    b.decrease_indent();
    b.indent();
    b.push(")");

    if props.combobox_use_on_input {
        let input_variant = CodeBuilder::msg_variant(&name, "OnInput", false);
        b.dot_method("on_input", &format!("Message::{}", input_variant));
    }

    if props.combobox_use_on_option_hovered {
        b.on_option_hovered(&name);
    }

    if props.combobox_use_on_open {
        b.on_open(&name);
    }

    if props.combobox_use_on_close {
        b.on_close(&name);
    }

    if props.combobox_size != 16.0 {
        b.add_size(props.combobox_size);
    }

    if !matches!(props.width, Length::Fill) {
        b.add_width(props.width);
    }

    // A combo box's style is for the field and its menu; a text input's only
    // for the field. A menu's own style goes before both.
    let style = props.custom_style_name.as_deref();
    let menu = props.menu_style_name.as_deref();
    let menu = menu.filter(|menu| has_custom_style(custom_styles, ThemePaneEnum::Menu, menu));
    let whole = style.filter(|name| has_custom_style(custom_styles, ThemePaneEnum::Combobox, name));
    if let Some(name) = whole {
        b.add_input_style("styles::combo_box", &format!("{}_input_style", style_fn_name(name)));
    } else if let Some(name) =
        style.filter(|name| has_custom_style(custom_styles, ThemePaneEnum::TextInput, name))
    {
        b.add_input_style("styles::text_input", &style_fn_name(name));
    }
    if let Some(name) = menu {
        b.add_menu_style("styles::menu", &style_fn_name(name));
    } else if let Some(name) = whole {
        b.add_menu_style("styles::combo_box", &format!("{}_menu_style", style_fn_name(name)));
    }

    if let Some(icon) = &icon {
        close_input_icon_row(b, icon, props.combobox_icon_side, props.combobox_icon_spacing);
    }
}

fn generate_qrcode(b: &mut CodeBuilder, widget: &Widget) {
    let props = &widget.properties;

    b.indent();
    b.push("qr_code(&self.qr_data)");

    b.increase_indent();
    if props.qrcode_cell_size != 4.0 {
        b.dot_method("cell_size", &format!("{}", props.qrcode_cell_size));
    }
    b.decrease_indent();
}

fn generate_column(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let look = b.looks.look(widget);

    b.indent();
    b.push("column![");
    b.newline();

    b.increase_indent();
    if use_self {
        if widget.children.is_empty() {
            b.indent();
            b.push("text(\"Column Item\")");
            b.newline();
        } else {
            for (i, child) in widget.children.iter().enumerate() {
                generate_widget_code(
                    b,
                    child,
                    names,
                    use_self,
                    custom_styles,
                    type_system,
                    view_refs,
                );
                if i < widget.children.len() - 1 {
                    b.push(",");
                }
                b.newline();
            }
        }
    } else {
        b.indent();
        b.push("// child widgets");
        b.newline();
    }
    b.decrease_indent();
    b.indent();
    b.push("]");

    if look.spacing != 0.0 {
        b.add_spacing(look.spacing);
    }

    let width = bound_max(widget.properties.width, widget.properties.max_width);
    if width != Length::Shrink {
        b.add_width(width);
    }

    if widget.properties.height != Length::Shrink {
        b.add_height(widget.properties.height);
    }

    if look.align_items != Alignment::Start {
        b.add_align_x(look.align_items);
    }

    if widget.properties.padding != Padding::ZERO {
        b.add_padding(&widget.properties.padding, widget.properties.padding_mode);
    }

    if widget.properties.clip {
        b.add_clip();
    }
}

fn generate_row(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;

    let look = b.looks.look(widget);

    b.indent();
    b.push("row![");
    b.newline();
    b.increase_indent();

    if use_self {
        if widget.children.is_empty() {
            b.indent();
            b.push("text(\"Row Item\")");
            b.newline();
        } else {
            for (i, child) in widget.children.iter().enumerate() {
                generate_widget_code(
                    b,
                    child,
                    names,
                    use_self,
                    custom_styles,
                    type_system,
                    view_refs,
                );
                if i < widget.children.len() - 1 {
                    b.push(",");
                }
                b.newline();
            }
        }
    } else {
        b.indent();
        b.push("// child widgets");
        b.newline();
    }

    b.decrease_indent();
    b.indent();
    b.push("]");

    if look.spacing != 0.0 {
        b.add_spacing(look.spacing);
    }

    if !matches!(look.align_items, Alignment::Start) {
        b.add_align_y(look.align_items);
    }

    if !matches!(props.width, Length::Shrink) {
        b.add_width(props.width);
    }

    if !matches!(props.height, Length::Shrink) {
        b.add_height(props.height);
    }

    if !matches!(props.padding, Padding::ZERO) {
        b.add_padding(&props.padding, props.padding_mode);
    }

    if props.is_wrapping_row {
        b.dot_method_no_args("wrap");

        if props.match_horizontal_spacing {
            b.dot_method(
                "vertical_spacing",
                &format!("{:.1}", props.wrapping_vertical_spacing),
            );
        }

        if !matches!(props.wrapping_align_x, ContainerAlignX::Left) {
            b.add_align_x(props.wrapping_align_x.into());
        }
    }

    if props.clip {
        b.add_clip();
    }
}

fn split_strategy_code(strategy: SplitStrategy) -> &'static str {
    match strategy {
        SplitStrategy::Relative => "iced_split::Strategy::Relative",
        SplitStrategy::Start => "iced_split::Strategy::Start",
        SplitStrategy::End => "iced_split::Strategy::End",
    }
}

fn generate_child_or_placeholder(
    b: &mut CodeBuilder,
    child: Option<&Widget>,
    placeholder: &str,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    if let Some(child) = child {
        generate_widget_code(
            b,
            child,
            names,
            use_self,
            custom_styles,
            type_system,
            view_refs,
        );
    } else {
        b.indent();
        b.push(&format!(
            "container(text(\"{}\")).center(Length::Fill)",
            placeholder
        ));
    }
}

fn generate_split(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let has_custom_name = !props.widget_name.trim().is_empty();
    let split_at = if use_self {
        format!("self.{}_split_at", to_snake_case(&name))
    } else {
        format!("{:.4}", props.split_at)
    };
    let on_drag = if use_self {
        format!(
            "Message::{}",
            CodeBuilder::msg_variant(&name, "Changed", has_custom_name)
        )
    } else {
        "|_| Message::Noop".to_string()
    };
    let constructor = match props.orientation {
        Orientation::Vertical => "iced_split::vertical_split",
        Orientation::Horizontal => "iced_split::horizontal_split",
    };

    b.indent();
    b.push("container(");
    b.newline();
    b.increase_indent();

    b.indent();
    b.push(&format!("{}(", constructor));
    b.newline();
    b.increase_indent();

    if let Some(child) = widget.children.get(0) {
        generate_widget_code(
            b,
            child,
            names,
            use_self,
            custom_styles,
            type_system,
            view_refs,
        );
    } else {
        b.indent();
        b.push("container(text(\"Start Pane\")).center(Length::Fill)");
    }
    b.push(",");
    b.newline();

    if let Some(child) = widget.children.get(1) {
        generate_widget_code(
            b,
            child,
            names,
            use_self,
            custom_styles,
            type_system,
            view_refs,
        );
    } else {
        b.indent();
        b.push("container(text(\"End Pane\")).center(Length::Fill)");
    }
    b.push(",");
    b.newline();

    b.indent();
    b.push(&split_at);
    b.push(",");
    b.newline();

    b.indent();
    b.push(&on_drag);
    b.newline();

    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();
    b.dot_method("strategy", split_strategy_code(props.split_strategy));
    if (props.split_handle_width - 11.0).abs() > f32::EPSILON {
        b.dot_method("handle_width", &format!("{:.1}", props.split_handle_width));
    }
    b.decrease_indent();
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");

    add_bounded_size(b, props, Length::Shrink, Length::Shrink);
    if props.clip {
        b.add_clip();
    }
}

/// Whether the panes have a bar with a title. All of them do if one does.
pub fn has_pane_titles(widget: &Widget) -> bool {
    widget.children.iter().any(|child| !child.properties.pane_title.is_empty())
}

fn generate_pane_grid(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;
    let look = b.looks.look(widget);
    let name = names.get(&widget.id).cloned().unwrap_or_else(|| "widget".to_string());
    let of = if use_self { "self." } else { "" };
    let is_titled = has_pane_titles(widget);
    let children = &widget.children;
    let has_choice = children.len() > 1;

    b.line(&format!(
        "pane_grid(&{of}{}_panes, |_, {}, _| {{",
        to_snake_case(&name),
        if has_choice { "pane" } else { "_" }
    ));
    b.increase_indent();
    if is_titled {
        let title = |child: &Widget| {
            format!("\"{}\"", escape_string_literal(&child.properties.pane_title))
        };
        if has_choice {
            b.line("let title = match pane {");
            b.increase_indent();
            for (at, child) in children.iter().enumerate().take(children.len() - 1) {
                b.line(&format!("{at} => {},", title(child)));
            }
            b.line(&format!("_ => {},", title(&children[children.len() - 1])));
            b.decrease_indent();
            b.line("};");
        } else {
            b.line(&format!("let title = {};", title(&children[0])));
        }
    }
    if has_choice {
        b.line("let content = match pane {");
        b.increase_indent();
        for (at, child) in children.iter().enumerate() {
            match at + 1 == children.len() {
                true => b.line("_ => {"),
                false => b.line(&format!("{at} => {{")),
            }
            b.increase_indent();
            generate_widget_code(b, child, names, use_self, custom_styles, type_system, view_refs);
            b.increase_indent();
            b.dot_method_no_args("boxed");
            b.decrease_indent();
            b.newline();
            b.decrease_indent();
            b.line("}");
        }
        b.decrease_indent();
        b.line("};");
    } else {
        b.line("let content =");
        b.increase_indent();
        match children.first() {
            Some(child) => {
                generate_widget_code(b, child, names, use_self, custom_styles, type_system, view_refs);
            }
            None => {
                b.indent();
                b.push("text(\"A pane for each widget in here\")");
            }
        }
        b.push(";");
        b.newline();
        b.decrease_indent();
    }

    // A style of the user's own is for all of it; one of a container's only
    // for the panes.
    let style = look.style.as_deref();
    let own = style
        .filter(|_| b.looks.moon().is_none())
        .and_then(|style| own_style_fn(custom_styles, ThemePaneEnum::Panegrid, style));
    let pane_style = if b.looks.moon().is_some() {
        moonveil::class_code(widget.widget_type, style).map(|class| {
            let (variant, appearance) = match class.strip_suffix(".floating()") {
                Some(variant) => (variant, "floating_appearance"),
                None => (class.as_str(), "appearance"),
            };
            format!(
                "|_| moonveil::widget::container::{appearance}(&crate::moonveil_theme::theme(), {variant})"
            )
        })
    } else {
        own.as_ref().map(|own| format!("{own}_pane")).or_else(|| match ContainerStyleType::get(style?)? {
            ContainerStyleType::Background => Some(
                "|theme: &Theme| container::background(theme.palette().background.base.color)"
                    .to_string(),
            ),
            _ => Some(format!("container::{}", to_snake_case(style?))),
        })
    };

    b.indent();
    b.push("pane_grid::Content::new(");
    b.newline();
    b.increase_indent();
    b.indent();
    b.push("container(content).width(iced::Fill).height(iced::Fill).clip(true)");
    b.increase_indent();
    if look.padding != Padding::ZERO {
        b.add_padding(&look.padding, look.padding_mode);
    }
    b.decrease_indent();
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();
    if is_titled {
        let style = own.as_ref().map(|own| format!(".style({own}_title)")).unwrap_or_default();
        b.dot_method(
            "title_bar",
            &format!(
                "pane_grid::TitleBar::new(text(title).size({:.1})).padding([6, 10]){style}",
                look.text_size
            ),
        );
    }
    if let Some(style) = pane_style {
        b.dot_method("style", &style);
    }
    b.decrease_indent();
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push("})");
    b.increase_indent();
    if look.spacing != 0.0 {
        b.dot_method("spacing", &format!("{:.1}", look.spacing));
    }
    if props.pane_min_size != 50.0 {
        b.dot_method("min_size", &format!("{:.1}", props.pane_min_size));
    }
    if use_self {
        let message = |suffix: &str| format!("Message::{}{suffix}", to_pascal_case(&name));
        if props.pane_resizable {
            b.dot_method("on_resize", &format!("8, {}", message("Resized")));
        }
        if props.pane_draggable {
            b.dot_method("on_drag", &message("Dragged"));
        }
    }
    add_bounded_size(b, props, Length::Fill, Length::Fill);
    if let Some(own) = own {
        b.dot_method("style", &own);
    }
    b.decrease_indent();
}

fn generate_float(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;

    b.indent();
    b.push("container(");
    b.newline();
    b.increase_indent();

    b.indent();
    b.push("float(");
    b.newline();
    b.increase_indent();
    generate_child_or_placeholder(
        b,
        widget.children.first(),
        "Float Content",
        names,
        custom_styles,
        use_self,
        type_system,
        view_refs,
    );
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();
    if (props.float_scale - 1.0).abs() > f32::EPSILON {
        b.dot_method("scale", &format!("{:.2}", props.float_scale));
    }
    if props.float_translate_x != 0.0 || props.float_translate_y != 0.0 {
        b.dot_method(
            "translate",
            &format!(
                "move |_, _| Vector::new({:.1}, {:.1})",
                props.float_translate_x, props.float_translate_y
            ),
        );
    }
    b.decrease_indent();
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");

    add_bounded_size(b, props, Length::Shrink, Length::Shrink);
    if props.clip {
        b.add_clip();
    }
}

fn generate_responsive(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;
    let compact = widget.children.first();
    let expanded = widget.children.get(1);
    let breakpoint = props.responsive_breakpoint.max(0.0);

    b.indent();
    b.push("container(");
    b.newline();
    b.increase_indent();

    b.line("responsive(move |size| {");
    b.increase_indent();
    b.line(&format!("if size.width <= {:.1} {{", breakpoint));
    b.increase_indent();
    generate_child_or_placeholder(
        b,
        compact.or(expanded),
        "Compact View",
        names,
        custom_styles,
        use_self,
        type_system,
        view_refs,
    );
    b.newline();
    b.decrease_indent();
    b.line("} else {");
    b.increase_indent();
    generate_child_or_placeholder(
        b,
        expanded.or(compact),
        "Expanded View",
        names,
        custom_styles,
        use_self,
        type_system,
        view_refs,
    );
    b.newline();
    b.decrease_indent();
    b.line("}");
    b.decrease_indent();
    b.indent();
    b.push("})");
    b.increase_indent();
    if !matches!(props.width, Length::Fill) {
        b.add_width(props.width);
    }
    if !matches!(props.height, Length::Fill) {
        b.add_height(props.height);
    }
    b.decrease_indent();
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");

    if props.max_width.is_some() || props.max_height.is_some() {
        add_bounded_size(b, props, Length::Shrink, Length::Shrink);
    }
    if props.clip {
        b.add_clip();
    }
}

fn generate_sensor(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let pascal_name = to_pascal_case(&name);

    b.indent();
    b.push("container(");
    b.newline();
    b.increase_indent();

    b.indent();
    b.push("sensor(");
    b.newline();
    b.increase_indent();
    generate_child_or_placeholder(
        b,
        widget.children.first(),
        "Sensor Content",
        names,
        custom_styles,
        use_self,
        type_system,
        view_refs,
    );
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();
    if props.sensor_on_show {
        b.dot_method(
            "on_show",
            &format!(
                "|size| Message::{}Shown(size.width, size.height)",
                pascal_name
            ),
        );
    }
    if props.sensor_on_resize {
        b.dot_method(
            "on_resize",
            &format!(
                "|size| Message::{}Resized(size.width, size.height)",
                pascal_name
            ),
        );
    }
    if props.sensor_on_hide {
        b.dot_method("on_hide", &format!("Message::{}Hidden", pascal_name));
    }
    if props.sensor_anticipate > 0.0 {
        b.dot_method("anticipate", &format!("{:.1}", props.sensor_anticipate));
    }
    if props.sensor_delay_ms > 0 {
        b.dot_method(
            "delay",
            &format!(
                "std::time::Duration::from_millis({})",
                props.sensor_delay_ms
            ),
        );
    }
    b.decrease_indent();
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");

    add_bounded_size(b, props, Length::Shrink, Length::Shrink);
    if props.clip {
        b.add_clip();
    }
}

fn generate_container(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;
    let look = b.looks.look(widget);

    b.indent();
    b.push("container(");
    b.newline();
    b.increase_indent();

    if use_self {
        if widget.children.is_empty() {
            b.indent();
            b.push("text(\"Container Content\")");
        } else {
            for child in &widget.children {
                generate_widget_code(
                    b,
                    child,
                    names,
                    use_self,
                    custom_styles,
                    type_system,
                    view_refs,
                );
            }
        }
    } else {
        b.indent();
        b.push("// child widgets");
    }

    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");

    if let Some(ref id) = props.widget_id {
        if !id.is_empty() {
            b.add_id(id);
        }
    }

    // Sizing
    match props.container_sizing_mode {
        ContainerSizingMode::Manual => {
            // Shrink = "use iced's fluid default" → skip emission.
            // Any other value (Fill, Fixed, FillPortion) is explicit → always emit.
            let width = bound_max(look.width, look.max_width);
            let height = bound_max(look.height, props.max_height);
            if width != Length::Shrink {
                b.add_width(width);
            }
            if height != Length::Shrink {
                b.add_height(height);
            }
            if !matches!(props.align_x, ContainerAlignX::Left) {
                b.add_align_x(props.align_x.into());
            }
            if !matches!(props.align_y, ContainerAlignY::Top) {
                b.add_align_y(props.align_y.into());
            }
        }
        ContainerSizingMode::CenterX => {
            b.add_center_x(bound_max(props.container_center_length, look.max_width));
        }
        ContainerSizingMode::CenterY => {
            b.add_center_y(bound_max(props.container_center_length, props.max_height));
        }
        ContainerSizingMode::Center => {
            b.add_center(props.container_center_length);
        }
    }

    if look.padding != Padding::ZERO {
        b.add_padding(&look.padding, look.padding_mode);
    }

    if props.clip {
        b.add_clip();
    }

    if b.looks.moon().is_some() {
        if let Some(class) = moon_class_code(widget, look.style.as_deref()) {
            b.dot_method("class", &class);
        }
        return;
    }

    // Style generation — only when a named style has been explicitly assigned
    let resolve_container_style = |style: &str| resolve_container_style_fn(custom_styles, style);

    let default_style = look
        .style
        .as_deref()
        .and_then(resolve_container_style);
    let alternate_style = props
        .active_style_name
        .as_deref()
        .and_then(resolve_container_style);
    let uses_condition = props.style_condition_field.is_some();
    let condition = crate::logic::script::condition(widget);

    match (&default_style, &alternate_style, &condition, uses_condition) {
        (_, Some(alternate_fn), Some(cond), true) => {
            let default_fn = default_style.as_deref().unwrap_or("container::transparent");
            b.dot_method("style", &format!(
                "{{ let _use_alternate = {}; move |theme: &Theme| if _use_alternate {{ ({})(theme) }} else {{ ({})(theme) }} }}",
                cond, alternate_fn, default_fn
            ));
        }
        (_, Some(alternate_fn), _, false) => {
            b.dot_method("style", alternate_fn);
        }
        (Some(default_fn), _, _, _) => {
            b.dot_method("style", default_fn);
        }
        _ => {}
    }
}

fn generate_scrollable(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;
    let look = b.looks.look(widget);
    // iced's scrollable has no room inside of its own.
    let is_padded = look.padding != Padding::ZERO;

    b.indent();
    b.push("scrollable(");
    b.newline();
    b.increase_indent();
    if is_padded {
        b.indent();
        b.push("container(");
        b.newline();
        b.increase_indent();
    }

    if use_self {
        if widget.children.is_empty() {
            b.indent();
            b.push("column![");
            b.newline();
            b.increase_indent();
            for i in 1..=10 {
                b.indent();
                b.push(&format!("text(\"Scrollable Item {}\")", i));
                if i < 10 {
                    b.push(",");
                }
                b.newline();
            }
            b.decrease_indent();
            b.indent();
            b.push("]");
        } else {
            for child in &widget.children {
                generate_widget_code(
                    b,
                    child,
                    names,
                    use_self,
                    custom_styles,
                    type_system,
                    view_refs,
                );
            }
        }
    } else {
        b.indent();
        b.push("// child widgets");
    }

    if is_padded {
        b.newline();
        b.decrease_indent();
        b.indent();
        b.push(")");
        b.increase_indent();
        b.add_padding(&look.padding, look.padding_mode);
        b.decrease_indent();
    }
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();

    let is_default_dir = matches!(
        props.scroll_dir,
        iced::widget::scrollable::Direction::Vertical(_)
    );

    if !is_default_dir {
        let dir_arg = match props.scroll_dir {
            iced::widget::scrollable::Direction::Horizontal(_) => {
                "scrollable::Direction::Horizontal(scrollable::Scrollbar::default())"
            }
            iced::widget::scrollable::Direction::Both { .. } => {
                "scrollable::Direction::Both { vertical: scrollable::Scrollbar::default(), horizontal: scrollable::Scrollbar::default() }"
            }
            _ => "",
        };
        if !dir_arg.is_empty() {
            b.dot_method("direction", dir_arg);
        }
    }

    let width = bound_max(look.width, look.max_width);
    if width != Length::Shrink {
        b.add_width(width);
    }
    let height = bound_max(look.height, props.max_height);
    if height != Length::Shrink {
        b.add_height(height);
    }
    if let Some(style) = scrollable_style_code(&b.looks, widget, custom_styles) {
        b.dot_method("style", &style);
    }

    b.decrease_indent();
}

/// The surface behind what scrolls. The bars stay what they are.
fn scrollable_style_code(
    looks: &Looks,
    widget: &Widget,
    custom_styles: &CustomThemes,
) -> Option<String> {
    let style = looks.look(widget).style?;
    // On Moonveil the theme is Moonveil's, which `Theme` does not name.
    let (theme, surface, usual) = if looks.moon().is_some() {
        let class = moonveil::class_code(widget.widget_type, Some(&style))?;
        let (variant, appearance) = match class.strip_suffix(".floating()") {
            Some(variant) => (variant, "floating_appearance"),
            None => (class.as_str(), "appearance"),
        };
        (
            "theme",
            format!("moonveil::widget::container::{appearance}(theme, {variant})"),
            "moonveil::widget::scrollable::appearance(theme, status, Default::default())",
        )
    } else {
        let surface = match resolve_container_style_fn(custom_styles, &style)? {
            closure if closure.starts_with('|') => format!("({closure})(theme)"),
            function => format!("{function}(theme)"),
        };
        ("theme: &Theme", surface, "scrollable::default(theme, status)")
    };
    Some(format!(
        "|{theme}, status| scrollable::Style {{ container: {surface}, ..{usual} }}"
    ))
}

/// Whether the code of a scrollable names iced's `container`.
pub fn scrollable_needs_container(looks: &Looks, widget: &Widget) -> bool {
    let look = looks.look(widget);
    let named = look.style.as_deref().and_then(ContainerStyleType::get);
    look.padding != Padding::ZERO || (looks.moon().is_none() && named.is_some())
}

fn generate_stack(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;

    b.indent();
    b.push("stack![");
    b.newline();
    b.increase_indent();

    if use_self {
        if widget.children.is_empty() {
            b.indent();
            b.push("text(\"Layer 1\"),");
            b.newline();
            b.indent();
            b.push("text(\"Layer 2\"),");
        } else {
            for (i, child) in widget.children.iter().enumerate() {
                generate_widget_code(
                    b,
                    child,
                    names,
                    use_self,
                    custom_styles,
                    type_system,
                    view_refs,
                );
                if i < widget.children.len() - 1 {
                    b.push(",");
                }
                b.newline();
            }
        }
    } else {
        b.indent();
        b.push("// child widgets");
    }
    b.newline();

    b.decrease_indent();
    b.indent();
    b.push("]");

    if !matches!(props.width, Length::Fill) {
        b.add_width(props.width);
    }
    if !matches!(props.height, Length::Fill) {
        b.add_height(props.height);
    }
}

fn generate_collapsible(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;
    let default_padding = Padding {
        top: 4.0,
        right: 8.0,
        bottom: 4.0,
        left: 8.0,
    };

    b.indent();
    b.push("widgets::collapsible::collapsible(");
    b.newline();
    b.increase_indent();

    b.indent();
    b.push(&format!("\"{}\",", escape_string_literal(&props.collapsible_title)));
    b.newline();

    if use_self {
        if let Some(child) = widget.children.get(0) {
            generate_widget_code(
                b,
                child,
                names,
                use_self,
                custom_styles,
                type_system,
                view_refs,
            );
        } else {
            b.indent();
            b.push("space::horizontal().height(Length::Shrink)");
        }
    } else {
        b.indent();
        b.push("// collapsible content");
    }

    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();

    if !matches!(props.width, Length::Fill) {
        b.add_width(props.width);
    }
    if !matches!(props.height, Length::Shrink) {
        b.add_height(props.height);
    }
    if (props.collapsible_header_height - 32.0).abs() > f32::EPSILON {
        b.dot_method(
            "header_height",
            &format!("{:.1}", props.collapsible_header_height),
        );
    }
    match props.align_x {
        ContainerAlignX::Left => {}
        ContainerAlignX::Center => b.dot_method("title_alignment", "iced::Alignment::Center"),
        ContainerAlignX::Right => b.dot_method("title_alignment", "iced::Alignment::End"),
    }
    if !props.collapsible_header_clickable {
        b.dot_method("header_clickable", "false");
    }
    if props.padding_mode != PaddingMode::Symmetric
        || props.padding.top != default_padding.top
        || props.padding.right != default_padding.right
        || props.padding.bottom != default_padding.bottom
        || props.padding.left != default_padding.left
    {
        b.add_padding(&props.padding, props.padding_mode);
    }
    if props.collapsible_expanded {
        b.dot_method("expanded", "true");
    }
    if (props.text_size - 16.0).abs() > f32::EPSILON {
        b.dot_method("text_size", &format!("{:.1}", props.text_size));
    }
    if props.font != FontType::Default {
        b.add_font(props.font);
    }

    let default_style = props
        .custom_style_name
        .as_deref()
        .and_then(|name| resolve_collapsible_style_fn(custom_styles, name));
    let alternate_style = props
        .active_style_name
        .as_deref()
        .and_then(|name| resolve_collapsible_style_fn(custom_styles, name));
    let (uses_condition, condition) = style_condition_code(widget);

    match (&default_style, &alternate_style, &condition, uses_condition) {
        (_, Some(alternate_fn), Some(cond), true) => {
            let default_fn = default_style
                .as_deref()
                .unwrap_or("widgets::collapsible::default");
            b.dot_method(
                "style",
                &format!(
                    "{{ let _use_alternate = {}; move |theme: &Theme, status| if _use_alternate {{ {}(theme, status) }} else {{ {}(theme, status) }} }}",
                    cond, alternate_fn, default_fn
                ),
            );
        }
        (_, Some(alternate_fn), _, false) => {
            b.dot_method("style", alternate_fn);
        }
        (Some(default_fn), _, _, _) => {
            b.dot_method("style", default_fn);
        }
        _ => {}
    }

    b.decrease_indent();
}

fn generate_collapsible_group(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;

    b.indent();
    b.push("widgets::collapsible::CollapsibleGroup::new(vec![");
    b.newline();
    b.increase_indent();

    if use_self {
        for (index, child) in widget.children.iter().enumerate() {
            generate_widget_code(
                b,
                child,
                names,
                use_self,
                custom_styles,
                type_system,
                view_refs,
            );
            b.push(".boxed()");
            if index + 1 < widget.children.len() {
                b.push(",");
            }
            b.newline();
        }
    } else {
        b.indent();
        b.push("// collapsible items");
        b.newline();
    }

    b.decrease_indent();
    b.indent();
    b.push("])");
    b.increase_indent();

    if !matches!(props.width, Length::Fill) {
        b.add_width(props.width);
    }
    if !matches!(props.height, Length::Shrink) {
        b.add_height(props.height);
    }
    if props.spacing != 0.0 {
        b.add_spacing(props.spacing);
    }

    b.decrease_indent();
}

/// Emits the child at `index`, or a stand-in when there is none.
fn generate_overlay_child(
    b: &mut CodeBuilder,
    widget: &Widget,
    index: usize,
    placeholder: &str,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    match (use_self, widget.children.get(index)) {
        (true, Some(child)) => generate_widget_code(
            b,
            child,
            names,
            use_self,
            custom_styles,
            type_system,
            view_refs,
        ),
        (true, None) if index == 0 => {
            // The trigger slot falls back to a button carrying the widget's own
            // size, padding and style, matching what the preview draws.
            let props = &widget.properties;

            let label = if props.text_content.is_empty() {
                placeholder
            } else {
                &props.text_content
            };

            b.indent();
            let label = text_argument(b, label);
            let own_style = props
                .custom_style_name
                .as_deref()
                .and_then(|name| resolve_overlay_trigger_style_fn(custom_styles, name));
            // Without a style of its own it is one of Moonveil's buttons there.
            let is_native = b.looks.moon().is_some() && own_style.is_none();
            b.push(&match is_native {
                true => format!(
                    "crate::moonveil_theme::native(moonveil::widget::button(moonveil::widget::text({label}).size(14))"
                ),
                false => format!("iced::widget::button(iced::widget::text({label}))"),
            });
            // The widget around it opens by itself, but a button without a
            // message is drawn as one that is turned off.
            b.push(".on_press(Message::Noop)");

            if !matches!(props.width, Length::Fit) {
                b.push(&format!(".width({})", format_length(props.width)));
            }
            if !matches!(props.height, Length::Fit) {
                b.push(&format!(".height({})", format_length(props.height)));
            }

            if props.padding != Padding::from([5.0, 10.0]) {
                b.push(&format!(".padding({})", format_padding(&props.padding)));
            }
            match is_native {
                true => b.push(".class(moonveil::widget::button::Variant::Secondary))"),
                false => {
                    if let Some(style) = own_style {
                        b.push(&format!(".style({style})"));
                    }
                }
            }
        }
        (true, None) => {
            b.indent();
            b.push(&format!("iced::widget::text(\"{placeholder}\")"));
        }
        (false, _) => {
            b.indent();
            b.push(&format!("// {placeholder}"));
        }
    }
}

/// The `widgets::animation::Motion` constant for an animation preset.
fn overlay_motion_code(preset: OverlayAnimationPreset) -> &'static str {
    match preset {
        OverlayAnimationPreset::Default => "widgets::animation::Motion::SMOOTH",
        OverlayAnimationPreset::Quick => "widgets::animation::Motion::QUICK",
        OverlayAnimationPreset::Slow => {
            "widgets::animation::Motion::SMOOTH.duration(std::time::Duration::from_millis(420))"
        }
    }
}

/// Emits the shared surface settings of an anchored overlay.
/// The values a widget's own constructor starts from.
///
/// Generated code only calls a builder method when the project differs from
/// this, so the output reads like hand-written code rather than a full
/// restatement of every default. Each widget has its own set, which is why
/// this is passed in rather than being a set of constants.
struct OverlayDefaults {
    side: OverlayPosition,
    align: ContainerAlignX,
    gap: f32,
    padding: f32,
    radius: f32,
    motion: OverlayAnimationPreset,
}

impl OverlayDefaults {
    /// `widgets::popover::Popover::new`
    const POPOVER: Self = Self {
        side: OverlayPosition::Bottom,
        align: ContainerAlignX::Center,
        gap: 6.0,
        padding: 12.0,
        radius: 8.0,
        motion: OverlayAnimationPreset::Quick,
    };

    /// `widgets::menu::Menu::new`
    const MENU: Self = Self {
        side: OverlayPosition::Bottom,
        align: ContainerAlignX::Left,
        gap: 4.0,
        padding: 4.0,
        radius: 6.0,
        motion: OverlayAnimationPreset::Quick,
    };

    /// `widgets::layer::Layer::new`
    const LAYER: Self = Self {
        side: OverlayPosition::Bottom,
        align: ContainerAlignX::Center,
        gap: 16.0,
        padding: 16.0,
        radius: 10.0,
        motion: OverlayAnimationPreset::Default,
    };
}

/// Emits the surface settings shared by the anchored overlays.
fn generate_anchored_common(
    b: &mut CodeBuilder,
    props: &Properties,
    defaults: &OverlayDefaults,
    include_side_extras: bool,
) {
    if props.overlay_hover_position != defaults.side {
        b.dot_method("side", overlay_position_code(props.overlay_hover_position));
    }
    if props.overlay_hover_alignment != defaults.align {
        b.dot_method(
            "align",
            overlay_alignment_code(props.overlay_hover_alignment),
        );
    }

    // `PositionMode::Inside` had no counterpart in the new widgets; a negative
    // gap is what pulls a surface back over its trigger.
    let gap = props.overlay_hover_mode.signed_gap(props.overlay_hover_gap);

    if (gap - defaults.gap).abs() > f32::EPSILON {
        b.dot_method("gap", &format!("{gap:.1}"));
    }

    if include_side_extras && !props.overlay_hover_snap {
        b.dot_method("flip", "false");
    }

    if props.overlay_min_width > 0.0 {
        b.dot_method("min_width", &format!("{:.1}", props.overlay_min_width));
    }
    if let Some(max) = props.overlay_max_width {
        b.dot_method("max_width", &format!("{max:.1}"));
    }

    if (props.overlay_padding - defaults.padding).abs() > f32::EPSILON {
        b.dot_method("padding", &format!("{:.1}", props.overlay_padding));
    }
    if (props.overlay_radius - defaults.radius).abs() > f32::EPSILON {
        b.dot_method("radius", &format!("{:.1}", props.overlay_radius));
    }

    if props.overlay_animate {
        if props.overlay_animation_preset != defaults.motion {
            b.dot_method(
                "motion",
                overlay_motion_code(props.overlay_animation_preset),
            );
        }
    } else {
        b.dot_method_no_args("no_animation");
    }
}

fn generate_popover(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let has_custom_name = !props.widget_name.trim().is_empty();

    b.indent();
    b.push("widgets::popover::popover(");
    b.newline();
    b.increase_indent();

    generate_overlay_child(
        b,
        widget,
        0,
        "Trigger",
        names,
        custom_styles,
        use_self,
        type_system,
        view_refs,
    );
    b.push(",");
    b.newline();
    generate_overlay_child(
        b,
        widget,
        1,
        "Popover content",
        names,
        custom_styles,
        use_self,
        type_system,
        view_refs,
    );
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();

    if let Some(ref id) = props.widget_id
        && !id.is_empty()
    {
        b.add_id(id);
    }

    if props.overlay_on_hover {
        b.dot_method_no_args("on_hover");
    }

    generate_anchored_common(b, props, &OverlayDefaults::POPOVER, true);

    if props.overlay_close_on_click_outside {
        b.dot_method("dismiss_on_outside_press", "true");
    }
    if !props.overlay_safe_triangle {
        b.dot_method("safe_corridor", "false");
    }

    if use_self {
        let variant = CodeBuilder::msg_variant(&name, "Toggled", has_custom_name);
        b.dot_method("open", &format!("self.{}_open", to_snake_case(&name)));
        b.dot_method("on_toggle", &format!("Message::{variant}"));
    } else {
        b.dot_method("open", "false");
        b.newline();
        b.indent();
        b.push(".on_toggle(|_| Message::Noop)");
    }

    if let Some(ref style_name) = props.overlay_style_name
        && let Some(style_fn) = resolve_overlay_style_fn(custom_styles, ThemePaneEnum::Popover, style_name)
    {
        b.dot_method("style", &style_fn);
    }

    b.decrease_indent();
}

/// One row of a menu panel.
///
/// The kind is not decoration: a Submenu emitted as a plain entry silently
/// loses its nested rows, and a Toggle loses its checkmark. The preview reads
/// it through `menu_item_for`, and this is its counterpart.
fn generate_menu_row(
    b: &mut CodeBuilder,
    menu: &Properties,
    child: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &child.properties;

    let kind = crate::logic::parts::row_kind(child);

    // A rule drawn across the panel: no content, so nothing else applies.
    if kind == MenuItemKind::Separator {
        b.line("widgets::menu::separator(),");
        return;
    }

    let name = names.get(&child.id).map_or("widget", String::as_str);
    let has_custom_name = !props.widget_name.trim().is_empty();
    let message = |suffix| format!("Message::{}", CodeBuilder::msg_variant(name, suffix, has_custom_name));

    // A row for each option, of which the chosen one is checked.
    if child.widget_type == WidgetType::Radio {
        for (at, option) in props.radio_options.iter().enumerate() {
            b.line("widgets::menu::toggle(");
            b.increase_indent();
            b.line(&format!("iced::widget::text(\"{}\"),", escape_string_literal(option)));
            b.line(&format!("self.{}_selected == {at},", to_snake_case(name)));
            b.decrease_indent();
            b.indent();
            b.push(")");
            b.increase_indent();
            b.dot_method("on_press", &format!("{}({at})", message("Selected")));
            if !props.menu_item_enabled {
                b.dot_method("enabled", "false");
            }
            b.decrease_indent();
            b.push(",");
            b.newline();
        }
        return;
    }

    // What it is checked by, for one that switches something.
    let ticked = match child.widget_type {
        WidgetType::Checkbox => Some((format!("self.{}_checked", to_snake_case(name)), &props.checkbox_label)),
        WidgetType::Toggler => Some((format!("self.{}_active", to_snake_case(name)), &props.toggler_label)),
        _ => None,
    };
    let is_submenu = kind == MenuItemKind::Submenu;

    b.indent();
    b.push(match kind {
        MenuItemKind::Submenu => "widgets::menu::submenu(",
        MenuItemKind::Toggle => "widgets::menu::toggle(",
        _ if ticked.is_some() => "widgets::menu::toggle(",
        _ => "widgets::menu::item(",
    });
    b.newline();
    b.increase_indent();

    // A button, checkbox or toggler is the row, so only its label goes on it.
    let label = match (&ticked, child.widget_type) {
        (Some((_, label)), _) => Some(format!("\"{}\"", escape_string_literal(label))),
        (None, WidgetType::Button) if child.children.is_empty() || is_submenu => {
            Some(text_argument(b, &props.text_content))
        }
        _ => None,
    };
    let content = match child.widget_type {
        WidgetType::Button => child.children.first().unwrap_or(child),
        _ => child,
    };
    let icon = props.menu_item_icon_enabled.then(|| {
        icon_expr(
            &props.menu_item_icon_family,
            &props.menu_item_icon_name,
            props.menu_item_icon_size,
        )
    });
    // The menu itself only draws icons on the left.
    let is_icon_last = icon.is_some() && menu.menu_icon_side == MenuCheckSide::Trailing;
    if is_icon_last {
        b.line("iced::widget::row![");
        b.increase_indent();
    }
    match label {
        Some(label) => {
            b.indent();
            b.push(&format!("iced::widget::text({label})"));
        }
        None => generate_widget_code(
            b,
            content,
            names,
            use_self,
            custom_styles,
            type_system,
            view_refs,
        ),
    }

    if let Some(icon) = icon.as_ref().filter(|_| is_icon_last) {
        b.push(",");
        b.newline();
        b.line("iced::widget::space::horizontal(),");
        b.line(&format!("{icon},"));
        b.decrease_indent();
        b.indent();
        b.push("]");
        b.increase_indent();
        b.dot_method("spacing", &format!("{:.1}", menu.menu_gutter_spacing / 2.0));
        b.dot_method("align_y", "iced::Center");
        b.decrease_indent();
    }

    match kind {
        MenuItemKind::Entry | MenuItemKind::Toggle if let Some((checked, _)) = &ticked => {
            b.push(",");
            b.newline();
            b.line(&format!("{checked},"));
        }
        MenuItemKind::Submenu => {
            b.push(",");
            b.newline();
            b.line("vec![");
            b.increase_indent();

            for grandchild in &child.children {
                generate_menu_row(
                    b,
                    menu,
                    grandchild,
                    names,
                    custom_styles,
                    use_self,
                    type_system,
                    view_refs,
                );
            }

            b.decrease_indent();
            b.line("],");
        }
        MenuItemKind::Toggle => {
            b.push(",");
            b.newline();
            b.line(&format!("{},", props.menu_item_checked));
        }
        _ => b.newline(),
    }

    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();

    if let Some((checked, _)) = ticked.as_ref().filter(|_| !is_submenu) {
        b.dot_method("on_press", &format!("{}(!{checked})", message("Toggled")));
    } else if child.widget_type == WidgetType::Button
        && !is_submenu
        && (props.button_on_press_enabled
            || props.button_on_press_maybe_enabled
            || props.button_on_press_with_enabled)
    {
        b.dot_method("on_press", &message("Pressed"));
    }

    // The panel indents every row past the widest icon, so a row with one
    // does not push its neighbours' labels out of line.
    if let Some(icon) = icon.filter(|_| !is_icon_last) {
        b.dot_method("icon", &icon);
    }

    if !props.menu_item_enabled {
        b.dot_method("enabled", "false");
    }

    b.decrease_indent();
    b.push(",");
    b.newline();
}

fn generate_menu(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let has_custom_name = !props.widget_name.trim().is_empty();

    b.indent();
    b.push("widgets::menu::menu(");
    b.newline();
    b.increase_indent();

    generate_overlay_child(
        b,
        widget,
        0,
        "Trigger",
        names,
        custom_styles,
        use_self,
        type_system,
        view_refs,
    );
    b.push(",");
    b.newline();

    // Every child after the trigger is one row of the panel.
    b.indent();
    b.push("vec![");
    b.newline();
    b.increase_indent();

    if use_self && widget.children.len() > 1 {
        for child in &widget.children[1..] {
            generate_menu_row(
                b,
                props,
                child,
                names,
                custom_styles,
                use_self,
                type_system,
                view_refs,
            );
        }
    } else {
        b.indent();
        b.push("// menu items");
        b.newline();
    }

    b.decrease_indent();
    b.indent();
    b.push("],");
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();

    if let Some(ref id) = props.widget_id
        && !id.is_empty()
    {
        b.add_id(id);
    }

    generate_anchored_common(b, props, &OverlayDefaults::MENU, false);

    // The panel chrome a menu has and the other overlays do not.
    if (props.menu_submenu_gap - (-4.0)).abs() > f32::EPSILON {
        b.dot_method("submenu_gap", &format!("{:.1}", props.menu_submenu_gap));
    }
    if props.menu_item_padding != Padding::from([4.0, 8.0]) {
        b.dot_method("item_padding", &format_padding(&props.menu_item_padding));
    }
    if props.menu_trigger_padding != Padding::from([4.0, 10.0]) {
        b.dot_method(
            "trigger_padding",
            &format_padding(&props.menu_trigger_padding),
        );
    }
    // A button has a surface already.
    if props.menu_plain_trigger || crate::logic::parts::has_button_trigger(widget) {
        b.dot_method_no_args("plain_trigger");
    }
    if props.menu_check_side != MenuCheckSide::Leading {
        b.dot_method("check_side", "widgets::menu::CheckSide::Trailing");
    }
    if (props.menu_gutter_spacing - 8.0).abs() > f32::EPSILON {
        b.dot_method(
            "gutter_spacing",
            &format!("{:.1}", props.menu_gutter_spacing),
        );
    }

    if use_self {
        let variant = CodeBuilder::msg_variant(&name, "Toggled", has_custom_name);
        b.dot_method("on_toggle", &format!("Message::{variant}"));
    } else {
        b.newline();
        b.indent();
        b.push(".on_toggle(|_| Message::Noop)");
    }

    if let Some(ref style_name) = props.overlay_style_name
        && let Some(style_fn) = resolve_overlay_style_fn(custom_styles, ThemePaneEnum::MenuWidget, style_name)
    {
        b.dot_method("style", &style_fn);
    }

    b.decrease_indent();
}

fn generate_layer(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let has_custom_name = !props.widget_name.trim().is_empty();

    b.indent();
    b.push("widgets::layer::layer(");
    b.newline();
    b.increase_indent();

    generate_overlay_child(
        b,
        widget,
        0,
        "Layer content",
        names,
        custom_styles,
        use_self,
        type_system,
        view_refs,
    );

    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();

    if let Some(ref id) = props.widget_id
        && !id.is_empty()
    {
        b.add_id(id);
    }

    if use_self {
        b.dot_method("open", &format!("self.{}_open", to_snake_case(&name)));
    } else {
        b.dot_method("open", "false");
    }

    // A layer is placed against the viewport rather than against a trigger, so
    // it carries its own anchor and the gap becomes a margin.
    if props.layer_anchor != OverlayAnchor::Center {
        b.dot_method("anchor", overlay_anchor_code(props.layer_anchor));
    }
    if props.layer_position_enabled {
        // An explicit point overrides the anchor entirely.
        b.dot_method(
            "at",
            &format!(
                "iced::Point::new({:.1}, {:.1})",
                props.layer_position_x, props.layer_position_y
            ),
        );
    }
    if (props.overlay_hover_gap - OverlayDefaults::LAYER.gap).abs() > f32::EPSILON {
        b.dot_method("margin", &format!("{:.1}", props.overlay_hover_gap));
    }

    if !props.overlay_hide_header {
        b.dot_method("title", &format!("\"{}\"", escape_string_literal(&props.overlay_title)));
    }
    // `Layer::new` draws a close button, is neither draggable nor resizable,
    // has no backdrop, and dismisses on both the backdrop and Escape.
    if props.overlay_hide_close_button {
        b.dot_method("close_button", "false");
    }
    if !props.overlay_block_dragging {
        b.dot_method("draggable", "true");
    }
    if props.overlay_resizable.is_resizable() {
        b.dot_method("resizable", "true");
    }
    if props.layer_stretch {
        b.dot_method("stretch", "true");
    }
    if props.overlay_opaque {
        b.dot_method("backdrop", &format!("{:.2}", props.overlay_opaque_alpha));
    }
    if !props.overlay_close_on_click_outside {
        b.dot_method("dismiss_on_backdrop", "false");
    }
    if !props.layer_dismiss_on_escape {
        b.dot_method("dismiss_on_escape", "false");
    }

    if props.overlay_min_width > 0.0 {
        b.dot_method("min_width", &format!("{:.1}", props.overlay_min_width));
    }
    if let Some(max) = props.overlay_max_width {
        b.dot_method("max_width", &format!("{max:.1}"));
    }
    if props.layer_min_height > 0.0 {
        b.dot_method("min_height", &format!("{:.1}", props.layer_min_height));
    }
    if (props.overlay_padding - OverlayDefaults::LAYER.padding).abs() > f32::EPSILON {
        b.dot_method("padding", &format!("{:.1}", props.overlay_padding));
    }
    if (props.overlay_radius - OverlayDefaults::LAYER.radius).abs() > f32::EPSILON {
        b.dot_method("radius", &format!("{:.1}", props.overlay_radius));
    }

    if props.overlay_animate {
        if props.overlay_animation_preset != OverlayDefaults::LAYER.motion {
            b.dot_method(
                "motion",
                overlay_motion_code(props.overlay_animation_preset),
            );
        }
    } else {
        b.dot_method_no_args("no_animation");
    }

    // A layer has no trigger of its own, so the only message it sends is the
    // one that closes it.
    if use_self {
        let variant = CodeBuilder::msg_variant(&name, "Toggled", has_custom_name);
        b.dot_method("on_dismiss", &format!("Message::{variant}(false)"));
    } else {
        b.dot_method("on_dismiss", "Message::Noop");
    }

    if let Some(ref style_name) = props.overlay_style_name
        && let Some(style_fn) = resolve_overlay_style_fn(custom_styles, ThemePaneEnum::Layer, style_name)
    {
        b.dot_method("style", &style_fn);
    }

    b.decrease_indent();
}

fn generate_toast(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let has_custom_name = !props.widget_name.trim().is_empty();

    b.indent();
    b.push("widgets::toast::toasts(");
    b.newline();
    b.increase_indent();
    b.indent();
    b.push("vec![");
    b.newline();
    b.increase_indent();

    // Each child is one notification, carrying its own variant and timeout.
    if use_self && !widget.children.is_empty() {
        for child in &widget.children {
            let child_props = &child.properties;

            b.indent();
            b.push("widgets::toast::toast(");
            b.newline();
            b.increase_indent();
            b.indent();
            b.push(&format!("{}u64,", child.id.0));
            b.newline();
            generate_widget_code(
                b,
                child,
                names,
                use_self,
                custom_styles,
                type_system,
                view_refs,
            );
            b.newline();
            b.decrease_indent();
            b.indent();
            b.push(")");

            if child_props.toast_variant != ToastVariant::Neutral {
                b.push(&format!(
                    ".variant({})",
                    toast_variant_code(child_props.toast_variant)
                ));
            }
            if child_props.toast_without_icon {
                b.push(".without_icon()");
            }
            if child_props.toast_timeout_secs > 0.0 {
                b.push(&format!(
                    ".timeout(std::time::Duration::from_secs_f32({:.1}))",
                    child_props.toast_timeout_secs
                ));
            }

            b.push(",");
            b.newline();
        }
    } else {
        b.indent();
        b.push("// toasts");
        b.newline();
    }

    b.decrease_indent();
    b.indent();
    b.push("],");
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();

    if let Some(ref id) = props.widget_id
        && !id.is_empty()
    {
        b.add_id(id);
    }

    if props.toast_anchor != OverlayAnchor::BottomRight {
        b.dot_method("anchor", overlay_anchor_code(props.toast_anchor));
    }
    if (props.toast_margin - 16.0).abs() > f32::EPSILON {
        b.dot_method("margin", &format!("{:.1}", props.toast_margin));
    }
    if (props.toast_spacing - 10.0).abs() > f32::EPSILON {
        b.dot_method("spacing", &format!("{:.1}", props.toast_spacing));
    }
    if (props.overlay_padding - 14.0).abs() > f32::EPSILON {
        b.dot_method("padding", &format!("{:.1}", props.overlay_padding));
    }
    if (props.overlay_radius - 8.0).abs() > f32::EPSILON {
        b.dot_method("radius", &format!("{:.1}", props.overlay_radius));
    }
    if (props.toast_width - 360.0).abs() > f32::EPSILON {
        b.dot_method("width", &format!("{:.1}", props.toast_width));
    }

    if props.overlay_animate {
        if props.overlay_animation_preset != OverlayAnimationPreset::Default {
            b.dot_method(
                "motion",
                overlay_motion_code(props.overlay_animation_preset),
            );
        }
    } else {
        b.dot_method_no_args("no_animation");
    }

    // A toast's style is per-variant, so the swatch presets the other three
    // overlays offer cannot apply here — the panel offers only the M3 style,
    // which keeps the variants apart.
    if props.overlay_style_name.as_deref() == Some(crate::controls::MATERIAL_STYLE) {
        b.dot_method("style", "widgets::m3::toast::material");
    } else if let Some(own) = props
        .overlay_style_name
        .as_deref()
        .and_then(|name| own_style_fn(custom_styles, ThemePaneEnum::Toast, name))
    {
        b.dot_method("style", &own);
    }

    let _ = (name, has_custom_name);

    b.decrease_indent();
}

/// The path to a `toast::Variant`, for generated code.
fn toast_variant_code(variant: ToastVariant) -> &'static str {
    match variant {
        ToastVariant::Neutral => "widgets::toast::Variant::Neutral",
        ToastVariant::Info => "widgets::toast::Variant::Info",
        ToastVariant::Warning => "widgets::toast::Variant::Warning",
        ToastVariant::Success => "widgets::toast::Variant::Success",
        ToastVariant::Danger => "widgets::toast::Variant::Danger",
    }
}

fn generate_date_picker(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    _type_system: &TypeSystem,
    _view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let sname = to_snake_case(&name);
    let default_padding = Padding {
        top: 5.0,
        bottom: 5.0,
        right: 10.0,
        left: 10.0,
    };
    let placeholder = escape_string_literal(&props.text_content);

    b.indent();
    b.push("stack![");
    b.newline();
    b.increase_indent();

    b.indent();
    b.push("button(");
    b.newline();
    b.increase_indent();
    b.indent();
    if use_self {
        b.push(&format!(
            "text(Self::date_picker_button_label(&self.{}_selection, self.{}_time, \"{}\", {}))",
            sname,
            sname,
            placeholder,
            if props.date_picker_show_time {
                "true"
            } else {
                "false"
            }
        ));
    } else {
        b.push(&format!("text(\"{}\")", placeholder));
    }
    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();

    if use_self {
        b.dot_method(
            "on_press",
            &format!("Message::{}OpenRequested", to_pascal_case(&name)),
        );
    }

    if !matches!(props.width, Length::Shrink) {
        b.add_width(props.width);
    }
    if !matches!(props.height, Length::Shrink) {
        b.add_height(props.height);
    }
    if props.padding_mode != PaddingMode::Symmetric || props.padding != default_padding {
        b.add_padding(&props.padding, props.padding_mode);
    }
    if props.clip {
        b.dot_method("clip", "true");
    }

    let default_style = props
        .custom_style_name
        .as_deref()
        .and_then(|style_name| resolve_overlay_trigger_style_fn(custom_styles, style_name));
    let alternate_style = props
        .active_style_name
        .as_deref()
        .and_then(|style_name| resolve_overlay_trigger_style_fn(custom_styles, style_name));
    let (uses_condition, condition) = style_condition_code(widget);

    match (&default_style, &alternate_style, &condition, uses_condition) {
        (_, Some(alternate_fn), Some(cond), true) => {
            let default_fn = default_style
                .as_deref()
                .unwrap_or("iced::widget::button::primary");
            b.dot_method(
                "style",
                &format!(
                    "{{ let _use_alternate = {}; move |theme: &Theme, status: iced::widget::button::Status| if _use_alternate {{ {}(theme, status) }} else {{ {}(theme, status) }} }}",
                    cond, alternate_fn, default_fn
                ),
            );
        }
        (_, Some(alternate_fn), _, false) => {
            b.dot_method("style", alternate_fn);
        }
        (Some(default_fn), _, _, _) => {
            b.dot_method("style", default_fn);
        }
        _ => {}
    }

    b.push(",");
    b.newline();

    b.decrease_indent();
    b.indent();
    if use_self {
        b.push(&format!(
            "widgets::date_picker::date_picker(self.{}_open, self.{}_selection.clone())",
            sname, sname
        ));
        b.increase_indent();
        if props.date_picker_show_time {
            b.dot_method_no_args("show_time");
            b.dot_method("initial_time", &format!("self.{}_time", sname));
            b.newline();
            b.indent();
            b.push(&format!(
                ".on_change_with_time(Message::{}ChangedWithTime)",
                to_pascal_case(&name)
            ));
        } else {
            b.newline();
            b.indent();
            b.push(&format!(
                ".on_change(Message::{}Changed)",
                to_pascal_case(&name)
            ));
        }
        b.newline();
        b.indent();
        b.push(&format!(
            ".on_close(|| Message::{}Closed)",
            to_pascal_case(&name)
        ));
        b.decrease_indent();
    } else {
        b.push("widgets::date_picker::date_picker(false, widgets::date_picker::DateSelection::single())");
        b.increase_indent();
        if props.date_picker_show_time {
            b.dot_method_no_args("show_time");
            b.dot_method(
                "initial_time",
                "widgets::date_picker::TimeSelection::default()",
            );
            b.newline();
            b.indent();
            b.push(".on_change_with_time(|_, _| Message::Noop)");
        } else {
            b.newline();
            b.indent();
            b.push(".on_change(|_| Message::Noop)");
        }
        b.newline();
        b.indent();
        b.push(".on_close(|| Message::Noop)");
        b.decrease_indent();
    }
    b.newline();

    b.decrease_indent();
    b.indent();
    b.push("]");
}

fn generate_mousearea(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();

    b.indent();
    b.push("mouse_area(");
    b.newline();

    b.increase_indent();
    if use_self {
        if let Some(child) = widget.children.first() {
            generate_widget_code(
                b,
                child,
                names,
                use_self,
                custom_styles,
                type_system,
                view_refs,
            );
        } else {
            b.line("text(\"Mouse Area Content\")");
        }
    } else {
        b.indent();
        b.push("// child widgets");
        b.newline();
    }
    b.decrease_indent();

    b.indent();
    b.push(")");
    b.increase_indent();

    if props.mousearea_on_press {
        b.on_press(&name);
    }
    if props.mousearea_on_release {
        b.on_release(&name);
    }
    if props.mousearea_on_double_click {
        b.on_double_click(&name);
    }
    if props.mousearea_on_right_press {
        b.on_right_press(&name);
    }
    if props.mousearea_on_right_release {
        b.on_right_release(&name);
    }
    if props.mousearea_on_middle_press {
        b.on_middle_press(&name);
    }
    if props.mousearea_on_middle_release {
        b.on_middle_release(&name);
    }
    if props.mousearea_on_scroll {
        b.on_scroll(&name);
    }
    if props.mousearea_on_enter {
        b.on_enter(&name);
    }
    if props.mousearea_on_move {
        b.on_move(&name);
    }
    if props.mousearea_on_exit {
        b.on_exit(&name);
    }

    if let Some(interaction) = props.mousearea_interaction {
        b.on_mouse_interaction(&interaction);
    }

    b.decrease_indent();
}

fn generate_tooltip(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;

    b.indent();
    b.push("tooltip(");
    b.newline();
    b.increase_indent();

    if use_self {
        if let Some(host) = widget.children.get(0) {
            generate_widget_code(
                b,
                host,
                names,
                use_self,
                custom_styles,
                type_system,
                view_refs,
            );
        } else {
            b.indent();
            b.push("text(\"Hover me\")");
        }
        b.push(",");
        b.newline();

        if let Some(content) = widget.children.get(1) {
            generate_widget_code(
                b,
                content,
                names,
                use_self,
                custom_styles,
                type_system,
                view_refs,
            );
        } else {
            b.indent();
            b.push(&format!("text(\"{}\")", escape_string_literal(&props.tooltip_text)));
        }
    } else {
        b.indent();
        b.push("// host widget");
        b.push(",");
        b.newline();
        b.indent();
        b.push("// tooltip content");
    }
    b.push(",");
    b.newline();

    let pos = match props.tooltip_position {
        TooltipPosition::Top => "tooltip::Position::Top",
        TooltipPosition::Bottom => "tooltip::Position::Bottom",
        TooltipPosition::Left => "tooltip::Position::Left",
        TooltipPosition::Right => "tooltip::Position::Right",
        TooltipPosition::FollowCursor => "tooltip::Position::FollowCursor",
    };

    b.decrease_indent();
    b.indent();
    b.push(")");
    b.newline();
    b.increase_indent();
    b.indent();
    b.push(&format!(".position({pos})"));
    b.decrease_indent();
}

fn generate_grid(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;

    b.indent();
    b.push("grid(vec![");
    b.newline();
    b.increase_indent();

    if use_self {
        if widget.children.is_empty() {
            b.indent();
            b.push("text(\"Grid Cell\").boxed(),");
        } else {
            for (i, child) in widget.children.iter().enumerate() {
                generate_widget_code(
                    b,
                    child,
                    names,
                    use_self,
                    custom_styles,
                    type_system,
                    view_refs,
                );
                b.push(".boxed()");
                if i < widget.children.len() - 1 {
                    b.push(",");
                }
                b.newline();
            }
        }
    } else {
        b.indent();
        b.push("// child widgets");
    }
    b.newline();

    b.decrease_indent();
    b.indent();
    b.push("])");

    b.increase_indent();
    if props.grid_use_fluid {
        b.dot_method("fluid", &format!("{:.1}", props.grid_fluid_max_width));
    } else if props.grid_columns != 3 {
        b.dot_method("columns", &format!("{}", props.grid_columns));
    }
    if props.grid_spacing != 0.0 {
        b.add_spacing(props.grid_spacing);
    }
    if let Some(w) = props.grid_fixed_width {
        b.dot_method("width", &format!("{:.1}", w));
    }
    b.decrease_indent();
}

fn generate_themer(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;

    b.indent();
    b.push("themer(");
    match &props.themer_theme {
        Some(theme) => b.push(&format!("Some({})", super::app::theme_code(theme))),
        None => b.push("None::<Theme>"),
    }
    b.push(", ");
    b.newline();
    b.increase_indent();

    if use_self {
        if widget.children.is_empty() {
            b.indent();
            b.push("container(text(\"Themed content\"))");
        } else {
            for child in &widget.children {
                generate_widget_code(
                    b,
                    child,
                    names,
                    use_self,
                    custom_styles,
                    type_system,
                    view_refs,
                );
            }
        }
    } else {
        b.indent();
        b.push("// child widgets");
    }

    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
}

fn generate_pin(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    custom_styles: &CustomThemes,
    use_self: bool,
    type_system: &TypeSystem,
    view_refs: &[ViewRefInfo],
) {
    let props = &widget.properties;

    b.indent();
    b.push("pin(");
    b.newline();
    b.increase_indent();

    if use_self {
        if !widget.children.is_empty() {
            generate_widget_code(
                b,
                &widget.children[0],
                names,
                use_self,
                custom_styles,
                type_system,
                view_refs,
            );
        } else {
            b.indent();
            b.push("text(\"Pinned Content\")");
        }
    } else {
        b.indent();
        b.push("// child widget");
    }

    b.newline();
    b.decrease_indent();
    b.indent();
    b.push(")");
    b.increase_indent();

    if props.pin_point != Point::ORIGIN {
        if props.pin_point.x != 0.0 && props.pin_point.y != 0.0 {
            b.dot_method(
                "position",
                &format!(
                    "Point::new({:.1}, {:.1})",
                    props.pin_point.x, props.pin_point.y
                ),
            );
        } else if props.pin_point.x != 0.0 {
            b.dot_method("x", &format!("{:.1}", props.pin_point.x));
        } else {
            b.dot_method("y", &format!("{:.1}", props.pin_point.y));
        }
    }

    if !matches!(props.width, Length::Fill) {
        b.add_width(props.width);
    }

    if !matches!(props.height, Length::Fill) {
        b.add_height(props.height);
    }

    b.decrease_indent();
}

fn generate_markdown(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    use_self: bool,
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();

    let (items, link) = if use_self {
        (
            format!("&self.{}_items", to_snake_case(&name)),
            format!("Message::{}LinkClicked", to_pascal_case(&name)),
        )
    } else {
        ("&items".to_string(), "Message::LinkClicked".to_string())
    };

    let theme = b.theme_code.clone();
    b.indent();
    b.push(&format!(
        "markdown::view({items}, markdown::Settings::with_text_size({:.1}), {theme})",
        props.markdown_text_size,
    ));
    b.increase_indent();
    b.dot_method("map", &link);
    b.decrease_indent();
}

fn generate_table(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    use_self: bool,
    type_system: &TypeSystem,
) {
    let props = &widget.properties;
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();

    let struct_def = props
        .table_referenced_struct
        .and_then(|id| type_system.get_struct(id));

    b.indent();
    if let Some(sdef) = struct_def {
        // The size is that of the space it is in, which may be more than it
        // needs.
        b.push("container(");
        b.newline();
        b.increase_indent();
        b.indent();
        b.push("table(");
        b.newline();
        b.increase_indent();

        // Columns
        b.indent();
        b.push("vec![");
        b.newline();
        b.increase_indent();

        // Rows made just now go into the table; others stay where they are.
        let made = use_self && crate::logic::parts::makes_rows(widget);
        let by = if made { "" } else { "&" };
        for field in &sdef.fields {
            b.indent();
            let value = format!("row.{}", field.name);
            let cell_expr = match made {
                true => format!("text({})", field.field_type.text_expr(&value, type_system)),
                false => format!("text({})", field.field_type.shown_expr(&value, type_system)),
            };
            if props.table_bold_headers {
                b.push(&format!(
                    "table::column(text(\"{}\").font(Font {{ weight: font::Weight::Bold, ..Font::DEFAULT }}), |row: {by}{}| {}),",
                    field.name, sdef.name, cell_expr,
                ));
            } else {
                b.push(&format!(
                    "table::column(\"{}\", |row: {by}{}| {}),",
                    field.name, sdef.name, cell_expr,
                ));
            }
            b.newline();
        }
        b.decrease_indent();
        b.indent();
        b.push("],");
        b.newline();

        // Rows
        b.indent();
        if use_self {
            b.push(&format!("{by}{},", crate::logic::parts::rows(widget, &to_snake_case(&name))));
        } else {
            b.push("&rows,");
        }
        b.newline();

        b.decrease_indent();
        b.indent();
        b.push(")");

        b.increase_indent();
        if props.table_padding_x != 10.0 {
            b.dot_method("padding_x", &format!("{:.1}", props.table_padding_x));
        }
        if props.table_padding_y != 5.0 {
            b.dot_method("padding_y", &format!("{:.1}", props.table_padding_y));
        }
        if props.table_separator_x != 1.0 {
            b.dot_method("separator_x", &format!("{:.1}", props.table_separator_x));
        }
        if props.table_separator_y != 1.0 {
            b.dot_method("separator_y", &format!("{:.1}", props.table_separator_y));
        }
        if props.width != Length::Fit {
            b.add_width(props.width);
        }
        b.decrease_indent();
        b.newline();
        b.decrease_indent();
        b.indent();
        b.push(")");
        b.increase_indent();
        if props.width != Length::Fit {
            b.add_width(props.width);
        }
        if props.height != Length::Fit {
            b.add_height(props.height);
        }
        b.decrease_indent();
    } else {
        b.push("// table: no struct selected");
        b.newline();
        b.indent();
        b.push("text(\"Table: Select a struct type\")");
    }
}

/// The `advanced-table` data grid.
///
/// Every part of this widget that reports something back leaves the state with
/// the host: it renders the selection and the sort it is handed, and says what
/// each should become. So a table with selection or sorting turned on has
/// fields in the generated app (see `app.rs`) and messages that write them
/// (see `events.rs`), and this is where they are read back out.
fn generate_data_table(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    use_self: bool,
    type_system: &TypeSystem,
) {
    let props = &widget.properties;
    let look = b.looks.look(widget);
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let field = to_snake_case(&name);
    // A data table emits several messages, so they all keep their suffix --
    // `msg_variant` drops it for a named widget, which would collapse them
    // into one another.
    let variant = |suffix: &str| format!("{}{suffix}", to_pascal_case(&name));

    let struct_def = props
        .data_table_referenced_struct
        .and_then(|id| type_system.get_struct(id));

    let Some(struct_def) = struct_def else {
        b.indent();
        b.push("text(\"Data Table: select a struct type\")");
        return;
    };

    if props.data_table_columns.is_empty() {
        b.indent();
        b.push(&format!(
            "text(\"Data Table: {} has no fields\")",
            struct_def.name
        ));
        return;
    }

    // A reorderable table's columns move at runtime, so neither its header
    // nor its cell mapping can be a literal here — both go through the
    // generated methods that read the order the app is holding.
    let reorderable = use_self && props.data_table_reorderable;

    let rows = if use_self {
        format!("&{}", crate::logic::parts::rows(widget, &field))
    } else {
        "&rows".to_string()
    };

    // Rows that are made just now are gone before the table is drawn, so their
    // cells hold copies.
    let made = use_self && crate::logic::parts::makes_rows(widget);
    let columns = props.data_table_columns.len();
    if made {
        b.indent();
        b.push(&format!("{}.into_iter().fold(", crate::logic::parts::rows(widget, &field)));
        b.newline();
        b.increase_indent();
    }

    if reorderable && made {
        b.indent();
        b.push(&format!("advanced_table::data_table(self.{field}_header()),"));
        b.newline();
        b.indent();
        b.push(&format!(
            "|table, row| table.row((0..{columns}).map(|column| Self::{field}_cell(&row, self.{field}_column_order[column]))),"
        ));
        b.newline();
        b.decrease_indent();
        b.indent();
        b.push(")");
        b.increase_indent();
    } else if reorderable {
        b.indent();
        b.push(&format!("advanced_table::data_table(self.{field}_header())"));
        b.increase_indent();
        b.newline();
        b.indent();
        b.push(&format!(
            ".rows({rows}, |row, column| Self::{field}_cell(row, self.{field}_column_order[column]))"
        ));
    } else {
        b.indent();
        b.push("advanced_table::data_table(");
        b.newline();
        b.increase_indent();

        generate_data_table_header(b, props, look.text_size);

        b.decrease_indent();
        b.indent();
        b.push(if made { ")," } else { ")" });
        if !made {
            b.increase_indent();
        }

        // ── The body ───────────────────────────────────────────────────────
        // The view function is indexed by *leaf column*, which is the order
        // the columns are in here rather than the order the struct declares
        // its fields in.
        b.newline();
        b.indent();
        b.push(&match made {
            true => format!("|table, row: {}| table.row([", struct_def.name),
            false => format!(".rows({rows}, |row: &{}, column| match column {{", struct_def.name),
        });
        b.newline();
        b.increase_indent();

        let last = props.data_table_columns.len() - 1;

        for (index, column) in props.data_table_columns.iter().enumerate() {
            let cell =
                data_table_cell_expr(struct_def, &column.field, look.text_size, type_system, made);

            b.indent();
            // The last arm is the catch-all: `column` is a `usize`, so a
            // match on it needs one whatever the column count.
            if made {
                b.push(&format!("{cell},"));
            } else if index == last {
                b.push(&format!("_ => {cell},"));
            } else {
                b.push(&format!("{index} => {cell},"));
            }
            b.newline();
        }

        b.decrease_indent();
        b.indent();
        b.push(if made { "])," } else { "})" });
        if made {
            b.newline();
            b.decrease_indent();
            b.indent();
            b.push(")");
            b.increase_indent();
        }
    }

    // ── The scalars, each omitted when it matches the widget's own default ──
    if props.data_table_spacing != 0.0 {
        b.dot_method("spacing", &format!("{:.1}", props.data_table_spacing));
    }

    if look.padding != Padding::from([6.0, 10.0]) {
        b.dot_method("padding", &format_padding(&look.padding));
    }

    if props.data_table_overflow != DataTableOverflow::Scroll {
        b.dot_method("overflow", "advanced_table::Overflow::Shrink");
    }

    if props.data_table_measure_all {
        b.dot_method_no_args("measure_all");
    } else if props.data_table_measure_sample != 200.0 {
        b.dot_method(
            "measure_sample",
            &format!("{}", props.data_table_measure_sample.max(0.0) as usize),
        );
    }

    if props.data_table_min_row_height != 0.0 {
        b.dot_method(
            "min_row_height",
            &format!("{:.1}", props.data_table_min_row_height),
        );
    }

    if props.data_table_scrollbar_width != 10.0 {
        b.dot_method(
            "scrollbar_width",
            &format!("{:.1}", props.data_table_scrollbar_width),
        );
    }

    if props.data_table_vertical_scroll != DataTableScrollPolicy::Auto {
        b.dot_method("vertical_scroll", "advanced_table::Policy::Hidden");
    }

    if props.data_table_horizontal_scroll != DataTableScrollPolicy::Auto {
        b.dot_method("horizontal_scroll", "advanced_table::Policy::Hidden");
    }

    if props.data_table_gutter != 8.0 {
        b.dot_method("gutter", &format!("{:.1}", props.data_table_gutter));
    }

    if !props.data_table_resizable {
        b.dot_method("resizable", "false");
    }

    if props.data_table_min_column_width != 32.0 {
        b.dot_method(
            "min_column_width",
            &format!("{:.1}", props.data_table_min_column_width),
        );
    }

    // ── What it reports ────────────────────────────────────────────────────
    // Only with `use_self`: without somewhere to store what comes back, a
    // selection would render from nothing and a message would have no arm.
    if use_self {
        if props.data_table_row_selection.is_on() {
            let variant = variant("RowsSelected");

            b.dot_method(
                "selection",
                &format!(
                    "{}, &self.{field}_selected_rows, Message::{variant}",
                    props.data_table_row_selection.code()
                ),
            );
        }

        if props.data_table_column_selection.is_on() {
            let variant = variant("ColumnsSelected");

            b.dot_method(
                "column_selection",
                &format!(
                    "{}, &self.{field}_selected_columns, Message::{variant}",
                    props.data_table_column_selection.code()
                ),
            );
        }

        if props.data_table_cell_selection.is_on() {
            let variant = variant("CellsSelected");

            b.dot_method(
                "cell_selection",
                &format!(
                    "{}, &self.{field}_selected_cells, Message::{variant}",
                    props.data_table_cell_selection.code()
                ),
            );
        }

        if props.data_table_sorting {
            let variant = variant("Sorted");

            b.dot_method(
                "sorting",
                &format!("self.{field}_sort, Message::{variant}"),
            );
        }

        if props.data_table_on_copy {
            let variant = variant("Copied");

            b.dot_method("on_copy", &format!("|| Message::{variant}"));
        }

        if props.data_table_on_right_click {
            let variant = variant("RightClicked");

            b.dot_method("on_right_click", &format!("Message::{variant}"));
        }

        // The table does not reorder itself, for the same reason it does not
        // sort: the order belongs to the column definitions, and a widget
        // keeping its own permutation would disagree with them the moment a
        // column was added or removed.
        if reorderable {
            let variant = variant("Reordered");

            b.dot_method("on_reorder", &format!("Message::{variant}"));
        }
    }

    if !matches!(props.width, Length::Fill) {
        b.add_width(props.width);
    }

    if !matches!(props.height, Length::Fill) {
        b.add_height(props.height);
    }

    if let Some(ref id) = props.widget_id
        && !id.is_empty()
    {
        b.add_id(id);
    }

    b.decrease_indent();
}

/// The header tree: a leaf per column, wrapped in a group wherever a run of
/// columns names one.
///
/// Grouped columns are always adjacent — `Properties` keeps them that way when
/// a column joins or moves — so a run is a stretch of equal group indices.
fn generate_data_table_header(b: &mut CodeBuilder, props: &Properties, text_size: f32) {
    b.line("vec![");
    b.increase_indent();

    let mut index = 0;

    while index < props.data_table_columns.len() {
        let column = &props.data_table_columns[index];

        let Some(group) = column.group else {
            b.indent();
            b.push(&format!(
                "advanced_table::leaf({})",
                data_table_header_expr(props, &data_table_column_label(column), text_size)
            ));
            b.increase_indent();
            generate_data_table_leaf_calls(b, column);

            if column.sticky {
                b.dot_method_no_args("sticky");
            }

            b.push(",");
            b.decrease_indent();
            b.newline();

            index += 1;
            continue;
        };

        let end = props.data_table_columns[index..]
            .iter()
            .position(|candidate| candidate.group != Some(group))
            .map_or(props.data_table_columns.len(), |offset| index + offset);

        let definition = props.data_table_groups.get(group);

        let label = definition
            .map(|definition| definition.header.clone())
            .filter(|header| !header.trim().is_empty())
            .unwrap_or_else(|| format!("Group {}", group + 1));

        b.indent();
        b.push(&format!(
            "advanced_table::group({}, vec![",
            data_table_header_expr(props, &label, text_size)
        ));
        b.newline();
        b.increase_indent();

        for column in &props.data_table_columns[index..end] {
            b.indent();
            b.push(&format!(
                "advanced_table::leaf({})",
                data_table_header_expr(props, &data_table_column_label(column), text_size)
            ));
            b.increase_indent();
            generate_data_table_leaf_calls(b, column);
            b.push(",");
            b.decrease_indent();
            b.newline();
        }

        b.decrease_indent();
        b.indent();
        b.push("])");
        b.increase_indent();

        // A sticky group takes every column beneath it, which is what keeps
        // one from being split by the frozen boundary.
        if definition.is_some_and(|definition| definition.sticky) {
            b.dot_method_no_args("sticky");
        }

        b.push(",");
        b.decrease_indent();
        b.newline();

        index = end;
    }

    b.decrease_indent();
    b.line("]");
}

/// The calls that describe one leaf column: how wide, how aligned, and whether
/// it sorts.
fn generate_data_table_leaf_calls(b: &mut CodeBuilder, column: &DataTableColumn) {
    let sizing = match column.sizing {
        DataTableSizing::Fixed => {
            format!("advanced_table::Sizing::Fixed({:.1})", column.width)
        }
        DataTableSizing::Fit => format!(
            "advanced_table::Sizing::Fit {{ min: {:.1}, max: {} }}",
            column.min_width,
            // No cap entered means no cap, not a zero-width column.
            if column.max_width > 0.0 {
                format!("{:.1}", column.max_width)
            } else {
                "f32::INFINITY".to_string()
            }
        ),
        DataTableSizing::Fill => format!(
            "advanced_table::Sizing::Fill {{ weight: {}, min: {:.1} }}",
            column.weight.max(1),
            column.min_width
        ),
    };

    b.dot_method("sizing", &sizing);

    if column.align != ContainerAlignX::Left {
        b.dot_method(
            "align",
            match column.align {
                ContainerAlignX::Center => "iced::alignment::Horizontal::Center",
                ContainerAlignX::Right => "iced::alignment::Horizontal::Right",
                ContainerAlignX::Left => "iced::alignment::Horizontal::Left",
            },
        );
    }

    if column.sortable {
        b.dot_method_no_args("sortable");
    }
}

/// A header cell's content expression.
fn data_table_header_expr(props: &Properties, label: &str, text_size: f32) -> String {
    format!(
        "text(\"{}\"){}",
        escape_string_literal(label),
        data_table_header_calls(props, text_size)
    )
}

/// What every header's text has set on it.
fn data_table_header_calls(props: &Properties, text_size: f32) -> String {
    let mut calls = text_size_call(text_size);

    if props.data_table_bold_headers {
        calls.push_str(".font(Font { weight: font::Weight::Bold, ..Font::DEFAULT })");
    }

    calls
}

/// Nothing for the size a text already is.
fn text_size_call(text_size: f32) -> String {
    match text_size {
        16.0 => String::new(),
        _ => format!(".size({text_size})"),
    }
}

/// What a column's header reads: its own text, or the field name it shows.
fn data_table_column_label(column: &DataTableColumn) -> String {
    if column.header.trim().is_empty() {
        column.field.clone()
    } else {
        column.header.trim().to_string()
    }
}

/// One cell: the field, rendered.
///
/// `text` borrows from few types, so every one goes through a `String` — the
/// same rule `generate_table` follows.
fn data_table_cell_expr(
    struct_def: &crate::enum_builder::StructDef,
    field_name: &str,
    text_size: f32,
    type_system: &TypeSystem,
    owned: bool,
) -> String {
    let shown = |field: &crate::enum_builder::FieldDef| {
        let value = format!("row.{field_name}");
        match owned {
            true => field.field_type.text_expr(&value, type_system),
            false => field.field_type.shown_expr(&value, type_system),
        }
    };
    match struct_def.fields.iter().find(|field| field.name == field_name) {
        Some(field) => format!(
            "text({}){}.boxed()",
            shown(field),
            text_size_call(text_size)
        ),
        // The struct lost the field. Better an empty cell than a reference to
        // something that is not there.
        None => "text(\"\").boxed()".to_string(),
    }
}

fn generate_view_reference(b: &mut CodeBuilder, widget: &Widget, view_refs: &[ViewRefInfo]) {
    if let Some(vr) = view_refs.iter().find(|vr| vr.widget_id == widget.id) {
        let sel_variant = vr.primary_variant(); // for Selection enum match arm
        let msg_variant = vr.msg_variant(); // for ViewMessages routing
        if vr.is_multi() {
            // Emit a match on the selection enum
            let sel_type = vr.selection_type();
            b.indent();
            b.push(&format!("match self.{}_selection {{", vr.field_name));
            b.newline();
            b.increase_indent();
            b.indent();
            b.push(&format!(
                "{}::{} => self.{}.view().map(|msg| Message::ViewMessages(ViewMessages::{}(msg))).boxed(),",
                sel_type, sel_variant, vr.field_name, msg_variant
            ));
            b.newline();
            for (ef, _, _) in &vr.extra_views {
                let ep = to_pascal_case(ef);
                b.indent();
                b.push(&format!(
                    "{}::{} => self.{}.view().map(|msg| Message::ViewMessages(ViewMessages::{}(msg))).boxed(),",
                    sel_type, ep, ef, ep
                ));
                b.newline();
            }
            b.decrease_indent();
            b.indent();
            b.push("}");
        } else {
            b.indent();
            b.push(&format!(
                "self.{}.view().map(|msg| Message::ViewMessages(ViewMessages::{}(msg))).boxed()",
                vr.field_name, msg_variant
            ));
        }
    } else {
        b.indent();
        b.push("text(\"ViewReference: not resolved\")");
    }
}

/// A `Padding` literal for generated code.
///
/// The menu takes padding for its rows and its trigger separately from the
/// panel's own, and neither goes through `CodeBuilder::add_padding`, which
/// emits a `.padding(..)` call rather than a bare value.
fn format_padding(padding: &Padding) -> String {
    if padding.top == padding.bottom && padding.left == padding.right {
        // No `.into()`: both call sites take `impl Into<Padding>`, and calling
        // `into()` on something that is already the argument leaves the target
        // type unfixed — `[f32; 2]` converts into more than one thing.
        format!("[{:.1}, {:.1}]", padding.top, padding.left)
    } else {
        format!(
            "iced::Padding {{ top: {:.1}, right: {:.1}, bottom: {:.1}, left: {:.1} }}",
            padding.top, padding.right, padding.bottom, padding.left
        )
    }
}

/// Every reorderable data table in this view, in tree order.
///
/// A reorderable table's header cannot be a literal: the columns move at
/// runtime, so the tree has to be built from the order the app is holding.
/// That means generated methods rather than an expression inline in `view`.
pub fn reorderable_data_tables<'a>(root: &'a Widget) -> Vec<&'a Widget> {
    let mut found = Vec::new();
    collect_reorderable_data_tables(root, &mut found);
    found
}

fn collect_reorderable_data_tables<'a>(widget: &'a Widget, found: &mut Vec<&'a Widget>) {
    if widget.widget_type == WidgetType::DataTable
        && widget.properties.data_table_reorderable
        && !widget.properties.data_table_columns.is_empty()
    {
        found.push(widget);
    }

    for child in &widget.children {
        collect_reorderable_data_tables(child, found);
    }
}

/// The three methods a reorderable data table needs: its header tree, one
/// column's header, and one cell.
///
/// All three are keyed by a column's *original* index — the position it has in
/// the builder — because that is what the `match` arms can be written against.
/// The live order is a permutation of those indices, held by the app.
pub fn generate_data_table_order_methods(
    b: &mut CodeBuilder,
    widget: &Widget,
    names: &HashMap<WidgetId, String>,
    type_system: &TypeSystem,
) {
    let props = &widget.properties;
    let look = b.looks.look(widget);
    let name = names
        .get(&widget.id)
        .unwrap_or(&"widget".to_string())
        .clone();
    let field = to_snake_case(&name);

    let Some(struct_def) = props
        .data_table_referenced_struct
        .and_then(|id| type_system.get_struct(id))
    else {
        return;
    };

    let columns = &props.data_table_columns;

    // Which group each column belongs to, in the original order. The live
    // order indexes into this, so a run of equal entries is a group's span
    // wherever those columns have been moved to.
    let groups = columns
        .iter()
        .map(|column| match column.group {
            Some(group) => format!("Some({group})"),
            None => "None".to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ");

    b.line("/// The header tree, in the order the columns are currently in.");
    b.line(&format!(
        "fn {field}_header(&self) -> Vec<advanced_table::HeaderNode<'_, Message, Theme, iced::Renderer>> {{"
    ));
    b.increase_indent();
    b.line(&format!(
        "const GROUPS: [Option<usize>; {}] = [{groups}];",
        columns.len()
    ));

    if !props.data_table_groups.is_empty() {
        let headers = props
            .data_table_groups
            .iter()
            .enumerate()
            .map(|(index, group)| {
                let header = if group.header.trim().is_empty() {
                    format!("Group {}", index + 1)
                } else {
                    group.header.trim().to_string()
                };

                format!("\"{header}\"")
            })
            .collect::<Vec<_>>()
            .join(", ");

        let sticky = props
            .data_table_groups
            .iter()
            .map(|group| group.sticky.to_string())
            .collect::<Vec<_>>()
            .join(", ");

        b.line(&format!(
            "const HEADERS: [&str; {}] = [{headers}];",
            props.data_table_groups.len()
        ));
        b.line(&format!(
            "const STICKY: [bool; {}] = [{sticky}];",
            props.data_table_groups.len()
        ));
    }

    b.newline();
    b.line(&format!("let order = &self.{field}_column_order;"));
    b.line("let mut nodes = Vec::new();");
    b.line("let mut index = 0;");
    b.newline();
    b.line("while index < order.len() {");
    b.increase_indent();
    b.line("let column = order[index];");
    b.newline();
    b.line("match GROUPS[column] {");
    b.increase_indent();
    b.line("None => {");
    b.increase_indent();
    b.line(&format!("nodes.push(Self::{field}_leaf(column));"));
    b.line("index += 1;");
    b.decrease_indent();
    b.line("}");

    if props.data_table_groups.is_empty() {
        // No groups to span, so nothing can reach the other arm.
        b.line("Some(_) => index += 1,");
    } else {
        b.line("Some(group) => {");
        b.increase_indent();
        b.line("// The run of columns under this group, wherever they have");
        b.line("// been moved to — a group's columns stay adjacent, which is");
        b.line("// what keeps it a rectangle.");
        b.line("let end = order[index..]");
        b.increase_indent();
        b.line(".iter()");
        b.line(".position(|candidate| GROUPS[*candidate] != Some(group))");
        b.line(".map_or(order.len(), |offset| index + offset);");
        b.decrease_indent();
        b.newline();
        b.line("let children: Vec<_> = order[index..end]");
        b.increase_indent();
        b.line(".iter()");
        b.line(&format!(".map(|column| Self::{field}_leaf(*column))"));
        b.line(".collect();");
        b.decrease_indent();
        b.newline();
        b.line(&format!(
            "let node = advanced_table::group(text(HEADERS[group]){}, children);",
            data_table_header_calls(props, look.text_size)
        ));
        b.line("nodes.push(if STICKY[group] { node.sticky() } else { node });");
        b.line("index = end;");
        b.decrease_indent();
        b.line("}");
    }

    b.decrease_indent();
    b.line("}");
    b.decrease_indent();
    b.line("}");
    b.newline();
    b.line("nodes");
    b.decrease_indent();
    b.line("}");
    b.newline();

    // ── One column's header ────────────────────────────────────────────────
    b.line("/// One column's header, by the index it was authored at.");
    b.line(&format!(
        "fn {field}_leaf(column: usize) -> advanced_table::HeaderNode<'static, Message, Theme, iced::Renderer> {{"
    ));
    b.increase_indent();
    b.line("match column {");
    b.increase_indent();

    let last = columns.len() - 1;

    for (index, column) in columns.iter().enumerate() {
        let pattern = if index == last {
            "_".to_string()
        } else {
            index.to_string()
        };

        b.line(&format!("{pattern} => {{"));
        b.increase_indent();
        b.indent();
        b.push(&format!(
            "advanced_table::leaf({})",
            data_table_header_expr(props, &data_table_column_label(column), look.text_size)
        ));
        b.increase_indent();
        generate_data_table_leaf_calls(b, column);

        // Freezing is positional: a column dragged away from the leading edge
        // stops being frozen, which the widget handles by ignoring the flag.
        if column.sticky && column.group.is_none() {
            b.dot_method_no_args("sticky");
        }

        b.decrease_indent();
        b.newline();
        b.decrease_indent();
        b.line("}");
    }

    b.decrease_indent();
    b.line("}");
    b.decrease_indent();
    b.line("}");
    b.newline();

    // ── One cell ───────────────────────────────────────────────────────────
    let made = crate::logic::parts::makes_rows(widget);
    b.line("/// One cell, by the index its column was authored at.");
    b.line(&format!(
        "fn {field}_cell(row: &{}, column: usize) -> Element<'{}, Message> {{",
        struct_def.name,
        if made { "static" } else { "_" }
    ));
    b.increase_indent();
    b.line("match column {");
    b.increase_indent();

    for (index, column) in columns.iter().enumerate() {
        let pattern = if index == last {
            "_".to_string()
        } else {
            index.to_string()
        };

        b.line(&format!(
            "{pattern} => {},",
            data_table_cell_expr(struct_def, &column.field, look.text_size, type_system, made)
        ));
    }

    b.decrease_indent();
    b.line("}");
    b.decrease_indent();
    b.line("}");
}
