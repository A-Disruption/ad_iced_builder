//! Page templates: starting points that turn into ordinary widgets.
//!
//! A template says what a page is made of and which role each section has. It
//! names no colors and no pixels, so it looks like the project it lands in and
//! follows when a role changes. Once inserted it is a copy like any other
//! widgets; nothing remembers which template it came from.
//!
//! Some parts are [slots](Slot): what is in them is a sample, which something
//! that knows better, like a struct's fields, can replace.

pub mod builtin;
pub mod from_struct;
pub mod own;
pub mod whole;
mod wiring;

use iced::Length;
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

use crate::action_system::flow::{AppFlow, Destination, EventRow, NodeKind, TRIGGER, Trigger};
use crate::code_gen_version_two::builder::to_snake_case;
use crate::data_structures::types::type_implementations::{ContainerSizingMode, DataTableSelection};
use crate::data_structures::types::types::{AppView, Widget, WidgetId, WidgetType};
use crate::design_system::{Design, Prop, RoleId, Value};
use crate::enum_builder::TypeSystem;

/// A place in a template that takes other content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// The buttons that switch pages.
    Nav,
    /// What a list lists.
    Rows,
    /// One entry per field.
    Fields,
}

/// One widget of a template.
#[derive(Debug, Clone)]
pub struct Node {
    pub kind: WidgetType,
    role: Option<&'static str>,
    lead: bool,
    slot: Option<Slot>,
    /// What it says: a label, a placeholder, a button's text.
    text: String,
    name: String,
    fill_width: bool,
    fill_height: bool,
    overrides: BTreeMap<Prop, Value>,
    /// Makes a widget keep to its content, where its kind would fill.
    fit_height: bool,
    /// Puts what a container holds in the middle of the space there is.
    centered: bool,
    /// Hides what is typed.
    secret: bool,
    /// The struct a data table shows, and its columns.
    rows_of: Option<(Uuid, Vec<String>)>,
    /// Rust for the list a data table shows, and whether its rows can be
    /// chosen.
    rows_from: Option<(String, bool)>,
    /// The enum a pick list offers.
    choices_of: Option<Uuid>,
    rows_to_choose: Option<Uuid>,
    children: Vec<Node>,
}

impl Node {
    pub fn new(kind: WidgetType) -> Self {
        Self {
            kind,
            role: None,
            lead: false,
            slot: None,
            text: String::new(),
            name: String::new(),
            fill_width: false,
            fill_height: false,
            overrides: BTreeMap::new(),
            fit_height: false,
            centered: false,
            secret: false,
            rows_of: None,
            rows_from: None,
            choices_of: None,
            rows_to_choose: None,
            children: Vec::new(),
        }
    }

    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    /// Names the widget, and with it its state and messages.
    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// The section's title, or its main button.
    pub fn lead(mut self) -> Self {
        self.lead = true;
        self
    }

    pub fn slot(mut self, slot: Slot) -> Self {
        self.slot = Some(slot);
        self
    }

    pub fn fill_width(mut self) -> Self {
        self.fill_width = true;
        self
    }

    pub fn fill(mut self) -> Self {
        self.fill_height = true;
        self.fill_width()
    }

    pub fn decide(mut self, prop: Prop, value: Value) -> Self {
        self.overrides.insert(prop, value);
        self
    }

    pub fn fit_height(mut self) -> Self {
        self.fit_height = true;
        self
    }

    pub fn centered(mut self) -> Self {
        self.centered = true;
        self
    }

    pub fn secret(mut self) -> Self {
        self.secret = true;
        self
    }

    pub fn rows_of(mut self, struct_id: Uuid, columns: Vec<String>) -> Self {
        self.rows_of = Some((struct_id, columns));
        self
    }

    pub fn rows_from(mut self, code: String, chosen: bool) -> Self {
        self.rows_from = Some((code, chosen));
        self
    }

    pub fn choices_of(mut self, enum_id: Uuid) -> Self {
        self.choices_of = Some(enum_id);
        self
    }

    /// Offers the rows of a struct that is kept in the database.
    pub fn rows_to_choose(mut self, struct_id: Uuid) -> Self {
        self.rows_to_choose = Some(struct_id);
        self
    }

    /// Leaves out the widget with a name.
    pub fn without(mut self, name: &str) -> Self {
        self.children.retain(|child| child.name != name);
        self.children = self.children.into_iter().map(|child| child.without(name)).collect();
        self
    }

    /// Puts something in the place of the widget with a name, or after it.
    pub fn beside(mut self, name: &str, after: bool, node: &Node) -> Self {
        if let Some(at) = self.children.iter().position(|child| child.name == name) {
            self.children.insert(at + usize::from(after), node.clone());
        }
        self.children =
            self.children.into_iter().map(|child| child.beside(name, after, node)).collect();
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = Node>) -> Self {
        self.children.extend(children);
        self
    }

    /// Replaces a slot's sample content.
    pub fn with(mut self, slot: Slot, content: &[Node]) -> Self {
        if self.slot == Some(slot) {
            self.children = content.to_vec();
        } else {
            self.children = self
                .children
                .into_iter()
                .map(|child| child.with(slot, content))
                .collect();
        }
        self
    }

    /// Which child to take at each level to get to a slot.
    pub fn path_to(&self, slot: Slot) -> Option<Vec<usize>> {
        if self.slot == Some(slot) {
            return Some(Vec::new());
        }
        self.children.iter().enumerate().find_map(|(index, child)| {
            let mut path = child.path_to(slot)?;
            path.insert(0, index);
            Some(path)
        })
    }

    /// Changes the title, which every page and most sections have one of.
    pub fn titled(mut self, title: &str) -> Self {
        fn find(node: &mut Node) -> Option<&mut Node> {
            if node.kind == WidgetType::Text && node.lead {
                return Some(node);
            }
            node.children.iter_mut().find_map(find)
        }

        if let Some(node) = find(&mut self) {
            node.text = title.to_string();
        }
        self
    }

    /// The widget itself. Every ID is a stand-in until it is inserted.
    pub fn widget(&self) -> Widget {
        let mut widget = Widget::new(self.kind, WidgetId(0));
        let props = &mut widget.properties;

        if !self.text.is_empty() {
            match self.kind {
                WidgetType::TextInput => props.text_input_placeholder = self.text.clone(),
                WidgetType::Checkbox => props.checkbox_label = self.text.clone(),
                WidgetType::PickList => props.picklist_placeholder = self.text.clone(),
                _ => props.text_content = self.text.clone(),
            }
        }
        props.widget_name = self.name.clone();
        if self.fill_width {
            props.width = Length::Fill;
        }
        if self.fill_height {
            props.height = Length::Fill;
        }
        if self.fit_height {
            props.height = Length::Fit;
        }
        if self.centered {
            props.container_sizing_mode = ContainerSizingMode::Center;
            props.container_center_length = Length::Fill;
        }
        props.is_secure = self.secret;
        if let Some((struct_id, columns)) = &self.rows_of {
            props.data_table_referenced_struct = Some(*struct_id);
            props.sync_data_table_columns(columns);
        }
        if let Some((code, chosen)) = &self.rows_from {
            props.rows_from = code.clone();
            if *chosen {
                props.data_table_row_selection = DataTableSelection::Single;
            }
        }
        props.referenced_enum = self.choices_of;
        props.picklist_linked = self.rows_to_choose;

        widget.design.role = self.role.map(|id| RoleId(id.to_string()));
        widget.design.lead = self.lead;
        widget.design.overrides = self.overrides.clone();
        widget.children = self.children.iter().map(Node::widget).collect();
        widget
    }
}

/// Where a template can go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A frame around the project's pages, with buttons to switch them.
    Shell,
    /// A view of its own.
    Page,
    /// Inside another widget.
    Section,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateId(pub String);

/// What a template turns into.
#[derive(Debug, Clone)]
pub enum Content {
    /// One that comes with the builder.
    Built(Node),
    /// One the user saved.
    Saved(Box<own::Saved>),
}

#[derive(Debug, Clone)]
pub struct Template {
    pub id: TemplateId,
    pub name: String,
    pub about: String,
    pub place: Place,
    pub content: Content,
}

impl Template {
    pub fn kind(&self) -> WidgetType {
        match &self.content {
            Content::Built(node) => node.kind,
            Content::Saved(saved) => saved.kind,
        }
    }

    /// Whether the user made it, and so can remove it.
    pub fn is_own(&self) -> bool {
        matches!(self.content, Content::Saved(..))
    }

    /// What makes it work, if it was saved with that.
    pub fn whole(&self) -> Option<&whole::Whole> {
        match &self.content {
            Content::Saved(saved) => saved.whole.as_ref(),
            Content::Built(_) => None,
        }
    }

    /// The widget, ready to go into a project with these types and roles.
    pub fn widget(&self, types: &TypeSystem, design: &Design) -> Result<Widget, String> {
        match &self.content {
            Content::Built(node) => Ok(node.widget()),
            Content::Saved(saved) => {
                let mut widget: Widget = serde_json::from_value(saved.widget.clone())
                    .map_err(|error| format!("{} can't be read: {error}", self.name))?;
                own::settle_in(&mut widget, types, design);
                Ok(widget)
            }
        }
    }
}

/// Whether nothing has been put in a view yet.
pub fn is_blank(view: &AppView) -> bool {
    view.hierarchy.root().children.is_empty() && view.custom_state.is_empty()
}

/// Turns `view`, which is blank, into `page`.
///
/// A page is a container with one child, and so is a view's root, so the root
/// becomes the page rather than holding another container.
fn put(view: &mut AppView, page: Widget) {
    let root = view.hierarchy.root_mut();
    root.design = page.design;
    root.properties = page.properties;

    let id = root.id;
    for child in page.children {
        view.hierarchy
            .insert_subtree(id, child, usize::MAX)
            .expect("a template's page fits in a view");
    }
}

/// Makes a page: out of the selected view while that is blank, or as a new
/// one. Either way it ends up selected.
pub fn insert_page(
    views: &mut BTreeMap<Uuid, AppView>,
    selected: &mut Uuid,
    name: &str,
    page: Widget,
) {
    if !views.get(selected).is_some_and(is_blank) {
        *selected = add_view(views, name);
    } else if views[selected].name == "Main View" || views[selected].name == "New View" {
        let name = free_name(views, name);
        views.get_mut(selected).expect("checked above").name = name;
    }

    put(views.get_mut(selected).expect("just made"), page);
}

/// Adds a blank view after the others.
pub fn add_view(views: &mut BTreeMap<Uuid, AppView>, name: &str) -> Uuid {
    let order = views.values().map(|view| view.order + 1).max().unwrap_or(0);
    let mut view = AppView::new(free_name(views, name), order);
    view.is_main = views.is_empty();

    let id = view.id;
    views.insert(id, view);
    id
}

/// A name no view has. Views become modules, so two that differ only in case
/// or spaces are the same name.
fn free_name(views: &BTreeMap<Uuid, AppView>, name: &str) -> String {
    let taken: HashSet<_> = views.values().map(|view| to_snake_case(&view.name)).collect();

    (1..)
        .map(|n| match n {
            1 => name.to_string(),
            _ => format!("{name} {n}"),
        })
        .find(|name| !taken.contains(&to_snake_case(name)))
        .expect("some number is free")
}

/// A name for a page that is no type's either: both become a struct.
pub fn page_name(views: &BTreeMap<Uuid, AppView>, types: &[&TypeSystem], name: &str) -> String {
    let structs = types.iter().flat_map(|types| types.structs.values()).map(|def| &def.name);
    let enums = types.iter().flat_map(|types| types.enums.values()).map(|def| &def.name);
    let taken: HashSet<_> = structs.chain(enums).map(|name| to_snake_case(name)).collect();
    match taken.contains(&to_snake_case(name)) {
        true => free_name(views, &format!("{name} page")),
        false => free_name(views, name),
    }
}

/// Puts a frame around the project's pages and returns the flow that switches
/// them.
///
/// Every view that has something in it and is not shown by another becomes a
/// page. A project with none gets three to start from. The frame is what the
/// application opens with, so if the main view is a page already, a new one
/// takes over as the main view.
pub fn insert_shell(
    views: &mut BTreeMap<Uuid, AppView>,
    selected: &mut Uuid,
    shell: &Node,
    title_bar: Option<Uuid>,
) -> Option<AppFlow> {
    let mut shown: HashSet<Uuid> = title_bar.into_iter().collect();
    for view in views.values() {
        crate::schema::each_widget(view.hierarchy.root(), &mut |widget| {
            shown.extend(widget.properties.referenced_view_id);
            shown.extend(&widget.properties.extra_view_ids);
        });
    }

    let mut pages: Vec<_> = views
        .values()
        .filter(|view| !is_blank(view) && !shown.contains(&view.id))
        .map(|view| (view.order, view.id))
        .collect();
    pages.sort();
    let mut pages: Vec<Uuid> = pages.into_iter().map(|(_, id)| id).collect();

    let main = views.values().find(|view| view.is_main).map(|view| view.id);
    let frame = match main {
        Some(main) if is_blank(&views[&main]) => main,
        _ => {
            for view in views.values_mut() {
                view.is_main = false;
                view.order += 1;
            }
            let mut view = AppView::new(free_name(views, "App shell"), 0);
            view.is_main = true;
            let id = view.id;
            views.insert(id, view);
            id
        }
    };

    if pages.is_empty() {
        for (name, page) in builtin::sample_pages() {
            let id = add_view(views, name);
            put(views.get_mut(&id).expect("just added"), page.titled(name).widget());
            pages.push(id);
        }
    }

    let buttons: Vec<Node> = pages
        .iter()
        .map(|id| {
            let name = &views[id].name;
            builtin::button(name).named(format!("show {}", name.to_lowercase()))
        })
        .collect();
    let view = views.get_mut(&frame).expect("found or made above");
    put(view, shell.clone().with(Slot::Nav, &buttons).widget());
    *selected = frame;

    // The buttons and the page switcher have their IDs now.
    let mut nav = Vec::new();
    let mut switcher = None;
    crate::schema::each_widget(view.hierarchy.root(), &mut |widget| match widget.widget_type {
        WidgetType::Button => nav.push(widget.id),
        WidgetType::ViewReference => switcher = Some(widget.id),
        _ => {}
    });
    let switcher = switcher.expect("a shell shows pages");
    let props = &mut view
        .hierarchy
        .get_widget_by_id_mut(switcher)
        .expect("just found")
        .properties;
    props.referenced_view_id = Some(pages[0]);
    props.extra_view_ids = pages[1..].to_vec();

    // With one page there is nothing to switch.
    (pages.len() > 1).then(|| switch_pages(frame, switcher, &nav, &pages))
}

/// Has flows that show a page in the whole window show it in the page switcher
/// it is in now. Returns the flows this changed, as they were.
///
/// `was_main` is the view that was the main one before the frame, which flows
/// that do not name one are about.
pub fn into_switchers(
    views: &BTreeMap<Uuid, AppView>,
    flows: &mut [AppFlow],
    was_main: Option<Uuid>,
) -> Vec<AppFlow> {
    let was_main = was_main.filter(|id| views.get(id).is_some_and(|view| !view.is_main));
    let mut before = Vec::new();
    for flow in flows {
        let old = flow.clone();
        let names_view = matches!(&flow.trigger, Trigger::Events(rows) if !rows.is_empty());
        if !names_view && flow.page.is_none() {
            flow.page = was_main;
        }
        for node in &mut flow.nodes {
            if let NodeKind::GoTo(Some(Destination::Page(page))) = node.kind {
                node.kind = wiring::go_to(views, page);
            }
        }
        if *flow != old {
            before.push(old);
        }
    }
    before
}

/// A flow in which each button shows its page.
fn switch_pages(
    frame: Uuid,
    switcher: WidgetId,
    buttons: &[WidgetId],
    pages: &[Uuid],
) -> AppFlow {
    let rows = buttons
        .iter()
        .map(|button| EventRow { widget: Some((frame, *button)), ..EventRow::default() })
        .collect();
    let mut flow = AppFlow::new("Switch pages", Trigger::Events(rows));
    for (way, page) in pages.iter().enumerate() {
        let shows = Destination::Switcher { view: frame, widget: switcher, page: *page };
        flow.then(TRIGGER, way, NodeKind::GoTo(Some(shows)));
    }
    flow
}

/// A page for something to go on.
pub fn page_with_nothing() -> Widget {
    builtin::page([]).widget()
}

/// A page with one section on it, for a section chosen without a place to go.
pub fn page_with(section: Widget) -> Widget {
    let mut page = page_with_nothing();
    page.children[0].children.push(section);
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_structures::widget_hierarchy::WidgetHierarchy;

    /// Checks a whole tree against the rules for adding widgets by hand.
    fn check(hierarchy: &WidgetHierarchy, widget: &Widget) {
        for child in &widget.children {
            hierarchy
                .check_accepts_child(widget.id, child.widget_type, true)
                .unwrap_or_else(|why| panic!("{:?} in {:?}: {why}", child.widget_type, widget.widget_type));
            check(hierarchy, child);
        }
    }

    #[test]
    fn every_template_is_a_tree_a_person_could_have_built() {
        for template in builtin::all() {
            let widget = template.widget(&TypeSystem::new(), &Design::default()).unwrap();
            let page = match template.place {
                Place::Section => page_with(widget),
                _ => widget,
            };
            let mut view = AppView::new("Test".to_string(), 0);
            put(&mut view, page);
            check(&view.hierarchy, view.hierarchy.root());
        }
    }

    #[test]
    fn templates_name_no_pixels_and_no_missing_roles() {
        fn walk(node: &Node, name: &str) {
            for value in node.overrides.values() {
                assert!(!matches!(value, Value::Px(_) | Value::Own), "{name}: {value:?}");
            }
            if let Some(role) = node.role {
                let id = RoleId(role.to_string());
                for system in [
                    crate::design_system::presets::iced(),
                    crate::design_system::presets::moonveil(),
                ] {
                    assert!(system.role(&id).is_some(), "{name}: no role {role}");
                }
            }
            node.children.iter().for_each(|child| walk(child, name));
        }

        for template in builtin::all() {
            let Content::Built(node) = &template.content else { unreachable!() };
            walk(node, &template.name);
        }
    }

    #[test]
    fn a_shell_goes_around_the_pages_there_are() {
        let mut views = BTreeMap::new();
        let mut selected = add_view(&mut views, "Main View");
        let list = || builtin::list().widget();

        insert_page(&mut views, &mut selected, "List", list());
        let first = selected;
        insert_page(&mut views, &mut selected, "List", list());
        let second = selected;
        assert_eq!(views[&first].name, "List");
        assert_eq!(views[&second].name, "List 2");

        let flow = insert_shell(&mut views, &mut selected, &builtin::shell(), None);
        assert_eq!(views.len(), 3);
        assert!(views[&selected].is_main && !views[&first].is_main);
        assert_eq!(flow.expect("two pages to switch").wires.len(), 2);

        // Shown already, so a second frame leaves them alone.
        let again = insert_shell(&mut views, &mut selected, &builtin::shell(), None);
        assert!(again.is_none());
    }
}
