//! The templates that come with the builder.

use super::{Content, Node, Place, Slot, Template, TemplateId};
use crate::data_structures::types::types::WidgetType;
use crate::design_system::{Across, Prop, SpaceStep, Value};

pub fn section(role: &'static str, children: impl IntoIterator<Item = Node>) -> Node {
    let mut node = Node::new(WidgetType::Container);
    node.role = Some(role);
    node.children([column(children).fill_width()])
}

fn column(children: impl IntoIterator<Item = Node>) -> Node {
    Node::new(WidgetType::Column).children(children)
}

pub fn row(children: impl IntoIterator<Item = Node>) -> Node {
    Node::new(WidgetType::Row)
        .decide(Prop::Align, Value::Across(Across::Center))
        .children(children)
}

pub fn text(text: impl Into<String>) -> Node {
    Node::new(WidgetType::Text).text(text)
}

pub fn title(content: impl Into<String>) -> Node {
    text(content).lead()
}

pub fn button(label: impl Into<String>) -> Node {
    Node::new(WidgetType::Button).text(label)
}

/// Pushes what comes after it to the far side.
fn gap() -> Node {
    Node::new(WidgetType::Space)
}

fn rule() -> Node {
    Node::new(WidgetType::Rule)
}

/// A page: a view's whole content.
pub fn page(children: impl IntoIterator<Item = Node>) -> Node {
    let mut node = Node::new(WidgetType::Container);
    node.role = Some("page");
    node.children([column(children).fill()])
}

/// Content that scrolls once it no longer fits. The column keeps it at its own
/// height when it does.
pub fn scrolling(content: Node) -> Node {
    Node::new(WidgetType::Scrollable)
        .fill()
        .children([column([content]).fill_width()])
}

/// A name above whatever holds the value, close enough to read as one.
pub fn labelled(label: &str, value: Node) -> Node {
    column([text(label), value])
        .fill_width()
        .decide(Prop::Spacing, Value::Space(SpaceStep::Xs))
}

/// A frame: the pages' names on the left, and one of them beside it.
pub fn shell() -> Node {
    Node::new(WidgetType::Container).fill().children([Node::new(WidgetType::Row)
        .fill()
        .children([
            section("sidebar", [
                title("My app"),
                column([]).fill_width().slot(Slot::Nav),
            ]),
            Node::new(WidgetType::ViewReference).named("page"),
        ])])
}

fn line(name: &str, detail: &str) -> Node {
    row([text(name), gap(), text(detail)]).fill_width()
}

pub fn list() -> Node {
    page([
        row([title("Items"), gap(), button("New").lead().named("new item")]).fill_width(),
        Node::new(WidgetType::TextInput).text("Search").named("search"),
        column([section(
            "card",
            [
                line("First item", "Today"),
                rule(),
                line("Second item", "Yesterday"),
                rule(),
                line("Third item", "Last week"),
            ],
        )])
        .fill()
        .slot(Slot::Rows),
    ])
}

pub fn detail() -> Node {
    page([
        row([
            title("Details"),
            gap(),
            button("Delete").named("delete"),
            button("Edit").lead().named("edit"),
        ])
        .fill_width(),
        scrolling(section(
            "card",
            [column([
                labelled("Name", text("First item")),
                labelled("Status", text("Open")),
                labelled("Notes", text("Anything worth knowing about it.")),
            ])
            .fill_width()
            .slot(Slot::Fields)],
        )),
    ])
}

pub fn input(placeholder: &str, name: &str) -> Node {
    Node::new(WidgetType::TextInput).text(placeholder).named(name)
}

pub fn form() -> Node {
    page([
        title("Settings"),
        scrolling(section(
            "card",
            [
                column([
                    labelled("Name", input("Your name", "name")),
                    labelled("Email", input("you@example.com", "email")),
                    Node::new(WidgetType::Checkbox)
                        .text("Send me updates")
                        .named("updates"),
                ])
                .fill_width()
                .slot(Slot::Fields),
                rule(),
                row([
                    button("Save").lead().named("save"),
                    button("Cancel").named("cancel"),
                ]),
            ],
        )),
    ])
}

fn dialog() -> Node {
    section("dialog", [
        title("Delete this item?"),
        text("This can't be undone."),
        row([
            gap(),
            button("Cancel").named("keep"),
            button("Delete").lead().named("confirm delete"),
        ])
        .fill_width(),
    ])
}

fn dashboard() -> Node {
    let number = |what: &str, value: &str| section("card", [text(what), title(value)]);

    page([
        title("Overview"),
        row([
            number("Open", "12"),
            number("Done this week", "48"),
            number("Waiting", "3"),
        ])
        .fill_width(),
        section("card", [
            title("What's new"),
            line("First thing that happened", "Today"),
            rule(),
            line("Second thing that happened", "Yesterday"),
        ]),
    ])
}

fn login() -> Node {
    page([Node::new(WidgetType::Container).centered().children([section(
        "dialog",
        [
            title("Welcome back"),
            labelled("Email", input("you@example.com", "email")),
            labelled("Password", input("Password", "password").secret()),
            Node::new(WidgetType::Checkbox)
                .text("Keep me signed in")
                .named("remember"),
            button("Sign in").lead().named("sign in"),
        ],
    )])])
}

fn side_panel() -> Node {
    let choice = |label: &str| Node::new(WidgetType::Checkbox).text(label).named(label);

    section("sidebar", [
        title("Filters"),
        choice("Open"),
        choice("Done"),
        choice("Waiting"),
        rule(),
        button("Clear").named("clear filters"),
    ])
}

fn empty_state() -> Node {
    let mut card = section("card", []);
    card.children = vec![
        column([
            title("Nothing here yet"),
            text("What you add will show up here."),
            button("Add the first one").lead().named("add first"),
        ])
        .fill_width()
        .decide(Prop::Align, Value::Across(Across::Center)),
    ];
    card
}

/// What a shell shows in a project with no pages yet.
pub fn sample_pages() -> [(&'static str, Node); 3] {
    [("Items", list()), ("Details", detail()), ("Settings", form())]
}

pub fn all() -> Vec<Template> {
    [
        (
            "App shell",
            "A sidebar that switches between your pages",
            Place::Shell,
            shell(),
        ),
        ("List", "A title, a search box and rows", Place::Page, list()),
        ("Detail", "One thing and everything about it", Place::Page, detail()),
        ("Form", "Fields to fill in, with Save and Cancel", Place::Page, form()),
        ("Dashboard", "Numbers at a glance, and what is new", Place::Page, dashboard()),
        ("Login", "A name, a password and a way in", Place::Page, login()),
        ("Dialog", "A question with two answers", Place::Section, dialog()),
        ("Side panel", "Choices down the side, like filters", Place::Section, side_panel()),
        ("Empty state", "What to show when there is nothing yet", Place::Section, empty_state()),
    ]
    .into_iter()
    .map(|(name, about, place, node)| Template {
        id: TemplateId(name.to_string()),
        name: name.to_string(),
        about: about.to_string(),
        place,
        content: Content::Built(node),
    })
    .collect()
}
