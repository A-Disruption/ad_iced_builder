//! Compiles generated projects, rather than reading them for strings.
//!
//! The other tests say a project contains what it should. Only `rustc` can say
//! it builds, and iced's master moves often enough that the two come apart.
//!
//! This needs the git checkouts the builder already has and takes a while the
//! first time, so it is left out of a plain `cargo test`:
//!
//! ```text
//! cargo test generated_projects_compile -- --ignored --nocapture
//! ```

use super::CodeGeneratorV2;
use super::tests as fixtures;
use crate::action_system::flow::{
    AppFlow, Change, Destination, EventRow, FieldRef, FieldSource, Is, ItemChange, Keys, NodeKind,
    TRIGGER, Test, Trigger, Value as From, Which,
};
use crate::data_structures::types::type_implementations::{
    OverlayPosition, SnackbarCorner, ContainerAlignX, ContainerSizingMode, DataTableColumn, DataTableSelection, FontType,
};
use crate::data_structures::types::types::{AppView, Widget, WidgetId, WidgetType};
use crate::database::exported::{Exported, starting_text};
use crate::database::test_db::{Starting, TestDatabase};
use crate::design_system::{Design, DesignSystem, Prop, TypeStep, Value, Weight};
use crate::action_system::custom_state::CustomStateField;
use crate::enum_builder::{FieldType, TypeSystem};
use crate::views::theme_and_stylefn_builder::{
    CustomThemes, EditingStatus, Message as StyleMessage, StatusColorField, ThemePaneEnum,
};
use crate::{Window, WindowEnum};
use iced::{Color, Length};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

const FLAGS: &str = "-Adead_code -Cdebuginfo=0";

pub(crate) type Files = HashMap<String, String>;

/// Every project the check compiles.
fn projects() -> Vec<(&'static str, Files)> {
    vec![
        ("icons", fixtures::generate_icon_project()),
        ("data_table", fixtures::generate_data_table_project(false)),
        (
            "data_table_reorderable",
            fixtures::generate_data_table_project(true),
        ),
        ("material", fixtures::generate_material_project()),
        ("menu", fixtures::generate_menu_project()),
        ("title_bar", fixtures::generate_title_bar_project()),
        ("lengths", fixtures::generate_length_project()),
        ("plain", fixtures::generate_project(false)),
        ("native_frame", fixtures::generate_project(true)),
        ("gallery", gallery_project()),
        ("styled", styled_project()),
        ("names", names_project()),
        ("flows", flows_project()),
        ("events", events_project()),
        ("orders", orders_project()),
        ("old_save", old_project()),
        ("roles_iced", roles_project(DesignSystem::Iced)),
        ("roles_moonveil", roles_project(DesignSystem::Moonveil)),
        ("hosted_moonveil", hosted_project()),
        ("moonveils", moonveils_app().files()),
        ("spinners", spinners_project()),
        ("over_moonveil", over_page_app(DesignSystem::Moonveil).files()),
        ("over_iced", over_page_app(DesignSystem::Iced).files()),
        ("actions", actions_app().files()),
        ("shown", shown_app().files()),
        ("lists", lists_app().files()),
        ("order_app", order_app().files()),
        ("kept_app", kept_app().files()),
        ("order_screen", order_screen().files()),
        ("books", books_app().files()),
        ("hours", hours_app(DesignSystem::Iced).files()),
        ("hours_moonveil", hours_app(DesignSystem::Moonveil).files()),
        ("own_templates", own_templates_app().files()),
        ("made_rows", made_rows_app().files()),
        ("fields_iced", made_pages(true, DesignSystem::Iced).files()),
        ("fields_moonveil", made_pages(true, DesignSystem::Moonveil).files()),
        ("templates_iced", templates_app(DesignSystem::Iced).files()),
        ("templates_moonveil", templates_app(DesignSystem::Moonveil).files()),
    ]
}

pub(crate) fn generate(
    views: BTreeMap<uuid::Uuid, AppView>,
    type_system: &TypeSystem,
    styles: &CustomThemes,
) -> Files {
    generate_with_flows(views, type_system, styles, &[])
}

fn generate_with_flows(
    views: BTreeMap<uuid::Uuid, AppView>,
    type_system: &TypeSystem,
    styles: &CustomThemes,
    flows: &[AppFlow],
) -> Files {
    let windows = BTreeMap::from([(
        iced::window::Id::unique(),
        Window::new(iced::window::Id::unique(), WindowEnum::Visualizer),
    )]);
    let theme = iced::Theme::Dark;
    crate::project_file::tests::check_parts(&views, type_system, flows, &Design::default(), styles);

    CodeGeneratorV2::new(&views, &windows, &theme, type_system, flows)
        .generate_project_structure(styles)
}

pub(crate) fn add(view: &mut AppView, parent: WidgetId, kind: WidgetType) -> WidgetId {
    view.hierarchy
        .add_child(parent, kind)
        .unwrap_or_else(|error| panic!("{kind:?}: {error}"))
}

/// One of every widget, with the content and sizes a user would give them.
fn gallery_project() -> Files {
    generate(
        gallery_views().into_iter().map(|view| (view.id, view)).collect(),
        &TypeSystem::new(),
        &CustomThemes::new(&iced::Theme::Dark),
    )
}

/// Every widget that reports anything, with everything it can report switched
/// on, once with a name and once without.
pub(crate) fn events_view(types: &TypeSystem, order: &FieldType, status: &FieldType) -> AppView {
    let FieldType::CustomStruct(order) = order else { unreachable!() };
    let FieldType::CustomEnum(status) = status else { unreachable!() };
    let mut view = AppView::with_id(uuid::Uuid::new_v4(), "Main View".to_string(), 0);
    let root = view.hierarchy.root().id;
    let column = add(&mut view, root, WidgetType::Column);
    for named in [false, true] {
        for kind in [
            WidgetType::Button,
            WidgetType::TextEditor,
            WidgetType::TextInput,
            WidgetType::Checkbox,
            WidgetType::Radio,
            WidgetType::Slider,
            WidgetType::VerticalSlider,
            WidgetType::Split,
            WidgetType::PaneGrid,
            WidgetType::RichText,
            WidgetType::Toggler,
            WidgetType::Alert,
            WidgetType::Dialog,
            WidgetType::Drawer,
            WidgetType::Snackbar,
            WidgetType::TabBar,
            WidgetType::PickList,
            WidgetType::ComboBox,
            WidgetType::Markdown,
            WidgetType::MouseArea,
            WidgetType::Popover,
            WidgetType::Menu,
            WidgetType::Layer,
            WidgetType::DatePicker,
            WidgetType::Sensor,
            WidgetType::DataTable,
        ] {
            let id = add(&mut view, column, kind);
            let props = &mut view.hierarchy.get_widget_by_id_mut(id).unwrap().properties;
            if named {
                props.widget_name = format!("my {kind:?}");
            }
            props.button_on_press_enabled = true;
            props.text_input_on_submit = true;
            props.text_input_on_paste = true;
            props.text_input_value = "He said \"hi\" \\ and left".to_string();
            props.date_picker_show_time = named;
            props.combobox_use_on_input = true;
            props.combobox_use_on_option_hovered = true;
            props.combobox_use_on_open = true;
            props.combobox_use_on_close = true;
            props.snackbar_action = "Undo".to_string();
            if matches!(kind, WidgetType::ComboBox | WidgetType::TabBar) && named {
                props.referenced_enum = Some(*status);
            }
            props.sensor_on_show = true;
            props.sensor_on_resize = true;
            props.sensor_on_hide = true;
            props.mousearea_on_press = true;
            props.mousearea_on_release = true;
            props.mousearea_on_double_click = true;
            props.mousearea_on_right_press = true;
            props.mousearea_on_right_release = true;
            props.mousearea_on_middle_press = true;
            props.mousearea_on_middle_release = true;
            props.mousearea_on_scroll = true;
            props.mousearea_on_enter = true;
            props.mousearea_on_move = true;
            props.mousearea_on_exit = true;
            if kind == WidgetType::RichText {
                linked_pieces(&mut view, id);
                continue;
            }
            if kind == WidgetType::DataTable {
                props.data_table_referenced_struct = Some(*order);
                props.data_table_columns = types.structs[order]
                    .fields
                    .iter()
                    .map(|field| DataTableColumn::new(field.name.clone()))
                    .collect();
                props.data_table_row_selection = DataTableSelection::Multiple;
                props.data_table_column_selection = DataTableSelection::Multiple;
                props.data_table_cell_selection = DataTableSelection::Multiple;
                props.data_table_sorting = true;
                props.data_table_on_copy = true;
                props.data_table_on_right_click = true;
                props.data_table_reorderable = true;
            }
        }
    }
    filled_menu(&mut view, column);
    view.hierarchy.refresh_looks(&Design::default());
    view
}

fn events_project() -> Files {
    let (types, order, status) = order_types();
    let view = events_view(&types, &order, &status);
    generate(
        BTreeMap::from([(view.id, view)]),
        &types,
        &CustomThemes::new(&iced::Theme::Dark),
    )
}

fn gallery_views() -> Vec<AppView> {
    let main_id = uuid::Uuid::new_v4();
    let side_id = uuid::Uuid::new_v4();

    let mut side = AppView::with_id(side_id, "Side Panel".to_string(), 1);
    side.is_main = false;
    let root = side.hierarchy.root().id;
    let column = add(&mut side, root, WidgetType::Column);
    add(&mut side, column, WidgetType::Button);
    add(&mut side, column, WidgetType::Text);

    let mut main = AppView::with_id(main_id, "Main View".to_string(), 0);
    let root = main.hierarchy.root().id;
    let column = add(&mut main, root, WidgetType::Column);

    // `Table` and `DataTable` draw a struct, and have projects of their own.
    for kind in [
        WidgetType::Container,
        WidgetType::Scrollable,
        WidgetType::Row,
        WidgetType::Column,
        WidgetType::Button,
        WidgetType::Text,
        WidgetType::TextEditor,
        WidgetType::TextInput,
        WidgetType::Checkbox,
        WidgetType::Radio,
        WidgetType::Slider,
        WidgetType::VerticalSlider,
        WidgetType::ProgressBar,
        WidgetType::Badge,
        WidgetType::Alert,
        WidgetType::Spinner,
        WidgetType::Dialog,
        WidgetType::Drawer,
        WidgetType::Snackbar,
        WidgetType::TabBar,
        WidgetType::Toggler,
        WidgetType::PickList,
        WidgetType::Space,
        WidgetType::Rule,
        WidgetType::Image,
        WidgetType::Svg,
        WidgetType::Tooltip,
        WidgetType::ComboBox,
        WidgetType::Markdown,
        WidgetType::MouseArea,
        WidgetType::QRCode,
        WidgetType::Stack,
        WidgetType::Collapsible,
        WidgetType::CollapsibleGroup,
        WidgetType::Popover,
        WidgetType::Menu,
        WidgetType::Layer,
        WidgetType::Toast,
        WidgetType::DatePicker,
        WidgetType::Split,
        WidgetType::PaneGrid,
        WidgetType::Float,
        WidgetType::RichText,
        WidgetType::ImageViewer,
        WidgetType::Hover,
        WidgetType::Sticky,
        WidgetType::Opaque,
        WidgetType::Responsive,
        WidgetType::Sensor,
        WidgetType::Themer,
        WidgetType::Grid,
        WidgetType::Pin,
        WidgetType::ViewReference,
        WidgetType::Icon,
    ] {
        let id = add(&mut main, column, kind);
        let props = &mut main
            .hierarchy
            .get_widget_by_id_mut(id)
            .expect("just added")
            .properties;

        // Quotes, a backslash and a line break: everything a string literal
        // has to escape.
        let awkward = "He said \"hi\" \\ and\nleft".to_string();
        props.text_content = awkward.clone();
        props.checkbox_label = awkward.clone();
        props.alert_description = awkward.clone();
        props.overlay_title = awkward.clone();
        props.snackbar_messages = vec![awkward.clone()];
        props.snackbar_action = awkward.clone();
        props.toggler_label = awkward.clone();
        props.text_input_placeholder = awkward.clone();
        props.combobox_placeholder = awkward.clone();
        props.tooltip_text = awkward.clone();
        props.collapsible_title = awkward.clone();
        props.overlay_title = awkward;

        props.max_width = Some(320.0);

        if kind == WidgetType::ViewReference {
            props.referenced_view_id = Some(side_id);
        }
    }

    // Text with every setting it has.
    let id = add(&mut main, column, WidgetType::Text);
    let props = &mut main
        .hierarchy
        .get_widget_by_id_mut(id)
        .expect("just added")
        .properties;
    props.text_color = Color::from_rgb(0.2, 0.4, 0.6);
    props.font = FontType::Monospace;
    props.line_height = iced::widget::text::LineHeight::Absolute(20.0.into());
    props.wrap = iced::widget::text::Wrapping::Glyph;
    props.shaping = iced::widget::text::Shaping::Advanced;
    props.text_align_x = iced::widget::text::Alignment::Center;
    props.text_align_y = iced::alignment::Vertical::Center;

    // A centered, bounded container around a relative-line-height text.
    let id = add(&mut main, column, WidgetType::Container);
    let props = &mut main
        .hierarchy
        .get_widget_by_id_mut(id)
        .expect("just added")
        .properties;
    props.container_sizing_mode = ContainerSizingMode::CenterX;
    props.container_center_length = Length::Fill;
    props.max_width = Some(480.0);
    props.max_height = Some(200.0);
    props.align_x = ContainerAlignX::Center;
    let id = add(&mut main, id, WidgetType::Text);
    main.hierarchy
        .get_widget_by_id_mut(id)
        .expect("just added")
        .properties
        .line_height = iced::widget::text::LineHeight::Relative(2.0);

    vec![main, side]
}

/// A combo box's own style is for its field and its menu, and a menu style
/// goes before it.
#[test]
fn a_combo_box_wears_its_own_style() {
    let mut styles = CustomThemes::new(&iced::Theme::Dark);
    for pane in [ThemePaneEnum::Combobox, ThemePaneEnum::TextInput, ThemePaneEnum::Menu] {
        let _ = styles.update(StyleMessage::ChangeView(pane));
        let _ = styles.update(StyleMessage::UpdateStyleName("Mine".to_string()));
        let _ = styles.update(StyleMessage::SaveStyle);
    }
    let code = |menu: Option<&str>| {
        let mut view = AppView::with_id(uuid::Uuid::new_v4(), "Main View".to_string(), 0);
        let root = view.hierarchy.root().id;
        let column = add(&mut view, root, WidgetType::Column);
        let id = add(&mut view, column, WidgetType::ComboBox);
        let properties = &mut view.hierarchy.get_widget_by_id_mut(id).unwrap().properties;
        properties.custom_style_name = Some("Mine".to_string());
        properties.menu_style_name = menu.map(str::to_string);
        let files = generate(BTreeMap::from([(view.id, view)]), &TypeSystem::new(), &styles);
        files.iter().find(|(name, _)| name.ends_with("main.rs")).unwrap().1.clone()
    };
    let whole = code(None);
    assert!(whole.contains("styles::combo_box::mine_input_style"), "{whole}");
    assert!(whole.contains("styles::combo_box::mine_menu_style"), "{whole}");
    let split = code(Some("Mine"));
    assert!(split.contains("styles::combo_box::mine_input_style"), "{split}");
    assert!(split.contains("styles::menu::mine"), "{split}");
}

/// Styles of the widgets that are not iced's own are worn by them, and the
/// menu of a pick list looks like the pick list.
#[test]
fn every_widget_wears_its_style() {
    let files = styled_project();
    let code = files.iter().find(|(name, _)| name.ends_with("main.rs")).unwrap().1;
    for style in [
        "pick_list::my_brand_menu",
        "collapsible::my_brand",
        "pane_grid::my_brand",
        "popover::my_brand",
        "menu_widget::my_brand",
        "layer::my_brand",
        "toast::my_brand",
    ] {
        assert!(code.contains(&format!("styles::{style}")), "{style}\n{code}");
    }
}

/// A menu with a row of every kind, and one that opens another menu.
fn filled_menu(view: &mut AppView, parent: WidgetId) {
    use crate::data_structures::types::type_implementations::{MenuCheckSide, MenuItemKind};

    let menu = add(view, parent, WidgetType::Menu);
    view.hierarchy.get_widget_by_id_mut(menu).unwrap().properties.menu_icon_side = MenuCheckSide::Trailing;
    add(view, menu, WidgetType::Button);
    for kind in [
        WidgetType::Button,
        WidgetType::Checkbox,
        WidgetType::Rule,
        WidgetType::Toggler,
        WidgetType::Radio,
        WidgetType::Text,
    ] {
        let row = add(view, menu, kind);
        view.hierarchy.get_widget_by_id_mut(row).unwrap().properties.menu_item_icon_enabled = true;
    }
    let shown = add(view, menu, WidgetType::Button);
    add(view, shown, WidgetType::Text);
    let more = add(view, menu, WidgetType::Button);
    let props = &mut view.hierarchy.get_widget_by_id_mut(more).unwrap().properties;
    props.menu_item_kind = MenuItemKind::Submenu;
    props.text_content = "More \"of\" these".to_string();
    for kind in [WidgetType::Button, WidgetType::Toggler, WidgetType::Button] {
        add(view, more, kind);
    }
}

/// Pieces with every look, and a link.
fn linked_pieces(view: &mut AppView, text: WidgetId) {
    for at in 0..5 {
        let piece = add(view, text, WidgetType::Text);
        let props = &mut view.hierarchy.get_widget_by_id_mut(piece).expect("just added").properties;
        props.text_content = ["Read ", "the \"guide\"", " or ", "code", " again"][at].to_string();
        props.italic = at == 0;
        props.underline = at == 1;
        props.strikethrough = at == 2;
        if at == 1 {
            props.link = "guide".to_string();
            props.text_color = Color::from_rgb(0.2, 0.6, 0.9);
        }
        if at == 3 {
            props.font = FontType::Monospace;
        }
        if at == 4 {
            let design = &mut view.hierarchy.get_widget_by_id_mut(piece).expect("just added").design;
            for prop in [Prop::Style, Prop::MoonStyle] {
                design.overrides.insert(prop, Value::style("Danger"));
            }
        }
    }
}

/// Three panes, of which two have a title.
fn titled_panes(view: &mut AppView, grid: WidgetId) {
    for (kind, title) in [
        (WidgetType::Checkbox, "The \"first\""),
        (WidgetType::Text, ""),
        (WidgetType::Button, "Last"),
    ] {
        let pane = add(view, grid, kind);
        let widget = view.hierarchy.get_widget_by_id_mut(pane).expect("just added");
        widget.properties.pane_title = title.to_string();
    }
}

/// Every kind of custom style, on every widget that takes one.
fn styled_project() -> Files {
    let mut styles = CustomThemes::new(&iced::Theme::Dark);

    let view_id = uuid::Uuid::new_v4();
    let mut view = AppView::with_id(view_id, "Main View".to_string(), 0);
    let root = view.hierarchy.root().id;
    let column = add(&mut view, root, WidgetType::Column);

    for (pane, kinds) in [
        (
            ThemePaneEnum::Button,
            &[WidgetType::Button, WidgetType::DatePicker][..],
        ),
        (ThemePaneEnum::Checkbox, &[WidgetType::Checkbox]),
        (ThemePaneEnum::Combobox, &[WidgetType::ComboBox]),
        (ThemePaneEnum::Container, &[WidgetType::Container, WidgetType::Scrollable]),
        (ThemePaneEnum::Picklist, &[WidgetType::PickList]),
        (ThemePaneEnum::Progressbar, &[WidgetType::ProgressBar]),
        (ThemePaneEnum::Radio, &[WidgetType::Radio]),
        (ThemePaneEnum::Rule, &[WidgetType::Rule]),
        (
            ThemePaneEnum::Slider,
            &[WidgetType::Slider, WidgetType::VerticalSlider],
        ),
        (ThemePaneEnum::TextEditor, &[WidgetType::TextEditor]),
        (ThemePaneEnum::TextInput, &[WidgetType::TextInput]),
        (ThemePaneEnum::Toggler, &[WidgetType::Toggler]),
        (ThemePaneEnum::Menu, &[]),
        (ThemePaneEnum::Panegrid, &[WidgetType::PaneGrid]),
        (ThemePaneEnum::Collapsible, &[WidgetType::Collapsible]),
        (ThemePaneEnum::Popover, &[WidgetType::Popover]),
        (ThemePaneEnum::MenuWidget, &[WidgetType::Menu]),
        (ThemePaneEnum::Layer, &[WidgetType::Layer]),
        (ThemePaneEnum::Toast, &[WidgetType::Toast]),
    ] {
        let _ = styles.update(StyleMessage::ChangeView(pane));
        let _ = styles.update(StyleMessage::UpdateStyleName("My Brand".to_string()));
        let _ = styles.update(StyleMessage::SaveStyle);

        // The same again with everything a style can carry.
        let _ = styles.update(StyleMessage::UpdateStyleName("Every Setting".to_string()));
        let _ = styles.update(StyleMessage::UpdateShadowEnabled(true));
        let _ = styles.update(StyleMessage::UpdateBorderRadiusTopLeft(9.0));
        for status in [
            EditingStatus::Hovered,
            EditingStatus::Pressed,
            EditingStatus::Disabled,
            EditingStatus::Focused,
        ] {
            for field in [
                StatusColorField::Text,
                StatusColorField::Background,
                StatusColorField::Border,
                StatusColorField::Icon,
            ] {
                let _ = styles.update(StyleMessage::UpdateStatusColor {
                    status,
                    field,
                    color: Color::WHITE,
                    source: Some("theme.palette().danger.base.color".to_string()),
                });
            }
        }
        let _ = styles.update(StyleMessage::SaveStyle);

        for &kind in kinds {
            let id = add(&mut view, column, kind);
            if kind == WidgetType::PaneGrid {
                titled_panes(&mut view, id);
            }
            let widget = view.hierarchy.get_widget_by_id_mut(id).expect("just added");
            let is_overlay = matches!(
                kind,
                WidgetType::Popover | WidgetType::Menu | WidgetType::Layer | WidgetType::Toast
            );
            *match is_overlay {
                true => &mut widget.properties.overlay_style_name,
                false => &mut widget.properties.custom_style_name,
            } = Some("My Brand".to_string());
        }
    }

    generate(
        BTreeMap::from([(view_id, view)]),
        &TypeSystem::new(),
        &styles,
    )
}

/// Widgets of different kinds that share a name, and a name that looks like a
/// numbered one.
fn names_project() -> Files {
    let view_id = uuid::Uuid::new_v4();
    let mut view = AppView::with_id(view_id, "Main View".to_string(), 0);
    let root = view.hierarchy.root().id;
    let column = add(&mut view, root, WidgetType::Column);
    for (kind, name) in [
        (WidgetType::Text, "Status"),
        (WidgetType::TextInput, "Status"),
        (WidgetType::PickList, "Status"),
        (WidgetType::Checkbox, "Status"),
        (WidgetType::Button, "Status"),
        (WidgetType::Button, "Status 2"),
        (WidgetType::Button, ""),
        (WidgetType::Button, "Button"),
    ] {
        let id = add(&mut view, column, kind);
        view.hierarchy.get_widget_by_id_mut(id).unwrap().properties.widget_name = name.to_string();
    }

    generate(
        BTreeMap::from([(view_id, view)]),
        &TypeSystem::new(),
        &CustomThemes::new(&iced::Theme::Dark),
    )
}

/// Every trigger that fires without a widget.
fn flows_project() -> Files {
    let view_id = uuid::Uuid::new_v4();
    let mut view = AppView::with_id(view_id, "Main View".to_string(), 0);
    let mut field = CustomStateField::new("count".to_string());
    field.field_type = FieldType::I32;
    let count = FieldRef { view: view_id, source: FieldSource::Own(field.id), path: Vec::new() };
    view.custom_state.push(field);

    let flows = [
        ("Tick", Trigger::Timer { interval_ms: 1000 }),
        ("Save", Trigger::Keys(Keys { ctrl: true, shift: true, alt: false, key: "s".into() })),
        ("Send", Trigger::Keys(Keys { key: "enter".into(), ..Keys::default() })),
        ("Begin", Trigger::Start),
    ]
    .map(|(name, trigger)| {
        let mut flow = AppFlow::new(name, trigger);
        let change = Change { field: Some(count.clone()), value: From::Formula("self.count + 1".into()) };
        flow.then(TRIGGER, 0, NodeKind::Set(vec![change]));
        flow
    });

    generate_with_flows(
        BTreeMap::from([(view_id, view)]),
        &TypeSystem::new(),
        &CustomThemes::new(&iced::Theme::Dark),
        &flows,
    )
}

/// Every role, holding a title, a line of text, both kinds of button, a button
/// with a label of its own, and a widget that decides something for itself.
/// The order screen's types: every kind of type there is, in state, in structs
/// and carried by an enum.
pub(crate) fn order_types() -> (TypeSystem, FieldType, FieldType) {
    let mut types = TypeSystem::new();
    let list = |inner| FieldType::Vec(Box::new(inner));
    let maybe = |inner| FieldType::Option(Box::new(inner));

    let item = types.add_struct("Item".to_string()).unwrap();
    let status = types
        .add_enum("Status".to_string(), vec!["Open".to_string(), "Paid".to_string()])
        .unwrap();
    let paid = types.enums[&status].variants[1].id;
    let order = types.add_struct("Order".to_string()).unwrap();

    for (name, field_type) in [
        ("name", FieldType::String),
        ("price", FieldType::Decimal),
        ("parts", list(FieldType::CustomStruct(item))),
    ] {
        types.add_struct_field(item, name.to_string(), field_type).unwrap();
    }
    for (name, field_type) in [
        ("on", FieldType::Date),
        ("receipt", maybe(FieldType::CustomStruct(item))),
    ] {
        types
            .add_variant_field(status, paid, name.to_string(), field_type)
            .unwrap();
    }
    for (name, field_type) in [
        ("id", FieldType::Uuid),
        ("customer", FieldType::String),
        ("total", FieldType::Decimal),
        ("rush", FieldType::Bool),
        ("due", maybe(FieldType::Date)),
        ("placed", FieldType::DateTime),
        ("note", maybe(FieldType::String)),
        ("status", FieldType::CustomEnum(status)),
        ("items", list(FieldType::CustomStruct(item))),
    ] {
        types.add_struct_field(order, name.to_string(), field_type).unwrap();
    }

    (types, FieldType::CustomStruct(order), FieldType::CustomEnum(status))
}

/// State and both tables over the order screen's types.
/// A file from an older builder, through loading and out the other side.
fn old_project() -> Files {
    let mut app = crate::saved_before_the_schema_page();
    for view in app.views.values_mut() {
        // The one it is generated with.
        view.hierarchy.refresh_looks(&Design::default());
    }

    generate(app.views, &app.type_system, &app.custom_styles)
}

fn orders_project() -> Files {
    let (types, order, status) = order_types();
    let FieldType::CustomStruct(order_id) = order else {
        unreachable!()
    };

    let mut view = AppView::with_id(uuid::Uuid::new_v4(), "Main View".to_string(), 0);
    for (name, field_type) in [
        ("orders", FieldType::Vec(Box::new(order.clone()))),
        ("selected", FieldType::Option(Box::new(order.clone()))),
        ("draft", order),
        ("filter", status),
    ] {
        let mut field = CustomStateField::new(name.to_string());
        field.field_type = field_type;
        view.custom_state.push(field);
    }

    let root = view.hierarchy.root().id;
    let column = add(&mut view, root, WidgetType::Column);
    let table = add(&mut view, column, WidgetType::Table);
    let grid = add(&mut view, column, WidgetType::DataTable);
    let table = view.hierarchy.get_widget_by_id_mut(table).unwrap();
    table.properties.table_referenced_struct = Some(order_id);
    let grid = view.hierarchy.get_widget_by_id_mut(grid).unwrap();
    grid.properties.data_table_referenced_struct = Some(order_id);
    grid.properties.data_table_columns = types.structs[&order_id]
        .fields
        .iter()
        .map(|field| DataTableColumn::new(field.name.clone()))
        .collect();

    generate(
        BTreeMap::from([(view.id, view)]),
        &types,
        &CustomThemes::new(&iced::Theme::Dark),
    )
}

pub(crate) fn roles_view(design: &Design) -> AppView {
    let mut view = AppView::with_id(uuid::Uuid::new_v4(), "Main View".to_string(), 0);
    let root = view.hierarchy.root().id;
    let column = add(&mut view, root, WidgetType::Column);

    fn set(view: &mut AppView, id: WidgetId, edit: impl FnOnce(&mut Widget)) {
        edit(view.hierarchy.get_widget_by_id_mut(id).expect("just added"));
    }

    for (index, role) in design.current().roles.iter().enumerate() {
        // The last one scrolls, which is the other thing that can have a role.
        let is_last = index + 1 == design.current().roles.len();
        let kind = if is_last { WidgetType::Scrollable } else { WidgetType::Container };
        let section = add(&mut view, column, kind);
        set(&mut view, section, |widget| {
            widget.design.role = Some(role.id.clone());
            // Five sections share one window, so none may take all of it.
            widget.design.overrides.insert(Prop::Height, Value::Fit);
        });

        // One of each, so `Align` is seen on both.
        let kind = if index % 2 == 0 { WidgetType::Row } else { WidgetType::Column };
        let inner = add(&mut view, section, kind);

        let title = add(&mut view, inner, WidgetType::Text);
        set(&mut view, title, |widget| {
            widget.design.lead = true;
            widget.design.overrides.insert(Prop::Weight, Value::Weight(Weight::Bold));
            widget.properties.text_content = role.name.clone();
        });
        add(&mut view, inner, WidgetType::Text);

        let main = add(&mut view, inner, WidgetType::Button);
        set(&mut view, main, |widget| widget.design.lead = true);
        add(&mut view, inner, WidgetType::Button);

        let labelled = add(&mut view, inner, WidgetType::Button);
        set(&mut view, labelled, |widget| {
            widget.design.overrides.insert(Prop::TextSize, Value::Type(TypeStep::Title));
            widget.design.overrides.insert(Prop::PadY, Value::Px(9.0));
        });
        add(&mut view, labelled, WidgetType::Text);

        // The fields a form is made of, and a line between.
        let fields = add(&mut view, inner, WidgetType::Column);
        add(&mut view, fields, WidgetType::TextInput);
        let choice = add(&mut view, fields, WidgetType::PickList);
        set(&mut view, choice, |widget| {
            widget.properties.picklist_options = vec!["First".into(), "Second".into()];
        });
        let checked = add(&mut view, fields, WidgetType::Checkbox);
        set(&mut view, checked, |widget| widget.properties.checkbox_checked = true);
        add(&mut view, fields, WidgetType::Rule);
        let icon = add(&mut view, fields, WidgetType::TextInput);
        set(&mut view, icon, |widget| {
            widget.properties.text_input_icon_enabled = true;
            widget.design.overrides.insert(Prop::Width, Value::Px(200.0));
        });
    }

    // Panes with a look from the page around them, and one of their own.
    let page = design.current().roles[0].id.clone();
    let section = add(&mut view, column, WidgetType::Container);
    set(&mut view, section, |widget| widget.design.role = Some(page));
    let row = add(&mut view, section, WidgetType::Row);
    let grid = add(&mut view, row, WidgetType::PaneGrid);
    titled_panes(&mut view, grid);
    let plain = add(&mut view, row, WidgetType::PaneGrid);
    add(&mut view, plain, WidgetType::Text);
    add(&mut view, plain, WidgetType::Rule);
    let own = add(&mut view, row, WidgetType::PaneGrid);
    let text = add(&mut view, row, WidgetType::RichText);
    linked_pieces(&mut view, text);
    for kind in [WidgetType::Hover, WidgetType::Sticky, WidgetType::Opaque] {
        let around = add(&mut view, row, kind);
        add(&mut view, around, WidgetType::Button);
        if kind == WidgetType::Hover {
            add(&mut view, around, WidgetType::Text);
        }
    }
    let (prop, style) = match design.system {
        DesignSystem::Iced => (Prop::Style, "Background"),
        DesignSystem::Moonveil => (Prop::MoonStyle, "Raised, floating"),
    };
    set(&mut view, own, |widget| {
        widget.design.overrides.insert(prop, Value::style(style));
    });

    view.hierarchy.refresh_looks(design);
    view
}

fn roles_project(system: DesignSystem) -> Files {
    let design = Design { system, ..Design::default() };
    let view = roles_view(&design);

    in_design(&design, vec![view], &BTreeMap::new())
}

/// The other projects' widgets, on Moonveil: everything that has to be drawn
/// in iced's theme, with Moonveil's inside it, and a frame around the lot.
fn hosted_project() -> Files {
    let mut design = Design {
        system: DesignSystem::Moonveil,
        ..Design::default()
    };
    design.moon_theme.colors.insert(
        crate::design_system::moonveil::Seed::Accent,
        "#33aa77".parse().unwrap(),
    );

    let mut views = gallery_views();

    for view in &mut views {
        let column = &view.hierarchy.root().children[0];
        let ids: Vec<_> = column.children.iter().map(|widget| widget.id).collect();

        for id in ids {
            // Moonveil's own again, inside whatever takes a child.
            if let Ok(row) = view.hierarchy.add_child(id, WidgetType::Row) {
                add(view, row, WidgetType::Button);
                add(view, row, WidgetType::Checkbox);
            }
        }
        view.hierarchy.refresh_looks(&design);
    }

    let mut window = Window::new(iced::window::Id::unique(), WindowEnum::Visualizer);
    window.config.use_native_frame = true;

    in_design(
        &design,
        views,
        &BTreeMap::from([(iced::window::Id::unique(), window)]),
    )
}

/// An application drawn both by the preview and by its own code, to be
/// compared.
#[allow(clippy::duplicate_mod)]
mod rows {
    include!("rows_in.rs");
}

pub(crate) use crate::command::{finished, pump};

struct Compared {
    design: Design,
    views: BTreeMap<uuid::Uuid, AppView>,
    main: uuid::Uuid,
    flows: Vec<AppFlow>,
    types: TypeSystem,
    size: [f32; 2],
    /// Buttons pressed one after the other, with a picture after each and a
    /// look at the state. With none there is one picture, of how the
    /// application starts. `Name<x` types an x into the field that says Name,
    /// `!Tick` is what the flow Tick waits for, `!!` starts the application
    /// over, and `List>One`
    /// presses the second of them while what the first opened is there.
    presses: Vec<String>,
    /// What an application exported before had in its database.
    exported: Exported,
    /// The rows it starts with.
    starting: Option<Starting>,
}

impl Compared {
    /// The project in use, with the looks its design gives it.
    fn run(&self) -> crate::logic::Run {
        let windows = BTreeMap::new();
        let theme = iced::Theme::Dark;
        let mut run = crate::logic::Run::with_database();
        run.follow(&self.views);
        for (id, view) in &mut run.views {
            view.hierarchy.refresh_looks(&self.design);
            view.hierarchy.pressed = crate::logic::parts::pressed_in(*id, &self.flows);
        }
        run.refresh(&mut CodeGeneratorV2::new(
            &self.views,
            &windows,
            &theme,
            &self.types,
            &self.flows,
        ));
        assert_eq!(run.problems().next(), None, "the preview runs the whole project");
        run
    }

    fn files(&self) -> Files {
        let windows = BTreeMap::new();
        let theme = iced::Theme::Dark;
        let styles = CustomThemes::new(&theme);
        crate::project_file::tests::check_parts(
            &self.views, &self.types, &self.flows, &self.design, &styles,
        );
        let mut generator =
            CodeGeneratorV2::new(&self.views, &windows, &theme, &self.types, &self.flows);
        generator.set_design(&self.design);
        generator.set_database(&self.exported, self.starting.is_some());
        let mut files = generator.generate_project_structure(&CustomThemes::new(&theme));
        if let Some(starting) = &self.starting {
            let text = starting_text(starting, &crate::database::Schema::of(&self.types)).unwrap();
            files.insert("starting.json".to_string(), text);
        }
        files
    }
}

fn roles_app(system: DesignSystem) -> Compared {
    let design = Design { system, ..Design::default() };
    let view = roles_view(&design);
    Compared {
        exported: Default::default(),
        starting: None,
        design,
        main: view.id,
        views: BTreeMap::from([(view.id, view)]),
        flows: Vec::new(),
        types: TypeSystem::new(),
        size: [900.0, 1700.0],
        presses: Vec::new(),
    }
}

/// The widgets that are Moonveil's own there, and what is drawn instead of its
/// popover where that would not do.
fn moonveils_app() -> Compared {
    use crate::data_structures::properties::properties::Properties;
    use crate::data_structures::types::type_implementations::{MoonSize, Orientation};

    let design = Design { system: DesignSystem::Moonveil, ..Design::default() };
    let mut view = AppView::with_id(uuid::Uuid::new_v4(), "Main View".to_string(), 0);
    view.is_main = true;
    view.hierarchy.refresh_looks(&design);
    let main = view.id;
    let root = view.hierarchy.root().id;
    let column = add(&mut view, root, WidgetType::Column);
    let mut widget = |parent, kind, style: &str, set: &dyn Fn(&mut Properties)| {
        let id = add(&mut view, parent, kind);
        let widget = view.hierarchy.get_widget_by_id_mut(id).unwrap();
        if !style.is_empty() {
            widget.design.overrides.insert(Prop::MoonStyle, Value::style(style));
        }
        set(&mut widget.properties);
        id
    };
    let say = |text: &'static str| move |props: &mut Properties| props.text_content = text.to_string();

    widget(column, WidgetType::Toggler, "", &|props| props.toggler_label = "Plain".into());
    widget(column, WidgetType::Toggler, "Success", &|props| {
        props.toggler_label = "On".into();
        props.toggler_active = true;
        props.toggler_size = 24.0;
    });
    widget(column, WidgetType::Slider, "", &|props| {
        props.slider_value = 30.0;
        props.slider_step = 0.5;
    });
    widget(column, WidgetType::VerticalSlider, "Danger", &|props| {
        props.slider_value = 60.0;
        props.height = Length::Fixed(90.0);
    });
    for style in ["", "Separated"] {
        let group = widget(column, WidgetType::CollapsibleGroup, style, &|_| {});
        for title in ["Open", "Closed"] {
            let section = widget(group, WidgetType::Collapsible, "", &|props| {
                props.collapsible_title = title.into();
                props.collapsible_expanded = title == "Open";
            });
            widget(section, WidgetType::Text, "", &say("In a section"));
        }
    }
    widget(column, WidgetType::Collapsible, "Ghost", &|props| props.collapsible_title = "Alone".into());
    let split = widget(column, WidgetType::Split, "Handle", &|props| {
        props.height = Length::Fixed(120.0);
        props.split_at = 0.3;
    });
    // One of the others in one of Moonveil's, and back.
    widget(split, WidgetType::Radio, "", &|_| {});
    widget(split, WidgetType::Split, "Track", &|props| props.orientation = Orientation::Horizontal);

    let row = widget(column, WidgetType::Row, "", &|props| props.spacing = 20.0);
    let popover = widget(row, WidgetType::Popover, "", &|_| {});
    widget(popover, WidgetType::Button, "", &say("Filters"));
    let panel = widget(popover, WidgetType::Column, "", &|props| props.spacing = 8.0);
    widget(panel, WidgetType::Text, "", &say("What to show"));
    widget(panel, WidgetType::Toggler, "", &|props| props.toggler_label = "Late ones".into());
    widget(row, WidgetType::Popover, "Subtle", &say("Bare"));
    // Its press means something already.
    let busy = widget(row, WidgetType::Popover, "", &|props| props.overlay_animate = false);
    let load = widget(busy, WidgetType::Button, "", &say("Load"));
    widget(busy, WidgetType::Text, "", &say("Loaded"));

    let badges = widget(column, WidgetType::Row, "", &|props| props.spacing = 8.0);
    widget(badges, WidgetType::Badge, "", &say("Plain"));
    widget(badges, WidgetType::Badge, "Outline", &|props| {
        props.text_content = "Small".into();
        props.badge_size = MoonSize::Small;
    });
    widget(badges, WidgetType::Badge, "Success", &say("{self.loads} loaded"));
    widget(badges, WidgetType::Badge, "Danger, solid", &|props| {
        props.text_content = "Late".into();
        props.badge_pill = true;
        props.badge_size = MoonSize::Large;
    });
    widget(badges, WidgetType::Badge, "Warning, outline", &say("Soon"));
    widget(column, WidgetType::Alert, "", &|props| {
        props.text_content = "For your information".into();
        props.alert_dismissible = false;
    });
    // Not there until the flow shows it.
    let alert = widget(column, WidgetType::Alert, "Success", &|props| {
        props.text_content = "Loaded".into();
        props.alert_description = "That makes {self.loads}.".into();
        props.alert_shown = false;
    });

    let mut field = CustomStateField::new("loads".to_string());
    field.field_type = FieldType::Usize;
    let shown = FieldSource::Widget(alert, "_shown".to_string());
    let shown = FieldRef { view: main, source: shown, path: Vec::new() };
    let loads = FieldRef { view: main, source: FieldSource::Own(field.id), path: Vec::new() };
    view.custom_state.push(field);
    let row = EventRow { widget: Some((main, load)), event: "on_press".to_string() };
    let mut flow = AppFlow::new("Load", Trigger::Events(vec![row]));
    let value = From::Formula("self.loads + 1".to_string());
    let changes = vec![
        Change { field: Some(loads), value },
        Change { field: Some(shown), value: From::Formula("true".to_string()) },
    ];
    flow.then(TRIGGER, 0, NodeKind::Set(changes));

    view.hierarchy.refresh_looks(&design);
    Compared {
        exported: Default::default(),
        starting: None,
        design,
        views: BTreeMap::from([(main, view)]),
        main,
        flows: vec![flow],
        types: TypeSystem::new(),
        size: [700.0, 1100.0],
        presses: ["Filters", "Filters", "Bare", "Load"].map(String::from).to_vec(),
    }
}

/// A dialog, a drawer and a snackbar around a page with tabs, and a page in it
/// that has a snackbar of its own.
fn over_page_app(system: DesignSystem) -> Compared {
    use crate::data_structures::properties::properties::Properties;

    let design = Design { system, ..Design::default() };
    let mut notes = AppView::with_id(uuid::Uuid::new_v4(), "Notes".to_string(), 1);
    let root = notes.hierarchy.root().id;
    let own = add(&mut notes, root, WidgetType::Snackbar);
    let props = &mut notes.hierarchy.get_widget_by_id_mut(own).unwrap().properties;
    props.snackbar_messages = vec!["In here".to_string()];
    props.snackbar_width = 240.0;
    props.snackbar_corner = SnackbarCorner::TopLeft;
    notes.hierarchy.refresh_looks(&design);

    let mut view = AppView::with_id(uuid::Uuid::new_v4(), "Main View".to_string(), 0);
    view.is_main = true;
    view.hierarchy.refresh_looks(&design);
    let main = view.id;
    let root = view.hierarchy.root().id;
    let mut widget = |parent, kind, style: &str, set: &dyn Fn(&mut Properties)| {
        let id = add(&mut view, parent, kind);
        let widget = view.hierarchy.get_widget_by_id_mut(id).unwrap();
        if !style.is_empty() {
            widget.design.overrides.insert(Prop::MoonStyle, Value::style(style));
        }
        set(&mut widget.properties);
        id
    };
    let say = |text: &'static str| move |props: &mut Properties| props.text_content = text.to_string();
    let still = |title: &'static str| {
        move |props: &mut Properties| {
            props.overlay_title = title.to_string();
            props.overlay_animate = false;
        }
    };

    let dialog = widget(root, WidgetType::Dialog, "", &still("Sure?"));
    let drawer = widget(dialog, WidgetType::Drawer, "Floating", &|props| {
        still("Filters")(props);
        props.drawer_side = OverlayPosition::Left;
        props.width = Length::Fixed(220.0);
    });
    widget(dialog, WidgetType::Text, "", &say("It is gone then."));
    let keep = widget(dialog, WidgetType::Button, "", &say("Keep"));
    widget(dialog, WidgetType::Button, "", &say("Drop"));

    let snackbar = widget(drawer, WidgetType::Snackbar, "Danger", &|props| {
        props.snackbar_messages = vec!["Started\nWith a second line".to_string()];
        props.snackbar_action = "Undo".to_string();
    });
    let apply = widget(drawer, WidgetType::Button, "", &say("Apply"));

    let page = widget(snackbar, WidgetType::Column, "", &|props| props.spacing = 12.0);
    for style in ["", "Full underline", "Rounded"] {
        widget(page, WidgetType::TabBar, style, &|props| {
            props.picklist_options = [style, "Other", "Last"].map(|tab| format!("{tab} ")).to_vec();
            props.picklist_selected = Some("Last ".to_string());
        });
    }
    let tabs = widget(page, WidgetType::TabBar, "", &|props| {
        props.picklist_options = ["Open", "Done"].map(String::from).to_vec();
    });
    let row = widget(page, WidgetType::Row, "", &|props| props.spacing = 8.0);
    let save = widget(row, WidgetType::Button, "", &say("Save"));
    let ask = widget(row, WidgetType::Button, "", &say("Delete…"));
    let more = widget(row, WidgetType::Button, "", &say("Filter"));
    let inside = widget(page, WidgetType::Container, "", &|props| {
        props.height = Length::Fixed(140.0);
        props.container_sizing_mode = ContainerSizingMode::Manual;
    });
    let notes_id = notes.id;
    widget(inside, WidgetType::ViewReference, "", &|props| props.referenced_view_id = Some(notes_id));
    view.hierarchy.refresh_looks(&design);

    let field = |widget, suffix: &str| {
        let source = FieldSource::Widget(widget, suffix.to_string());
        FieldRef { view: main, source, path: Vec::new() }
    };
    let flow = |name: &str, widget, event: &str, kind: NodeKind| {
        let row = EventRow { widget: Some((main, widget)), event: event.to_string() };
        let mut flow = AppFlow::new(name, Trigger::Events(vec![row]));
        flow.then(TRIGGER, 0, kind);
        flow
    };
    let opens = |widget, to: &str| {
        let value = From::Formula(to.to_string());
        NodeKind::Set(vec![Change { field: Some(field(widget, "_open")), value }])
    };
    let adds = |text: &str| NodeKind::AddItem {
        list: Some(field(snackbar, "_messages")),
        value: From::Formula(text.to_string()),
    };
    let flows = vec![
        flow("Save", save, "on_press", adds("String::from(\"Saved\")")),
        flow("Ask", ask, "on_press", opens(dialog, "true")),
        flow("Keep", keep, "on_press", opens(dialog, "false")),
        flow("More", more, "on_press", {
            let open = Some(field(drawer, "_open"));
            NodeKind::Set(vec![Change { field: open, value: From::Opposite }])
        }),
        flow("Apply", apply, "on_press", opens(drawer, "false")),
        flow("Undo", snackbar, "on_action", adds("format!(\"Undid {}\", text)")),
        flow("Tab", tabs, "on_select", adds("format!(\"Shows {}\", selected)")),
    ];
    Compared {
        exported: Default::default(),
        starting: None,
        design,
        views: BTreeMap::from([(main, view), (notes.id, notes)]),
        main,
        flows,
        types: TypeSystem::new(),
        size: [760.0, 700.0],
        presses: ["Save", "Undo", "Done", "Delete…", "Keep", "Filter", "Apply"]
            .map(String::from)
            .to_vec(),
    }
}

/// Every shape of the progress spinner. They never hold still, so they are
/// only compiled and not compared.
fn spinners_project() -> Files {
    use crate::data_structures::types::type_implementations::{MoonSize, SpinnerShape};

    let design = Design { system: DesignSystem::Moonveil, ..Design::default() };
    let mut view = AppView::with_id(uuid::Uuid::new_v4(), "Main View".to_string(), 0);
    view.hierarchy.refresh_looks(&design);
    let root = view.hierarchy.root().id;
    let column = add(&mut view, root, WidgetType::Column);
    for (at, shape) in SpinnerShape::ALL.iter().enumerate() {
        let id = add(&mut view, column, WidgetType::Spinner);
        let widget = view.hierarchy.get_widget_by_id_mut(id).unwrap();
        widget.properties.spinner_shape = *shape;
        widget.properties.spinner_size = MoonSize::ALL[at % 3];
        if at % 2 == 1 {
            widget.design.overrides.insert(Prop::MoonStyle, Value::style("Danger"));
            widget.properties.width = Length::Fixed(80.0);
        }
    }
    view.hierarchy.refresh_looks(&design);
    Compared {
        exported: Default::default(),
        starting: None,
        design,
        main: view.id,
        views: BTreeMap::from([(view.id, view)]),
        flows: Vec::new(),
        types: TypeSystem::new(),
        size: [400.0, 400.0],
        presses: Vec::new(),
    }
    .files()
}

/// Every template on a page of its own, in the shell.
fn templates_app(system: DesignSystem) -> Compared {
    use crate::templates::{Place, builtin, insert_page, page_with};

    let design = Design { system, ..Design::default() };
    let mut views = BTreeMap::new();
    let mut main = uuid::Uuid::nil();
    for template in builtin::all() {
        let widget = template.widget(&TypeSystem::new(), &design).unwrap();
        let page = match template.place {
            Place::Shell => continue,
            Place::Page => widget,
            Place::Section => page_with(widget),
        };
        insert_page(&mut views, &mut main, &template.name, page);
    }
    in_shell(design, views, TypeSystem::new())
}

/// The order screen's pages, made from its struct, in a shell or by themselves.
fn made_pages(shell: bool, system: DesignSystem) -> Compared {
    let (mut types, order, _) = order_types();
    let FieldType::CustomStruct(id) = order else {
        unreachable!()
    };
    types.structs.get_mut(&id).unwrap().fields.retain(|field| field.name != "id");
    all_pages_of(types, order, shell, system)
}

fn pages_of(mut types: TypeSystem, order: FieldType, kept: bool) -> Compared {
    let FieldType::CustomStruct(id) = order else {
        unreachable!()
    };
    types.keep(id, kept).unwrap();
    all_pages_of(types, order, false, DesignSystem::Iced)
}

fn all_pages_of(types: TypeSystem, order: FieldType, shell: bool, system: DesignSystem) -> Compared {
    use crate::templates::from_struct::{Shape, insert};

    let FieldType::CustomStruct(order) = order else {
        unreachable!()
    };

    let mut views = BTreeMap::new();
    let mut main = uuid::Uuid::nil();
    let mut flows = Vec::new();
    for shape in Shape::ALL {
        flows.extend(insert(&mut views, &mut main, &types, &flows, order, shape).unwrap());
    }
    let design = Design { system, ..Design::default() };
    if shell {
        let mut app = in_shell(design, views, types);
        crate::templates::into_switchers(&app.views, &mut flows, None);
        app.flows.extend(flows);
        return app;
    }
    for view in views.values_mut() {
        view.hierarchy.refresh_looks(&design);
    }
    let main = views.values().find(|view| view.is_main).unwrap().id;
    let presses = [
        "New", "Total<x", "Save", "Cancel", "New", "Customer<Ann", "Total<12.5", "Save", "Ann", "Edit", "Note<Soon", "Open>Paid", "Save", "Ann", "Back", "Ann", "Delete",
    ];
    Compared {
        exported: Default::default(),
        starting: None,
        design,
        views,
        main,
        flows,
        types,
        size: [1100.0, 1300.0],
        presses: presses.map(String::from).to_vec(),
    }
}

/// The same, with the orders in a database, and started over in the middle.
fn kept_app() -> Compared {
    let (mut types, order, _) = order_types();
    let FieldType::CustomStruct(order_id) = order else { unreachable!() };
    let customer = types.add_struct("Customer".to_string()).unwrap();
    types.add_struct_field(customer, "id".to_string(), FieldType::I64).unwrap();
    types.add_struct_field(customer, "name".to_string(), FieldType::String).unwrap();
    types.keep(customer, true).unwrap();
    let maybe = |ty| FieldType::Option(Box::new(ty));
    let link = FieldType::Link(customer);
    types.add_struct_field(order_id, "buyer".to_string(), link.clone()).unwrap();
    types.add_struct_field(order_id, "agent".to_string(), maybe(link)).unwrap();
    // One of everything there is, to be compiled.
    let all = types.add_struct("Everything".to_string()).unwrap();
    for (at, ty) in FieldType::choices(&types).into_iter().enumerate() {
        let list = |ty| FieldType::Vec(Box::new(ty));
        let maybe = |ty| FieldType::Option(Box::new(ty));
        for (what, ty) in [
            ("one", ty.clone()),
            ("maybe", maybe(ty.clone())),
            ("list", list(ty.clone())),
            ("lists", maybe(list(maybe(ty.clone())))),
        ] {
            // It cannot be inside itself.
            let _ = types.add_struct_field(all, format!("{what}_{at}"), ty);
        }
    }
    types.keep(all, true).unwrap();
    let mut app = pages_of(types, order, true);
    let mut presses = [
        "New", "Customer<Ann", "Total<12.5", "Save", "Cancel", "!Meet", "!Meet", "New",
        "Customer<Ann", "Total<12.5", "Choose one>Bee 1", "Save", "Ann", "Edit", "Note<Soon",
        "Open>Paid", "Bee 1>Bee 2", "Save", "!Stock", "New", "Customer<O'Brien", "Total<7",
        "Choose one>Bee 1", "Save", "!Rename", "!!", "Ann", "Back", "O'Brien", "Delete", "!!",
    ]
    .map(String::from)
    .to_vec();
    std::mem::swap(&mut app.presses, &mut presses);

    let view = app.main;
    let mut field = CustomStateField::new("customers".to_string());
    field.field_type = FieldType::Vec(Box::new(FieldType::CustomStruct(customer)));
    field.kept = true;
    let own = |id| FieldRef { view, source: FieldSource::Own(id), path: Vec::new() };
    let customers = own(field.id);
    let shown = app.views.get_mut(&view).unwrap();
    let orders = own(shown.custom_state.iter().find(|field| field.name == "orders").unwrap().id);
    shown.custom_state.push(field);
    let id_of = |of: uuid::Uuid, name: &str| {
        app.types.structs[&of].fields.iter().find(|field| field.name == name).unwrap().id
    };
    let mut flow = |name: &str, node: NodeKind| {
        let mut flow = AppFlow::new(name, Trigger::Timer { interval_ms: 1000 });
        flow.then(TRIGGER, 0, node);
        app.flows.push(flow);
    };
    let first = |list, field, code: &str| NodeKind::ChangeItem {
        list: Some(list),
        which: Which::At(From::Typed("0".to_string())),
        changes: vec![ItemChange { field: Some(field), value: From::Formula(code.to_string()) }],
    };
    let bee = "Customer { id: 0, name: format!(\"Bee {}\", self.customers.len() + 1) }";
    let value = From::Formula(bee.to_string());
    flow("Meet", NodeKind::AddItem { list: Some(customers.clone()), value });
    flow("Rename", first(customers, id_of(customer, "name"), "\"Wasp\".to_string()"));
    let items = "vec![Item { name: \"Tea, 'green'\".to_string(), price: rust_decimal::Decimal::new(250, 2), \
                 parts: vec![Item { name: \"Leaf\".to_string(), ..Item::new() }] }, Item::new()]";
    flow("Stock", first(orders, id_of(order_id, "items"), items));
    app
}

/// Without the shell, orders are added, changed and removed.
fn order_app() -> Compared {
    made_pages(false, DesignSystem::Iced)
}

#[test]
fn a_kept_list_is_there_the_next_time() {
    let app = kept_app();
    let states = draw_preview(&app, &build_dir().join("pictures/kept_app"));
    let last = states.last().unwrap();
    let rows = |state: &[String]| {
        state.iter().filter(|line| line.starts_with("orders: ")).cloned().collect::<Vec<_>>()
    };
    // The list in it is in a table of its own, and the buyer a key.
    let row = &rows(last)[..];
    assert!(row.len() == 1 && row[0].ends_with("Integer(2), Null]"), "{row:?}");
    assert_eq!(last.iter().filter(|line| line.starts_with("order_items: ")).count(), 2);
    let list = last.iter().find(|line| line.starts_with("Orders.orders")).unwrap();
    assert!(list.contains("customer: \"Ann\", total: 12.5") && !list.contains("Brien"), "{list}");
    assert!(list.contains("status: Paid { on: 1970-01-01, receipt: None }"), "{list}");
    assert!(list.contains("parts: [Item { name: \"Leaf\", price: 0, parts: [] }]"), "{list}");
    // One that is not chosen is asked for.
    assert!(states[3].iter().any(|line| line == "Order form.problem = Choose a buyer"));
}

#[test]
fn pages_made_from_a_struct_work() {
    let app = order_app();
    let states = draw_preview(&app, &build_dir().join("pictures/order_app"));
    let order = |total: &str, note: &str, status: &str| {
        format!(
            "Order {{ customer: \"Ann\", total: {total}, rush: false, due: None, \
             placed: 1970-01-01T00:00:00, note: {note}, status: {status}, items: [] }}"
        )
    };
    let new = order("12.5", "None", "Open");
    let changed =
        order("12.5", "Some(\"Soon\")", "Paid { on: 1970-01-01, receipt: None }");
    for (at, wanted) in [
        (2, "Orders.orders = []".to_string()),
        (2, "Order form.problem = Total is not a number".to_string()),
        (4, "Order form.problem = ".to_string()),
        (7, format!("Orders.orders = [{new}]")),
        (8, format!("Order details.order = {new}")),
        (12, format!("Orders.orders = [{changed}]")),
        (13, format!("Order details.order = {changed}")),
        (16, "Orders.orders = []".to_string()),
    ] {
        assert!(states[at].contains(&wanted), "{at}: {wanted}\n{:#?}", states[at]);
    }
}

#[test]
fn the_order_screen_works() {
    let app = order_screen();
    let states = draw_preview(&app, &build_dir().join("pictures/order_screen"));
    for (at, wanted) in [
        (0, "problem = There is nothing to pay"),
        (5, "problem = The count is not a whole number"),
        (6, "problem = Choose an item first"),
        (9, "total = 0"),
        (13, "total = 80"),
        (13, "discount = 0"),
        // 111.50 without the discount.
        (17, "discount = 11.150"),
        (17, "total = 100.350"),
        (18, "chosen = Some(0)"),
        (19, "total = 31.5"),
        (19, "chosen = None"),
        (22, "problem = This order is paid"),
    ] {
        let wanted = format!("Order screen.{wanted}");
        assert!(states[at].contains(&wanted), "{at}: {wanted}\n{:#?}", states[at]);
    }
    let order = states[22].iter().find(|line| line.contains("order = ")).unwrap();
    assert!(order.contains("status: Paid { on: 2026-02-03, amount: 31.5 }"), "{order}");
}

type Parts = (BTreeMap<uuid::Uuid, AppView>, Vec<AppFlow>, TypeSystem);

pub(crate) fn order_app_project() -> Parts {
    let app = order_app();
    (app.views, app.flows, app.types)
}

pub(crate) fn order_screen_project() -> Parts {
    let app = order_screen();
    (app.views, app.flows, app.types)
}

/// The screen everything was planned around: an order with its items, a total
/// that follows them and whether it is paid.
/// The same with its rows in both kinds of table, and columns that move.
fn made_rows_app() -> Compared {
    let text = include_str!("../command/books.adui").replace("\r\n", "\n");
    let rows = text.lines().find(|line| line.contains("rows_from: ")).unwrap();
    let table = "              row_selection: Single\n";
    let both = format!("{table}              reorderable: true\n");
    let next = "\n  Book details:\n";
    let plain = format!("            - table:\n              of: Book\n{rows}\n{next}");
    books_from(&text.replacen(table, &both, 1).replacen(next, &plain, 1))
}

/// The second example in the guide for an AI, from its file.
fn books_app() -> Compared {
    books_from(include_str!("../command/books.adui"))
}

/// Both of them as templates of the user's, in a shell.
fn own_templates_app() -> Compared {
    use crate::templates::whole::{From, Into, Whole};

    let (mut views, mut types, mut design) = (BTreeMap::new(), TypeSystem::new(), Design::default());
    let (mut main, mut flows) = (uuid::Uuid::nil(), Vec::new());
    // One is named as its file might be.
    let named = ["Mine", "Mine-2", "Mine"];
    for (from, name) in [books_app(), hours_app(DesignSystem::Iced), books_app()].into_iter().zip(named) {
        let root = from.views[&from.main].hierarchy.root().id;
        let source =
            From { views: &from.views, types: &from.types, flows: &from.flows, design: &from.design };
        let whole = Whole::take(source, from.main, root, true).unwrap();
        let into = Into { views: &mut views, types: &mut types, design: &mut design, flows: &flows };
        let more = whole.insert_pages(into, &mut main, name).unwrap();
        flows.extend(more);
    }
    let was_main = views.values().find(|view| view.is_main).map(|view| view.id);
    let mut app = in_shell(design, views, types);
    crate::templates::into_switchers(&app.views, &mut flows, was_main);
    app.flows.extend(flows);
    let presses = [
        "Mine", "Title<Momo", "Add", "Mine 3", "Title<Dune", "Add", "Mine-2", "Clients", "Name<Ann", "Rate<80.5", "Add",
    ];
    app.presses = presses.map(String::from).to_vec();
    app
}

/// The third.
fn hours_app(system: DesignSystem) -> Compared {
    let mut data = crate::project_file::read(include_str!("../command/hours.adui")).unwrap().data;
    let design = data.design.get_or_insert_default();
    design.system = system;
    data.views.values_mut().for_each(|view| view.hierarchy.refresh_looks(design));
    let presses = ["Clients", "Name<Ann", "Rate<80.5", "Add", "Entries", "Add"];
    Compared {
        design: data.design.unwrap(),
        main: data.selected_view_id,
        views: data.views,
        flows: data.flows,
        types: data.type_system,
        size: [900.0, 600.0],
        presses: presses.map(String::from).to_vec(),
        exported: Exported::default(),
        starting: None,
    }
}

fn books_from(text: &str) -> Compared {
    let data = crate::project_file::read(text).unwrap_or_else(|wrong| panic!("{wrong:?}\n{text}")).data;
    let schema = crate::database::Schema::of(&data.type_system);
    let row = |id: &str, title: &str| {
        vec![Some(id.to_string()), Some(title.to_string()), Some(String::new()), None]
    };
    let starting = Starting { rows: vec![vec![row("1", "Momo"), row("2", "Dune")]], schema };
    let presses = ["Dune", "Lend", "Delete…", "Keep", "Delete…", "Delete", "Momo", "Back", "!!"];
    Compared {
        design: data.design.unwrap(),
        main: data.selected_view_id,
        views: data.views,
        flows: data.flows,
        types: data.type_system,
        size: [700.0, 600.0],
        presses: presses.map(String::from).to_vec(),
        exported: Exported::default(),
        starting: Some(starting),
    }
}

fn order_screen() -> Compared {
    use crate::templates::{Node as Part, builtin, insert_page};

    let mut types = TypeSystem::new();
    let customer = types.add_struct("Customer".to_string()).unwrap();
    let item = types.add_struct("OrderItem".to_string()).unwrap();
    let order = types.add_struct("Order".to_string()).unwrap();
    let status = types
        .add_enum("PaymentStatus".to_string(), vec!["Unpaid".to_string(), "Paid".to_string()])
        .unwrap();
    let [unpaid, paid] = [0, 1].map(|at| types.enums[&status].variants[at].id);
    let list = |item| FieldType::Vec(Box::new(FieldType::CustomStruct(item)));
    for (owner, name, ty) in [
        (order, "id", FieldType::I64),
        (customer, "name", FieldType::String),
        (item, "name", FieldType::String),
        (item, "price", FieldType::Decimal),
        (item, "count", FieldType::U32),
        (order, "customer", FieldType::CustomStruct(customer)),
        (order, "items", list(item)),
        (order, "status", FieldType::CustomEnum(status)),
    ] {
        types.add_struct_field(owner, name.to_string(), ty).unwrap();
    }
    for (name, ty) in [("on", FieldType::Date), ("amount", FieldType::Decimal)] {
        types.add_variant_field(status, paid, name.to_string(), ty).unwrap();
    }
    types.keep(order, true).unwrap();
    let schema = crate::database::Schema::of(&types);
    // Exported once when an order had no status yet, and its items were called
    // something else.
    let mut old = types.clone();
    let field = |name: &str| {
        types.structs[&order].fields.iter().find(|field| field.name == name).unwrap().id
    };
    let owner = crate::enum_builder::FieldOwner::Struct(order);
    old.remove_field(owner, field("status")).unwrap();
    old.rename_field(owner, field("items"), "lines".to_string()).unwrap();
    let exported = Exported::default().with(&crate::database::Schema::of(&old));
    let row = |cells: &[&str]| cells.iter().map(|cell| Some(cell.to_string())).collect::<Vec<_>>();
    let starting = Starting {
        schema,
        rows: vec![
            vec![row(&["1", r#"{"value":"","value.name":"O'Brien"}"#, r#"{"value":"Unpaid"}"#])],
            vec![row(&["1", "0", "Lamp", "12.50", "2"]), row(&["1", "1", "Desk", "40", "1"])],
        ],
    };
    let inside = |owner: uuid::Uuid, name: &str| {
        types.structs[&owner].fields.iter().find(|field| field.name == name).unwrap().id
    };

    let columns = ["name", "price", "count"].map(String::from).to_vec();
    let paid_or_not = "{match &self.order.status { PaymentStatus::Unpaid => \"Not paid yet\"\
                       .to_string(), PaymentStatus::Paid { on, amount } => \
                       format!(\"Paid {amount} on {on}\") }}";
    let page = builtin::page([
        builtin::title("Order for {if self.order.customer.name.is_empty() { \"someone\" } \
                        else { self.order.customer.name.as_str() }}"),
        builtin::labelled("Customer", builtin::input("Who is it for?", "customer")),
        builtin::section("card", [
            builtin::labelled("Item", builtin::input("What is it?", "item name")),
            builtin::labelled("Price", builtin::input("0.00", "price")),
            builtin::labelled("Count", builtin::input("1", "count")),
            builtin::row([
                builtin::button("Add").lead().named("add item"),
                builtin::text("{self.problem}"),
            ]),
        ]),
        Part::new(WidgetType::DataTable)
            .rows_of(item, columns)
            .rows_from("self.order.items".to_string(), true)
            .named("items")
            .fill(),
        builtin::section("card", [
            builtin::text("Discount: {self.discount.round_dp(2)}"),
            builtin::title("Total: {self.total.round_dp(2)}"),
            builtin::text(paid_or_not),
            builtin::row([
                builtin::button("Pay").lead().named("pay"),
                builtin::button("Remove item").named("remove item"),
                builtin::button("Start over").named("start over"),
                builtin::button("Save order").named("save order"),
            ]),
            builtin::text("Saved: {self.orders.iter().map(|order| format!(\"{} ({})\", \
                           order.customer.name, order.items.len()))\
                           .collect::<Vec<_>>().join(\", \")}"),
        ]),
    ]);
    let mut views = BTreeMap::new();
    let mut main = uuid::Uuid::nil();
    insert_page(&mut views, &mut main, "Order screen", page.widget());

    let view = views.get_mut(&main).unwrap();
    let mut own = std::collections::HashMap::new();
    for (name, ty, initial) in [
        ("order", FieldType::CustomStruct(order), "Order::new()"),
        ("orders", list(order), "Vec::new()"),
        ("total", FieldType::Decimal, "rust_decimal::Decimal::ZERO"),
        ("discount", FieldType::Decimal, "rust_decimal::Decimal::ZERO"),
        ("problem", FieldType::String, "String::new()"),
        ("chosen", FieldType::Option(Box::new(FieldType::Usize)), "None"),
        (
            "today",
            FieldType::Date,
            "chrono::NaiveDate::from_ymd_opt(2026, 2, 3).unwrap()",
        ),
    ] {
        let mut field = CustomStateField::new(name.to_string());
        field.field_type = ty;
        field.default_expr = initial.to_string();
        field.kept = name == "orders";
        let source = FieldSource::Own(field.id);
        own.insert(name, FieldRef { view: main, source, path: Vec::new() });
        view.custom_state.push(field);
    }
    let mut widgets = std::collections::HashMap::new();
    crate::schema::each_widget(view.hierarchy.root(), &mut |widget| {
        widgets.insert(widget.properties.widget_name.clone(), widget.id);
    });

    let at = |name: &str, path: &[uuid::Uuid]| {
        Some(FieldRef { path: path.to_vec(), ..own[name].clone() })
    };
    let input = |name: &str| FieldRef {
        view: main,
        source: FieldSource::Widget(widgets[name], "_value".to_string()),
        path: Vec::new(),
    };
    let items = at("order", &[inside(order, "items")]);
    let its_status = at("order", &[inside(order, "status")]);
    let set = |field: Option<FieldRef>, value| Change { field, value };
    let typed = |text: &str| From::Typed(text.to_string());
    let named = |name: &str| From::Event(name.to_string());
    let says = |text: &str| NodeKind::Set(vec![set(at("problem", &[]), typed(text))]);
    let flow = |name: &str, widget: &str, event: &str| {
        let row = EventRow { widget: Some((main, widgets[widget])), event: event.to_string() };
        AppFlow::new(name, Trigger::Events(vec![row]))
    };

    // What only Rust can do.
    let mut add_up = AppFlow::new("Add up", Trigger::Called);
    let sum = "use rust_decimal::Decimal;\n\
               let sum = self.order.items.iter().fold(Decimal::ZERO, |sum, item| {\n    \
               sum + item.price * Decimal::from(item.count)\n});\n\
               // Ten percent off from 100 on.\n\
               self.discount = if sum < Decimal::from(100) { Decimal::ZERO } \
               else { sum / Decimal::from(10) };\n\
               self.total = sum - self.discount";
    let summed = add_up.then(TRIGGER, 0, NodeKind::Rust(sum.to_string()));
    add_up.then(summed, 0, says(""));
    let run = || NodeKind::Run(Some(add_up.id));

    let mut name_customer = flow("Name customer", "customer", "on_input");
    let field = at("order", &[inside(order, "customer"), inside(customer, "name")]);
    name_customer.then(TRIGGER, 0, NodeKind::Set(vec![set(field, named("text"))]));

    let mut add_item = flow("Add item", "add item", "on_press");
    let is_paid = Test {
        left: From::Field(its_status.clone().unwrap()),
        is: Is::Different,
        right: From::Variant(unpaid),
    };
    let test = add_item.then(TRIGGER, 0, NodeKind::If { tests: vec![is_paid], any: false });
    add_item.then(test, 0, says("This order is paid"));
    let read = |from: &str, to, name: &str| NodeKind::Read {
        from: From::Field(input(from)),
        to,
        name: name.to_string(),
    };
    let price = add_item.then(test, 1, read("price", FieldType::Decimal, "new_price"));
    let count = add_item.then(price, 0, read("count", FieldType::U32, "new_count"));
    let change = |name: &str, value| ItemChange { field: Some(inside(item, name)), value };
    let made = NodeKind::Make {
        of: Some(item),
        name: "new_item".to_string(),
        fields: vec![
            change("name", From::Field(input("item name"))),
            change("price", named("new_price")),
            change("count", named("new_count")),
        ],
    };
    let made = add_item.then(count, 0, made);
    let add = NodeKind::AddItem { list: items.clone(), value: named("new_item") };
    let added = add_item.then(made, 0, add);
    let clear = ["item name", "price", "count"].map(|name| set(Some(input(name)), typed("")));
    let cleared = add_item.then(added, 0, NodeKind::Set(clear.to_vec()));
    add_item.then(cleared, 0, run());
    add_item.then(price, 1, says("The price is not a number"));
    add_item.then(count, 1, says("The count is not a whole number"));

    let mut choose = flow("Choose item", "items", "on_rows_selected");
    choose.then(TRIGGER, 0, NodeKind::Set(vec![set(at("chosen", &[]), named("index"))]));

    let mut remove = flow("Remove item", "remove item", "on_press");
    let chosen = Which::At(From::Field(own["chosen"].clone()));
    let removed = remove.then(TRIGGER, 0, NodeKind::RemoveItem { list: items, which: chosen });
    let none = remove.then(removed, 0, NodeKind::Clear(at("chosen", &[])));
    let rows = FieldSource::Widget(widgets["items"], "_selected_rows".to_string());
    let rows = FieldRef { view: main, source: rows, path: Vec::new() };
    let empty = From::Formula("std::collections::BTreeSet::new()".to_string());
    let none = remove.then(none, 0, NodeKind::Set(vec![set(Some(rows), empty)]));
    remove.then(none, 0, run());
    remove.then(removed, 1, says("Choose an item first"));

    let mut pay = flow("Pay", "pay", "on_press");
    let whole = From::Formula("self.total".to_string());
    let nothing = Test { left: whole, is: Is::Equal, right: From::Formula("rust_decimal::Decimal::ZERO".to_string()) };
    let test = pay.then(TRIGGER, 0, NodeKind::If { tests: vec![nothing], any: false });
    pay.then(test, 0, says("There is nothing to pay"));
    let done = "PaymentStatus::Paid { on: self.today, amount: self.total }";
    let done = set(its_status, From::Formula(done.to_string()));
    pay.then(test, 1, NodeKind::Set(vec![done, set(at("problem", &[]), typed(""))]));

    let mut restart = flow("Start over", "start over", "on_press");
    let blank = NodeKind::Clear(at("order", &[]));
    let blank = restart.then(TRIGGER, 0, blank);
    let inputs = ["customer", "item name", "price", "count"];
    let clear = inputs.map(|name| set(Some(input(name)), typed("")));
    let cleared = restart.then(blank, 0, NodeKind::Set(clear.to_vec()));
    restart.then(cleared, 0, run());

    let mut save = flow("Save order", "save order", "on_press");
    let left = From::Formula("self.order.items.is_empty()".to_string());
    let nothing = Test { left, is: Is::Yes, right: From::default() };
    let test = save.then(TRIGGER, 0, NodeKind::If { tests: vec![nothing], any: false });
    save.then(test, 0, says("There is nothing to save"));
    let value = From::Field(own["order"].clone());
    let saved = save.then(test, 1, NodeKind::AddItem { list: at("orders", &[]), value });
    let blank = save.then(saved, 0, NodeKind::Clear(at("order", &[])));
    let clear = inputs.map(|name| set(Some(input(name)), typed("")));
    let cleared = save.then(blank, 0, NodeKind::Set(clear.to_vec()));
    save.then(cleared, 0, run());

    let design = Design::default();
    views.get_mut(&main).unwrap().hierarchy.refresh_looks(&design);
    Compared {
        exported,
        starting: Some(starting),
        design,
        views,
        main,
        flows: vec![name_customer, add_item, choose, remove, pay, restart, save, add_up],
        types,
        size: [900.0, 1100.0],
        presses: [
            "Pay", "Customer<Ann", "Item<Desk", "Price<40", "Count<x", "Add", "Remove item",
            "Count<2", "Add", "Start over", "Item<Desk", "Price<40", "Count<2", "Add", "Item<Pen",
            "Price<10.5", "Count<3", "Add", "Desk", "Remove item", "Pay", "Item<Late", "Add",
            "Customer<Ann", "Save order", "Save order", "!!",
        ]
        .map(String::from)
        .to_vec(),
    }
}

/// Puts the shell around some pages, and has each of them looked at.
fn in_shell(
    design: Design,
    mut views: BTreeMap<uuid::Uuid, AppView>,
    types: TypeSystem,
) -> Compared {
    let mut pages: Vec<_> = views.values().map(|view| (view.order, view.name.clone())).collect();
    pages.sort();

    let mut main = uuid::Uuid::nil();
    let shell = crate::templates::builtin::shell();
    let flow = crate::templates::insert_shell(&mut views, &mut main, &shell, None);
    for view in views.values_mut() {
        view.hierarchy.refresh_looks(&design);
    }

    Compared {
        exported: Default::default(),
        starting: None,
        design,
        views,
        main,
        flows: flow.into_iter().collect(),
        types,
        size: [900.0, 900.0],
        presses: pages.into_iter().map(|(_, name)| name).collect(),
    }
}

/// How far under its name a field is pressed.
const UNDER: f32 = 25.0;

/// What the state of a run is, in words both sides can say.
fn state_of(app: &Compared, run: &crate::logic::Run) -> Vec<String> {
    let windows = BTreeMap::new();
    let theme = iced::Theme::Dark;
    let generator =
        CodeGeneratorV2::new(&app.views, &windows, &theme, &app.types, &app.flows);
    let project = generator.project().unwrap();
    run.values()
        .into_iter()
        .filter(|(read, _)| project.is_shown(read.view) && is_compared(read))
        .map(|(read, value)| {
            rows::same_ids(&format!("{}.{} = {value}", app.views[&read.view].name, read.key))
        })
        .collect()
}

/// The stand-in for a date picker's state writes itself in a way of its own.
fn is_compared(read: &crate::logic::script::Read) -> bool {
    read.ty.as_ref().is_some_and(|ty| !ty.contains("date_picker"))
}

/// Draws the project the way the builder's preview does, to `path` and a
/// number. Returns the state after every press.
fn draw_preview(app: &Compared, path: &Path) -> Vec<Vec<String>> {
    let theme = match app.design.system {
        DesignSystem::Iced => iced::Theme::Dark,
        DesignSystem::Moonveil => {
            crate::design_system::moonveil::host_theme(&app.design.moon_theme.theme())
        }
    };
    // The previews share their fonts with each other, so an icon has to have
    // its own from the start, here and in the application.
    let settings = || iced::Settings {
        fonts: crate::icon::FONTS.iter().map(|font| (*font).into()).collect(),
        ..Default::default()
    };
    let styles = CustomThemes::new(&theme);
    let mut run = app.run();
    let database = TestDatabase::default();
    // Another check may be drawing the same one right now.
    let name = path.file_name().unwrap().to_string_lossy();
    let kept = path.with_file_name(format!("{name}-{}", std::process::id()));
    let file = crate::database::test_db::beside(&kept);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let clean = || {
        for left in [file.clone(), file.with_extension("db-wal"), file.with_extension("db-shm")] {
            let _ = std::fs::remove_file(left);
        }
    };
    clean();
    database.goes_to(&kept);
    database.start_with(app.starting.clone());
    pump(&mut run, &database);
    run.page = Some(app.main);
    let mut states = Vec::new();

    // Starting the graphics is what takes the time, so the simulator that draws
    // a screen is also the one the next press goes to.
    let show = |run: &crate::logic::Run, picture: Option<usize>, press: Option<&String>| {
        let page = run.page.unwrap();
        let preview = crate::views::preview::view(
            &run.views[&page].hierarchy,
            &theme,
            &styles,
            false,
            &run.views,
            Some(page),
            &app.types,
        );
        use iced_test::selector::Bounded as _;
        crate::command::draw_without_graphics_card();
        let mut simulator = iced_test::Simulator::with_size(settings(), app.size, preview);
        if let Some(index) = picture {
            simulator
                .snapshot(&theme)
                .expect("the preview draws")
                .matches_image(format!("{}-{index}", path.display()))
                .expect("the picture is saved");
        }
        match press.map(|press| (press, press.split_once('<'))) {
            // A field is under the text that names it.
            Some((_, Some((name, typed)))) => {
                let name = simulator.find(name).expect("it is there").bounds();
                simulator.point_at([name.x + 20.0, name.y + name.height + UNDER]);
                simulator.simulate(iced_test::simulator::click());
                simulator.typewrite(typed);
            }
            Some((press, None)) => {
                for press in press.split('>') {
                    simulator.click(press).expect("it is there");
                }
            }
            None => {}
        }
        simulator.into_messages().collect::<Vec<_>>()
    };
    let pressed = |index: usize| app.presses.get(index).filter(|press| !press.starts_with('!'));

    let mut messages = match pressed(0) {
        Some(press) => show(&run, None, Some(press)),
        None => Vec::new(),
    };
    for index in 0..app.presses.len().max(1) {
        match app.presses.get(index).and_then(|press| press.strip_prefix('!')) {
            Some("!") => run.restart(),
            Some(name) => {
                run.signal(app.flows.iter().find(|flow| flow.name == name).unwrap().id);
            }
            None => {
                for message in messages {
                    let _ = crate::views::preview::update(&mut run, message);
                }
            }
        }
        pump(&mut run, &database);
        assert_eq!(run.problems().next(), None, "{:?}", app.presses.get(index));
        let mut state = state_of(app, &run);
        if !run.schema().tables.is_empty() {
            state.extend(rows::rows_in(&file));
        }
        states.push(state);
        messages = show(&run, Some(index), pressed(index + 1));
    }
    drop(database);
    // It closes on a thread of its own.
    for _ in 0..50 {
        clean();
        if !file.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    states
}

/// Has a generated project draw itself and compare that, and what it keeps,
/// with the preview.
fn add_picture_test(app: &Compared, package: &Path, picture: &Path) {
    let windows = BTreeMap::new();
    let theme = iced::Theme::Dark;
    let mut generator =
        CodeGeneratorV2::new(&app.views, &windows, &theme, &app.types, &app.flows);
    let program = generator.program(&Default::default());
    let project = generator.project().unwrap();

    // Each view says what it keeps, as only it can see all of it.
    let mut all = String::new();
    for view in app.views.values().filter(|view| project.is_shown(view.id)) {
        let (file, name) = match view.is_main {
            true => ("main".to_string(), "App".to_string()),
            false => (
                super::to_snake_case(&view.name),
                super::generated_view_type_name(&view.name),
            ),
        };
        let mut code = format!("\n#[cfg(test)]\nimpl {name} {{\n    pub fn state(&self) -> Vec<String> {{\n        vec![\n");
        for read in program.reads.iter().filter(|read| read.view == view.id && is_compared(read)) {
            let field = crate::logic::parts::Field {
                name: read.key.clone(),
                ty: read.ty.clone().unwrap(),
                initial: String::new(),
                public: true,
            };
            let value = crate::logic::script::way_out(&field);
            code += &format!("format!(\"{}.{} = {{}}\", {value}),\n", view.name, read.key);
        }
        code += "        ]\n    }\n}\n";
        let file = package.join(format!("src/{file}.rs"));
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(file, text + code.as_str()).unwrap();
        all += &format!("all.extend(app{}.state());\n", project.places[&view.id].path);
    }
    let signals: String = app
        .flows
        .iter()
        .filter(|flow| matches!(flow.trigger, Trigger::Timer { .. } | Trigger::Keys(_)))
        .map(|flow| format!("\"!{0}\" => vec![Message::{0}],\n", flow.name))
        .collect();

    let main = package.join("src/main.rs");
    let code = std::fs::read_to_string(&main).unwrap();
    let picture = picture.to_string_lossy().replace('\\', "/");
    let size = app.size;
    let fonts = match code.contains("icon::FONTS") {
        true => "fonts: icon::FONTS.iter().map(|font| (*font).into()).collect(),",
        false => "",
    };
    let presses = &app.presses;
    // The rows are compared as well.
    let database = code.contains("mod database;");
    let (settled, rows) = match database {
        true => (SETTLE, "all.extend(rows_in(std::path::Path::new(&std::env::var(\"APP_DATABASE\").unwrap())));"),
        false => ("fn settle(_: &mut App, _: iced::Task<Message>) {}", ""),
    };
    let same_ids = include_str!("rows_in.rs");
    let same_ids = match database {
        true => same_ids,
        false => &same_ids[same_ids.rfind("#[cfg(test)]").unwrap()..],
    };

    std::fs::write(
        main,
        format!(
            r#"{code}
{same_ids}
#[cfg(test)]
{settled}
#[test]
fn looks_like_the_preview() {{
    let settings = || iced::Settings {{ {fonts} ..Default::default() }};
    let (mut app, task) = App::new();
    settle(&mut app, task);
    let presses: &[&str] = &{presses:?};
    let states = std::fs::read_to_string("{picture}-states.txt").unwrap();
    let states: Vec<Vec<&str>> = states
        .split('\u{{1e}}')
        .map(|state| state.split('\u{{1f}}').filter(|line| !line.is_empty()).collect())
        .collect();

    let show = |app: &App, picture: Option<usize>, press: Option<&&str>| -> Vec<Message> {{
        let mut simulator = iced_test::Simulator::with_size(settings(), {size:?}, app.view());
        if let Some(index) = picture {{
            let drawn = simulator.snapshot(&app.theme()).unwrap();
            if !drawn.matches_image(format!("{picture}-{{index}}")).unwrap() {{
                drawn.matches_image(format!("{picture}-{{index}}-generated")).unwrap();
                panic!("the application and the preview differ; compare {picture}-{{index}}*");
            }}
        }}
        match press.map(|press| (press, press.split_once('<'))) {{
            Some((_, Some((name, typed)))) => {{
                #[allow(unused_imports)]
                use iced_test::selector::Bounded as _;
                let name = simulator.find(name).unwrap().bounds();
                simulator.point_at([name.x + 20.0, name.y + name.height + {UNDER:?}]);
                simulator.simulate(iced_test::simulator::click());
                simulator.typewrite(typed);
            }}
            Some((press, None)) => {{
                for press in press.split('>') {{
                    simulator.click(press).unwrap();
                }}
            }}
            None => {{}}
        }}
        simulator.into_messages().collect()
    }};
    let pressed = |index: usize| presses.get(index).filter(|press| !press.starts_with('!'));

    let mut messages = match pressed(0) {{
        Some(press) => show(&app, None, Some(press)),
        None => Vec::new(),
    }};
    for index in 0..presses.len().max(1) {{
        let messages_now: Vec<Message> = match presses.get(index).copied().unwrap_or_default() {{
            "!!" => {{
                let (again, task) = App::new();
                app = again;
                settle(&mut app, task);
                Vec::new()
            }}
            {signals}
            _ => messages,
        }};
        for message in messages_now {{
            let task = app.update(message);
            settle(&mut app, task);
        }}
        let mut all = Vec::new();
        {all}
        let mut all: Vec<String> = all.iter().map(|line: &String| same_ids(line)).collect();
        {rows}
        assert_eq!(all, states[index], "after {{:?}}", presses.get(index));
        messages = show(&app, Some(index), pressed(index + 1));
    }}
}}
"#
        )
        .replace("&[[", "&[&[").replace("], [", "], &["),
    )
    .unwrap();

    let manifest = package.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        manifest,
        text + "\n[dev-dependencies]\niced_test = \"0.15.0-dev\"\n",
    )
    .unwrap();
}

/// Has an application do all that a task leads to.
const SETTLE: &str = "fn settle(app: &mut App, task: iced::Task<Message>) {
    use iced::futures::StreamExt;

    let Some(stream) = iced_test::runtime::task::into_stream(task) else { return };
    for action in iced::futures::executor::block_on(stream.collect::<Vec<_>>()) {
        if let iced_test::runtime::Action::Output(message) = action {
            let task = app.update(message);
            settle(app, task);
        }
    }
}";

/// Widgets that show what is in the state: texts, tables and a pick list.
fn shown_app() -> Compared {
    use crate::data_structures::properties::messages::{PropertyChange, apply_property_change};

    let (types, order, status) = order_types();
    let FieldType::CustomStruct(order_id) = order else { unreachable!() };
    let FieldType::CustomEnum(status_id) = status else { unreachable!() };
    let FieldType::Vec(item) = &types.get_struct(order_id).unwrap().fields.last().unwrap().field_type
    else {
        unreachable!()
    };
    let FieldType::CustomStruct(item_id) = **item else { unreachable!() };

    let mut view = AppView::with_id(uuid::Uuid::new_v4(), "Main View".to_string(), 0);
    view.is_main = true;
    let main = view.id;
    let mut own = Vec::new();
    for (name, ty, initial) in [
        (
            "orders",
            FieldType::Vec(Box::new(order.clone())),
            "vec![Order { customer: \"Ann\".to_string(), total: rust_decimal::Decimal::new(1250, 2), \
             items: vec![Item { name: \"Pen \\\"x\\\"\".to_string(), ..Item::new() }], ..Order::new() }, \
             Order { customer: \"Bob\".to_string(), due: Some(chrono::NaiveDate::default()), \
             status: Status::all().remove(1), ..Order::new() }]",
        ),
        ("draft", order, ""),
        ("state", status, ""),
        ("at", FieldType::Option(Box::new(FieldType::Usize)), ""),
    ] {
        let mut field = CustomStateField::new(name.to_string());
        field.field_type = ty;
        if !initial.is_empty() {
            field.default_expr = initial.to_string();
        }
        let source = FieldSource::Own(field.id);
        own.push(FieldRef { view: main, source, path: Vec::new() });
        view.custom_state.push(field);
    }

    let root = view.hierarchy.root().id;
    let column = add(&mut view, root, WidgetType::Column);
    let mut widget = |kind, set: &dyn Fn(&mut Widget)| {
        let id = add(&mut view, column, kind);
        set(view.hierarchy.get_widget_by_id_mut(id).unwrap());
        id
    };
    for content in [
        "{self.orders.len()} orders, {{total}} {self.orders.iter().fold(rust_decimal::Decimal::ZERO, \
         |sum, order| sum + order.total)}",
        "{self.draft.customer}",
        "\"{self.draft.due}\" {self.state} {self.draft.items} {if self.at.is_some() { \"{on}\" } else { \"off\" }}",
    ] {
        widget(WidgetType::Text, &|widget| widget.properties.text_content = content.to_string());
    }
    widget(WidgetType::Button, &|widget| {
        widget.properties.text_content = "Forget {self.draft.customer}".to_string();
        widget.properties.widget_name = "forget".to_string();
    });
    let bind = |widget: &mut Widget, code: &str, item| {
        let change = PropertyChange::RowsFrom(code.to_string(), item);
        apply_property_change(&mut widget.properties, change, &types);
    };
    let grid = widget(WidgetType::DataTable, &|widget| {
        bind(widget, "self.orders", order_id);
        widget.properties.data_table_row_selection = DataTableSelection::Single;
        widget.properties.height = Length::Fixed(220.0);
        // The menu below has to be the only place that says Paid.
        widget.properties.data_table_columns.retain(|column| column.field != "status");
    });
    widget(WidgetType::Table, &|widget| bind(widget, "self.draft.items", item_id));
    let list = widget(WidgetType::PickList, &|widget| {
        let change = PropertyChange::PickListEnum(Some(status_id));
        apply_property_change(&mut widget.properties, change, &types);
        widget.properties.picklist_placeholder = "Choose".to_string();
    });
    let forget = view.hierarchy.root().children[0]
        .children
        .iter()
        .find(|widget| widget.widget_type == WidgetType::Button)
        .unwrap()
        .id;

    let flow = |name: &str, widget, event: &str, changes: Vec<(usize, From)>| {
        let row = EventRow { widget: Some((main, widget)), event: event.to_string() };
        let mut flow = AppFlow::new(name, Trigger::Events(vec![row]));
        let changes = changes
            .into_iter()
            .map(|(at, value)| Change { field: Some(own[at].clone()), value })
            .collect();
        flow.then(TRIGGER, 0, NodeKind::Set(changes));
        flow
    };
    let event = |name: &str| From::Event(name.to_string());
    let flows = vec![
        flow("Chosen", grid, "on_rows_selected", vec![(1, event("row")), (3, event("index"))]),
        flow("Stated", list, "on_select", vec![(2, event("selected"))]),
        flow(
            "Forgotten",
            forget,
            "on_press",
            vec![(1, From::Formula("Order::new()".into())), (3, From::Formula("None".into()))],
        ),
    ];

    let design = Design::default();
    view.hierarchy.refresh_looks(&design);
    Compared {
        exported: Default::default(),
        starting: None,
        design,
        views: BTreeMap::from([(main, view)]),
        main,
        flows,
        types,
        size: [1100.0, 900.0],
        presses: ["Bob", "Choose>Paid", "Ann", "Forget Ann"].map(String::from).to_vec(),
    }
}

#[test]
fn widgets_show_the_state_in_the_preview() {
    let app = shown_app();
    let states = draw_preview(&app, &build_dir().join("pictures/shown"));
    let has = |at: usize, line: &str| states[at].iter().any(|other| other.contains(line));
    assert!(has(0, "draft = Order") && has(0, "customer: \"Bob\"") && has(0, "at = Some(1)"));
    assert!(has(1, "pick_list_selected = Some(Paid") && has(1, "state = Paid"), "{states:?}");
    assert!(has(2, "customer: \"Ann\"") && has(2, "at = Some(0)"));
    assert!(has(3, "at = None"));
}

/// The one that works with lists, too.
pub(crate) fn lists_project() -> (BTreeMap<uuid::Uuid, AppView>, Vec<AppFlow>, TypeSystem) {
    let app = lists_app();
    (app.views, app.flows, app.types)
}

/// Every node that makes something, reads a text or works with a list.
fn lists_app() -> Compared {
    use crate::action_system::flow::{ItemChange, Which, Wire};
    use crate::data_structures::properties::messages::{PropertyChange, apply_property_change};
    use crate::templates::{builtin, insert_page};

    let (types, order, _) = order_types();
    let FieldType::CustomStruct(order_id) = order else { unreachable!() };
    let FieldType::Vec(item) = &types.get_struct(order_id).unwrap().fields.last().unwrap().field_type
    else {
        unreachable!()
    };
    let item = (**item).clone();
    let FieldType::CustomStruct(item_id) = item else { unreachable!() };
    let inside: Vec<_> =
        types.get_struct(item_id).unwrap().fields.iter().map(|field| field.id).collect();
    let (name, price) = (inside[0], inside[1]);

    let mut views = BTreeMap::new();
    let mut main = uuid::Uuid::nil();
    let presses = [
        "Add", "Add", "Read", "Raise", "Raise all", "Sum", "Replace", "Drop", "Drop", "Raise",
        "Number", "Empty", "Replace", "Sum",
    ];
    let mut names: Vec<&str> = Vec::new();
    for press in presses {
        if !names.contains(&press) {
            names.push(press);
        }
    }
    let page = builtin::page(names.iter().map(|name| builtin::button(*name).named(*name)));
    insert_page(&mut views, &mut main, "Lists", page.widget());

    let view = views.get_mut(&main).unwrap();
    let mut own = std::collections::HashMap::new();
    for (name, ty, initial) in [
        ("stock", FieldType::Vec(Box::new(item.clone())), ""),
        ("draft", item, ""),
        ("price", FieldType::String, "String::from(\" 2.50 \")"),
        ("sum", FieldType::Decimal, "rust_decimal::Decimal::ONE"),
        ("said", FieldType::String, ""),
        ("on", FieldType::Option(Box::new(FieldType::Date)), ""),
        ("at", FieldType::DateTime, ""),
        ("n", FieldType::F64, "7.0"),
        ("place", FieldType::Option(Box::new(FieldType::Usize)), "Some(0)"),
    ] {
        let mut field = CustomStateField::new(name.to_string());
        field.field_type = ty;
        if !initial.is_empty() {
            field.default_expr = initial.to_string();
        }
        let source = FieldSource::Own(field.id);
        own.insert(name, FieldRef { view: main, source, path: Vec::new() });
        view.custom_state.push(field);
    }
    let column = view.hierarchy.root().children[0].id;
    let text = add(view, column, WidgetType::Text);
    let text = view.hierarchy.get_widget_by_id_mut(text).unwrap();
    text.properties.text_content = "{self.said}, {self.sum}".to_string();
    let table = add(view, column, WidgetType::Table);
    let table = view.hierarchy.get_widget_by_id_mut(table).unwrap();
    let bound = PropertyChange::RowsFrom("self.stock".to_string(), item_id);
    apply_property_change(&mut table.properties, bound, &types);

    let field = |name: &str| Some(own[name].clone());
    let typed = |text: &str| From::Typed(text.to_string());
    let named = |name: &str| From::Event(name.to_string());
    let formula = |code: &str| From::Formula(code.to_string());
    let set = |name: &str, value| NodeKind::Set(vec![Change { field: field(name), value }]);
    let change = |field, value| ItemChange { field: Some(field), value };
    let read = |from, to, name: &str| NodeKind::Read { from, to, name: name.to_string() };
    let each = || NodeKind::ForEach { list: field("stock"), name: "item".to_string() };
    let pen = || Which::With(Some(name), typed("Pen"));

    let mut flows = Vec::new();
    for press in names {
        let button = view
            .hierarchy
            .root()
            .children[0]
            .children
            .iter()
            .find(|widget| widget.properties.widget_name == press)
            .unwrap()
            .id;
        let row = EventRow { widget: Some((main, button)), event: "on_press".to_string() };
        let mut flow = AppFlow::new(press, Trigger::Events(vec![row]));
        match press {
            // What cannot be read the second time meets the rest again.
            "Add" => {
                let number = From::Field(own["price"].clone());
                let price_read = flow.then(TRIGGER, 0, read(number, FieldType::Decimal, "cost"));
                let make = NodeKind::Make {
                    of: Some(item_id),
                    name: "new_item".to_string(),
                    fields: vec![change(name, typed("Pen")), change(price, named("cost"))],
                };
                let made = flow.then(price_read, 0, make);
                let add = NodeKind::AddItem { list: field("stock"), value: named("new_item") };
                let added = flow.then(made, 0, add);
                let ink = formula("Item { name: \"Ink\".to_string(), ..new_item }");
                let more =
                    flow.then(added, 0, NodeKind::AddItem { list: field("stock"), value: ink });
                let clear = flow.then(more, 0, NodeKind::Clear(field("price")));
                let wrong = flow.then(price_read, 1, set("said", typed("not a price")));
                let count = flow.then(clear, 0, set("place", formula("Some(self.stock.len())")));
                flow.connect(Wire { from: wrong, way: 0, to: count });
            }
            "Read" => {
                let date = flow.then(TRIGGER, 0, read(typed("2026-01-31"), FieldType::Date, "day"));
                let date = flow.then(date, 0, set("on", named("day")));
                let text = formula("\"2026-02-01 08:30\".to_string()");
                let time = flow.then(date, 0, read(text, FieldType::DateTime, "moment"));
                flow.then(time, 0, set("at", named("moment")));
            }
            "Raise" => {
                let list = field("stock");
                let raise = change(price, formula("old.price + rust_decimal::Decimal::ONE"));
                let kind = NodeKind::ChangeItem { list, which: pen(), changes: vec![raise] };
                let raised = flow.then(TRIGGER, 0, kind);
                flow.then(raised, 0, set("said", typed("raised")));
                flow.then(raised, 1, set("said", typed("no pen")));
            }
            "Raise all" => {
                let loops = flow.then(TRIGGER, 0, each());
                let twice = formula("item.price\n\n+ item.price");
                let kind = NodeKind::ChangeItem {
                    list: field("stock"),
                    which: Which::At(named("item_index")),
                    changes: vec![change(price, twice)],
                };
                flow.then(loops, 0, kind);
                flow.then(loops, 1, set("said", typed("doubled")));
            }
            "Sum" => {
                let clear = flow.then(TRIGGER, 0, NodeKind::Clear(field("sum")));
                let loops = flow.then(clear, 0, each());
                let is_pen =
                    Test { left: named("item.name"), is: Is::Equal, right: formula("\"Pen\"\n    .to_string()") };
                let test = flow.then(loops, 0, NodeKind::If { tests: vec![is_pen], any: false });
                flow.then(test, 0, set("sum", formula("self.sum\n    + item.price")));
                flow.then(loops, 1, set("said", formula("format!(\n    \"{} items\",\n    self.stock.len(),\n)")));
            }
            "Replace" => {
                let all = ItemChange { field: None, value: From::Field(own["draft"].clone()) };
                let kind = NodeKind::ChangeItem {
                    list: field("stock"),
                    which: Which::At(typed("1")),
                    changes: vec![all],
                };
                let replaced = flow.then(TRIGGER, 0, kind);
                flow.then(replaced, 1, set("said", typed("nothing to replace")));
            }
            "Drop" => {
                let kind = NodeKind::RemoveItem { list: field("stock"), which: pen() };
                let gone = flow.then(TRIGGER, 0, kind);
                let place = Which::At(From::Field(own["place"].clone()));
                let kind = NodeKind::RemoveItem { list: field("stock"), which: place };
                let other = flow.then(gone, 1, kind);
                flow.then(other, 1, set("said", typed("nothing to drop")));
            }
            "Number" => {
                let number = flow.then(TRIGGER, 0, read(typed("nan"), FieldType::F64, "number_read"));
                flow.then(number, 0, set("n", named("number_read")));
                flow.then(number, 1, set("n", typed("-1")));
            }
            "Empty" => {
                flow.then(TRIGGER, 0, NodeKind::Clear(field("stock")));
            }
            other => unreachable!("{other}"),
        }
        flows.push(flow);
    }

    let design = Design::default();
    views.get_mut(&main).unwrap().hierarchy.refresh_looks(&design);
    Compared {
        exported: Default::default(),
        starting: None,
        design,
        views,
        main,
        flows,
        types,
        size: [700.0, 900.0],
        presses: presses.map(String::from).to_vec(),
    }
}

#[test]
fn lists_change_as_the_flow_says() {
    let app = lists_app();
    let states = draw_preview(&app, &build_dir().join("pictures/lists"));
    let pen = |price: &str| format!("Item {{ name: \"Pen\", price: {price}, parts: [] }}");
    let ink = |price: &str| format!("Item {{ name: \"Ink\", price: {price}, parts: [] }}");
    let stock = |items: &[String]| format!("Lists.stock = [{}]", items.join(", "));
    let blank = "Item { name: \"\", price: 0, parts: [] }".to_string();
    for (at, wanted) in [
        (0, stock(&[pen("2.50"), ink("2.50")])),
        (0, "Lists.price = ".to_string()),
        (0, "Lists.place = Some(2)".to_string()),
        (1, "Lists.said = not a price".to_string()),
        (1, stock(&[pen("2.50"), ink("2.50")])),
        (2, "Lists.on = Some(2026-01-31)".to_string()),
        (2, "Lists.at = 2026-02-01T08:30:00".to_string()),
        (3, stock(&[pen("3.50"), ink("2.50")])),
        (4, stock(&[pen("7.00"), ink("5.00")])),
        (4, "Lists.said = doubled".to_string()),
        (5, "Lists.sum = 7.00".to_string()),
        (5, "Lists.said = 2 items".to_string()),
        (6, stock(&[pen("7.00"), blank.clone()])),
        (7, stock(&[blank.clone()])),
        (8, stock(&[blank])),
        (8, "Lists.said = nothing to drop".to_string()),
        (9, "Lists.said = no pen".to_string()),
        (10, "Lists.n = -1.0".to_string()),
        (11, stock(&[])),
        (12, "Lists.said = nothing to replace".to_string()),
        (13, "Lists.sum = 0".to_string()),
    ] {
        assert!(states[at].contains(&wanted), "{at}: {wanted}\n{:#?}", states[at]);
    }
}

/// The project with every kind of node, for a picture of its flows.
pub(crate) fn actions_project() -> (BTreeMap<uuid::Uuid, AppView>, Vec<AppFlow>, TypeSystem) {
    let app = actions_app();
    (app.views, app.flows, app.types)
}

/// Every kind of node and value, in views that sit inside each other and on a
/// page of their own, used by pressing buttons.
fn actions_app() -> Compared {
    use crate::templates::{builtin, insert_page};

    let (types, order, status) = order_types();
    let FieldType::CustomStruct(order_id) = order else { unreachable!() };
    let FieldType::CustomEnum(status_id) = status else { unreachable!() };
    let maybe = |ty| FieldType::Option(Box::new(ty));
    let design = Design::default();

    let mut views = BTreeMap::new();
    let mut main = uuid::Uuid::nil();
    let button = |name: &str| builtin::button(name).named(name);
    for (name, buttons) in [
        ("Start", &["Count", "Sort", "Swap", "Open", "Ask"][..]),
        ("Side", &["Deep", "Own"]),
        ("Inner", &["Reach", "Both"]),
        ("Other", &["Return"]),
        ("Detail", &["Back", "Keep"]),
    ] {
        let page = builtin::page(buttons.iter().map(|name| button(name)));
        insert_page(&mut views, &mut main, name, page.widget());
    }
    let id = |name: &str, views: &BTreeMap<uuid::Uuid, AppView>| {
        views.values().find(|view| view.name == name).unwrap().id
    };
    let [start, side, inner, other, detail] =
        ["Start", "Side", "Inner", "Other", "Detail"].map(|name| id(name, &views));

    let mut widget = |view, kind, set: &dyn Fn(&mut Widget)| {
        let view: &mut AppView = views.get_mut(&view).unwrap();
        let parent = view.hierarchy.root().children[0].id;
        let id = add(view, parent, kind);
        set(view.hierarchy.get_widget_by_id_mut(id).unwrap());
        id
    };
    let switcher = widget(start, WidgetType::ViewReference, &|widget| {
        widget.properties.widget_name = "area".to_string();
        widget.properties.referenced_view_id = Some(side);
        widget.properties.extra_view_ids = vec![other];
    });
    widget(side, WidgetType::ViewReference, &|widget| {
        widget.properties.referenced_view_id = Some(inner);
    });
    let mut field = |view, name: &str| {
        widget(view, WidgetType::Text, &|widget| {
            widget.properties.text_content = name.to_string();
        });
        widget(view, WidgetType::TextInput, &|widget| {
            widget.properties.widget_name = name.to_string();
            widget.properties.text_input_placeholder = name.to_string();
        })
    };
    let (search, note) = (field(start, "Search"), field(inner, "Note"));
    let editors = [start, inner].map(|view| widget(view, WidgetType::TextEditor, &|_| {}));
    let check = widget(inner, WidgetType::Checkbox, &|_| {});

    let own = |view: uuid::Uuid, fields: &[(&str, FieldType)], views: &mut BTreeMap<_, AppView>| {
        let state = &mut views.get_mut(&view).unwrap().custom_state;
        fields
            .iter()
            .map(|(name, ty)| {
                let mut field = CustomStateField::new(name.to_string());
                field.field_type = ty.clone();
                let source = FieldSource::Own(field.id);
                state.push(field);
                FieldRef { view, source, path: Vec::new() }
            })
            .collect::<Vec<_>>()
    };
    let fields = own(
        start,
        &[
            ("count", FieldType::I32),
            ("name", FieldType::String),
            ("total", FieldType::Decimal),
            ("status", FieldType::CustomEnum(status_id)),
            ("draft", FieldType::CustomStruct(order_id)),
            ("tags", FieldType::Vec(Box::new(FieldType::String))),
            ("maybe", maybe(FieldType::String)),
            ("ratio", FieldType::F32),
            ("due", FieldType::Date),
            ("at", FieldType::DateTime),
            ("key", FieldType::Uuid),
            ("on", FieldType::Bool),
            ("log", FieldType::String),
        ],
        &mut views,
    );
    let at = |name: &str, views: &BTreeMap<uuid::Uuid, AppView>| {
        let index = views[&start].custom_state.iter().position(|field| field.name == name);
        fields[index.unwrap()].clone()
    };
    let seen = own(side, &[("seen", FieldType::U32)], &mut views).remove(0);
    let deep = own(inner, &[("deep", FieldType::I64)], &mut views).remove(0);
    let kept = own(detail, &[("kept", FieldType::String)], &mut views).remove(0);
    let inside = |name: &str| {
        let mut field = at("draft", &views);
        let def = types.get_struct(order_id).unwrap();
        field.path.push(def.fields.iter().find(|field| field.name == name).unwrap().id);
        field
    };
    let of = |view, widget, suffix: &str| FieldRef {
        view,
        source: FieldSource::Widget(widget, suffix.to_string()),
        path: Vec::new(),
    };
    let field = |name: &str| at(name, &views);
    let variant = |at: usize| types.get_enum(status_id).unwrap().variants[at].id;

    let typed = |text: &str| From::Typed(text.to_string());
    let rust = |code: &str| From::Formula(code.to_string());
    let set = |all: Vec<(FieldRef, From)>| {
        NodeKind::Set(
            all.into_iter().map(|(field, value)| Change { field: Some(field), value }).collect(),
        )
    };
    let log = |text: &str| {
        set(vec![(field("log"), rust(&format!("format!(\"{{}}{text} \", self.log)")))])
    };
    let test = |left, is, right| Test { left, is, right };

    let named = |view: uuid::Uuid, name: &str| {
        let mut found = None;
        crate::schema::each_widget(views[&view].hierarchy.root(), &mut |widget| {
            if widget.properties.widget_name == name {
                found = Some(widget.id);
            }
        });
        EventRow { widget: Some((view, found.unwrap())), event: "on_press".to_string() }
    };
    let on = |name: &str, rows: Vec<EventRow>| AppFlow::new(name, Trigger::Events(rows));
    let mut flows = Vec::new();

    // Every type, typed in and taken from another field.
    let mut flow = on("Count", vec![named(start, "Count")]);
    let first = flow.then(
        TRIGGER,
        0,
        set(vec![
            (field("count"), rust("self.count + 1")),
            (field("total"), From::Field(field("count"))),
            (field("name"), From::Field(field("count"))),
            (field("ratio"), From::Field(field("count"))),
            (field("maybe"), From::Field(field("name"))),
            (field("status"), From::Variant(variant(1))),
            (field("due"), typed("2026-02-03")),
            (field("at"), typed("2026-02-03 04:05")),
            (field("key"), typed("67e55044-10b1-426f-9247-bb680e5fe0c8")),
            (field("on"), typed("true")),
            (inside("customer"), typed("Ann \"A\" \\ self.count")),
            (inside("total"), typed("-12.50")),
            (inside("due"), typed("2026-03-04")),
            (inside("note"), From::Field(field("name"))),
            (field("tags"), rust("vec![String::from(\"self.x\"), self.name.clone()]")),
        ]),
    );
    flow.then(first, 0, NodeKind::Run(None));
    flows.push(flow);

    // Ways that part and meet.
    let mut flow = on("Sort", vec![named(start, "Sort")]);
    let sort = flow.then(
        TRIGGER,
        0,
        NodeKind::Match {
            on: From::Field(field("status")),
            arms: vec![variant(0).to_string(), variant(1).to_string()],
        },
    );
    let open = flow.then(sort, 0, log("open"));
    let paid = flow.then(
        sort,
        1,
        NodeKind::Match { on: From::Field(field("name")), arms: vec!["1".into(), "\"".into()] },
    );
    let one = flow.then(paid, 0, log("one"));
    let many = flow.then(paid, 2, log("many"));
    let end = flow.then(open, 0, log("end"));
    for from in [one, many] {
        flow.connect(crate::action_system::flow::Wire { from, way: 0, to: end });
    }
    flow.then(
        end,
        0,
        NodeKind::Match { on: rust("self.count * 2"), arms: vec!["2".into(), "4".into()] },
    );
    flows.push(flow);

    // Every comparison, in all the ways that hold.
    let mut flow = on("Ask", vec![named(start, "Ask")]);
    let asks = [
        test(From::Field(field("count")), Is::Equal, typed("1")),
        test(From::Field(field("count")), Is::Different, typed("0")),
        test(From::Field(field("count")), Is::Less, rust("self.count + 1")),
        test(From::Field(field("total")), Is::More, typed("0.5")),
        test(From::Field(field("total")), Is::AtMost, typed("1")),
        test(From::Field(field("ratio")), Is::AtLeast, typed("1")),
        test(From::Field(field("name")), Is::Equal, typed("1")),
        test(From::Field(field("name")), Is::Containing, typed("1")),
        test(From::Field(field("name")), Is::StartingWith, From::Field(field("name"))),
        test(From::Field(field("name")), Is::EndingWith, typed("")),
        test(From::Field(field("name")), Is::Filled, typed("")),
        test(From::Field(of(start, search, "_value")), Is::Empty, typed("")),
        test(From::Field(field("maybe")), Is::Filled, typed("")),
        test(From::Field(field("maybe")), Is::Equal, typed("1")),
        test(From::Field(inside("note")), Is::Filled, typed("")),
        test(From::Field(field("tags")), Is::Containing, typed("self.x")),
        test(From::Field(field("tags")), Is::Filled, typed("")),
        test(From::Field(field("due")), Is::Equal, typed("2026-02-03")),
        test(From::Field(field("status")), Is::Equal, From::Variant(variant(1))),
        test(From::Field(field("on")), Is::Yes, typed("")),
        test(rust("self.count > 5"), Is::No, typed("")),
    ];
    let every = flow.then(TRIGGER, 0, NodeKind::If { tests: asks.to_vec(), any: false });
    let yes = flow.then(every, 0, log("all"));
    flow.then(every, 1, log("not all"));
    let email = test(rust("String::from(\"a@b.c\")"), Is::Email, typed(""));
    let not = test(From::Field(field("name")), Is::Email, typed(""));
    let any = flow.then(yes, 0, NodeKind::If { tests: vec![not.clone(), email], any: true });
    flow.then(any, 0, log("email"));
    let none = flow.then(any, 1, NodeKind::If { tests: vec![not], any: false });
    flow.then(none, 1, log("no email"));
    flows.push(flow);

    // From one view to another, and pages.
    let mut flow = on("Swap", vec![named(start, "Swap")]);
    let shows = |page| {
        NodeKind::GoTo(Some(Destination::Switcher { view: start, widget: switcher, page }))
    };
    flow.then(TRIGGER, 0, shows(other));
    flows.push(flow);
    let mut flow = on("Return", vec![named(other, "Return")]);
    let next = flow.then(TRIGGER, 0, shows(side));
    flow.then(next, 0, set(vec![(field("log"), typed("returned "))]));
    flows.push(flow);
    let mut flow = on("Open", vec![named(start, "Open")]);
    let next = flow.then(TRIGGER, 0, set(vec![(kept.clone(), From::Field(field("name")))]));
    flow.then(next, 0, NodeKind::GoTo(Some(Destination::Page(detail))));
    flows.push(flow);
    let mut flow = on("Back", vec![named(detail, "Back")]);
    let next = flow.then(TRIGGER, 0, set(vec![(field("name"), rust("self.kept.to_uppercase()"))]));
    flow.then(next, 0, NodeKind::GoTo(Some(Destination::Page(start))));
    flows.push(flow);
    let mut flow = on("Keep", vec![named(detail, "Keep")]);
    flow.then(TRIGGER, 0, set(vec![(kept, rust("format!(\"{}!\", self.kept)"))]));
    flows.push(flow);

    // What a view does for itself, and what the application does about it.
    let mut flow = on("Own", vec![named(side, "Own")]);
    flow.then(TRIGGER, 0, set(vec![(seen.clone(), rust("self.seen + 1"))]));
    flows.push(flow);
    let mut flow = on("Deep", vec![named(side, "Deep")]);
    flow.then(TRIGGER, 0, set(vec![(deep.clone(), rust("i64::from(self.seen) + self.inner.deep"))]));
    flows.push(flow);
    let mut flow = on("Reach", vec![named(inner, "Reach")]);
    let next = flow.then(TRIGGER, 0, set(vec![(field("count"), rust("self.deep as i32"))]));
    flow.then(next, 0, set(vec![(of(inner, note, "_value"), typed("reached"))]));
    flows.push(flow);
    let mut flow = on("Both", vec![named(inner, "Both"), named(start, "Count")]);
    let next = flow.then(TRIGGER, 0, set(vec![(field("ratio"), rust("self.ratio + 0.5"))]));
    flow.connect(crate::action_system::flow::Wire { from: TRIGGER, way: 1, to: next });
    let mut helper = AppFlow::new("Help", Trigger::Called);
    helper.then(TRIGGER, 0, log("helped"));
    flow.then(next, 0, NodeKind::Run(Some(helper.id)));
    flows.extend([flow, helper]);

    // What events bring along.
    let input = |view, widget, event: &str| EventRow {
        widget: Some((view, widget)),
        event: event.to_string(),
    };
    let text = From::Event("text".to_string());
    let rows = vec![input(start, search, "on_input"), input(inner, note, "on_input")];
    let mut flow = on("Typing", rows);
    let next = flow.then(TRIGGER, 0, set(vec![(field("name"), text.clone())]));
    flow.connect(crate::action_system::flow::Wire { from: TRIGGER, way: 1, to: next });
    flow.then(next, 0, set(vec![(field("count"), rust("text.len() as i32 + self.count"))]));
    flows.push(flow);
    let rows = vec![input(start, editors[0], "on_edit"), input(inner, editors[1], "on_edit")];
    let mut flow = on("Writing", rows);
    let next = flow.then(TRIGGER, 0, set(vec![(of(start, editors[0], "_text"), text)]));
    flow.connect(crate::action_system::flow::Wire { from: TRIGGER, way: 1, to: next });
    flows.push(flow);
    let mut flow = on("Checked", vec![input(inner, check, "on_toggle")]);
    flow.then(TRIGGER, 0, set(vec![(field("on"), From::Event("checked".to_string()))]));
    flows.push(flow);

    // What no widget sets off.
    let mut flow = AppFlow::new("Tick", Trigger::Timer { interval_ms: 60_000 });
    flow.then(TRIGGER, 0, log("tick"));
    flows.push(flow);
    let mut flow = AppFlow::new("Begin", Trigger::Start);
    flow.then(TRIGGER, 0, set(vec![(seen, typed("40"))]));
    flows.push(flow);
    // The one that is not finished.
    flows[0].nodes.pop();
    flows[0].wires.pop();

    for view in views.values_mut() {
        view.hierarchy.refresh_looks(&design);
    }
    Compared {
        exported: Default::default(),
        starting: None,
        design,
        views,
        main: start,
        flows,
        types,
        size: [900.0, 1400.0],
        presses: [
            "Ask", "Count", "Ask", "Sort", "Count", "Sort", "!Tick", "Own", "Deep", "Reach",
            "Both", "Note<x", "Search<y", "Swap", "Return", "Open", "Keep", "Back", "Count",
        ]
        .map(String::from)
        .to_vec(),
    }
}

/// The same presses as in the big check, which also asks the application.
#[test]
fn actions_do_what_they_say_in_the_preview() {
    let app = actions_app();
    let states = draw_preview(&app, &build_dir().join("pictures/actions"));
    // The last time it was pressed.
    let value = |press: &str, field: &str| {
        let at = app.presses.iter().rposition(|other| other == press).unwrap();
        let start = format!("{field} = ");
        states[at].iter().find_map(|line| line.strip_prefix(&start)).unwrap().to_string()
    };
    assert_eq!(
        value("Search<y", "Start.log"),
        "not all helped all email one end helped many end tick helped "
    );
    assert_eq!(value("Deep", "Inner.deep"), "41");
    assert_eq!(value("Reach", "Start.count"), "41");
    assert_eq!(value("Swap", "Start.area_selection"), "Other");
    assert_eq!(value("Return", "Start.log"), "returned ");
    assert_eq!(value("Open", "Start.current_view"), "Detail");
    assert_eq!(value("Back", "Start.name"), "Y!");
}

fn in_design(
    design: &Design,
    views: Vec<AppView>,
    windows: &BTreeMap<iced::window::Id, Window>,
) -> Files {
    let views = views.into_iter().map(|view| (view.id, view)).collect();
    let type_system = TypeSystem::new();
    let theme = iced::Theme::Dark;
    let mut generator = CodeGeneratorV2::new(&views, windows, &theme, &type_system, &[]);
    generator.set_design(design);
    generator.generate_project_structure(&CustomThemes::new(&theme))
}

/// Where cargo is putting this build, which need not be under the project.
pub(crate) fn build_dir() -> PathBuf {
    // <build folder>/debug/deps/<this test>
    let test = std::env::current_exe().expect("a test has a path");
    test.ancestors().nth(3).expect("cargo's layout").to_path_buf()
}

/// Lays the projects out as one workspace, so iced is compiled once for all of
/// them, and against the versions this builder's own lockfile names.
fn write_workspace(dir: &Path, projects: &[(&str, Files)]) {
    let mut members = Vec::new();
    let mut patch = String::new();

    for (name, files) in projects {
        let package = dir.join(name);
        // Left over files from an earlier run would be compiled too.
        let _ = std::fs::remove_dir_all(&package);
        fixtures::write_project(&package, files);

        let manifest = files.get("Cargo.toml").expect("Cargo.toml is generated");
        let (head, tail) = manifest
            .split_once("\n[patch.")
            .expect("generated projects patch iced");
        // Moonveil's patches everything the others do and more, with the same
        // commit of iced, and a workspace can only have one.
        if tail.len() > patch.len() {
            patch = format!("\n[patch.{tail}");
            // The picture tests draw with this; no project depends on it.
            let iced = tail.lines().find_map(|line| line.strip_prefix("iced = "));
            patch.insert_str(
                "\n[patch.crates-io]\n".len(),
                &format!("iced_test = {}\n", iced.expect("iced is patched")),
            );
        }

        // Every project is named after its app, and a workspace wants them
        // told apart.
        let head = head
            .lines()
            .map(|line| match line.starts_with("name = ") {
                true => format!("name = \"{name}\""),
                false => line.to_string(),
            })
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(package.join("Cargo.toml"), head + "\n").unwrap();
        members.push(format!("\"{name}\""));
    }

    let root = format!(
        "[workspace]\nresolver = \"3\"\nmembers = [{}]\n\n\
         [profile.dev.package.\"*\"]\nopt-level = 1\n{}",
        members.join(", "),
        patch
    );
    std::fs::write(dir.join("Cargo.toml"), root).unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.lock"),
        dir.join("Cargo.lock"),
    )
    .expect("the builder has a lockfile");
}

/// Makes `to` the same as `from`, touching only what differs, so that cargo
/// builds only the projects that changed. What cargo and the pictures keep in
/// `to` stays.
fn replace_changed(from: &Path, to: &Path) {
    fn sync(from: &Path, to: &Path, top: bool) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(to).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name();
            let kept = top && (name == "target" || name == "pictures");
            if kept || from.join(&name).exists() {
                continue;
            }
            match entry.file_type().unwrap().is_dir() {
                true => std::fs::remove_dir_all(entry.path()).unwrap(),
                false => std::fs::remove_file(entry.path()).unwrap(),
            }
        }
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                sync(&entry.path(), &target, false);
                continue;
            }
            let new = std::fs::read(entry.path()).unwrap();
            if std::fs::read(&target).ok().as_ref() != Some(&new) {
                std::fs::write(target, new).unwrap();
            }
        }
    }
    sync(from, to, true);
}

#[test]
#[ignore = "compiles every generated project; run it by name"]
fn generated_projects_compile() {
    let begun = std::time::Instant::now();
    let took = |what: &str| println!("{what}: {:.0} s", begun.elapsed().as_secs_f32());
    let dir = build_dir().join("generated-check");
    let fresh = build_dir().join("generated-check-new");
    let _ = std::fs::remove_dir_all(&fresh);
    std::fs::create_dir_all(&fresh).unwrap();

    write_workspace(&fresh, &projects());

    took("projects written");
    let pictures = dir.join("pictures");
    let _ = std::fs::remove_dir_all(&pictures);
    let compared: [(&str, fn() -> Compared); 19] = [
        // The ones that take longest come first.
        ("order_screen", order_screen),
        ("books", books_app),
        ("hours", || hours_app(DesignSystem::Iced)),
        ("hours_moonveil", || hours_app(DesignSystem::Moonveil)),
        ("kept_app", kept_app),
        ("order_app", order_app),
        ("actions", actions_app),
        ("lists", lists_app),
        ("roles_iced", || roles_app(DesignSystem::Iced)),
        ("roles_moonveil", || roles_app(DesignSystem::Moonveil)),
        ("fields_iced", || made_pages(true, DesignSystem::Iced)),
        ("fields_moonveil", || made_pages(true, DesignSystem::Moonveil)),
        ("templates_iced", || templates_app(DesignSystem::Iced)),
        ("templates_moonveil", || templates_app(DesignSystem::Moonveil)),
        ("shown", shown_app),
        ("own_templates", own_templates_app),
        ("moonveils", moonveils_app),
        ("over_moonveil", || over_page_app(DesignSystem::Moonveil)),
        ("over_iced", || over_page_app(DesignSystem::Iced)),
    ];
    // What the previews keep goes into files, so that the projects can be
    // compiled in the meantime.
    let written = std::sync::Barrier::new(compared.len() + 1);
    let written = &written;
    let (ready, drawn) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        for (name, app) in compared {
            let ready = ready.clone();
            let (package, picture) = (fresh.join(name), pictures.join(name));
            scope.spawn(move || {
                let app = app();
                add_picture_test(&app, &package, &picture);
                written.wait();
                let states = draw_preview(&app, &picture);
                let states: Vec<_> = states.iter().map(|state| state.join("\u{1f}")).collect();
                let file = format!("{}-states.txt", picture.display());
                std::fs::write(file, states.join("\u{1e}")).unwrap();
                let _ = ready.send(name);
            });
        }
        drop(ready);
        written.wait();
        replace_changed(&fresh, &dir);
        compare(&dir, compared.map(|(name, _)| name), drawn, &took);
    });
}

/// Compiles every project, and runs those that are compared with a preview
/// once that has been drawn.
fn compare<const N: usize>(
    dir: &Path,
    compared: [&str; N],
    drawn: std::sync::mpsc::Receiver<&'static str>,
    took: &(dyn Fn(&str) + Sync),
) {
    let pictures = dir.join("pictures");
    let cargo = |args: &[&str]| {
        Command::new(env!("CARGO"))
            .args(args)
            .current_dir(dir)
            // No incremental state: it is the bulk of the disk space a check
            // uses.
            .env("CARGO_INCREMENTAL", "0")
            .env("CARGO_TARGET_DIR", dir.join("target"))
            .env("RUSTFLAGS", FLAGS)
            .status()
            .expect("cargo runs")
            .success()
    };

    assert!(
        cargo(&["check", "--workspace", "--keep-going", "--quiet"]),
        "a generated project does not compile; the errors are above, the projects in {}",
        dir.display()
    );

    took("projects compile");
    // Built in one go: on its own a project may pick other features of the
    // libraries, and build them all again.
    let packages = compared.map(|name| ["-p", name]).concat();
    assert!(cargo(&[&["test", "--quiet", "--no-run"], &packages[..]].concat()));
    let programs = programs(dir, &packages);
    took("tests built");
    // A graphics driver gives up on many more programs than this at a time.
    let drawn = std::sync::Mutex::new(drawn);
    let same = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                loop {
                    let Ok(name) = drawn.lock().unwrap().recv() else { break };
                    let program = programs.get(name).expect("it was built");
                    let status = Command::new(program)
                        .arg("--quiet")
                        .env("APP_DATABASE", pictures.join(format!("{name}-application.db")))
                        .status()
                        .expect("it runs");
                    same.lock().unwrap().push((name, status.success()));
                }
            });
        }
    });
    let same = same.into_inner().unwrap();
    assert_eq!(same.len(), N, "a preview could not be drawn");
    took("applications drawn");
    let different: Vec<_> =
        same.into_iter().filter(|(_, same)| !same).map(|(name, _)| name).collect();
    assert!(
        different.is_empty(),
        "{different:?} do not look or act like their previews; see {}",
        pictures.display()
    );
}

/// Where cargo put the tests of each package.
fn programs(dir: &Path, packages: &[&str]) -> HashMap<String, PathBuf> {
    let built = Command::new(env!("CARGO"))
        .args(["test", "--no-run", "--quiet", "--message-format", "json"])
        .args(packages)
        .current_dir(dir)
        .env("CARGO_INCREMENTAL", "0")
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .env("RUSTFLAGS", FLAGS)
        .output()
        .expect("cargo runs");
    String::from_utf8_lossy(&built.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|line| {
            let program = line["executable"].as_str()?;
            Some((line["target"]["name"].as_str()?.to_string(), PathBuf::from(program)))
        })
        .collect()
}

/// Every project is the same after it was saved and opened.
#[test]
fn projects_come_back_as_they_were() {
    let makes: [(&str, fn() -> Files); 17] = [
        ("gallery", gallery_project),
        ("styled", styled_project),
        ("names", names_project),
        ("flows", flows_project),
        ("events", events_project),
        ("orders", orders_project),
        ("old_save", old_project),
        ("actions", || actions_app().files()),
        ("shown", || shown_app().files()),
        ("lists", || lists_app().files()),
        ("order_app", || order_app().files()),
        ("kept_app", || kept_app().files()),
        ("order_screen", || order_screen().files()),
        ("fields_iced", || made_pages(true, DesignSystem::Iced).files()),
        ("fields_moonveil", || made_pages(true, DesignSystem::Moonveil).files()),
        ("templates_iced", || templates_app(DesignSystem::Iced).files()),
        ("templates_moonveil", || templates_app(DesignSystem::Moonveil).files()),
    ];
    let failed = makes.into_iter().filter(|(_, make)| std::panic::catch_unwind(make).is_err());
    let failed: Vec<_> = failed.map(|(name, _)| name).collect();
    assert!(failed.is_empty(), "{failed:?}");
}
