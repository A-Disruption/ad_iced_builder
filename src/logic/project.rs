//! How a project's views fit together, for whoever writes its Rust.
//!
//! The exported application and the preview's script hold the same views in
//! the same places, so what a flow calls a field is the same in both.

use super::parts::{self, Field};
use crate::action_system::flow::{AppFlow, Destination, FieldRef, FieldSource, NodeKind};
use crate::code_gen_version_two::builder::to_snake_case;
use crate::code_gen_version_two::events::{HeldView, ViewRefInfo, collect_view_refs};
use crate::code_gen_version_two::{generated_view_type_name, unique_names};
use crate::data_structures::types::types::{AppView, Widget, WidgetId};
use crate::enum_builder::{FieldType, TypeSystem};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use uuid::Uuid;

pub struct Project<'a> {
    pub views: &'a BTreeMap<Uuid, AppView>,
    pub types: &'a TypeSystem,
    pub main: Option<Uuid>,
    pub names: BTreeMap<Uuid, HashMap<WidgetId, String>>,
    /// The views each view holds in its page switchers.
    pub refs: BTreeMap<Uuid, Vec<ViewRefInfo>>,
    pub title_bar: Option<HeldView>,
    /// The views the main view holds because flows go to them.
    pub pages: Vec<HeldView>,
    /// What the window can show, with nothing in it if it only ever shows the
    /// main view.
    pub routes: Vec<Uuid>,
    pub places: BTreeMap<Uuid, Place>,
    /// The lists that are kept in the database.
    pub kept: Vec<Kept>,
    state: BTreeMap<Uuid, Vec<StateField>>,
}

/// A list of a view's state that is kept in the database.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub view: Uuid,
    /// Its own ID.
    pub field: Uuid,
    pub name: String,
    /// The struct of what is in it.
    pub of: Uuid,
}

/// Where a view sits.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// The view that holds everything around it: the main one, unless nothing
    /// shows this view yet.
    pub root: Uuid,
    /// How to get there from the root, as in `.side.menu`.
    pub path: String,
    /// The message something in this view arrives as, seen from what holds it.
    wraps: Vec<Wrap>,
}

/// One layer of message around another.
#[derive(Debug, Clone, PartialEq)]
struct Wrap {
    /// The module of the view that holds, with nothing for the main one.
    module: Option<String>,
    variant: String,
    /// The module of the view that is held.
    held: String,
    in_switcher: bool,
}

/// The lists that are kept, one for each table: with a second there would be
/// two answers to what is in it.
pub fn kept(views: &BTreeMap<Uuid, AppView>, types: &TypeSystem) -> Vec<Kept> {
    let mut views: Vec<&AppView> = views.values().collect();
    views.sort_by_key(|view| view.order);
    let mut kept: Vec<Kept> = Vec::new();
    for view in views {
        for field in view.custom_state.iter().filter(|field| field.kept) {
            if let Some(of) = could_keep(&field.field_type, types)
                && !kept.iter().any(|other| other.of == of)
            {
                kept.push(Kept { view: view.id, field: field.id, name: field.name.clone(), of });
            }
        }
    }
    kept
}

/// The struct in a list, if that has a table to keep the list in.
pub fn could_keep(ty: &FieldType, types: &TypeSystem) -> Option<Uuid> {
    let FieldType::Vec(item) = ty else { return None };
    let FieldType::CustomStruct(id) = **item else { return None };
    crate::database::key(types.get_struct(id)?)?;
    Some(id)
}

/// A field of a view's state and what it is there for.
#[derive(Debug, Clone, PartialEq)]
pub struct StateField {
    pub source: FieldSource,
    pub field: Field,
    /// Its type, unless only Rust has a word for it.
    pub ty: Option<FieldType>,
}

/// A field a flow uses, found.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub view: Uuid,
    /// Its name, and those of the fields inside it, as in `draft.customer`.
    pub name: String,
    /// Its type in Rust.
    pub rust: String,
    pub ty: Option<FieldType>,
}

impl<'a> Project<'a> {
    pub fn new(
        views: &'a BTreeMap<Uuid, AppView>,
        types: &'a TypeSystem,
        flows: &[AppFlow],
        title_bar: Option<HeldView>,
    ) -> Self {
        let main = views.values().find(|view| view.is_main).map(|view| view.id);
        let mut project = Self {
            views,
            types,
            main,
            names: BTreeMap::new(),
            refs: BTreeMap::new(),
            title_bar,
            pages: Vec::new(),
            routes: Vec::new(),
            places: BTreeMap::new(),
            kept: Vec::new(),
            state: BTreeMap::new(),
        };
        for view in views.values() {
            let root = view.hierarchy.root();
            project.names.insert(view.id, unique_names(root, &view.widget_state_names));
            project.refs.insert(view.id, collect_view_refs(root, views));
        }
        project.find_pages(flows);
        project.find_places();
        for view in views.values() {
            let state = project.state_of(view);
            project.state.insert(view.id, state);
        }
        project.kept = kept(views, types);
        project
    }

    /// Finds what flows can go to. Once one goes anywhere, every view that is
    /// not shown inside another is a page.
    fn find_pages(&mut self, flows: &[AppFlow]) {
        let goes_to = |id: Uuid| {
            flows.iter().filter(|flow| flow.enabled).any(|flow| {
                flow.nodes
                    .iter()
                    .any(|node| node.kind == NodeKind::GoTo(Some(Destination::Page(id))))
            })
        };
        let mut views: Vec<&AppView> = self.views.values().collect();
        views.sort_by_key(|view| view.order);
        if self.main.is_none() || !views.iter().any(|view| goes_to(view.id)) {
            return;
        }

        let bar = self.title_bar.as_ref().map(|bar| bar.view_id);
        let mut embedded: BTreeSet<Uuid> = bar.into_iter().collect();
        for refs in self.refs.values().flatten() {
            embedded.extend(refs.held().map(|(id, _)| id));
        }
        let in_main: BTreeSet<Uuid> = self.refs[&self.main.expect("checked above")]
            .iter()
            .flat_map(|refs| refs.held().map(|(id, _)| id))
            .collect();

        for view in views {
            let id = view.id;
            if Some(id) == self.main || in_main.contains(&id) {
                if Some(id) == self.main || goes_to(id) {
                    self.routes.push(id);
                }
            } else if goes_to(id) && Some(id) != bar || !embedded.contains(&id) {
                self.routes.push(id);
                let name = to_snake_case(&view.name);
                self.pages.push(HeldView {
                    view_id: id,
                    field_name: format!("{name}_page"),
                    struct_name: generated_view_type_name(&view.name),
                    variant: format!("{}Page", generated_view_type_name(&view.name)),
                    module_name: name,
                });
            }
        }
    }

    /// The views a view holds, with their fields and messages.
    fn held(&self, view: Uuid) -> Vec<(HeldView, bool)> {
        let mut held: Vec<_> = self
            .refs
            .get(&view)
            .into_iter()
            .flatten()
            .flat_map(|refs| refs.held().map(|(_, held)| (held, true)))
            .collect();
        if Some(view) == self.main {
            held.extend(self.title_bar.iter().chain(&self.pages).map(|held| (held.clone(), false)));
        }
        held
    }

    /// Views in the main view come first, and what is nearest to it before
    /// what is further in.
    fn find_places(&mut self) {
        let others = self.views.keys().copied().filter(|id| Some(*id) != self.main);
        let roots: Vec<Uuid> = self.main.into_iter().chain(others).collect();
        for root in roots {
            if self.places.contains_key(&root) {
                continue;
            }
            self.places.insert(root, Place { root, path: String::new(), wraps: Vec::new() });
            let mut next = std::collections::VecDeque::from([root]);
            while let Some(holder) = next.pop_front() {
                let place = self.places[&holder].clone();
                let module = self
                    .views
                    .get(&holder)
                    .filter(|view| !view.is_main)
                    .map(|view| to_snake_case(&view.name));
                for (held, in_switcher) in self.held(holder) {
                    if self.places.contains_key(&held.view_id) {
                        continue;
                    }
                    let mut wraps = place.wraps.clone();
                    wraps.push(Wrap {
                        module: module.clone(),
                        variant: held.variant.clone(),
                        held: held.module_name.clone(),
                        in_switcher,
                    });
                    let path = format!("{}.{}", place.path, held.field_name);
                    self.places.insert(held.view_id, Place { root, path, wraps });
                    next.push_back(held.view_id);
                }
            }
        }
    }

    fn state_of(&self, view: &AppView) -> Vec<StateField> {
        let names = &self.names[&view.id];
        let mut state = Vec::new();
        crate::schema::each_widget(view.hierarchy.root(), &mut |widget: &Widget| {
            let name = names.get(&widget.id).map(|name| to_snake_case(name)).unwrap_or_default();
            for field in parts::fields(widget, names, self.types, &self.refs[&view.id]) {
                let suffix = field.name.strip_prefix(&name).unwrap_or(&field.name).to_string();
                state.push(StateField {
                    source: FieldSource::Widget(widget.id, suffix),
                    ty: self.field_type(&field.ty),
                    field,
                });
            }
        });
        state.extend(view.custom_state.iter().map(|own| StateField {
            source: FieldSource::Own(own.id),
            field: Field {
                name: own.name.clone(),
                ty: own.field_type.rust_type(self.types),
                // The rows come once they are loaded.
                initial: match own.kept && could_keep(&own.field_type, self.types).is_some() {
                    true => "Vec::new()".to_string(),
                    false => own.initial(self.types),
                },
                public: true,
            },
            ty: Some(own.field_type.clone()),
        }));
        state
    }

    pub fn state(&self, view: Uuid) -> &[StateField] {
        self.state.get(&view).map_or(&[], Vec::as_slice)
    }

    /// The type a piece of Rust names.
    fn field_type(&self, rust: &str) -> Option<FieldType> {
        let inside = |wrapper: &str| rust.strip_prefix(wrapper)?.strip_suffix('>');
        if let Some(inner) = inside("Option<") {
            return Some(FieldType::Option(Box::new(self.field_type(inner)?)));
        }
        if let Some(inner) = inside("Vec<") {
            return Some(FieldType::Vec(Box::new(self.field_type(inner)?)));
        }
        FieldType::choices(self.types).into_iter().find(|ty| ty.rust_type(self.types) == rust)
    }

    pub fn find(&self, field: &FieldRef) -> Option<Found> {
        let state = self.state(field.view).iter().find(|state| state.source == field.source)?;
        let mut found = Found {
            view: field.view,
            name: state.field.name.clone(),
            rust: state.field.ty.clone(),
            ty: state.ty.clone(),
        };
        for step in &field.path {
            let Some(FieldType::CustomStruct(id)) = found.ty else {
                return None;
            };
            let inner = self.types.get_struct(id)?.fields.iter().find(|inner| inner.id == *step)?;
            found.name = format!("{}.{}", found.name, inner.name);
            found.rust = inner.field_type.rust_type(self.types);
            found.ty = Some(inner.field_type.clone());
        }
        Some(found)
    }

    /// Rust that shows what a piece of Rust in a view comes to. A field is
    /// written the way a table would, so that an optional one works, too.
    pub fn text_of(&self, view: Uuid, code: &str) -> String {
        match self.type_in(view, code) {
            Some(ty) => ty.text_expr(code, self.types),
            None => format!("({code}).to_string()"),
        }
    }

    /// The type of a field, given Rust that is nothing but the way to it.
    pub fn type_in(&self, view: Uuid, code: &str) -> Option<FieldType> {
        let mut steps = code.strip_prefix("self.")?.split('.');
        let first = steps.next()?;
        let mut ty = self.state(view).iter().find(|state| state.field.name == first)?.ty.clone()?;
        for step in steps {
            let FieldType::CustomStruct(id) = ty else {
                return None;
            };
            let fields = &self.types.get_struct(id)?.fields;
            ty = fields.iter().find(|field| field.name == step)?.field_type.clone();
        }
        Some(ty)
    }

    /// How a view gets to one inside it, as in `.side.menu`. Nothing if it is
    /// somewhere else.
    pub fn path(&self, from: Uuid, to: Uuid) -> Option<String> {
        let (from, to) = (self.places.get(&from)?, self.places.get(&to)?);
        let rest = to.path.strip_prefix(&from.path)?;
        let whole = rest.is_empty() || rest.starts_with('.');
        (from.root == to.root && whole).then(|| rest.to_string())
    }

    /// Whether the main view shows a view, itself or through others.
    pub fn has_database(&self) -> bool {
        // What is linked to has to be read, whether a list has it or not.
        self.kept.iter().any(|kept| self.is_shown(kept.view)) || !self.types.linked().is_empty()
    }

    pub fn is_shown(&self, view: Uuid) -> bool {
        self.places.get(&view).is_some_and(|place| Some(place.root) == self.main)
    }

    /// The view held by the main one that a view is inside of, by its field.
    pub fn branch(&self, view: Uuid) -> Option<&str> {
        self.places.get(&view)?.path.split('.').nth(1)
    }

    /// The pattern for a message of a view, seen from the main view's field
    /// that holds it.
    pub fn reported(&self, view: Uuid, message: &str) -> String {
        let place = &self.places[&view];
        let last = place.wraps.last().expect("it is held by something");
        let mut pattern = format!("{}::Message::{message}", last.held);
        for wrap in place.wraps.iter().skip(1).rev() {
            let module = wrap.module.as_deref().expect("only the first is held by the main view");
            pattern = match wrap.in_switcher {
                true => format!(
                    "{module}::Message::ViewMessages({module}::ViewMessages::{}({pattern}))",
                    wrap.variant
                ),
                false => format!("{module}::Message::{}({pattern})", wrap.variant),
            };
        }
        pattern
    }

    /// The variant of `View` for a page.
    pub fn route(&self, view: Uuid) -> Option<String> {
        self.routes.contains(&view).then(|| generated_view_type_name(&self.views[&view].name))
    }
}
