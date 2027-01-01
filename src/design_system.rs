//! Design systems: what a project's sections look like, decided once.
//!
//! A [`Role`] says how a section is drawn — its surface, its padding, how its
//! titles and buttons look. A container is given a role, and everything inside
//! it follows until another container with a role takes over. A widget that
//! should differ keeps an [override](WidgetDesign::overrides) for just the
//! property that does.
//!
//! Nothing here writes a role's values into a widget's `Properties`. Those hold
//! what the user set by hand, and [`resolve`] decides between the two.

pub mod moonveil;
pub mod moonveil_state;
pub mod presets;
pub mod resolve;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

use crate::data_structures::types::types::{Widget, WidgetType};

/// Which library a project's looks come from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DesignSystem {
    /// iced's own styles, and any made in the theme builder.
    #[default]
    Iced,
    Moonveil,
}

impl DesignSystem {
    pub const ALL: [Self; 2] = [Self::Iced, Self::Moonveil];
}

impl fmt::Display for DesignSystem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Iced => "Iced",
            Self::Moonveil => "Moonveil",
        })
    }
}

macro_rules! steps {
    ($(#[$doc:meta])* $name:ident { $($variant:ident => $label:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(match self { $(Self::$variant => $label),+ })
            }
        }
    };
}

steps! {
    /// A named distance. Changing what a step measures moves every use of it.
    SpaceStep { Xxs => "XXS", Xs => "XS", Sm => "SM", Md => "MD", Lg => "LG", Xl => "XL", Xxl => "XXL" }
}

steps! {
    /// A named text size.
    TypeStep {
        Label => "Label",
        Body => "Body",
        Title => "Title",
        TitleLg => "Title LG",
        Headline => "Headline",
        Display => "Display",
    }
}

steps! {
    Weight { Light => "Light", Normal => "Normal", Medium => "Medium", Semibold => "Semibold", Bold => "Bold" }
}

impl From<Weight> for iced::font::Weight {
    fn from(weight: Weight) -> Self {
        match weight {
            Weight::Light => Self::Light,
            Weight::Normal => Self::Normal,
            Weight::Medium => Self::Medium,
            Weight::Semibold => Self::Semibold,
            Weight::Bold => Self::Bold,
        }
    }
}

steps! {
    /// Where children sit across a row or column.
    Across { Start => "Start", Center => "Center", End => "End" }
}

/// One governed value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Value {
    /// Whatever the widget's own `Properties` say. Only an override is this.
    Own,
    Space(SpaceStep),
    Type(TypeStep),
    Px(f32),
    Fit,
    Fill,
    Weight(Weight),
    Across(Across),
    /// A style by name. Which library it belongs to is decided by where the
    /// value is kept: every role list belongs to one system, and an override
    /// is filed under [`Prop::Style`] or [`Prop::MoonStyle`].
    Style(String),
}

impl Value {
    pub fn style(name: &str) -> Self {
        Self::Style(name.to_string())
    }
}

/// A property of a widget that a role can decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Prop {
    Style,
    /// The style while the project is on Moonveil. Kept beside [`Self::Style`]
    /// because "Primary" exists in both and means two things, and so that
    /// switching systems and back loses neither.
    MoonStyle,
    PadY,
    PadX,
    Width,
    MaxWidth,
    Height,
    Spacing,
    Align,
    TextSize,
    Weight,
    Thickness,
}

impl Prop {
    /// Every property a role decides on this kind of widget, in the order the
    /// inspector lists them. Anything else a widget has is its own business.
    pub fn governed(kind: WidgetType, system: DesignSystem) -> Vec<Self> {
        let style = Self::style_in(system);

        match kind {
            WidgetType::Container | WidgetType::Scrollable => vec![
                style,
                Self::PadY,
                Self::PadX,
                Self::Width,
                Self::MaxWidth,
                Self::Height,
            ],
            WidgetType::Row | WidgetType::Column => vec![Self::Spacing, Self::Align],
            WidgetType::Text => vec![style, Self::TextSize, Self::Weight],
            WidgetType::Button => vec![
                style,
                Self::PadY,
                Self::PadX,
                Self::TextSize,
                Self::Width,
            ],
            WidgetType::TextInput | WidgetType::PickList => vec![
                style,
                Self::PadY,
                Self::PadX,
                Self::TextSize,
                Self::Width,
            ],
            WidgetType::Checkbox => vec![style, Self::TextSize],
            WidgetType::Rule => vec![style, Self::Thickness],
            WidgetType::PaneGrid => {
                vec![style, Self::PadY, Self::PadX, Self::Spacing, Self::TextSize]
            }
            // Moonveil has a widget of its own for each of these.
            WidgetType::Toggler
            | WidgetType::Slider
            | WidgetType::VerticalSlider
            | WidgetType::Collapsible
            | WidgetType::CollapsibleGroup
            | WidgetType::Split
            | WidgetType::Popover
            | WidgetType::Badge
            | WidgetType::Alert
            | WidgetType::Spinner
            | WidgetType::Drawer
            | WidgetType::Snackbar
            | WidgetType::TabBar
                if system == DesignSystem::Moonveil =>
            {
                vec![style]
            }
            // Drawn by a widget with one look of its own in both systems.
            WidgetType::DataTable => vec![Self::PadY, Self::PadX, Self::TextSize],
            _ => Vec::new(),
        }
    }

    pub fn style_in(system: DesignSystem) -> Self {
        match system {
            DesignSystem::Iced => Self::Style,
            DesignSystem::Moonveil => Self::MoonStyle,
        }
    }
}

impl fmt::Display for Prop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Style | Self::MoonStyle => "Style",
            Self::PadY => "Padding, vertical",
            Self::PadX => "Padding, sides",
            Self::Width => "Width",
            Self::MaxWidth => "Max width",
            Self::Height => "Height",
            Self::Spacing => "Spacing",
            Self::Align => "Align children",
            Self::TextSize => "Text size",
            Self::Weight => "Weight",
            Self::Thickness => "Thickness",
        })
    }
}

/// One line of a role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RoleKey {
    // The container itself.
    Surface,
    PadY,
    PadX,
    Width,
    MaxWidth,
    Height,
    /// Applies to the row or column directly inside.
    Align,
    // Everything inside, until another role takes over.
    Spacing,
    TitleStyle,
    TitleSize,
    TitleWeight,
    TextStyle,
    TextSize,
    TextWeight,
    MainButton,
    Button,
    ButtonPadY,
    ButtonPadX,
    ButtonTextSize,
    ButtonWidth,
    InputStyle,
    PickListStyle,
    CheckboxStyle,
    /// These four are shared, so that a form's fields line up. A checkbox has
    /// a use for only the text size.
    FieldPadY,
    FieldPadX,
    FieldTextSize,
    FieldWidth,
    RuleStyle,
    RuleThickness,
    CellPadY,
    CellPadX,
    CellTextSize,
    PaneStyle,
    PanePadY,
    PanePadX,
    PaneSpacing,
    PaneTitleSize,
}

impl RoleKey {
    /// Every line of a role, under the heading the Design page puts it in.
    pub const SECTIONS: [(&'static str, &'static [Self]); 8] = [
        (
            "The section",
            &[
                Self::Surface,
                Self::PadY,
                Self::PadX,
                Self::Width,
                Self::MaxWidth,
                Self::Height,
                Self::Spacing,
                Self::Align,
            ],
        ),
        (
            "Titles",
            &[Self::TitleStyle, Self::TitleSize, Self::TitleWeight],
        ),
        ("Text", &[Self::TextStyle, Self::TextSize, Self::TextWeight]),
        (
            "Buttons",
            &[
                Self::MainButton,
                Self::Button,
                Self::ButtonPadY,
                Self::ButtonPadX,
                Self::ButtonTextSize,
                Self::ButtonWidth,
            ],
        ),
        (
            "Fields",
            &[
                Self::InputStyle,
                Self::PickListStyle,
                Self::CheckboxStyle,
                Self::FieldPadY,
                Self::FieldPadX,
                Self::FieldTextSize,
                Self::FieldWidth,
            ],
        ),
        ("Dividers", &[Self::RuleStyle, Self::RuleThickness]),
        (
            "Data tables",
            &[Self::CellPadY, Self::CellPadX, Self::CellTextSize],
        ),
        (
            "Pane grids",
            &[
                Self::PaneStyle,
                Self::PaneSpacing,
                Self::PanePadY,
                Self::PanePadX,
                Self::PaneTitleSize,
            ],
        ),
    ];

    /// The property this line decides, and the kind of widget it is on.
    pub fn target(self) -> (WidgetType, Prop) {
        use WidgetType::{
            Button, Checkbox, Container, DataTable, PaneGrid, PickList, Row, Rule, Text, TextInput,
        };

        match self {
            Self::Surface => (Container, Prop::Style),
            Self::PadY => (Container, Prop::PadY),
            Self::PadX => (Container, Prop::PadX),
            Self::Width => (Container, Prop::Width),
            Self::MaxWidth => (Container, Prop::MaxWidth),
            Self::Height => (Container, Prop::Height),
            Self::Spacing => (Row, Prop::Spacing),
            Self::Align => (Row, Prop::Align),
            Self::TitleStyle | Self::TextStyle => (Text, Prop::Style),
            Self::TitleSize | Self::TextSize => (Text, Prop::TextSize),
            Self::TitleWeight | Self::TextWeight => (Text, Prop::Weight),
            Self::MainButton | Self::Button => (Button, Prop::Style),
            Self::ButtonPadY => (Button, Prop::PadY),
            Self::ButtonPadX => (Button, Prop::PadX),
            Self::ButtonTextSize => (Button, Prop::TextSize),
            Self::ButtonWidth => (Button, Prop::Width),
            Self::InputStyle => (TextInput, Prop::Style),
            Self::PickListStyle => (PickList, Prop::Style),
            Self::CheckboxStyle => (Checkbox, Prop::Style),
            Self::FieldPadY => (TextInput, Prop::PadY),
            Self::FieldPadX => (TextInput, Prop::PadX),
            Self::FieldTextSize => (TextInput, Prop::TextSize),
            Self::FieldWidth => (TextInput, Prop::Width),
            Self::RuleStyle => (Rule, Prop::Style),
            Self::RuleThickness => (Rule, Prop::Thickness),
            Self::CellPadY => (DataTable, Prop::PadY),
            Self::CellPadX => (DataTable, Prop::PadX),
            Self::CellTextSize => (DataTable, Prop::TextSize),
            Self::PaneStyle => (PaneGrid, Prop::Style),
            Self::PanePadY => (PaneGrid, Prop::PadY),
            Self::PanePadX => (PaneGrid, Prop::PadX),
            Self::PaneSpacing => (PaneGrid, Prop::Spacing),
            Self::PaneTitleSize => (PaneGrid, Prop::TextSize),
        }
    }
}

impl fmt::Display for RoleKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MainButton => f.write_str("Main button"),
            Self::Button => f.write_str("Other buttons"),
            Self::InputStyle => f.write_str("Text input"),
            Self::PickListStyle => f.write_str("Pick list"),
            Self::CheckboxStyle => f.write_str("Checkbox"),
            Self::PaneTitleSize => f.write_str("Title size"),
            _ => self.target().1.fmt(f),
        }
    }
}

/// A role, by an ID that survives renaming it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RoleId(pub String);

/// How one kind of section looks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Role {
    pub id: RoleId,
    pub name: String,
    /// A key that is missing is one this role has no opinion on.
    #[serde(default)]
    pub values: BTreeMap<RoleKey, Value>,
}

/// One design system's scales and roles, as this project has them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemDesign {
    pub spacing: BTreeMap<SpaceStep, f32>,
    pub text: BTreeMap<TypeStep, f32>,
    pub roles: Vec<Role>,
}

impl SystemDesign {
    pub fn role(&self, id: &RoleId) -> Option<&Role> {
        self.roles.iter().find(|role| role.id == *id)
    }

    /// The pixels behind a distance or text size.
    pub fn pixels(&self, value: &Value) -> Option<f32> {
        match value {
            Value::Space(step) => self.spacing.get(step).copied(),
            Value::Type(step) => self.text.get(step).copied(),
            Value::Px(pixels) => Some(*pixels),
            _ => None,
        }
    }
}

/// A project's design: which system it is on, and both systems' settings.
///
/// Both are kept, so trying the other system and coming back loses nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Design {
    #[serde(default)]
    pub system: DesignSystem,
    #[serde(default = "presets::iced")]
    pub iced: SystemDesign,
    #[serde(default = "presets::moonveil")]
    pub moonveil: SystemDesign,
    #[serde(default)]
    pub moon_theme: moonveil::MoonTheme,
}

impl Default for Design {
    fn default() -> Self {
        Self {
            system: DesignSystem::default(),
            iced: presets::iced(),
            moonveil: presets::moonveil(),
            moon_theme: moonveil::MoonTheme::default(),
        }
    }
}

impl Design {
    /// Adds a role that starts as a copy of another, in both systems so that
    /// it is still there after switching.
    pub fn add_role(&mut self, base: &RoleId) -> RoleId {
        let id = RoleId(uuid::Uuid::new_v4().to_string());

        for system in [&mut self.iced, &mut self.moonveil] {
            let values = system.role(base).map(|role| role.values.clone());
            let name = (1..)
                .map(|n| match n {
                    1 => "New role".to_string(),
                    _ => format!("New role {n}"),
                })
                .find(|name| system.roles.iter().all(|role| role.name != *name))
                .expect("some number is free");

            system.roles.push(Role {
                id: id.clone(),
                name,
                values: values.unwrap_or_default(),
            });
        }

        id
    }

    pub fn rename_role(&mut self, id: &RoleId, name: &str) {
        for system in [&mut self.iced, &mut self.moonveil] {
            for role in system.roles.iter_mut().filter(|role| role.id == *id) {
                role.name = name.to_string();
            }
        }
    }

    pub fn remove_role(&mut self, id: &RoleId) {
        for system in [&mut self.iced, &mut self.moonveil] {
            system.roles.retain(|role| role.id != *id);
        }
    }

    /// What the system in use starts out with.
    pub fn preset(&self) -> SystemDesign {
        match self.system {
            DesignSystem::Iced => presets::iced(),
            DesignSystem::Moonveil => presets::moonveil(),
        }
    }

    pub fn current(&self) -> &SystemDesign {
        match self.system {
            DesignSystem::Iced => &self.iced,
            DesignSystem::Moonveil => &self.moonveil,
        }
    }

    pub fn current_mut(&mut self) -> &mut SystemDesign {
        match self.system {
            DesignSystem::Iced => &mut self.iced,
            DesignSystem::Moonveil => &mut self.moonveil,
        }
    }
}

/// What a widget itself says about its design.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WidgetDesign {
    /// The section this container or scrollable is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<RoleId>,

    /// Marks a text as its section's title, or a button as its main action.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lead: bool,

    /// The properties this widget decides for itself. Anything not listed
    /// follows the role.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<Prop, Value>,
}

impl WidgetDesign {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A governed property as the widget's own `Properties` hold it, in a form two
/// widgets can be compared by. `None` for one `Properties` has no field for.
fn own_value(widget: &Widget, prop: Prop) -> Option<String> {
    let props = &widget.properties;

    Some(match prop {
        Prop::Style if widget.widget_type == WidgetType::Text => format!("{:?}", props.text_color),
        Prop::Style => format!("{:?}", props.custom_style_name),
        Prop::MoonStyle | Prop::Weight => return None,
        Prop::PadY => format!("{} {}", props.padding.top, props.padding.bottom),
        Prop::PadX => format!("{} {}", props.padding.left, props.padding.right),
        Prop::Width => format!("{:?}", props.width),
        Prop::MaxWidth => format!("{:?}", props.max_width),
        Prop::Height => format!("{:?}", props.height),
        Prop::Spacing => format!("{}", props.spacing),
        Prop::Align => format!("{:?}", props.align_items),
        Prop::TextSize => format!("{}", props.text_size),
        Prop::Thickness => format!("{}", props.rule_thickness),
    })
}

/// Every governed property as this widget's own `Properties` hold it.
pub fn own_values(widget: &Widget) -> BTreeMap<Prop, String> {
    Prop::governed(widget.widget_type, DesignSystem::Iced)
        .into_iter()
        .filter_map(|prop| Some((prop, own_value(widget, prop)?)))
        .collect()
}

/// Takes in a widget saved before roles existed.
///
/// Anything set to something other than the widget's default was set by the
/// user, so it becomes an override: giving its section a role later must not
/// throw it away.
pub fn adopt(widget: &mut Widget) {
    keep_own(widget);
    widget.children.iter_mut().for_each(adopt);
}

/// Takes in a tree saved before roles reached fields, dividers and tables.
///
/// Moves the values that had a home of their own to where every widget keeps
/// them, then does for these widgets what [`adopt`] does for a whole tree.
pub fn upgrade(widget: &mut Widget) {
    use iced::Padding;
    use WidgetType::{Checkbox, DataTable, PickList, Rule, TextInput};

    let kind = widget.widget_type;
    let props = &mut widget.properties;
    let size = props.old_text_input_size.take();
    let padding = props.old_text_input_padding.take();
    let cell_y = props.old_data_table_padding_y.take();
    let cell_x = props.old_data_table_padding_x.take();

    // Every widget was saved with it, whether it was a text input or not.
    if let Some(size) = size {
        match kind {
            TextInput => {
                props.text_size = size;
                props.padding = Padding::new(padding.unwrap_or(5.0));
            }
            DataTable => {
                props.padding =
                    Padding::from([cell_y.unwrap_or(6.0), cell_x.unwrap_or(10.0)]);
                props.padding_mode =
                    crate::data_structures::types::type_implementations::PaddingMode::Symmetric;
            }
            _ => {}
        }

        if matches!(kind, TextInput | PickList | Checkbox | Rule | DataTable) {
            keep_own(widget);
        }
    }

    widget.children.iter_mut().for_each(upgrade);
}

fn keep_own(widget: &mut Widget) {
    let untouched = own_values(&Widget::new(widget.widget_type, widget.id));

    for (prop, value) in own_values(widget) {
        if untouched.get(&prop) != Some(&value) {
            widget.design.overrides.insert(prop, Value::Own);
        }
    }
}
