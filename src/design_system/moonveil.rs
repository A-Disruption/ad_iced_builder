//! Moonveil: its styles by name, and the theme a project draws them in.
//!
//! Each style is one line of a table: what the inspector calls it, how the
//! preview draws it, and what a generated project writes. The preview runs on
//! iced's theme, so it asks Moonveil for the finished appearance; a generated
//! project runs on Moonveil's own theme and only names the variant.

use iced::widget::{button, checkbox, container, pick_list, rule, scrollable, text, text_input};
use moonveil::token::Intent;
use moonveil::widget::accordion::Variant as AccordionVariant;
use moonveil::widget::badge::{SemanticStyle, Variant as BadgeVariant};
use moonveil::widget::drawer::Variant as DrawerVariant;
use moonveil::widget::progress::Variant as SpinnerVariant;
use moonveil::widget::snackbar::Variant as SnackbarVariant;
use moonveil::widget::tab_bar::Variant as TabBarVariant;
use moonveil::widget::button::Variant as ButtonVariant;
use moonveil::widget::checkbox::Variant as CheckboxVariant;
use moonveil::widget::container::Variant as ContainerVariant;
use moonveil::widget::pick_list::Variant as PickListVariant;
use moonveil::widget::popover::Variant as PopoverVariant;
use moonveil::widget::rule::Variant as RuleVariant;
use moonveil::widget::slider::Variant as SliderVariant;
use moonveil::widget::split::Variant as SplitVariant;
use moonveil::widget::text::Variant as TextVariant;
use moonveil::widget::text_input::Variant as InputVariant;
use moonveil::widget::toggle::Variant as ToggleVariant;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use crate::data_structures::types::types::WidgetType;

#[path = "moonveil_host.rs"]
mod host;
pub use host::host_theme;

macro_rules! table {
    ($table:ident: $kind:ty { $($name:literal => $variant:expr),+ $(,)? }) => {
        /// Name, variant, and the variant as code.
        const $table: &[(&str, $kind, &str)] = &[$(($name, $variant, stringify!($variant))),+];
    };
}

table!(CONTAINERS: ContainerVariant {
    "Transparent" => ContainerVariant::Transparent,
    "Canvas" => ContainerVariant::Canvas,
    "Surface" => ContainerVariant::Surface,
    "Sunken" => ContainerVariant::Sunken,
    "Inset" => ContainerVariant::Inset,
    "Raised" => ContainerVariant::Raised,
    "Raised, floating" => ContainerVariant::Raised,
    "Overlay" => ContainerVariant::Overlay,
    "Popover" => ContainerVariant::Popover,
    "Modal" => ContainerVariant::Modal,
});

table!(TEXTS: TextVariant {
    "Default" => TextVariant::Inherited,
    "Primary" => TextVariant::Primary,
    "Secondary" => TextVariant::Secondary,
    "Muted" => TextVariant::Muted,
    "Accent" => TextVariant::Semantic(Intent::Accent),
    "Success" => TextVariant::Semantic(Intent::Success),
    "Warning" => TextVariant::Semantic(Intent::Warning),
    "Danger" => TextVariant::Semantic(Intent::Danger),
});

table!(BUTTONS: ButtonVariant {
    "Primary" => ButtonVariant::Primary,
    "Secondary" => ButtonVariant::Secondary,
    "Outline" => ButtonVariant::Outline,
    "Ghost" => ButtonVariant::Ghost,
});

table!(INPUTS: InputVariant {
    "Standard" => InputVariant::Standard,
    "Subtle" => InputVariant::Subtle,
    "Code" => InputVariant::Code,
    "Invalid" => InputVariant::Invalid,
});

table!(PICK_LISTS: PickListVariant {
    "Standard" => PickListVariant::Standard,
    "Subtle" => PickListVariant::Subtle,
    "Invalid" => PickListVariant::Invalid,
});

table!(CHECKBOXES: CheckboxVariant {
    "Standard" => CheckboxVariant::Standard,
    "Invalid" => CheckboxVariant::Invalid,
});

table!(RULES: RuleVariant {
    "Subtle" => RuleVariant::Subtle,
    "Standard" => RuleVariant::Standard,
    "Strong" => RuleVariant::Strong,
    "Accent" => RuleVariant::Semantic(Intent::Accent),
    "Success" => RuleVariant::Semantic(Intent::Success),
    "Warning" => RuleVariant::Semantic(Intent::Warning),
    "Danger" => RuleVariant::Semantic(Intent::Danger),
});

table!(TOGGLES: ToggleVariant {
    "Standard" => ToggleVariant::Standard,
    "Invalid" => ToggleVariant::Invalid,
    "Accent" => ToggleVariant::Semantic(Intent::Accent),
    "Success" => ToggleVariant::Semantic(Intent::Success),
    "Warning" => ToggleVariant::Semantic(Intent::Warning),
    "Danger" => ToggleVariant::Semantic(Intent::Danger),
});

table!(SLIDERS: SliderVariant {
    "Standard" => SliderVariant::Standard,
    "Accent" => SliderVariant::Semantic(Intent::Accent),
    "Success" => SliderVariant::Semantic(Intent::Success),
    "Warning" => SliderVariant::Semantic(Intent::Warning),
    "Danger" => SliderVariant::Semantic(Intent::Danger),
});

table!(ACCORDIONS: AccordionVariant {
    "Grouped" => AccordionVariant::Grouped,
    "Separated" => AccordionVariant::Separated,
    "Flush" => AccordionVariant::Flush,
    "Ghost" => AccordionVariant::Ghost,
});

table!(SPLITS: SplitVariant {
    "Hairline" => SplitVariant::Hairline,
    "Handle" => SplitVariant::Handle,
    "Track" => SplitVariant::Track,
    "Ghost" => SplitVariant::Ghost,
    "Flat" => SplitVariant::Flat,
});

table!(BADGES: BadgeVariant {
    "Neutral" => BadgeVariant::Neutral,
    "Outline" => BadgeVariant::Outline,
    "Accent" => BadgeVariant::Semantic { intent: Intent::Accent, style: SemanticStyle::Soft },
    "Success" => BadgeVariant::Semantic { intent: Intent::Success, style: SemanticStyle::Soft },
    "Warning" => BadgeVariant::Semantic { intent: Intent::Warning, style: SemanticStyle::Soft },
    "Danger" => BadgeVariant::Semantic { intent: Intent::Danger, style: SemanticStyle::Soft },
    "Accent, solid" => BadgeVariant::Semantic { intent: Intent::Accent, style: SemanticStyle::Solid },
    "Success, solid" => BadgeVariant::Semantic { intent: Intent::Success, style: SemanticStyle::Solid },
    "Warning, solid" => BadgeVariant::Semantic { intent: Intent::Warning, style: SemanticStyle::Solid },
    "Danger, solid" => BadgeVariant::Semantic { intent: Intent::Danger, style: SemanticStyle::Solid },
    "Accent, outline" => BadgeVariant::Semantic { intent: Intent::Accent, style: SemanticStyle::Outline },
    "Success, outline" => BadgeVariant::Semantic { intent: Intent::Success, style: SemanticStyle::Outline },
    "Warning, outline" => BadgeVariant::Semantic { intent: Intent::Warning, style: SemanticStyle::Outline },
    "Danger, outline" => BadgeVariant::Semantic { intent: Intent::Danger, style: SemanticStyle::Outline },
});

// An alert is told what it means rather than given a variant.
table!(ALERTS: Intent {
    "Accent" => Intent::Accent,
    "Success" => Intent::Success,
    "Warning" => Intent::Warning,
    "Danger" => Intent::Danger,
});

table!(SPINNERS: SpinnerVariant {
    "Standard" => SpinnerVariant::Standard,
    "Neutral" => SpinnerVariant::Neutral,
    "Inherited" => SpinnerVariant::Inherited,
    "Accent" => SpinnerVariant::Semantic(Intent::Accent),
    "Success" => SpinnerVariant::Semantic(Intent::Success),
    "Warning" => SpinnerVariant::Semantic(Intent::Warning),
    "Danger" => SpinnerVariant::Semantic(Intent::Danger),
});

table!(DRAWERS: DrawerVariant {
    "Standard" => DrawerVariant::Standard,
    "Sheet" => DrawerVariant::Sheet,
    "Floating" => DrawerVariant::Floating,
});

table!(SNACKBARS: SnackbarVariant {
    "Primary" => SnackbarVariant::Primary,
    "Secondary" => SnackbarVariant::Secondary,
    "Success" => SnackbarVariant::Semantic(Intent::Success),
    "Warning" => SnackbarVariant::Semantic(Intent::Warning),
    "Danger" => SnackbarVariant::Semantic(Intent::Danger),
});

table!(TAB_BARS: TabBarVariant {
    "Active underline" => TabBarVariant::ActiveUnderline,
    "Full underline" => TabBarVariant::FullUnderline,
    "Rounded" => TabBarVariant::Rounded,
});

table!(POPOVERS: PopoverVariant {
    "Standard" => PopoverVariant::Standard,
    "Subtle" => PopoverVariant::Subtle,
});

/// The one style that is a variant plus a border and shadow.
const FLOATING: &str = "Raised, floating";

fn find<V: Copy>(table: &[(&str, V, &'static str)], name: Option<&str>) -> Option<(V, &'static str)> {
    let name = name?;
    table
        .iter()
        .find(|(candidate, ..)| *candidate == name)
        .map(|(_, variant, code)| (*variant, *code))
}

/// Every style a widget kind can be given.
pub fn style_names(kind: WidgetType) -> Vec<String> {
    fn names<V>(table: &[(&str, V, &str)]) -> Vec<String> {
        table.iter().map(|(name, ..)| name.to_string()).collect()
    }

    match kind {
        WidgetType::Container | WidgetType::Scrollable | WidgetType::PaneGrid => names(CONTAINERS),
        WidgetType::Text => names(TEXTS),
        WidgetType::Button => names(BUTTONS),
        WidgetType::TextInput => names(INPUTS),
        WidgetType::PickList => names(PICK_LISTS),
        WidgetType::Checkbox => names(CHECKBOXES),
        WidgetType::Rule => names(RULES),
        WidgetType::Toggler => names(TOGGLES),
        WidgetType::Slider | WidgetType::VerticalSlider => names(SLIDERS),
        WidgetType::Collapsible | WidgetType::CollapsibleGroup => names(ACCORDIONS),
        WidgetType::Split => names(SPLITS),
        WidgetType::Popover => names(POPOVERS),
        WidgetType::Badge => names(BADGES),
        WidgetType::Alert => names(ALERTS),
        WidgetType::Spinner => names(SPINNERS),
        WidgetType::Drawer => names(DRAWERS),
        WidgetType::Snackbar => names(SNACKBARS),
        WidgetType::TabBar => names(TAB_BARS),
        _ => Vec::new(),
    }
}

pub fn container_style(theme: &moonveil::Theme, name: Option<&str>) -> container::Style {
    use moonveil::widget::container::{appearance, floating_appearance};

    match find(CONTAINERS, name) {
        Some((variant, _)) if name == Some(FLOATING) => floating_appearance(theme, variant),
        Some((variant, _)) => appearance(theme, variant),
        None => appearance(theme, ContainerVariant::default()),
    }
}

/// The bars are always Moonveil's; the box around what scrolls only has a
/// surface if it was given one.
pub fn scrollable_style(
    theme: &moonveil::Theme,
    status: scrollable::Status,
    name: Option<&str>,
) -> scrollable::Style {
    let bars = moonveil::widget::scrollable::appearance(theme, status, Default::default());
    match name {
        Some(_) => scrollable::Style { container: container_style(theme, name), ..bars },
        None => bars,
    }
}

pub fn text_style(theme: &moonveil::Theme, name: Option<&str>) -> text::Style {
    let variant = find(TEXTS, name).map_or(TextVariant::default(), |(variant, _)| variant);
    moonveil::widget::text::appearance(theme, variant)
}

pub fn button_style(
    theme: &moonveil::Theme,
    status: button::Status,
    name: Option<&str>,
) -> button::Style {
    let variant = find(BUTTONS, name).map_or(ButtonVariant::default(), |(variant, _)| variant);
    moonveil::widget::button::appearance(theme, status, variant)
}

pub fn text_input_style(
    theme: &moonveil::Theme,
    status: text_input::Status,
    name: Option<&str>,
) -> text_input::Style {
    let variant = find(INPUTS, name).map_or(InputVariant::default(), |(variant, _)| variant);
    moonveil::widget::text_input::appearance(theme, status, variant)
}

pub fn pick_list_style(
    theme: &moonveil::Theme,
    status: pick_list::Status,
    name: Option<&str>,
) -> pick_list::Style {
    let variant = find(PICK_LISTS, name).map_or(PickListVariant::default(), |(variant, _)| variant);
    moonveil::widget::pick_list::appearance(theme, status, variant)
}

/// The list that opens under a pick list.
pub fn menu_style(theme: &moonveil::Theme) -> iced::overlay::menu::Style {
    use moonveil::widget::overlay::menu;

    menu::appearance(theme, menu::Variant::Standard)
}

pub fn checkbox_style(
    theme: &moonveil::Theme,
    status: checkbox::Status,
    name: Option<&str>,
) -> checkbox::Style {
    let variant = find(CHECKBOXES, name).map_or(CheckboxVariant::default(), |(variant, _)| variant);
    moonveil::widget::checkbox::appearance(theme, status, variant)
}

pub fn rule_style(theme: &moonveil::Theme, name: Option<&str>) -> rule::Style {
    let variant = find(RULES, name).map_or(RuleVariant::default(), |(variant, _)| variant);
    moonveil::widget::rule::appearance(theme, variant)
}

// The widgets below are Moonveil's own in the preview too, so they are given
// the variant and draw themselves.

pub fn toggle_variant(name: Option<&str>) -> ToggleVariant {
    find(TOGGLES, name).map_or(ToggleVariant::default(), |(variant, _)| variant)
}

pub fn slider_variant(name: Option<&str>) -> SliderVariant {
    find(SLIDERS, name).map_or(SliderVariant::default(), |(variant, _)| variant)
}

pub fn accordion_variant(name: Option<&str>) -> AccordionVariant {
    find(ACCORDIONS, name).map_or(AccordionVariant::default(), |(variant, _)| variant)
}

pub fn split_variant(name: Option<&str>) -> SplitVariant {
    find(SPLITS, name).map_or(SplitVariant::default(), |(variant, _)| variant)
}

pub fn badge_variant(name: Option<&str>) -> BadgeVariant {
    find(BADGES, name).map_or(BadgeVariant::default(), |(variant, _)| variant)
}

pub fn alert_intent(name: Option<&str>) -> Intent {
    find(ALERTS, name).map_or(Intent::Accent, |(intent, _)| intent)
}

pub fn spinner_variant(name: Option<&str>) -> SpinnerVariant {
    find(SPINNERS, name).map_or(SpinnerVariant::default(), |(variant, _)| variant)
}

/// The style of a drawer that has none. Moonveil means its sheet for those
/// that come up from the bottom.
pub fn drawer_style<'s>(
    name: Option<&'s str>,
    side: crate::data_structures::types::type_implementations::OverlayPosition,
) -> Option<&'s str> {
    use crate::data_structures::types::type_implementations::OverlayPosition::Bottom;
    name.or((side == Bottom).then_some("Sheet"))
}

pub fn drawer_variant(name: Option<&str>) -> DrawerVariant {
    find(DRAWERS, name).map_or(DrawerVariant::default(), |(variant, _)| variant)
}

pub fn snackbar_variant(name: Option<&str>) -> SnackbarVariant {
    find(SNACKBARS, name).map_or(SnackbarVariant::default(), |(variant, _)| variant)
}

pub fn tab_bar_variant(name: Option<&str>) -> TabBarVariant {
    find(TAB_BARS, name).map_or(TabBarVariant::default(), |(variant, _)| variant)
}

pub fn popover_variant(name: Option<&str>) -> PopoverVariant {
    find(POPOVERS, name).map_or(PopoverVariant::default(), |(variant, _)| variant)
}

/// What a generated project passes to `.class(..)`, or nothing for a default.
pub fn class_code(kind: WidgetType, name: Option<&str>) -> Option<String> {
    let (module, code) = match kind {
        WidgetType::Container | WidgetType::Scrollable | WidgetType::PaneGrid => ("container", find(CONTAINERS, name)?.1),
        WidgetType::Text => ("text", find(TEXTS, name)?.1),
        WidgetType::Button => ("button", find(BUTTONS, name)?.1),
        WidgetType::TextInput => ("text_input", find(INPUTS, name)?.1),
        WidgetType::PickList => ("pick_list", find(PICK_LISTS, name)?.1),
        WidgetType::Checkbox => ("checkbox", find(CHECKBOXES, name)?.1),
        WidgetType::Rule => ("rule", find(RULES, name)?.1),
        WidgetType::Toggler => ("toggle", find(TOGGLES, name)?.1),
        WidgetType::Slider | WidgetType::VerticalSlider => ("slider", find(SLIDERS, name)?.1),
        WidgetType::Collapsible | WidgetType::CollapsibleGroup => ("accordion", find(ACCORDIONS, name)?.1),
        WidgetType::Split => ("split", find(SPLITS, name)?.1),
        WidgetType::Popover => ("popover", find(POPOVERS, name)?.1),
        WidgetType::Badge => ("badge", find(BADGES, name)?.1),
        WidgetType::Spinner => ("progress", find(SPINNERS, name)?.1),
        WidgetType::Drawer => ("drawer", find(DRAWERS, name)?.1),
        WidgetType::Snackbar => ("snackbar", find(SNACKBARS, name)?.1),
        WidgetType::TabBar => ("tab_bar", find(TAB_BARS, name)?.1),
        _ => return None,
    };

    // The table's own aliases, spelled the way another crate would.
    let code = code
        .split_once("::")
        .map(|(_, variant)| variant.replace("Intent::", "moonveil::token::Intent::"))?
        .replace("SemanticStyle::", "moonveil::widget::badge::SemanticStyle::");
    // A long one was broken into lines.
    let code = code.split_whitespace().collect::<Vec<_>>().join(" ");
    let floating = if name == Some(FLOATING) { ".floating()" } else { "" };

    Some(format!("moonveil::widget::{module}::Variant::{code}{floating}"))
}

/// The theme a project starts from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Base {
    #[default]
    Dark,
    Light,
    HighContrast,
}

impl Base {
    pub const ALL: [Self; 3] = [Self::Dark, Self::Light, Self::HighContrast];

    fn definition(self) -> moonveil::Definition {
        use moonveil::{Definition, Polarity};

        match self {
            Self::Dark => Definition::default_for(Polarity::Dark),
            Self::Light => Definition::default_for(Polarity::Light),
            Self::HighContrast => Definition::high_contrast(),
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Dark => "moonveil::Definition::default_for(moonveil::Polarity::Dark)",
            Self::Light => "moonveil::Definition::default_for(moonveil::Polarity::Light)",
            Self::HighContrast => "moonveil::Definition::high_contrast()",
        }
    }
}

impl fmt::Display for Base {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
            Self::HighContrast => "High contrast",
        })
    }
}

/// One of the colors the rest of a theme is worked out from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Seed {
    Background,
    Foreground,
    Tint,
    Shade,
    Accent,
    Success,
    Warning,
    Danger,
}

impl Seed {
    pub const ALL: [Self; 8] = [
        Self::Background,
        Self::Foreground,
        Self::Tint,
        Self::Shade,
        Self::Accent,
        Self::Success,
        Self::Warning,
        Self::Danger,
    ];

    fn field(self) -> &'static str {
        match self {
            Self::Background => "background",
            Self::Foreground => "foreground",
            Self::Tint => "tint",
            Self::Shade => "shade",
            Self::Accent => "accent",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Danger => "danger",
        }
    }

    fn of(self, seed: &mut moonveil::Seed) -> &mut moonveil::Color {
        match self {
            Self::Background => &mut seed.background,
            Self::Foreground => &mut seed.foreground,
            Self::Tint => &mut seed.tint,
            Self::Shade => &mut seed.shade,
            Self::Accent => &mut seed.accent,
            Self::Success => &mut seed.success,
            Self::Warning => &mut seed.warning,
            Self::Danger => &mut seed.danger,
        }
    }
}

impl fmt::Display for Seed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Background => "Background",
            Self::Foreground => "Text",
            Self::Tint => "Tint",
            Self::Shade => "Shade",
            Self::Accent => "Accent",
            Self::Success => "Success",
            Self::Warning => "Warning",
            Self::Danger => "Danger",
        })
    }
}

/// An opaque color, saved as `#rrggbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Hex(pub [u8; 3]);

impl FromStr for Hex {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let digits = text.trim().trim_start_matches('#');

        // Checked first, because parsing a number would accept a sign.
        if digits.len() != 6 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
            return Err(format!("{text:?} is not a color like #26728f"));
        }

        let number = u32::from_str_radix(digits, 16).expect("six hex digits");
        let [_, r, g, b] = number.to_be_bytes();
        Ok(Self([r, g, b]))
    }
}

impl TryFrom<String> for Hex {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        text.parse()
    }
}

impl From<Hex> for String {
    fn from(hex: Hex) -> Self {
        hex.to_string()
    }
}

impl fmt::Display for Hex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

/// A project's Moonveil theme: a built-in one, with any colors changed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MoonTheme {
    #[serde(default)]
    pub base: Base,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: BTreeMap<Seed, Hex>,
}

impl MoonTheme {
    /// Works the theme out, or says why Moonveil will not have it: it refuses
    /// colors that would leave something unreadable or two surfaces alike.
    pub fn build(&self) -> Result<moonveil::Theme, String> {
        let mut definition = self.base.definition();

        for (seed, Hex([r, g, b])) in &self.colors {
            *seed.of(&mut definition.seed) = moonveil::Color::from_rgb8(*r, *g, *b);
        }

        moonveil::Theme::new(definition).map_err(|error| error.to_string())
    }

    /// The theme to draw with. Colors are only kept once they build, so the
    /// fallback is for a file edited by hand or a stricter Moonveil.
    pub fn theme(&self) -> moonveil::Theme {
        self.build().unwrap_or_else(|_| {
            moonveil::Theme::new(self.base.definition()).expect("Moonveil's own themes build")
        })
    }

    pub fn color(&self, seed: Seed) -> Hex {
        self.colors.get(&seed).copied().unwrap_or_else(|| {
            let color: iced::Color = (*seed.of(&mut self.base.definition().seed)).into();
            let [r, g, b, _] = color.into_rgba8();
            Hex([r, g, b])
        })
    }

    /// `moonveil_theme.rs` in a generated project.
    pub fn module_code(&self) -> String {
        let colors = if self.build().is_ok() {
            self.colors
                .iter()
                .map(|(seed, hex)| {
                    format!(
                        "    definition.seed.{} = moonveil::color!(0x{});\n",
                        seed.field(),
                        hex.to_string().trim_start_matches('#')
                    )
                })
                .collect()
        } else {
            String::new()
        };
        let mutable = if colors.is_empty() { "" } else { "mut " };

        format!(
            r#"#![allow(dead_code)]
{host}
use std::sync::LazyLock;

static THEME: LazyLock<moonveil::Theme> = LazyLock::new(|| {{
    let {mutable}definition = {base};
{colors}
    moonveil::Theme::new(definition).expect("a readable theme")
}});

static HOST: LazyLock<iced::Theme> = LazyLock::new(|| host_theme(&THEME));

/// This application's theme.
pub fn theme() -> moonveil::Theme {{
    THEME.clone()
}}

/// The iced theme that goes with it.
pub fn host() -> iced::Theme {{
    HOST.clone()
}}

/// Places a widget that only knows iced's theme among Moonveil's.
pub fn hosted<'a, M: 'a>(
    content: impl iced::advanced::Widget<M, iced::Theme, iced::Renderer> + 'a,
) -> moonveil::Element<'a, M> {{
    moonveil::Widget::boxed(iced::widget::themer(Some(host()), content))
}}

/// Goes back to Moonveil's theme inside one of those.
pub fn native<'a, M: 'a>(
    content: impl iced::advanced::Widget<M, moonveil::Theme, iced::Renderer> + 'a,
) -> iced::Element<'a, M> {{
    iced::Widget::boxed(iced::widget::themer(Some(theme()), content))
}}
"#,
            host = include_str!("moonveil_host.rs"),
            base = self.base.code(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A preset naming a style that is not in the table would silently be
    /// drawn as the default one.
    #[test]
    fn every_style_the_presets_name_exists() {
        use crate::design_system::{Value, presets};

        for role in presets::moonveil().roles {
            for (key, value) in role.values {
                let Value::Style(name) = value else { continue };
                let (kind, _) = key.target();

                assert!(
                    class_code(kind, Some(&name)).is_some(),
                    "{}: {name} is not a {kind:?} style",
                    role.name
                );
            }
        }
    }

    #[test]
    fn a_snackbar_keeps_the_cards_it_can() {
        use crate::design_system::moonveil_state::Cards;
        use moonveil::widget::snackbar::{Message, Position};

        let mut cards = Cards::<()>::default();
        let mut show = |messages: &[&str], action: Option<(&str, ())>| {
            let messages: Vec<_> = messages.iter().map(|text| text.to_string()).collect();
            cards.show(&messages, Position::default(), SnackbarVariant::default(), action);
            let all = format!("{:?}", cards.state().entries());
            let ids: Vec<_> = all.split("id: Id(").skip(1).map(|rest| rest.split(')').next().unwrap().to_string()).collect();
            assert_eq!(ids.len(), messages.len());
            ids
        };
        assert_eq!(show(&["a", "b", "b"], None), ["1", "2", "3"]);
        assert_eq!(show(&["a", "b", "b"], None), ["1", "2", "3"]);
        assert_eq!(show(&["b", "b", "c"], None), ["2", "3", "4"]);
        assert_eq!(show(&["b", "c"], None), ["2", "4"]);
        // One before the others makes all of them new.
        assert_eq!(show(&["c", "b"], None), ["5", "6"]);
        assert_eq!(show(&["c", "b"], Some(("Undo", ()))), ["7", "8"]);
        assert!(show(&[], None).is_empty());

        show(&["d", "e"], None);
        let mut state = cards.state().clone();
        let id = state.push(moonveil::widget::snackbar::Entry::new("never shown"));
        assert_eq!(cards.message(Message::Dismiss(id)), (usize::MAX, String::new()));
    }

    #[test]
    fn a_theme_that_does_not_work_is_refused_with_a_reason() {
        let mut theme = MoonTheme::default();
        // Raised surfaces are the background, tinted. This leaves them flat.
        theme.colors.insert(Seed::Tint, theme.color(Seed::Background));

        assert!(!theme.build().unwrap_err().is_empty());
        // Something can still be drawn.
        assert_eq!(theme.theme().to_string(), "Moonveil Dark");
    }

    #[test]
    fn colors_survive_being_written_down() {
        let hex: Hex = "#26728F".parse().unwrap();

        assert_eq!(hex.to_string(), "#26728f");
        assert!("#+12345".parse::<Hex>().is_err());
        assert!("26728".parse::<Hex>().is_err());
    }
}
