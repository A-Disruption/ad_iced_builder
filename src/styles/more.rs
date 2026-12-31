//! Styles of the widgets that are not iced's own, and of its pane grid.
//!
//! They are made from the same settings as every other saved style. What each
//! setting means here is said once in [`Page`], next to the two things that
//! have to agree: the style as it is drawn, and as it is written into code.

use crate::code_gen_version_two::helpers::{
    format_color_with_source, format_radius, format_shadow, style_fn_name,
};
use crate::styles::style_enum::{SavedStyleDefinition, evaluate_theme_expression};
use crate::views::theme_and_stylefn_builder::ThemePaneEnum;
use iced::widget::{container, pane_grid};
use iced::{Background, Border, Color, Shadow, Theme};
use widgets::{collapsible, layer, menu, popover, toast};

/// One of the colors every saved style has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Text,
    Background,
    Icon,
    Selection,
    PickedText,
    PickedBackground,
}

/// What the page of a widget offers.
pub struct Page {
    /// The module of the widget, and of its styles in the generated code.
    pub module: &'static str,
    /// The feature of the widgets crate it is behind. The pane grid is iced's.
    pub feature: Option<&'static str>,
    pub colors: &'static [(Slot, &'static str)],
    /// Whether the style decides the corners. Elsewhere the widget does.
    pub corners: bool,
    pub shadow: bool,
}

pub const PANES: [ThemePaneEnum; 6] = [
    ThemePaneEnum::Panegrid,
    ThemePaneEnum::Collapsible,
    ThemePaneEnum::Popover,
    ThemePaneEnum::MenuWidget,
    ThemePaneEnum::Layer,
    ThemePaneEnum::Toast,
];

pub fn page(pane: ThemePaneEnum) -> Option<Page> {
    use Slot::*;

    Some(match pane {
        ThemePaneEnum::Panegrid => Page {
            module: "pane_grid",
            feature: None,
            colors: &[
                (PickedText, "Title"),
                (PickedBackground, "Title bar"),
                (Text, "Text"),
                (Background, "Background"),
                (Icon, "Drop area"),
                (Selection, "Divider in use"),
            ],
            corners: true,
            shadow: false,
        },
        ThemePaneEnum::Collapsible => Page {
            module: "collapsible",
            feature: Some("collapsible"),
            colors: &[
                (PickedText, "Title"),
                (PickedBackground, "Header"),
                (Text, "Text"),
                (Background, "Background"),
            ],
            corners: true,
            shadow: true,
        },
        ThemePaneEnum::Popover => Page {
            module: "popover",
            feature: Some("popover"),
            colors: &[(Text, "Text"), (Background, "Background")],
            corners: false,
            shadow: true,
        },
        ThemePaneEnum::MenuWidget => Page {
            module: "menu",
            feature: Some("menu"),
            colors: &[
                (Text, "Text"),
                (Background, "Background"),
                (PickedText, "Hovered text"),
                (PickedBackground, "Hovered background"),
            ],
            corners: false,
            shadow: true,
        },
        ThemePaneEnum::Layer => Page {
            module: "layer",
            feature: Some("layer"),
            colors: &[
                (Text, "Text"),
                (Background, "Background"),
                (PickedText, "Title"),
                (PickedBackground, "Header"),
                (Icon, "Close, hovered"),
                (Selection, "Behind it"),
            ],
            corners: false,
            shadow: true,
        },
        ThemePaneEnum::Toast => Page {
            module: "toast",
            feature: Some("toast"),
            colors: &[(Text, "Text"), (Background, "Background")],
            corners: false,
            shadow: true,
        },
        _ => return None,
    })
}

/// The colors a page starts with, as paths into the palette: the widget's own.
pub fn starts_with(pane: ThemePaneEnum) -> &'static [(Slot, &'static str)] {
    use Slot::*;

    match pane {
        ThemePaneEnum::Panegrid => &[
            (PickedText, "palette.background.weak.text"),
            (PickedBackground, "palette.background.weak.color"),
            (Text, "palette.background.base.text"),
            (Background, "palette.background.base.color"),
            (Icon, "palette.primary.base.color"),
            (Selection, "palette.primary.base.color"),
        ],
        ThemePaneEnum::Collapsible => &[
            (PickedText, "palette.background.strong.text"),
            (PickedBackground, "palette.background.strong.color"),
            (Text, "palette.background.weakest.text"),
            (Background, "palette.background.weakest.color"),
        ],
        ThemePaneEnum::MenuWidget => &[
            (Text, "palette.background.base.text"),
            (Background, "palette.background.weak.color"),
            (PickedText, "palette.primary.base.text"),
            (PickedBackground, "palette.primary.base.color"),
        ],
        ThemePaneEnum::Layer => &[
            (Text, "palette.background.base.text"),
            (Background, "palette.background.weak.color"),
            (PickedText, "palette.background.base.text"),
            (PickedBackground, "palette.background.strong.color"),
            (Icon, "palette.background.stronger.color"),
            (Selection, "palette.background.base.color"),
        ],
        _ => &[
            (Text, "palette.background.base.text"),
            (Background, "palette.background.weak.color"),
        ],
    }
}

/// How strongly the drop area covers what is under it.
const COVERS: f32 = 0.5;

impl SavedStyleDefinition {
    fn slot(&self, slot: Slot) -> (Color, &Option<String>) {
        match slot {
            Slot::Text => (self.text_color, &self.text_color_source),
            Slot::Background => (self.background_color, &self.background_color_source),
            Slot::Icon => (self.icon_color, &self.icon_color_source),
            Slot::Selection => (self.selection_color, &self.selection_color_source),
            Slot::PickedText => (self.selected_text_color, &self.selected_text_color_source),
            Slot::PickedBackground => {
                (self.selected_background_color, &self.selected_background_color_source)
            }
        }
    }

    fn is(&self, theme: &Theme, slot: Slot) -> Color {
        let (color, source) = self.slot(slot);
        source.as_ref().and_then(|source| evaluate_theme_expression(theme, source)).unwrap_or(color)
    }

    pub fn to_pane_grid_style(&self, theme: &Theme) -> pane_grid::Style {
        let line = pane_grid::Line { color: self.is(theme, Slot::Selection), width: 2.0 };
        pane_grid::Style {
            hovered_region: pane_grid::Highlight {
                background: Background::Color(Color {
                    a: COVERS,
                    ..self.is(theme, Slot::Icon)
                }),
                border: self.resolved_border(theme),
            },
            hovered_split: line,
            picked_split: line,
        }
    }

    /// One pane of a pane grid.
    pub fn to_pane_style(&self, theme: &Theme) -> container::Style {
        container::Style {
            text_color: Some(self.is(theme, Slot::Text)),
            background: Some(self.is(theme, Slot::Background).into()),
            border: self.resolved_border(theme),
            ..Default::default()
        }
    }

    pub fn to_pane_title_style(&self, theme: &Theme) -> container::Style {
        let border = Border {
            radius: iced::border::Radius {
                top_left: self.border_radius_top_left,
                top_right: self.border_radius_top_right,
                ..Default::default()
            },
            ..Default::default()
        };
        container::Style {
            text_color: Some(self.is(theme, Slot::PickedText)),
            background: Some(self.is(theme, Slot::PickedBackground).into()),
            border,
            ..Default::default()
        }
    }

    pub fn to_collapsible_style(&self, theme: &Theme) -> collapsible::Style {
        collapsible::Style {
            title_text_color: Some(self.is(theme, Slot::PickedText)),
            header_background: Some(self.is(theme, Slot::PickedBackground).into()),
            content_text_color: Some(self.is(theme, Slot::Text)),
            content_background: Some(self.is(theme, Slot::Background).into()),
            border: self.resolved_border(theme),
            shadow: self.resolved_shadow(theme),
            header_shadow: Shadow::default(),
        }
    }

    pub fn to_popover_style(&self, theme: &Theme) -> popover::Style {
        popover::Style {
            background: self.is(theme, Slot::Background).into(),
            border: self.resolved_border(theme),
            shadow: self.resolved_shadow(theme),
            text_color: self.is(theme, Slot::Text),
        }
    }

    pub fn to_menu_widget_style(&self, theme: &Theme) -> menu::Style {
        let border = self.resolved_border(theme);
        menu::Style {
            background: self.is(theme, Slot::Background).into(),
            border,
            shadow: self.resolved_shadow(theme),
            text_color: self.is(theme, Slot::Text),
            hovered_text_color: self.is(theme, Slot::PickedText),
            hovered_item_background: self.is(theme, Slot::PickedBackground).into(),
            separator_color: border.color,
            ..menu::default(theme)
        }
    }

    pub fn to_layer_style(&self, theme: &Theme) -> layer::Style {
        layer::Style {
            background: self.is(theme, Slot::Background).into(),
            border: self.resolved_border(theme),
            shadow: self.resolved_shadow(theme),
            text_color: self.is(theme, Slot::Text),
            backdrop_color: self.is(theme, Slot::Selection),
            header_background: self.is(theme, Slot::PickedBackground).into(),
            title_color: self.is(theme, Slot::PickedText),
            close_background: self.is(theme, Slot::Icon),
        }
    }

    /// The bar that counts down keeps the color of the kind of toast.
    pub fn to_toast_style(&self, theme: &Theme, variant: toast::Variant) -> toast::Style {
        toast::Style {
            background: self.is(theme, Slot::Background).into(),
            border: self.resolved_border(theme),
            shadow: self.resolved_shadow(theme),
            text_color: self.is(theme, Slot::Text),
            ..toast::default(theme, variant)
        }
    }
}

/// The style as a function, or nothing where another file writes it.
pub fn code(pane: ThemePaneEnum, style: &SavedStyleDefinition) -> Option<String> {
    let name = style_fn_name(&style.name);
    let color = |slot| {
        let (color, source) = style.slot(slot);
        format_color_with_source(color, source)
    };
    let fill = |slot| format!("Background::Color({})", color(slot));
    let radius = format_radius(
        style.border_radius_top_left,
        style.border_radius_top_right,
        style.border_radius_bottom_right,
        style.border_radius_bottom_left,
        "            ",
    );
    let border_color = format_color_with_source(style.border_color, &style.border_color_source);
    let mut parts = String::new();
    let border = format!(
        "Border {{\n            color: {border_color},\n            width: {:.1},\n            radius: {radius},\n        }}",
        style.border_width,
    );
    let shadow = format_shadow(
        style.shadow_enabled,
        style.shadow_color,
        &style.shadow_color_source,
        style.shadow_offset_x,
        style.shadow_offset_y,
        style.shadow_blur_radius,
        "        ",
    );
    use Slot::*;

    let (more, fields, rest) = match pane {
        ThemePaneEnum::Panegrid => {
            let corners = format_radius(
                style.border_radius_top_left,
                style.border_radius_top_right,
                0.0,
                0.0,
                "            ",
            );
            for (part, text, back, border) in [
                ("pane", Text, Background, border.clone()),
                (
                    "title",
                    PickedText,
                    PickedBackground,
                    format!("Border {{\n            radius: {corners},\n            ..Default::default()\n        }}"),
                ),
            ] {
                parts += &format!(
                    "\n\npub fn {name}_{part}(theme: &Theme) -> container::Style {{\n    let palette = theme.palette();\n\n    \
                     container::Style {{\n        text_color: Some({}),\n        background: Some({}),\n        border: {border},\n        \
                     ..Default::default()\n    }}\n}}",
                    color(text),
                    fill(back),
                );
            }
            let line = format!("pane_grid::Line {{ color: {}, width: 2.0 }}", color(Selection));
            let area = format!("Color {{ a: {COVERS:.1}, ..{} }}", color(Icon));
            let region = format!(
                "pane_grid::Highlight {{ background: Background::Color({area}), border: {border} }}"
            );
            let fields = vec![
                ("hovered_region", region),
                ("hovered_split", line.clone()),
                ("picked_split", line),
            ];
            ("", fields, None)
        }
        ThemePaneEnum::Collapsible => (
            ", _status: collapsible::Status",
            vec![
                ("title_text_color", format!("Some({})", color(PickedText))),
                ("header_background", format!("Some({})", fill(PickedBackground))),
                ("content_text_color", format!("Some({})", color(Text))),
                ("content_background", format!("Some({})", fill(Background))),
                ("border", border),
                ("shadow", shadow),
                ("header_shadow", "Shadow::default()".to_string()),
            ],
            None,
        ),
        ThemePaneEnum::Popover => (
            "",
            vec![
                ("background", fill(Background)),
                ("border", border),
                ("shadow", shadow),
                ("text_color", color(Text)),
            ],
            None,
        ),
        ThemePaneEnum::MenuWidget => (
            "",
            vec![
                ("background", fill(Background)),
                ("border", border),
                ("shadow", shadow),
                ("text_color", color(Text)),
                ("hovered_text_color", color(PickedText)),
                ("hovered_item_background", fill(PickedBackground)),
                ("separator_color", border_color),
            ],
            Some("menu::default(theme)"),
        ),
        ThemePaneEnum::Layer => (
            "",
            vec![
                ("background", fill(Background)),
                ("border", border),
                ("shadow", shadow),
                ("text_color", color(Text)),
                ("backdrop_color", color(Selection)),
                ("header_background", fill(PickedBackground)),
                ("title_color", color(PickedText)),
                ("close_background", color(Icon)),
            ],
            None,
        ),
        ThemePaneEnum::Toast => (
            ", variant: toast::Variant",
            vec![
                ("background", fill(Background)),
                ("border", border),
                ("shadow", shadow),
                ("text_color", color(Text)),
            ],
            Some("toast::default(theme, variant)"),
        ),
        _ => return None,
    };
    let module = page(pane)?.module;
    let fields: String =
        fields.into_iter().map(|(field, value)| format!("        {field}: {value},\n")).collect();
    let rest = rest.map(|rest| format!("        ..{rest}\n")).unwrap_or_default();
    Some(format!(
        "pub fn {name}(theme: &Theme{more}) -> {module}::Style {{\n    let palette = theme.palette();\n\n    \
         {module}::Style {{\n{fields}{rest}    }}\n}}{parts}"
    ))
}

/// Where the generated code finds these styles. A pick list's menu has the
/// module `menu` already.
pub fn styles_module(pane: ThemePaneEnum) -> Option<String> {
    let module = page(pane)?.module;
    Some(match pane {
        ThemePaneEnum::MenuWidget => "menu_widget".to_string(),
        _ => module.to_string(),
    })
}

/// The styles of one kind as a module, or nothing if there are none.
pub fn module<'a>(
    pane: ThemePaneEnum,
    styles: impl Iterator<Item = &'a SavedStyleDefinition>,
) -> Option<String> {
    let Page { module, feature, .. } = page(pane)?;
    let from = if feature.is_some() { "widgets" } else { "iced::widget" };
    let names = if pane == ThemePaneEnum::Panegrid { "{container, pane_grid}" } else { module };
    let functions: Vec<_> = styles.filter_map(|style| code(pane, style)).collect();
    if functions.is_empty() {
        return None;
    }
    let mut out =
        format!("pub mod {} {{\n    use super::*;\n    use {from}::{names};\n", styles_module(pane)?);
    for line in functions.iter().flat_map(|function| std::iter::once("").chain(function.lines())) {
        out += &if line.is_empty() { "\n".to_string() } else { format!("    {line}\n") };
    }
    Some(out + "}\n\n")
}
