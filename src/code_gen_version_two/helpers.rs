use iced::Color;
use widgets::anchor::{Align, Side};
use widgets::popover::{Popover, hover_popover};

/// A style's name as the function `styles.rs` generates for it.
///
/// Every reference to a style has to spell the name the same way the
/// definition does, and a style called "Search Field" would otherwise be
/// referred to as `search field` — not an identifier, so the generated
/// project would not compile.
pub fn style_fn_name(style_name: &str) -> String {
    style_name.to_lowercase().replace(' ', "_")
}

/// Format a color value as code, using theme source if available, otherwise RGBA.
pub fn format_color_with_source(color: Color, source: &Option<String>) -> String {
    if let Some(src) = source {
        // A source is written `theme.palette().x` or `palette.x`, depending on
        // where it was picked; the generated function binds `palette`.
        let path = src.strip_prefix("theme.").unwrap_or(src);
        let path = path
            .strip_prefix("palette().")
            .or_else(|| path.strip_prefix("palette."))
            .unwrap_or(path);
        format!("palette.{}", path)
    } else {
        format!(
            "Color {{ r: {:.3}, g: {:.3}, b: {:.3}, a: {:.3} }}",
            color.r, color.g, color.b, color.a
        )
    }
}

pub fn format_radius(
    top_left: f32,
    top_right: f32,
    bottom_right: f32,
    bottom_left: f32,
    indent: &str,
) -> String {
    if top_left == top_right && top_right == bottom_right && bottom_right == bottom_left {
        format!("{:.1}.into()", top_left)
    } else {
        let inner = format!("{}    ", indent);
        format!(
            "iced::border::Radius {{\n\
             {inner}top_left: {:.1},\n\
             {inner}top_right: {:.1},\n\
             {inner}bottom_right: {:.1},\n\
             {inner}bottom_left: {:.1},\n\
             {indent}}}",
            top_left, top_right, bottom_right, bottom_left,
        )
    }
}

pub fn format_shadow(
    enabled: bool,
    color: Color,
    color_source: &Option<String>,
    offset_x: f32,
    offset_y: f32,
    blur_radius: f32,
    indent: &str,
) -> String {
    if enabled {
        let inner = format!("{}    ", indent);
        format!(
            "Shadow {{\n\
             {inner}color: {},\n\
             {inner}offset: Vector {{ x: {:.1}, y: {:.1} }},\n\
             {inner}blur_radius: {:.1},\n\
             {indent}}}",
            format_color_with_source(color, color_source),
            offset_x,
            offset_y,
            blur_radius,
        )
    } else {
        "Shadow::default()".to_string()
    }
}

/// Reveals `corner` over the top-right of `content` on hover.
///
/// Replaces the `generic_overlay` hover button the widgets crate dropped when
/// it moved to iced master. `hover_popover` is the same interaction — the
/// cursor can travel into the surface and press what is inside it — and the
/// negative gap reproduces the old `PositionMode::Inside`, pulling the corner
/// element back over the trailing edge of the content instead of sitting
/// outside it.
pub fn internal_overlay<'a, Message, Theme, Renderer>(
    content: impl iced::advanced::Widget<Message, Theme, Renderer> + 'a,
    corner: impl iced::advanced::Widget<Message, Theme, Renderer> + 'a,
) -> Popover<'a, Message, Theme, Renderer>
where
    Theme: widgets::popover::Catalog,
    Renderer: iced::advanced::Renderer,
{
    hover_popover(content, corner)
        .side(Side::Right)
        .align(Align::Start)
        .gap(-COPY_BUTTON_INSET)
        .flip(false)
        .padding(0.0)
}

/// How far back over the content edge `internal_overlay` pulls its corner
/// element: the width of an icon button plus the old overlay's 11px gap.
const COPY_BUTTON_INSET: f32 = 41.0;
