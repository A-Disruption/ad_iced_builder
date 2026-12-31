use iced::Widget as _;
use crate::data_structures::types::types::AppView;
use crate::enum_builder::TypeSystem;
use crate::icon;
use crate::schema::TableId;
use crate::views::add_views::Message;
use crate::views::schema_page;
use crate::ui;
use crate::ui::widget::{button, checkbox, column, container, rule, text, text_input};
use iced::{Element, Length, padding};
use widgets::anchor::{Align, Side};
use widgets::popover::popover;

pub fn view<'a>(
    view: &'a AppView,
    type_system: &'a TypeSystem,
    schema: &'a schema_page::State,
    can_delete: bool,
) -> Element<'a, Message> {
    let vid = view.id;

    let title = column![
        text("Name").width(Length::Fixed(200.0)).center(),
        text_input("View Name", &view.name)
            .on_input(move |s| Message::RenameView(vid, s))
            .width(Length::Fixed(200.0)),
    ]
    .spacing(3);

    let state_col = column![
        text("State").size(ui::BODY),
        schema_page::table_editor(schema, type_system, TableId::State(vid)).map(Message::Schema),
    ]
    .spacing(8);

    let delete_view_button = if can_delete {
        button(text("Delete View"))
            .on_press(Message::RemoveView(vid))
            .style(button::danger)
            .width(Length::Fill)
    } else {
        button(text("Delete View"))
            .style(button::secondary)
            .width(Length::Fill)
    };

    let settings_view = container(crate::controls::scroll_y(
        column![
            title,
            checkbox(view.show_widget_bounds)
                .label("Enable .explain()")
                .on_toggle(move |_| Message::ToggleExplain(vid)),
            rule::horizontal(1),
            state_col,
            rule::horizontal(1),
            delete_view_button,
        ]
        .spacing(12)
        .padding(padding::top(10.0)),
    ))
    .center_x(Length::Fill);

    // `popover` keeps its own open state when `.open()` is never called, which
    // is what the old self-contained overlay button did.
    popover(
        button(icon::settings())
            .style(button::text)
            .padding(1.0),
        container(settings_view).width(420).height(400),
    )
    .side(Side::Bottom)
    .align(Align::End)
    .padding(5.0)
    .radius(10.0)
    .max_width(420.0)
    .dismiss_on_outside_press(true)
    .boxed()
}
