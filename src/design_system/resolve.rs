//! Works out what each widget ends up looking like.
//!
//! One walk down a view's tree gives a [`Looks`]: for every widget, what its
//! section says about each governed property, and which role said it. The
//! preview, the code generator and the inspector all read that one table, so
//! they cannot disagree. The saved tree is never written to.
//!
//! For any one property, in order: the widget's own override, the role of the
//! section it is in, the design system's default, and last the widget's
//! `Properties` — which is where a project without roles still gets
//! everything.

use iced::{Alignment, Color, Length, Padding};
use std::collections::{BTreeMap, HashMap, HashSet};

use super::{
    Across, Design, DesignSystem, Prop, RoleKey, SpaceStep, SystemDesign, TypeStep, Value, Weight,
};
use crate::data_structures::types::type_implementations::PaddingMode;
use crate::data_structures::types::types::{Widget, WidgetId, WidgetType};

/// A value a widget gets without deciding it itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Auto {
    pub value: Value,
    /// Who said so, as the inspector names it.
    pub from: String,
}

/// What every widget in one view looks like.
#[derive(Debug, Clone, Default)]
pub struct Looks {
    system: DesignSystem,
    scales: Option<SystemDesign>,
    /// What Moonveil's styles are drawn in, while the project is on it.
    moon: Option<moonveil::Theme>,
    auto: HashMap<WidgetId, BTreeMap<Prop, Auto>>,
    /// Widgets with a role somewhere above them.
    in_section: HashSet<WidgetId>,
    /// Lengths with no end to fill to, because something above scrolls.
    endless: HashSet<(WidgetId, Prop)>,
}

/// One widget's governed properties, decided and in pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// A named style. `None` is the widget's own default.
    pub style: Option<String>,
    /// Set only when a text has a color of its own; transparent otherwise.
    pub text_color: Color,
    pub padding: Padding,
    pub padding_mode: PaddingMode,
    pub width: Length,
    pub height: Length,
    pub max_width: Option<f32>,
    pub spacing: f32,
    pub align_items: Alignment,
    pub text_size: f32,
    pub weight: Weight,
    /// A divider's.
    pub thickness: f32,
}

impl Look {
    /// The look a widget's own `Properties` describe.
    fn own(widget: &Widget) -> Self {
        let props = &widget.properties;

        Self {
            style: match widget.widget_type {
                WidgetType::Text => None,
                _ => props.custom_style_name.clone(),
            },
            text_color: match widget.widget_type {
                WidgetType::Text => props.text_color,
                _ => Color::TRANSPARENT,
            },
            padding: props.padding,
            padding_mode: props.padding_mode,
            width: props.width,
            height: props.height,
            max_width: props.max_width,
            spacing: props.spacing,
            align_items: props.align_items,
            text_size: props.text_size,
            weight: Weight::Normal,
            thickness: props.rule_thickness,
        }
    }

    fn set(&mut self, prop: Prop, value: &Value, scales: &SystemDesign) {
        let pixels = scales.pixels(value);
        let length = match value {
            Value::Fill => Some(Length::Fill),
            Value::Fit => Some(Length::Fit),
            _ => pixels.map(Length::Fixed),
        };

        match (prop, value) {
            (Prop::Style | Prop::MoonStyle, Value::Style(name)) => {
                self.style = Some(name.clone());
                self.text_color = Color::TRANSPARENT;
            }
            (Prop::Weight, Value::Weight(weight)) => self.weight = *weight,
            (Prop::Align, Value::Across(across)) => {
                self.align_items = match across {
                    Across::Start => Alignment::Start,
                    Across::Center => Alignment::Center,
                    Across::End => Alignment::End,
                }
            }
            (Prop::PadY, _) => {
                if let Some(pixels) = pixels {
                    self.padding.top = pixels;
                    self.padding.bottom = pixels;
                }
            }
            (Prop::PadX, _) => {
                if let Some(pixels) = pixels {
                    self.padding.left = pixels;
                    self.padding.right = pixels;
                }
            }
            (Prop::Width, _) => self.width = length.unwrap_or(self.width),
            (Prop::Height, _) => self.height = length.unwrap_or(self.height),
            (Prop::MaxWidth, _) => self.max_width = pixels.or(self.max_width),
            (Prop::Spacing, _) => self.spacing = pixels.unwrap_or(self.spacing),
            (Prop::TextSize, _) => self.text_size = pixels.unwrap_or(self.text_size),
            (Prop::Thickness, _) => self.thickness = pixels.unwrap_or(self.thickness),
            _ => {}
        }
    }

    /// Puts one governed property into a widget's `Properties`.
    fn write(&self, widget: &mut Widget, prop: Prop) {
        let is_text = widget.widget_type == WidgetType::Text;
        let props = &mut widget.properties;

        match prop {
            Prop::Style if is_text => props.text_color = self.text_color,
            Prop::Style => props.custom_style_name = self.style.clone(),
            Prop::MoonStyle | Prop::Weight => {}
            Prop::PadY => {
                props.padding.top = self.padding.top;
                props.padding.bottom = self.padding.bottom;
            }
            Prop::PadX => {
                props.padding.left = self.padding.left;
                props.padding.right = self.padding.right;
            }
            Prop::Width => props.width = self.width,
            Prop::MaxWidth => props.max_width = self.max_width,
            Prop::Height => props.height = self.height,
            Prop::Spacing => props.spacing = self.spacing,
            Prop::Align => props.align_items = self.align_items,
            Prop::TextSize => props.text_size = self.text_size,
            Prop::Thickness => props.rule_thickness = self.thickness,
        }
    }
}

/// The simplest padding mode at or above `mode` that can hold `padding`.
///
/// A mode is not only how the inspector shows padding: the uniform one writes
/// a single number, so four different sides would be lost in it.
fn mode_for(padding: &Padding, mode: PaddingMode) -> PaddingMode {
    let paired = padding.top == padding.bottom && padding.left == padding.right;

    match mode {
        PaddingMode::Uniform if paired && padding.top == padding.left => PaddingMode::Uniform,
        PaddingMode::Uniform | PaddingMode::Symmetric if paired => PaddingMode::Symmetric,
        _ => PaddingMode::Individual,
    }
}

impl Looks {
    pub fn system(&self) -> DesignSystem {
        self.system
    }

    pub fn moon(&self) -> Option<&moonveil::Theme> {
        self.moon.as_ref()
    }

    /// What `prop` would be if this widget left it alone, and why.
    pub fn auto(&self, id: WidgetId, prop: Prop) -> Option<&Auto> {
        self.auto.get(&id)?.get(&prop)
    }

    /// Whether a role anywhere above has a say in this widget.
    pub fn in_section(&self, id: WidgetId) -> bool {
        self.in_section.contains(&id)
    }

    /// Whether a width or height may fill. Something that scrolls has no end
    /// to fill to, which is the rule the width and height controls keep too.
    pub fn can_fill(&self, id: WidgetId, prop: Prop) -> bool {
        !self.endless.contains(&(id, prop))
    }

    pub fn look(&self, widget: &Widget) -> Look {
        let own = Look::own(widget);

        // A view nobody has resolved, as in a test, is one without roles.
        let Some(scales) = &self.scales else {
            return own;
        };

        let mut look = own.clone();

        // `Properties` can name only iced's styles.
        if self.system == DesignSystem::Moonveil {
            look.style = None;
        }

        for prop in Prop::governed(widget.widget_type, self.system) {
            let value = match widget.design.overrides.get(&prop) {
                Some(Value::Own) => continue,
                Some(value) => value,
                None => match self.auto(widget.id, prop) {
                    Some(auto) => &auto.value,
                    None => continue,
                },
            };

            if *value == Value::Fill && !self.can_fill(widget.id, prop) {
                look.set(prop, &Value::Fit, scales);
            } else {
                look.set(prop, value, scales);
            }
        }

        if look.padding != own.padding {
            look.padding_mode = mode_for(&look.padding, PaddingMode::Uniform);
        }

        look
    }

    /// Runs an edit against the values on screen rather than the ones stored.
    ///
    /// A widget following a role still has its old `Properties` underneath, and
    /// an edit made on those would jump: nudging one side of a 12px padding
    /// would leave the other three at whatever was there before. So what is on
    /// screen goes in first, the edit runs, and anything it did not touch goes
    /// back. What it did touch is this widget's own from now on.
    pub fn edit(&self, widget: &mut Widget, edit: impl FnOnce(&mut Widget)) {
        let stored = Look::own(widget);
        let look = self.look(widget);
        let props = Prop::governed(widget.widget_type, DesignSystem::Iced);

        let follows = |widget: &Widget, prop: Prop| {
            !matches!(widget.design.overrides.get(&prop), Some(Value::Own))
        };
        // A named text style has no color to put in, and iced's style field
        // means nothing on another system.
        let showable = |widget: &Widget, prop: Prop| {
            prop != Prop::Style
                || (self.system == DesignSystem::Iced && widget.widget_type != WidgetType::Text)
        };

        for &prop in &props {
            if follows(widget, prop) && showable(widget, prop) {
                look.write(widget, prop);
            }
        }

        widget.properties.padding_mode = look.padding_mode;

        let before = super::own_values(widget);

        edit(widget);

        let after = super::own_values(widget);
        let mode_untouched = widget.properties.padding_mode == look.padding_mode;
        let mut padding_moved = false;

        for prop in props {
            if before.get(&prop) != after.get(&prop) {
                widget.design.overrides.insert(prop, Value::Own);
                padding_moved |= matches!(prop, Prop::PadY | Prop::PadX);
            } else if follows(widget, prop) {
                stored.write(widget, prop);
            }
        }

        if mode_untouched && !padding_moved {
            widget.properties.padding_mode = stored.padding_mode;
        }
        let props = &mut widget.properties;
        props.padding_mode = mode_for(&props.padding, props.padding_mode);
    }

    /// Makes a property this widget's own, starting from what is on screen.
    pub fn pin(&self, widget: &mut Widget, prop: Prop) {
        self.look(widget).write(widget, prop);
        widget.design.overrides.insert(prop, Value::Own);

        let props = &mut widget.properties;
        props.padding_mode = mode_for(&props.padding, props.padding_mode);
    }

    /// Walks a view's tree.
    pub fn resolve(root: &Widget, design: &Design) -> Self {
        let mut looks = Self {
            system: design.system,
            scales: Some(design.current().clone()),
            moon: (design.system == DesignSystem::Moonveil).then(|| design.moon_theme.theme()),
            ..Self::default()
        };

        looks.walk(root, &Context::default(), Place::default(), design);
        looks
    }

    fn walk(&mut self, widget: &Widget, context: &Context, place: Place, design: &Design) {
        // A button's label follows the button, so the section never reaches it.
        if !context.values.is_empty() && place.button.is_none() {
            self.in_section.insert(widget.id);
        }

        let role = widget
            .widget_type
            .takes_role()
            .then_some(widget.design.role.as_ref())
            .flatten()
            .and_then(|id| design.current().role(id));

        let entered = role.map(|role| context.enter(role));
        let context = entered.as_ref().unwrap_or(context);

        let mut autos = BTreeMap::new();

        for prop in Prop::governed(widget.widget_type, design.system) {
            let auto = match widget.widget_type {
                WidgetType::Container | WidgetType::Scrollable => container_key(prop)
                    .and_then(|key| Some((role?, role?.values.get(&key)?)))
                    .map(|(role, value)| Auto {
                        value: value.clone(),
                        from: role.name.clone(),
                    }),
                WidgetType::Row | WidgetType::Column => match prop {
                    Prop::Spacing => context.get(&[RoleKey::Spacing]),
                    Prop::Align => place.align.clone(),
                    _ => None,
                },
                // A label follows its button, not the section's text: the
                // button's style already picked a color that reads on it.
                WidgetType::Text if place.button.is_some() => {
                    (prop == Prop::TextSize).then(|| place.button.clone().flatten()).flatten()
                }
                WidgetType::Text => context.get(text_keys(prop, widget.design.lead)),
                WidgetType::Button => context.get(button_keys(prop, widget.design.lead)),
                kind => context.get(field_keys(kind, prop)),
            }
            .or_else(|| system_default(design.system, widget.widget_type, prop, &place));

            if (prop == Prop::Height && place.endless_height)
                || (prop == Prop::Width && place.endless_width)
            {
                self.endless.insert((widget.id, prop));
            }

            if let Some(mut auto) = auto {
                if auto.value == Value::Fill && !self.can_fill(widget.id, prop) {
                    auto.value = Value::Fit;
                }

                autos.insert(prop, auto);
            }
        }

        if !autos.is_empty() {
            self.auto.insert(widget.id, autos);
        }

        let mut inside = Place {
            align: role.and_then(|role| {
                Some(Auto {
                    value: role.values.get(&RoleKey::Align)?.clone(),
                    from: role.name.clone(),
                })
            }),
            button: place.button.clone(),
            ..place
        };

        match widget.widget_type {
            WidgetType::Scrollable => {
                use iced::widget::scrollable::Direction;

                let direction = widget.properties.scroll_dir;
                inside.endless_height = !matches!(direction, Direction::Horizontal(_));
                inside.endless_width = !matches!(direction, Direction::Vertical(_));
            }
            WidgetType::Button => {
                inside.button = Some(match widget.design.overrides.get(&Prop::TextSize) {
                    Some(Value::Own) => Some(Auto {
                        value: Value::Px(widget.properties.text_size),
                        from: "its button".to_string(),
                    }),
                    Some(value) => Some(Auto {
                        value: value.clone(),
                        from: "its button".to_string(),
                    }),
                    None => self.auto(widget.id, Prop::TextSize).cloned(),
                });
            }
            _ => {}
        }

        for child in &widget.children {
            self.walk(child, context, inside.clone(), design);
        }
    }
}

/// Where in the tree a widget sits, as far as its look is concerned.
#[derive(Debug, Clone, Default)]
struct Place {
    /// How the container directly above lines its children up.
    align: Option<Auto>,
    /// Inside a button, and the text size that button gives its label.
    button: Option<Option<Auto>>,
    endless_height: bool,
    endless_width: bool,
}

/// What the sections above a widget say, the nearest one winning.
#[derive(Debug, Clone, Default)]
struct Context {
    values: BTreeMap<RoleKey, Auto>,
}

impl Context {
    fn enter(&self, role: &super::Role) -> Self {
        let mut values = self.values.clone();

        for (key, value) in &role.values {
            values.insert(
                *key,
                Auto {
                    value: value.clone(),
                    from: role.name.clone(),
                },
            );
        }

        // A role that styles its text but says nothing about titles means its
        // titles too, rather than leaving them to the section outside.
        for (title, text) in [
            (RoleKey::TitleStyle, RoleKey::TextStyle),
            (RoleKey::TitleSize, RoleKey::TextSize),
            (RoleKey::TitleWeight, RoleKey::TextWeight),
            (RoleKey::MainButton, RoleKey::Button),
        ] {
            if !role.values.contains_key(&title) && role.values.contains_key(&text) {
                values.remove(&title);
            }
        }

        Self { values }
    }

    /// The first of `keys` anyone has an opinion on.
    fn get(&self, keys: &[RoleKey]) -> Option<Auto> {
        keys.iter().find_map(|key| self.values.get(key)).cloned()
    }
}

fn container_key(prop: Prop) -> Option<RoleKey> {
    Some(match prop {
        Prop::Style | Prop::MoonStyle => RoleKey::Surface,
        Prop::PadY => RoleKey::PadY,
        Prop::PadX => RoleKey::PadX,
        Prop::Width => RoleKey::Width,
        Prop::MaxWidth => RoleKey::MaxWidth,
        Prop::Height => RoleKey::Height,
        _ => return None,
    })
}

fn text_keys(prop: Prop, is_title: bool) -> &'static [RoleKey] {
    match (prop, is_title) {
        (Prop::Style | Prop::MoonStyle, true) => &[RoleKey::TitleStyle, RoleKey::TextStyle],
        (Prop::Style | Prop::MoonStyle, false) => &[RoleKey::TextStyle],
        (Prop::TextSize, true) => &[RoleKey::TitleSize, RoleKey::TextSize],
        (Prop::TextSize, false) => &[RoleKey::TextSize],
        (Prop::Weight, true) => &[RoleKey::TitleWeight, RoleKey::TextWeight],
        (Prop::Weight, false) => &[RoleKey::TextWeight],
        _ => &[],
    }
}

fn button_keys(prop: Prop, is_main: bool) -> &'static [RoleKey] {
    match (prop, is_main) {
        (Prop::Style | Prop::MoonStyle, true) => &[RoleKey::MainButton, RoleKey::Button],
        (Prop::Style | Prop::MoonStyle, false) => &[RoleKey::Button],
        (Prop::PadY, _) => &[RoleKey::ButtonPadY],
        (Prop::PadX, _) => &[RoleKey::ButtonPadX],
        (Prop::TextSize, _) => &[RoleKey::ButtonTextSize],
        (Prop::Width, _) => &[RoleKey::ButtonWidth],
        _ => &[],
    }
}

/// Fields, dividers, tables and panes.
fn field_keys(kind: WidgetType, prop: Prop) -> &'static [RoleKey] {
    use WidgetType::{Checkbox, DataTable, PaneGrid, PickList, Rule, TextInput};

    match (kind, prop) {
        (TextInput, Prop::Style | Prop::MoonStyle) => &[RoleKey::InputStyle],
        (PickList, Prop::Style | Prop::MoonStyle) => &[RoleKey::PickListStyle],
        (Checkbox, Prop::Style | Prop::MoonStyle) => &[RoleKey::CheckboxStyle],
        (Rule, Prop::Style | Prop::MoonStyle) => &[RoleKey::RuleStyle],
        (Rule, Prop::Thickness) => &[RoleKey::RuleThickness],
        (DataTable, Prop::PadY) => &[RoleKey::CellPadY],
        (DataTable, Prop::PadX) => &[RoleKey::CellPadX],
        (DataTable, Prop::TextSize) => &[RoleKey::CellTextSize],
        (PaneGrid, Prop::Style | Prop::MoonStyle) => &[RoleKey::PaneStyle],
        (PaneGrid, Prop::PadY) => &[RoleKey::PanePadY],
        (PaneGrid, Prop::PadX) => &[RoleKey::PanePadX],
        (PaneGrid, Prop::Spacing) => &[RoleKey::PaneSpacing],
        (PaneGrid, Prop::TextSize) => &[RoleKey::PaneTitleSize],
        (TextInput | PickList, Prop::PadY) => &[RoleKey::FieldPadY],
        (TextInput | PickList, Prop::PadX) => &[RoleKey::FieldPadX],
        (TextInput | PickList, Prop::Width) => &[RoleKey::FieldWidth],
        (TextInput | PickList | Checkbox, Prop::TextSize) => &[RoleKey::FieldTextSize],
        _ => &[],
    }
}

/// What a widget is in this system when no section has a say.
///
/// iced needs none: its defaults are what `Properties` start out as. Moonveil
/// draws its controls smaller and tighter, and a widget dropped outside any
/// section should still look like one of its own.
fn system_default(
    system: DesignSystem,
    kind: WidgetType,
    prop: Prop,
    place: &Place,
) -> Option<Auto> {
    if system == DesignSystem::Iced {
        return None;
    }

    let value = match (kind, prop) {
        (WidgetType::Button, Prop::MoonStyle) => Value::style("Primary"),
        (
            WidgetType::TextInput | WidgetType::PickList | WidgetType::Checkbox | WidgetType::Rule,
            Prop::MoonStyle,
        ) => Value::style("Standard"),
        (WidgetType::Rule, Prop::Thickness) => Value::Px(1.0),
        (WidgetType::Button | WidgetType::TextInput | WidgetType::PickList, Prop::PadY) => {
            Value::Space(SpaceStep::Xs)
        }
        (WidgetType::Button | WidgetType::TextInput | WidgetType::PickList, Prop::PadX) => {
            Value::Space(SpaceStep::Sm)
        }
        (
            WidgetType::Button
            | WidgetType::TextInput
            | WidgetType::PickList
            | WidgetType::Checkbox
            | WidgetType::DataTable,
            Prop::TextSize,
        ) => Value::Type(TypeStep::Body),
        (WidgetType::Text, Prop::TextSize) if place.button.is_none() => {
            Value::Type(TypeStep::Body)
        }
        _ => return None,
    };

    Some(Auto {
        value,
        from: system.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_structures::widget_hierarchy::WidgetHierarchy;
    use crate::design_system::RoleId;

    struct Tree {
        view: WidgetHierarchy,
        design: Design,
    }

    impl Tree {
        fn new() -> Self {
            Self {
                view: WidgetHierarchy::new(WidgetType::Container),
                design: Design::default(),
            }
        }

        fn add(&mut self, parent: WidgetId, kind: WidgetType) -> WidgetId {
            self.view.add_child(parent, kind).unwrap()
        }

        fn section(&mut self, parent: WidgetId, role: &str) -> (WidgetId, WidgetId) {
            let container = self.add(parent, WidgetType::Container);
            self.widget(container).design.role = Some(RoleId(role.to_string()));
            (container, self.add(container, WidgetType::Row))
        }

        fn widget(&mut self, id: WidgetId) -> &mut Widget {
            self.view.get_widget_by_id_mut(id).unwrap()
        }

        fn look(&self, id: WidgetId) -> Look {
            Looks::resolve(self.view.root(), &self.design)
                .look(self.view.get_widget_by_id(id).unwrap())
        }
    }

    #[test]
    fn a_button_takes_the_look_of_the_section_it_is_moved_to() {
        let mut tree = Tree::new();
        let column = tree.add(WidgetId(0), WidgetType::Column);
        let (_, card) = tree.section(column, "card");
        let (_, toolbar) = tree.section(column, "toolbar");
        let button = tree.add(card, WidgetType::Button);

        assert_eq!(tree.look(button).style.as_deref(), Some("Secondary"));
        tree.widget(button).design.lead = true;
        assert_eq!(tree.look(button).style.as_deref(), Some("Primary"));

        tree.view.move_widget(button, toolbar, 0).unwrap();
        assert_eq!(tree.look(button).style.as_deref(), Some("Background"));
        // Moving it wrote nothing down.
        assert!(tree.widget(button).properties.custom_style_name.is_none());
    }

    #[test]
    fn a_text_input_takes_the_look_of_the_section_it_is_moved_to() {
        for system in DesignSystem::ALL {
            let mut tree = Tree::new();
            tree.design.system = system;
            let column = tree.add(WidgetId(0), WidgetType::Column);
            let (_, card) = tree.section(column, "card");
            let (_, dialog) = tree.section(column, "dialog");
            let input = tree.add(card, WidgetType::TextInput);

            let in_card = tree.look(input);
            tree.view.move_widget(input, dialog, 0).unwrap();
            let in_dialog = tree.look(input);

            assert!(in_card.padding.top < in_dialog.padding.top, "{system}");
            assert!(in_card.text_size < in_dialog.text_size, "{system}");
        }
    }

    #[test]
    fn without_roles_a_widget_is_what_its_properties_say() {
        let mut tree = Tree::new();
        let column = tree.add(WidgetId(0), WidgetType::Column);
        let button = tree.add(column, WidgetType::Button);

        assert_eq!(tree.look(button), Look::own(tree.view.get_widget_by_id(button).unwrap()));
    }

    #[test]
    fn a_step_moves_everything_that_uses_it() {
        let mut tree = Tree::new();
        let column = tree.add(WidgetId(0), WidgetType::Column);
        let (card, _) = tree.section(column, "card");

        assert_eq!(tree.look(card).padding, Padding::new(15.0));
        tree.design.iced.spacing.insert(SpaceStep::Md, 18.0);
        assert_eq!(tree.look(card).padding, Padding::new(18.0));
    }

    #[test]
    fn a_plain_container_leaves_the_section_in_charge() {
        let mut tree = Tree::new();
        let column = tree.add(WidgetId(0), WidgetType::Column);
        let (_, card) = tree.section(column, "card");
        let wrapper = tree.add(card, WidgetType::Container);
        let text = tree.add(wrapper, WidgetType::Text);

        assert_eq!(tree.look(text).text_size, 14.0);
        assert_eq!(tree.look(wrapper).padding, Padding::ZERO);
    }

    #[test]
    fn a_label_follows_its_button() {
        let mut tree = Tree::new();
        let column = tree.add(WidgetId(0), WidgetType::Column);
        let (_, card) = tree.section(column, "card");
        let button = tree.add(card, WidgetType::Button);
        let label = tree.add(button, WidgetType::Text);

        assert_eq!(tree.look(label).style, None);
        assert_eq!(tree.look(label).text_size, 16.0);
    }

    #[test]
    fn a_section_that_scrolls_does_not_fill() {
        let mut tree = Tree::new();
        let column = tree.add(WidgetId(0), WidgetType::Column);
        let scrollable = tree.add(column, WidgetType::Scrollable);
        let (page, _) = tree.section(scrollable, "page");

        assert_eq!(tree.look(page).height, Length::Fit);
        assert_eq!(tree.look(page).width, Length::Fill);
    }

    #[test]
    fn a_scrollable_can_be_a_section() {
        let mut tree = Tree::new();
        let column = tree.add(WidgetId(0), WidgetType::Column);
        let (card, _) = tree.section(column, "card");
        let scrollable = tree.add(column, WidgetType::Scrollable);
        let inner = tree.add(scrollable, WidgetType::Column);
        let label = tree.add(inner, WidgetType::Text);
        assert!(!Looks::resolve(tree.view.root(), &tree.design).in_section(label));

        tree.widget(scrollable).design.role = Some(RoleId("card".to_string()));

        let (scrollable, card) = (tree.look(scrollable), tree.look(card));
        assert!(scrollable.style.is_some());
        assert_eq!(scrollable.style, card.style);
        assert_eq!(scrollable.padding, card.padding);
        assert!(Looks::resolve(tree.view.root(), &tree.design).in_section(label));
    }

    #[test]
    fn an_edit_starts_from_what_is_on_screen() {
        use crate::data_structures::properties::messages::PropertyChange;

        let mut tree = Tree::new();
        let column = tree.add(WidgetId(0), WidgetType::Column);
        let (bar, _) = tree.section(column, "toolbar");

        tree.view.refresh_looks(&tree.design);
        tree.view.apply_property_change(
            bar,
            PropertyChange::PaddingVertical(40.0),
            &crate::enum_builder::TypeSystem::new(),
        );

        let look = tree.look(bar);
        assert_eq!(look.padding, Padding::from([40.0, 15.0]));
        assert_eq!(look.padding_mode, PaddingMode::Symmetric);
        // Only what was touched is this widget's own.
        assert_eq!(
            tree.widget(bar).design.overrides.keys().copied().collect::<Vec<_>>(),
            [Prop::PadY]
        );

        tree.widget(bar).design.overrides.clear();
        assert_eq!(tree.look(bar).padding, Padding::from([10.0, 15.0]));
        assert_eq!(tree.look(bar).width, Length::Fill);
    }
}
