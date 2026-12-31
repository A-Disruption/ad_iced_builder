use iced::Widget as _;
use crate::data_structures::types::types::AppView;
use crate::enum_builder::TypeSystem;
use crate::icon;
use crate::schema::TableId;
use crate::views::add_views::Message;
use crate::views::schema_page;
use crate::ui;
use crate::ui::widget::{button, checkbox, column, container, hint, rule, text};
use crate::controls::{field, field_grid, note, text_field};
use iced::Element;
use widgets::anchor::{Align, Side};
use widgets::popover::popover;

pub fn view<'a>(
    view: &'a AppView,
    type_system: &'a TypeSystem,
    schema: &'a schema_page::State,
    can_delete: bool,
) -> Element<'a, Message> {
    let vid = view.id;

    let delete = (!can_delete).then(|| note("The main view cannot be deleted."));
    let settings_view = crate::controls::scroll_y(
        column![
            text("View").size(ui::TITLE),
            field_grid(vec![
                text_field("Name", "View name", &view.name, move |name| {
                    Message::RenameView(vid, name)
                }),
                field(
                    "Outlines",
                    hint(
                        checkbox(view.show_widget_bounds)
                            .on_toggle(move |_| Message::ToggleExplain(vid)),
                        "Draws where every widget begins and ends, with .explain()",
                    ),
                ),
            ]),
            rule::horizontal(1),
            text("State").size(ui::TITLE),
            schema_page::table_editor(schema, type_system, TableId::State(vid))
                .map(Message::Schema),
            rule::horizontal(1),
            delete,
            can_delete.then(|| {
                button(text("Delete this view"))
                    .on_press(Message::RemoveView(vid))
                    .style(button::danger)
            }),
        ]
        .spacing(12)
        .padding(4),
    );

    // `popover` keeps its own open state when `.open()` is never called, which
    // is what the old self-contained overlay button did.
    popover(
        // Not a button: one that does nothing by itself is drawn as disabled.
        container(icon::settings().size(ui::TITLE).style(text::secondary)).padding(2),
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
