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
use crate::action_system::flow::{AppFlow, FlowTrigger};
use crate::data_structures::types::type_implementations::{
    ContainerAlignX, ContainerSizingMode, DataTableColumn, DataTableSelection, FontType,
};
use crate::data_structures::types::types::{AppView, Widget, WidgetId, WidgetType};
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
        ("order_pages", order_pages(DesignSystem::Iced, true).files()),
        ("fields_iced", order_pages(DesignSystem::Iced, false).files()),
        ("fields_moonveil", order_pages(DesignSystem::Moonveil, false).files()),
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
            WidgetType::Toggler,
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
            if kind == WidgetType::ComboBox && named {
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
        WidgetType::Float,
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
        (ThemePaneEnum::Container, &[WidgetType::Container]),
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
            view.hierarchy
                .get_widget_by_id_mut(id)
                .expect("just added")
                .properties
                .custom_style_name = Some("My Brand".to_string());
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
    let view = AppView::with_id(view_id, "Main View".to_string(), 0);

    let flows = [
        ("Tick", FlowTrigger::Timer { interval_ms: 1000 }),
        (
            "Save",
            FlowTrigger::KeyCombo {
                ctrl: true,
                shift: true,
                alt: false,
                key: "s".to_string(),
            },
        ),
        ("Begin", FlowTrigger::AppStartup),
    ]
    .map(|(name, trigger)| {
        let mut flow = AppFlow::new(name.to_string(), trigger);
        flow.sync_trigger_topology();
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
    let app = crate::saved_before_the_schema_page();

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
        let section = add(&mut view, column, WidgetType::Container);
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
struct Compared {
    design: Design,
    views: BTreeMap<uuid::Uuid, AppView>,
    main: uuid::Uuid,
    flows: Vec<AppFlow>,
    types: TypeSystem,
    size: [f32; 2],
    /// Buttons pressed one after the other, with a picture after each. With
    /// none there is one picture, of how the application starts.
    presses: Vec<String>,
}

impl Compared {
    /// The project in use, with the looks its design gives it.
    fn run(&self) -> crate::logic::Run {
        let windows = BTreeMap::new();
        let theme = iced::Theme::Dark;
        let mut run = crate::logic::Run::default();
        run.follow(&self.views);
        for view in run.views.values_mut() {
            view.hierarchy.refresh_looks(&self.design);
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
        let mut generator =
            CodeGeneratorV2::new(&self.views, &windows, &theme, &self.types, &self.flows);
        generator.set_design(&self.design);
        generator.generate_project_structure(&CustomThemes::new(&theme))
    }
}

fn roles_app(system: DesignSystem) -> Compared {
    let design = Design { system, ..Design::default() };
    let view = roles_view(&design);
    Compared {
        design,
        main: view.id,
        views: BTreeMap::from([(view.id, view)]),
        flows: Vec::new(),
        types: TypeSystem::new(),
        size: [900.0, 1700.0],
        presses: Vec::new(),
    }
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

/// The order screen's pages, made from its struct. `tables` also brings what
/// is a table: the list, and an order's items. Those are filled in with
/// samples in the preview and start out empty in the application, so they
/// cannot be compared.
fn order_pages(system: DesignSystem, tables: bool) -> Compared {
    use crate::templates::from_struct::{Shape, insert};

    let (mut types, order, _) = order_types();
    let FieldType::CustomStruct(order) = order else {
        unreachable!()
    };
    if !tables {
        types.structs.get_mut(&order).unwrap().fields.retain(|field| field.name != "items");
    }

    let mut views = BTreeMap::new();
    let mut main = uuid::Uuid::nil();
    for shape in Shape::ALL {
        if tables || shape != Shape::List {
            assert!(insert(&mut views, &mut main, &types, order, shape));
        }
    }
    in_shell(Design { system, ..Design::default() }, views, types)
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
        design,
        views,
        main,
        flows: flow.into_iter().collect(),
        types,
        size: [900.0, 900.0],
        presses: pages.into_iter().map(|(_, name)| name).collect(),
    }
}

/// Draws the project the way the builder's preview does, to `path` and a
/// number.
fn draw_preview(mut app: Compared, path: &Path) {
    let theme = match app.design.system {
        DesignSystem::Iced => iced::Theme::Dark,
        DesignSystem::Moonveil => {
            crate::design_system::moonveil::host_theme(&app.design.moon_theme.theme())
        }
    };
    let styles = CustomThemes::new(&theme);
    let mut run = app.run();
    let drawn = |app: &Compared, run: &crate::logic::Run| {
        let preview = crate::views::preview::view(
            &run.views[&app.main].hierarchy,
            &theme,
            &styles,
            false,
            &run.views,
            Some(app.main),
            &app.types,
        )
;
        // Each press needs a simulator of its own, over the views as they are.
        let mut simulator =
            iced_test::Simulator::with_size(Default::default(), app.size, preview);
        let press = app.presses.first().cloned();
        if let Some(press) = press {
            simulator.click(press.as_str()).expect("the button is there");
        }
        simulator.into_messages().collect::<Vec<_>>()
    };

    for index in 0..app.presses.len().max(1) {
        for message in drawn(&app, &run) {
            let _ = crate::views::preview::update(&app.flows, &mut run, message);
        }
        if !app.presses.is_empty() {
            app.presses.remove(0);
        }

        let preview = crate::views::preview::view(
            &run.views[&app.main].hierarchy,
            &theme,
            &styles,
            false,
            &run.views,
            Some(app.main),
            &app.types,
        );
        iced_test::Simulator::with_size(Default::default(), app.size, preview)
            .snapshot(&theme)
            .expect("the preview draws")
            .matches_image(format!("{}-{index}", path.display()))
            .expect("the picture is saved");
    }
}

/// Has a generated project draw itself and compare that with the preview.
fn add_picture_test(app: &Compared, package: &Path, picture: &Path) {
    let main = package.join("src/main.rs");
    let code = std::fs::read_to_string(&main).unwrap();
    let picture = picture.to_string_lossy().replace('\\', "/");
    let size = app.size;
    let presses = &app.presses;

    std::fs::write(
        main,
        format!(
            r#"{code}
#[test]
fn looks_like_the_preview() {{
    let (mut app, _) = App::new();
    let presses: &[&str] = &{presses:?};

    for index in 0..presses.len().max(1) {{
        if let Some(press) = presses.get(index) {{
            let mut simulator =
                iced_test::Simulator::with_size(Default::default(), {size:?}, app.view());
            simulator.click(*press).unwrap();
            let messages: Vec<_> = simulator.into_messages().collect();
            for message in messages {{
                let _ = app.update(message);
            }}
        }}

        let drawn = iced_test::Simulator::with_size(Default::default(), {size:?}, app.view())
            .snapshot(&app.theme())
            .unwrap();
        if !drawn.matches_image(format!("{picture}-{{index}}")).unwrap() {{
            drawn.matches_image(format!("{picture}-{{index}}-generated")).unwrap();
            panic!("the application and the preview differ; compare {picture}-{{index}}*");
        }}
    }}
}}
"#
        ),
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
        "[workspace]\nresolver = \"3\"\nmembers = [{}]\n{}",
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
    let dir = build_dir().join("generated-check");
    let fresh = build_dir().join("generated-check-new");
    let _ = std::fs::remove_dir_all(&fresh);
    std::fs::create_dir_all(&fresh).unwrap();

    write_workspace(&fresh, &projects());

    let pictures = dir.join("pictures");
    let _ = std::fs::remove_dir_all(&pictures);
    let compared = [
        ("roles_iced", roles_app(DesignSystem::Iced)),
        ("roles_moonveil", roles_app(DesignSystem::Moonveil)),
        ("fields_iced", order_pages(DesignSystem::Iced, false)),
        ("fields_moonveil", order_pages(DesignSystem::Moonveil, false)),
        ("templates_iced", templates_app(DesignSystem::Iced)),
        ("templates_moonveil", templates_app(DesignSystem::Moonveil)),
    ];
    let mut test = vec!["test", "--quiet", "--no-fail-fast"];
    for (name, app) in compared {
        add_picture_test(&app, &fresh.join(name), &pictures.join(name));
        draw_preview(app, &pictures.join(name));
        test.extend(["-p", name]);
    }
    replace_changed(&fresh, &dir);

    let cargo = |args: &[&str]| {
        Command::new(env!("CARGO"))
            .args(args)
            .current_dir(&dir)
            // No incremental state: it is the bulk of the disk space a check
            // uses.
            .env("CARGO_INCREMENTAL", "0")
            .env("CARGO_TARGET_DIR", dir.join("target"))
            .env("RUSTFLAGS", "-Adead_code -Cdebuginfo=0")
            .status()
            .expect("cargo runs")
            .success()
    };

    assert!(
        cargo(&["check", "--workspace", "--keep-going", "--quiet"]),
        "a generated project does not compile; the errors are above, the projects in {}",
        dir.display()
    );
    assert!(
        cargo(&test),
        "a generated application does not look like its preview; see {}",
        pictures.display()
    );
}
