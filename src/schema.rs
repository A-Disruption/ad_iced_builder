//! What a project's structs, enums and state are used for, and how they hang
//! together.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::action_system::CustomStateField;
use crate::action_system::flow::{AppFlow, Destination, NodeKind};
use crate::code_gen_version_two::events::collect_view_refs;
use crate::logic::flows::{formulas_mut, home, renamed_field, with_names};
use crate::logic::parts::{self, mentions};
use crate::logic::project::{could_keep, kept};
use crate::data_structures::types::types::{AppView, Widget, WidgetId, WidgetType};
use crate::enum_builder::{self, FieldDef, FieldOwner, FieldType, TypeId, TypeSystem};

/// Everything that would be left pointing at nothing if this type went away.
pub fn uses(
    target: TypeId,
    types: &TypeSystem,
    views: &BTreeMap<Uuid, AppView>,
    flows: &[AppFlow],
) -> Vec<String> {
    let of_target = |field_type: &FieldType| field_type.about() == Some(target);
    let mut found = Vec::new();

    // What a type says about itself goes with it.
    for def in types.all_structs() {
        if TypeId::Struct(def.id) != target {
            for field in def.fields.iter().filter(|field| of_target(&field.field_type)) {
                found.push(format!("{}.{}", def.name, field.name));
            }
        }
    }
    for def in types.all_enums() {
        if TypeId::Enum(def.id) != target {
            for variant in &def.variants {
                for field in variant.fields.iter().filter(|field| of_target(&field.field_type)) {
                    found.push(format!("{}::{}.{}", def.name, variant.name, field.name));
                }
            }
        }
    }

    for view in views.values() {
        for field in view.custom_state.iter().filter(|field| of_target(&field.field_type)) {
            found.push(format!("{} state: {}", view.name, field.name));
        }
        each_widget(view.hierarchy.root(), &mut |widget| {
            if widget_types(widget).contains(&target) {
                let name = match widget.properties.widget_name.as_str() {
                    "" => format!("{:?}", widget.widget_type),
                    name => name.to_string(),
                };
                found.push(format!("{}: {name}", view.name));
            }
        });
    }

    // A flow has the IDs of what is inside the type, or its name in a formula.
    let inside: Vec<String> = match target {
        TypeId::Enum(id) => types
            .get_enum(id)
            .map(|def| def.variants.iter().map(|variant| variant.id.to_string()).collect()),
        TypeId::Struct(id) => types
            .get_struct(id)
            .map(|def| def.fields.iter().map(|field| field.id.to_string()).collect()),
    }
    .unwrap_or_default();
    let itself = match target {
        TypeId::Enum(id) | TypeId::Struct(id) => id.to_string(),
    };
    for flow in flows {
        let json = serde_json::to_string(flow).unwrap_or_default();
        let named = types.name(target).is_some_and(|name| {
            let mut nodes = flow.nodes.clone();
            nodes.iter_mut().flat_map(formulas_mut).any(|code| mentions(code, name))
        });
        if named || json.contains(&itself) || inside.iter().any(|id| json.contains(id)) {
            found.push(format!("Flow: {}", flow.name));
        }
    }

    found
}

/// The types a widget reads from.
fn widget_types(widget: &Widget) -> Vec<TypeId> {
    let props = &widget.properties;
    props
        .referenced_enum
        .map(TypeId::Enum)
        .into_iter()
        .chain(props.table_referenced_struct.map(TypeId::Struct))
        .chain(props.data_table_referenced_struct.map(TypeId::Struct))
        .collect()
}

pub fn each_widget<'w>(widget: &'w Widget, visit: &mut impl FnMut(&'w Widget)) {
    visit(widget);
    for child in &widget.children {
        each_widget(child, visit);
    }
}

/// Whether a view is another one or shows it, however far inside.
pub fn is_in(views: &BTreeMap<Uuid, AppView>, view: Uuid, shown: Uuid) -> bool {
    let mut seen = BTreeSet::new();
    let mut left = vec![view];
    while let Some(id) = left.pop() {
        if id == shown {
            return true;
        }
        if let Some(view) = views.get(&id).filter(|_| seen.insert(id)) {
            each_widget(view.hierarchy.root(), &mut |widget| left.extend(shows(widget)));
        }
    }
    false
}

/// The views a widget shows.
pub fn shows(widget: &Widget) -> impl Iterator<Item = Uuid> {
    let props = &widget.properties;
    let others = props.extra_view_ids.iter().copied();
    let all = props.referenced_view_id.into_iter().chain(others);
    all.filter(|_| widget.widget_type == WidgetType::ViewReference)
}

/// Takes out what shows a view inside itself, which would never end. Returns
/// the views it was in.
pub fn break_loops(views: &mut BTreeMap<Uuid, AppView>) -> Vec<Uuid> {
    // The outer views come first, and keep what they show.
    let mut ids: Vec<Uuid> = views.keys().copied().collect();
    ids.sort_by_key(|id| std::cmp::Reverse((!views[id].is_main, views[id].order)));
    let mut looped = Vec::new();
    for id in ids {
        let mut bad = Vec::new();
        each_widget(views[&id].hierarchy.root(), &mut |widget| {
            bad.extend(shows(widget).filter(|shown| is_in(views, *shown, id)));
        });
        if bad.is_empty() {
            continue;
        }
        looped.push(id);
        let view = views.get_mut(&id).expect("it is one of them");
        each_widget_mut(view.hierarchy.root_mut(), &mut |widget| {
            let props = &mut widget.properties;
            props.extra_view_ids.retain(|shown| !bad.contains(shown));
            if props.referenced_view_id.is_some_and(|shown| bad.contains(&shown)) {
                props.referenced_view_id = match props.extra_view_ids.is_empty() {
                    true => None,
                    false => Some(props.extra_view_ids.remove(0)),
                };
            }
        });
    }
    looped
}

/// Makes the view that shows the main one the main one: the application begins
/// with what is around the others. Flows that were about the main view without
/// saying so stay about that one.
pub fn put_main_outside(views: &mut BTreeMap<Uuid, AppView>, flows: &mut [AppFlow]) -> bool {
    let Some(old) = views.values().find(|view| view.is_main).map(|view| view.id) else {
        return false;
    };
    let mut new = old;
    // Without loops this comes to an end.
    while let Some(holder) = views.values().filter(|view| view.id != new && view.id != old).filter(|view| {
        let mut holds = false;
        each_widget(view.hierarchy.root(), &mut |widget| holds |= shows(widget).any(|id| id == new));
        holds
    }).min_by_key(|view| view.order)
    {
        new = holder.id;
    }
    if new == old {
        return false;
    }
    for view in views.values_mut() {
        view.is_main = view.id == new;
    }
    for flow in flows {
        if home(flow, Some(old)) == old && home(flow, Some(new)) != old {
            flow.page = Some(old);
        }
    }
    true
}

/// Puts the pages that a switcher's pages lead to in there with them, and has
/// their flows switch it instead of taking up the whole window. Returns the
/// flows that changed, as they were before, and whether any page came.
pub fn bring_pages(
    views: &mut BTreeMap<Uuid, AppView>,
    flows: &mut [AppFlow],
    view: Uuid,
    widget: WidgetId,
) -> (Vec<AppFlow>, bool) {
    let main = views.values().find(|view| view.is_main).map(|view| view.id);
    let held = |views: &BTreeMap<Uuid, AppView>| -> Vec<Uuid> {
        let found = views.get(&view).and_then(|view| view.hierarchy.get_widget_by_id(widget));
        found.into_iter().flat_map(shows).collect()
    };
    let before = held(views);
    let mut pages = before.clone();
    let mut at = 0;
    while let Some(page) = pages.get(at).copied() {
        at += 1;
        for node in flows.iter().filter(|flow| home(flow, main) == page).flat_map(|flow| &flow.nodes) {
            if let NodeKind::GoTo(Some(Destination::Page(to))) = node.kind
                && !pages.contains(&to)
                && views.contains_key(&to)
                && !is_in(views, to, view)
            {
                pages.push(to);
            }
        }
    }
    let Some(switcher) = views.get_mut(&view).and_then(|view| view.hierarchy.get_widget_by_id_mut(widget))
    else {
        return (Vec::new(), false);
    };
    switcher.properties.extra_view_ids.extend(&pages[before.len()..]);
    if pages.len() < 2 {
        return (Vec::new(), false);
    }

    let mut changed = Vec::new();
    for flow in flows.iter_mut().filter(|flow| pages.contains(&home(flow, main))) {
        let old = flow.clone();
        for node in &mut flow.nodes {
            if let NodeKind::GoTo(Some(to)) = &mut node.kind
                && let Destination::Page(page) = *to
                && pages.contains(&page)
            {
                *to = Destination::Switcher { view, widget, page };
            }
        }
        if *flow != old {
            changed.push(old);
        }
    }
    (changed, pages.len() > before.len())
}

pub fn each_widget_mut(widget: &mut Widget, visit: &mut impl FnMut(&mut Widget)) {
    visit(widget);
    for child in &mut widget.children {
        each_widget_mut(child, visit);
    }
}

/// What everything was called before an edit.
///
/// Types refer to each other by ID, but data table columns, style conditions
/// and formulas keep the names of fields, variants and state. This is how they
/// find out about a new one.
pub struct Names {
    types: TypeSystem,
    state: BTreeMap<(Uuid, Uuid), String>,
    /// The page switchers, by the view and the widget.
    switchers: HashMap<(Uuid, WidgetId), Switcher>,
}

/// What a page switcher is in Rust.
struct Switcher {
    /// The state that says which page it is on, and its type.
    field: String,
    selection: String,
    /// Each page with its variant.
    pages: Vec<(Uuid, String)>,
}

/// A page switcher of a view with other names, or with another page in the
/// place of one.
struct Reswitched {
    view: Uuid,
    widget: WidgetId,
    selection: (String, String),
    /// The page and its variant, before and now.
    pages: Vec<((Uuid, String), (Uuid, String))>,
}

fn switched(views: &BTreeMap<Uuid, AppView>) -> HashMap<(Uuid, WidgetId), Switcher> {
    let mut all = HashMap::new();
    for view in views.values() {
        for refs in collect_view_refs(view.hierarchy.root(), views) {
            let pages = std::iter::once(refs.referenced_view_id).chain(refs.extra_view_ids.iter().copied());
            let pages = pages.filter_map(|page| Some((page, refs.selection(page)?))).collect();
            let field = format!("{}_selection", refs.field_name);
            all.insert((view.id, refs.widget_id), Switcher { field, selection: refs.selection_type(), pages });
        }
    }
    all
}

/// One thing that is called something else now.
struct Renamed {
    enums: Vec<(String, String)>,
    structs: Vec<(String, String)>,
    /// The enum by the name it has now, then the variant's old and new one.
    variants: Vec<(String, String, String)>,
    /// By struct.
    fields: Vec<(Uuid, String, String)>,
    /// By view and field.
    state: Vec<(Uuid, Uuid, String, String)>,
    switchers: Vec<Reswitched>,
    /// The types, and each view's state with its type, as they are now.
    types: TypeSystem,
    now: Vec<(Uuid, String, FieldType)>,
}

impl Names {
    pub fn new(types: &TypeSystem, views: &BTreeMap<Uuid, AppView>) -> Self {
        Self {
            types: types.clone(),
            state: views
                .values()
                .flat_map(|view| {
                    view.custom_state
                        .iter()
                        .map(|field| ((view.id, field.id), field.name.clone()))
                })
                .collect(),
            switchers: switched(views),
        }
    }

    fn renamed(&self, types: &TypeSystem, views: &BTreeMap<Uuid, AppView>) -> Renamed {
        let changed = |old: &str, new: &str| (old != new).then(|| (old.to_string(), new.to_string()));
        let mut renamed = Renamed {
            enums: Vec::new(),
            structs: Vec::new(),
            variants: Vec::new(),
            fields: Vec::new(),
            state: Vec::new(),
            switchers: Vec::new(),
            types: types.clone(),
            now: Vec::new(),
        };
        for view in views.values() {
            renamed.now.extend(view.custom_state.iter().map(|field| {
                (view.id, field.name.clone(), field.field_type.clone())
            }));
        }

        for (id, old) in &self.types.enums {
            let Some(new) = types.enums.get(id) else { continue };
            renamed.enums.extend(changed(&old.name, &new.name));

            for old in &old.variants {
                if let Some(variant) = new.variants.iter().find(|variant| variant.id == old.id)
                    && let Some((from, to)) = changed(&old.name, &variant.name)
                {
                    renamed.variants.push((new.name.clone(), from, to));
                }
            }
        }
        for (id, old) in &self.types.structs {
            let Some(new) = types.structs.get(id) else { continue };
            renamed.structs.extend(changed(&old.name, &new.name));
            let find = |id: Uuid| new.fields.iter().find(|field: &&FieldDef| field.id == id);

            for old in &old.fields {
                if let Some((from, to)) = find(old.id).and_then(|new| changed(&old.name, &new.name)) {
                    renamed.fields.push((*id, from, to));
                }
            }
        }
        let now = switched(views);
        for ((view, widget), old) in &self.switchers {
            let Some(new) = now.get(&(*view, *widget)) else { continue };
            let has = |all: &Switcher, id: Uuid| all.pages.iter().any(|(page, _)| *page == id);
            let mut pages = Vec::new();
            for (at, page) in old.pages.iter().enumerate() {
                let same = new.pages.iter().find(|(id, _)| *id == page.0);
                // Another one in its place takes over what was about it.
                let instead = new
                    .pages
                    .get(at)
                    .filter(|(id, _)| old.pages.len() == new.pages.len() && !has(old, *id));
                pages.extend(same.or(instead).map(|now| (page.clone(), now.clone())));
            }
            if let Some((from, to)) = changed(&old.field, &new.field) {
                renamed.state.push((*view, Uuid::nil(), from, to));
            }
            pages.retain(|(from, to)| from != to || old.selection != new.selection);
            if !pages.is_empty() {
                let selection = (old.selection.clone(), new.selection.clone());
                renamed.switchers.push(Reswitched { view: *view, widget: *widget, selection, pages });
            }
        }
        for ((view, id), old) in &self.state {
            let new = views
                .get(view)
                .and_then(|view| view.custom_state.iter().find(|field| field.id == *id));
            if let Some((from, to)) = new.and_then(|new| changed(old, &new.name)) {
                renamed.state.push((*view, *id, from, to));
            }
        }

        renamed
    }

    /// Passes on every name that changed since.
    pub fn follow(
        self,
        types: &TypeSystem,
        views: &mut BTreeMap<Uuid, AppView>,
        flows: &mut [AppFlow],
    ) {
        let renamed = self.renamed(types, views);

        for view in views.values_mut() {
            let view_id = view.id;

            for field in &mut view.custom_state {
                field.default_expr = renamed.in_code(&field.default_expr, view_id);
            }

            each_widget_mut(view.hierarchy.root_mut(), &mut |widget| {
                let props = &mut widget.properties;

                for (id, from, to) in &renamed.fields {
                    if props.data_table_referenced_struct == Some(*id) {
                        for column in &mut props.data_table_columns {
                            if column.field == *from {
                                column.field = to.clone();
                            }
                        }
                    }
                }
                props.rows_from = renamed.in_code(&props.rows_from, view_id);
                for text in [&mut props.text_content, &mut props.alert_description] {
                    if !parts::pieces(text).iter().all(|p| matches!(p, parts::Piece::Text(_))) {
                        *text = parts::with_values(text, |code| renamed.in_code(code, view_id));
                    }
                }
                if let Some(field) = &mut props.style_condition_field {
                    for (view, _, from, to) in &renamed.state {
                        if *view == view_id && field == from {
                            *field = to.clone();
                            break;
                        }
                    }
                }
                if let Some(value) = &mut props.style_condition_value
                    && let Some((type_name, variant)) = value.split_once("::")
                {
                    let (mut type_name, mut variant) = (type_name.to_string(), variant.to_string());
                    renamed.enum_value(&mut type_name, &mut variant);
                    if let Some((selection, page)) = renamed.shown(view_id, &type_name, &variant) {
                        (type_name, variant) = (selection.to_string(), page.to_string());
                    }
                    *value = format!("{type_name}::{variant}");
                }
            });
        }

        let main = views.values().find(|view| view.is_main).map(|view| view.id);
        for flow in flows {
            let home = home(flow, main);
            for node in &mut flow.nodes {
                if let NodeKind::GoTo(Some(Destination::Switcher { view, widget, page })) = &mut node.kind
                    && let Some(switcher) =
                        renamed.switchers.iter().find(|it| it.view == *view && it.widget == *widget)
                    && let Some((_, now)) = switcher.pages.iter().find(|(old, _)| old.0 == *page)
                {
                    *page = now.0;
                }
            }
            for code in flow.nodes.iter_mut().flat_map(formulas_mut) {
                *code = renamed.in_code(code, home);
            }
        }
    }
}

impl Renamed {
    /// What the variant of a page switcher in a view is called now.
    fn shown(&self, view: Uuid, selection: &str, variant: &str) -> Option<(&str, &str)> {
        let of_view = self.switchers.iter().filter(|it| it.view == view && it.selection.0 == selection);
        of_view
            .flat_map(|it| it.pages.iter().map(move |page| (it, page)))
            .find(|(_, (old, _))| old.1 == variant)
            .map(|(it, (_, now))| (it.selection.1.as_str(), now.1.as_str()))
    }

    fn enum_value(&self, type_name: &mut String, variant: &mut String) {
        if let Some((_, to)) = self.enums.iter().find(|(from, _)| from == type_name) {
            *type_name = to.clone();
        }
        if let Some((.., to)) = self
            .variants
            .iter()
            .find(|(name, from, _)| name == type_name && from == variant)
        {
            *variant = to.clone();
        }
    }

    /// A piece of Rust in a view, with the new names.
    fn in_code(&self, code: &str, view: Uuid) -> String {
        let mut code = with_names(code, |before, name| {
            // By now the enum may have its new name in front of the variant.
            let variant = self.variants.iter().find(|(owner, from, _)| {
                let old = self.enums.iter().find(|(_, to)| to == owner).map(|(from, _)| from);
                name == from && (before == owner || Some(before) == old.map(String::as_str))
            });
            let types = || self.enums.iter().chain(&self.structs).find(|(from, _)| from == name);
            variant.map(|(.., to)| to.clone()).or_else(|| types().map(|(_, to)| to.clone()))
        });
        for switcher in self.switchers.iter().filter(|it| it.view == view) {
            let old = switcher.selection.0.as_str();
            // Before the name of the type changes, which the variant goes by.
            code = with_names(&code, |before, name| {
                let now = (before == old).then(|| self.shown(view, old, name));
                now.flatten().map(|(_, variant)| variant.to_string())
            });
            code = with_names(&code, |_, name| (name == old).then(|| switcher.selection.1.clone()));
        }
        for (_, _, from, to) in self.state.iter().filter(|(owner, ..)| *owner == view) {
            code = renamed_field(&code, from, to);
        }
        match self.fields.is_empty() {
            true => code,
            false => self.in_paths(&code, view),
        }
    }

    /// The same for the fields of structs, as in `self.order.total`.
    fn in_paths(&self, code: &str, view: Uuid) -> String {
        use crate::logic::check::{Token, tokens};

        enum At {
            Elsewhere,
            /// After `self`.
            View,
            /// After something of this type.
            Value(FieldType),
        }
        let mut at = At::Elsewhere;
        let mut dot = false;
        let mut written = String::new();
        for (token, piece) in tokens(code) {
            let mut new = piece.to_string();
            match token {
                Token::Name => {
                    at = match (&at, dot) {
                        (At::View, true) => {
                            let state =
                                self.now.iter().find(|(id, name, _)| *id == view && name == piece);
                            state.map_or(At::Elsewhere, |(.., ty)| At::Value(ty.clone()))
                        }
                        (At::Value(FieldType::CustomStruct(id)), true) => {
                            let other = self
                                .fields
                                .iter()
                                .find(|(owner, from, _)| owner == id && from == piece);
                            if let Some((.., to)) = other {
                                new = to.clone();
                            }
                            let def = self.types.get_struct(*id);
                            let field = def
                                .and_then(|def| def.fields.iter().find(|field| field.name == new));
                            field.map_or(At::Elsewhere, |field| At::Value(field.field_type.clone()))
                        }
                        _ if piece == "self" => At::View,
                        _ => At::Elsewhere,
                    };
                    dot = false;
                }
                Token::Mark if piece == "." && !dot => dot = true,
                _ => {
                    at = At::Elsewhere;
                    dot = false;
                }
            }
            written.push_str(&new);
        }
        written
    }
}

// ─── Tables ──────────────────────────────────────────────────────────────────

/// One table on the schema page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TableId {
    /// The state of a view.
    State(Uuid),
    Struct(Uuid),
    Enum(Uuid),
}

impl From<TypeId> for TableId {
    fn from(id: TypeId) -> Self {
        match id {
            TypeId::Enum(id) => Self::Enum(id),
            TypeId::Struct(id) => Self::Struct(id),
        }
    }
}

impl TableId {
    pub fn type_id(self) -> Option<TypeId> {
        match self {
            Self::State(_) => None,
            Self::Struct(id) => Some(TypeId::Struct(id)),
            Self::Enum(id) => Some(TypeId::Enum(id)),
        }
    }
}

/// One row of a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowId {
    /// A struct's field, or one the user gave a view.
    Field(Uuid),
    Variant(Uuid),
    /// Something a variant carries: the variant, then the field.
    VariantField(Uuid, Uuid),
    /// State a widget brings along, and which of its fields this is.
    Widget(WidgetId, usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: RowId,
    pub name: String,
    /// The type as words, or as Rust for state a widget made.
    pub type_label: String,
    /// `None` for a variant, and for state that is not the user's to change.
    pub field_type: Option<FieldType>,
    /// What the user's own state starts as.
    pub initial: Option<Initial>,
    /// Whether a list is kept in the database, if it could be.
    pub kept: Option<bool>,
    /// Why the project cannot be built with this in it.
    pub problem: Option<String>,
}

/// Rust for the value a piece of state starts with.
#[derive(Debug, Clone, PartialEq)]
pub struct Initial {
    /// What its type starts as.
    pub of_type: String,
    /// What the user wants instead, or nothing.
    pub own: String,
}

impl Row {
    /// The table this row points at.
    pub fn target(&self) -> Option<TableId> {
        self.field_type.as_ref()?.about().map(TableId::from)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub id: TableId,
    pub name: String,
    pub rows: Vec<Row>,
}

/// State a widget brings along: the widget, the field's name and its Rust type.
pub type WidgetState = (WidgetId, String, String);

/// Every table: the views' state in the order of the views, then structs and
/// enums by name.
pub fn tables(
    types: &TypeSystem,
    views: &BTreeMap<Uuid, AppView>,
    widget_state: &BTreeMap<Uuid, Vec<WidgetState>>,
) -> Vec<Table> {
    let row = |id, name: &str, field_type: &FieldType| Row {
        id,
        name: name.to_string(),
        type_label: field_type.label(types),
        field_type: Some(field_type.clone()),
        initial: None,
        kept: None,
        problem: match field_type.base() {
            FieldType::Missing(name) => Some(format!("There is no type called '{name}'")),
            _ => None,
        },
    };

    let mut ordered: Vec<&AppView> = views.values().collect();
    ordered.sort_by_key(|view| (!view.is_main, view.order));

    let state = ordered.into_iter().map(|view| {
        let own = view
            .custom_state
            .iter()
            .map(|field| Row {
                initial: Some(Initial {
                    of_type: field.field_type.default_value(types),
                    own: field.default_expr.clone(),
                }),
                kept: crate::logic::project::could_keep(&field.field_type, types)
                    .map(|_| field.kept),
                ..row(RowId::Field(field.id), &field.name, &field.field_type)
            });

        let mut counts = BTreeMap::new();
        let made = widget_state.get(&view.id).into_iter().flatten().map(|(widget, name, ty)| {
            let count = counts.entry(widget.0).or_insert(0);
            *count += 1;
            Row {
                id: RowId::Widget(*widget, *count - 1),
                name: name.clone(),
                type_label: ty.clone(),
                field_type: None,
                initial: None,
                kept: None,
                problem: None,
            }
        });

        let mut rows: Vec<Row> = own.chain(made).collect();
        let problems: Vec<Option<String>> = rows
            .iter()
            .map(|row| {
                row.field_type.as_ref()?;
                check_state_name(&row.name, Some(row.id), &rows).err()
            })
            .collect();
        for (row, problem) in rows.iter_mut().zip(problems) {
            row.problem = row.problem.take().or(problem);
        }

        Table {
            id: TableId::State(view.id),
            name: view.name.clone(),
            rows,
        }
    });

    let structs = types.all_structs().into_iter().map(|def| Table {
        id: TableId::Struct(def.id),
        name: def.name.clone(),
        rows: def
            .fields
            .iter()
            .map(|field| row(RowId::Field(field.id), &field.name, &field.field_type))
            .collect(),
    });

    let enums = types.all_enums().into_iter().map(|def| Table {
        id: TableId::Enum(def.id),
        name: def.name.clone(),
        rows: def
            .variants
            .iter()
            .flat_map(|variant| {
                let head = Row {
                    id: RowId::Variant(variant.id),
                    name: variant.name.clone(),
                    type_label: String::new(),
                    field_type: None,
                    initial: None,
                    kept: None,
                    problem: None,
                };
                let fields = variant.fields.iter().map(|field| {
                    row(
                        RowId::VariantField(variant.id, field.id),
                        &field.name,
                        &field.field_type,
                    )
                });
                std::iter::once(head).chain(fields)
            })
            .collect(),
    });

    state.chain(structs).chain(enums).collect()
}

// ─── Layout ──────────────────────────────────────────────────────────────────

/// Where the tables sit and where the camera is, saved with the project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    placed: Vec<(TableId, [f32; 2])>,
    /// Pan and zoom, or `None` to fit everything.
    pub camera: Option<([f32; 2], f32)>,
}

impl Layout {
    pub fn at(&self, id: TableId) -> Option<[f32; 2]> {
        self.placed
            .iter()
            .find(|(placed, _)| *placed == id)
            .map(|(_, at)| *at)
    }

    pub fn place(&mut self, id: TableId, at: [f32; 2]) {
        match self.placed.iter_mut().find(|(placed, _)| *placed == id) {
            Some((_, old)) => *old = at,
            None => self.placed.push((id, at)),
        }
    }

    /// Whether nothing has been put anywhere by hand.
    pub fn is_automatic(&self) -> bool {
        self.placed.is_empty()
    }

    /// Forgets where everything was put, so it all falls into place again.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Where every table goes: where it was put, or else where
    /// [`arrange`] has it, moved down past whatever is in the way.
    pub fn positions(&self, tables: &[Table], size: impl Fn(&Table) -> [f32; 2]) -> Vec<[f32; 2]> {
        let arranged = arrange(tables, &size);
        let mut taken: Vec<([f32; 2], [f32; 2])> = tables
            .iter()
            .filter_map(|table| Some((self.at(table.id)?, size(table))))
            .collect();
        let any_placed = !taken.is_empty();

        tables
            .iter()
            .zip(arranged)
            .map(|(table, mut at)| {
                if let Some(at) = self.at(table.id) {
                    return at;
                }
                let own = size(table);
                while any_placed
                    && let Some((other, theirs)) = taken.iter().find(|(other, theirs)| {
                        at[0] < other[0] + theirs[0]
                            && other[0] < at[0] + own[0]
                            && at[1] < other[1] + theirs[1]
                            && other[1] < at[1] + own[1]
                    })
                {
                    at[1] = other[1] + theirs[1] + GAP[1];
                }
                taken.push((at, own));
                at
            })
            .collect()
    }
}

/// The space left between tables.
const GAP: [f32; 2] = [90.0, 30.0];

/// How tall a column gets before the rest goes beside it.
const COLUMN_HEIGHT: f32 = 1400.0;

/// Lays tables out in columns, so that lines run from left to right: state
/// first, then what it uses, then what that uses.
pub fn arrange(tables: &[Table], size: impl Fn(&Table) -> [f32; 2]) -> Vec<[f32; 2]> {
    let index = |id: TableId| tables.iter().position(|table| table.id == id);
    let targets: Vec<Vec<usize>> = tables
        .iter()
        .map(|table| {
            table
                .rows
                .iter()
                .filter_map(|row| row.target().and_then(index))
                .collect()
        })
        .collect();

    // Types can hold lists of each other in a circle, so a table is only ever
    // pushed as far right as there are tables.
    let mut layer: Vec<usize> = tables
        .iter()
        .map(|table| match table.id {
            TableId::State(_) => 0,
            _ => 1,
        })
        .collect();
    let mut path = Vec::new();
    for from in 0..tables.len() {
        push_right(from, &targets, &mut layer, &mut path);
    }

    let mut at = vec![[0.0; 2]; tables.len()];
    let mut x = 0.0;
    for current in 0..=layer.iter().copied().max().unwrap_or(0) {
        let mut members: Vec<usize> = (0..tables.len()).filter(|i| layer[*i] == current).collect();
        // Beside whatever points at them, so lines cross less.
        let height = |i: usize| {
            let from: Vec<f32> = (0..tables.len())
                .filter(|from| layer[*from] < current && targets[*from].contains(&i))
                .map(|from| at[from][1])
                .collect();
            match from.len() {
                0 => f32::MAX,
                count => from.iter().sum::<f32>() / count as f32,
            }
        };
        let heights: BTreeMap<usize, f32> = members.iter().map(|i| (*i, height(*i))).collect();
        members.sort_by(|a, b| heights[a].total_cmp(&heights[b]));

        let (mut y, mut width) = (0.0, 0.0_f32);
        for member in members {
            let own = size(&tables[member]);
            if y > 0.0 && y + own[1] > COLUMN_HEIGHT {
                x += width + GAP[0];
                (y, width) = (0.0, 0.0);
            }
            at[member] = [x, y];
            y += own[1] + GAP[1];
            width = width.max(own[0]);
        }
        if width > 0.0 {
            x += width + GAP[0];
        }
    }
    at
}

fn push_right(from: usize, targets: &[Vec<usize>], layer: &mut [usize], path: &mut Vec<usize>) {
    path.push(from);
    for &to in &targets[from] {
        if !path.contains(&to) && layer[to] <= layer[from] {
            layer[to] = layer[from] + 1;
            push_right(to, targets, layer, path);
        }
    }
    path.pop();
}

// ─── Edits ───────────────────────────────────────────────────────────────────

/// A table, or a row in one.
pub type Place = (TableId, Option<RowId>);

/// A change to the project's data, from the schema page or a view's settings.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    AddStruct,
    AddEnum,
    RemoveTable(TableId),
    RenameTable(TableId, String),
    /// A field, or a variant when the table is an enum.
    AddRow(TableId),
    /// Something for a variant to carry: the enum, then the variant.
    AddVariantField(Uuid, Uuid),
    RenameRow(TableId, RowId, String),
    SetType(TableId, RowId, FieldType),
    /// Rust for what a view's own state starts as.
    SetInitial(TableId, RowId, String),
    /// One place down, or else up.
    MoveRow(TableId, RowId, bool),
    RemoveRow(TableId, RowId),
    /// Whether a struct has a table in the database.
    Keep(Uuid, bool),
    /// The field that stands for a row of a struct where it is linked to.
    ShownAs(Uuid, Uuid),
    /// Whether a list in a view's state is kept in the table of its struct.
    KeepList(TableId, RowId, bool),
}

impl Edit {
    /// What the edit is about, which is where a refusal shows up.
    pub fn place(&self) -> Option<Place> {
        match self {
            Self::AddStruct | Self::AddEnum => None,
            Self::RemoveTable(table) | Self::RenameTable(table, _) | Self::AddRow(table) => {
                Some((*table, None))
            }
            Self::Keep(id, _) | Self::ShownAs(id, _) => Some((TableId::Struct(*id), None)),
            Self::AddVariantField(of, variant) => {
                Some((TableId::Enum(*of), Some(RowId::Variant(*variant))))
            }
            Self::RenameRow(table, row, _)
            | Self::SetType(table, row, _)
            | Self::SetInitial(table, row, _)
            | Self::MoveRow(table, row, _)
            | Self::KeepList(table, row, _)
            | Self::RemoveRow(table, row) => Some((*table, Some(*row))),
        }
    }

    /// What was typed, for an edit that is made a letter at a time.
    pub fn typed(&self) -> Option<&str> {
        match self {
            Self::RenameTable(_, text) | Self::RenameRow(_, _, text) => Some(text),
            _ => None,
        }
    }
}

const NOT_YOURS: &str = "This comes with a widget, and is changed there";

/// `base`, or `base2` and so on when that is taken.
fn unused(base: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut name = base.to_string();
    let mut count = 1;
    while taken(&name) {
        count += 1;
        name = format!("{base}{count}");
    }
    name
}

/// The fields a row is one of, and its own ID.
fn owner(table: TableId, row: RowId) -> Option<(FieldOwner, Uuid)> {
    match (table, row) {
        (TableId::Struct(id), RowId::Field(field)) => Some((FieldOwner::Struct(id), field)),
        (TableId::Enum(enum_id), RowId::VariantField(variant_id, field)) => Some((
            FieldOwner::Variant {
                enum_id,
                variant_id,
            },
            field,
        )),
        _ => None,
    }
}

fn shift<T>(items: &mut [T], is: impl Fn(&T) -> bool, down: bool) {
    let Some(at) = items.iter().position(is) else {
        return;
    };
    let to = if down { at + 1 } else { at.wrapping_sub(1) };
    if to < items.len() {
        items.swap(at, to);
    }
}

/// Whether a view could have state by this name. `rows` are the ones its table
/// has now, the widgets' included.
fn check_state_name(name: &str, own: Option<RowId>, rows: &[Row]) -> Result<(), String> {
    // What a generated view keeps for itself.
    const TAKEN: &[&str] = &["frame", "current_view", "title_bar", "database_problem"];

    enum_builder::validate_field_name(name)?;
    if TAKEN.contains(&name) {
        return Err(format!("'{name}' is already used by the generated code"));
    }
    match rows.iter().find(|row| Some(row.id) != own && row.name == name) {
        Some(row) if row.field_type.is_none() => {
            Err(format!("A widget already keeps its state in '{name}'"))
        }
        Some(_) => Err(format!("There already is a '{name}'")),
        None => Ok(()),
    }
}

/// Makes a change, or says why not. Returns the table it made, if it made one.
/// `tables` is the project as it is now.
pub fn edit(
    types: &mut TypeSystem,
    views: &mut BTreeMap<Uuid, AppView>,
    flows: &[AppFlow],
    tables: &[Table],
    edit: Edit,
) -> Result<Option<TableId>, String> {
    if let Some((TableId::State(view), row)) = edit.place() {
        let rows = tables
            .iter()
            .find(|table| table.id == TableId::State(view))
            .map_or(&[][..], |table| &table.rows);
        let kept_elsewhere = match &edit {
            Edit::KeepList(_, RowId::Field(field), true) => views
                .get(&view)
                .and_then(|view| view.custom_state.iter().find(|own| own.id == *field))
                .and_then(|field| could_keep(&field.field_type, types))
                .and_then(|of| kept(views, types).into_iter().find(|kept| kept.of == of))
                .map(|kept| format!("{} on {}", kept.name, views[&kept.view].name)),
            _ => None,
        };
        let view = views.get_mut(&view).ok_or("That view is gone")?;
        edit_state(types, view, flows, rows, row, edit, kept_elsewhere)?;
        return Ok(None);
    }

    let taken = |types: &TypeSystem, name: &str| {
        types.get_struct_by_name(name).is_some() || types.get_enum_by_name(name).is_some()
    };

    match edit {
        Edit::AddStruct => {
            let name = unused("NewStruct", |name| taken(types, name));
            return types.add_struct(name).map(|id| Some(TableId::Struct(id)));
        }
        Edit::AddEnum => {
            let name = unused("NewEnum", |name| taken(types, name));
            return types
                .add_enum(name, vec!["First".to_string()])
                .map(|id| Some(TableId::Enum(id)));
        }
        Edit::RemoveTable(table) => {
            let id = table.type_id().ok_or("A view's state goes with the view")?;
            let uses = uses(id, types, views, flows);
            if !uses.is_empty() {
                return Err(format!("Still used by {}", uses.join(", ")));
            }
            types.remove(id);
        }
        Edit::RenameTable(table, name) => {
            let id = table.type_id().ok_or("A view's state goes by the view's name")?;
            types.rename(id, name)?;
        }
        Edit::AddRow(TableId::Enum(id)) => {
            let variants = types.get_enum(id).map_or(&[][..], |def| &def.variants);
            let name = unused("Variant", |name| variants.iter().any(|v| v.name == name));
            types.add_variant(id, name)?;
        }
        Edit::AddRow(table) => {
            let TableId::Struct(id) = table else {
                return Err(NOT_YOURS.to_string());
            };
            add_field(types, FieldOwner::Struct(id))?;
        }
        Edit::AddVariantField(enum_id, variant_id) => {
            add_field(
                types,
                FieldOwner::Variant {
                    enum_id,
                    variant_id,
                },
            )?;
        }
        Edit::RenameRow(TableId::Enum(id), RowId::Variant(variant), name) => {
            types.update_variant(id, variant, name)?;
        }
        Edit::RenameRow(table, row, name) => {
            let (owner, field) = owner(table, row).ok_or(NOT_YOURS)?;
            types.rename_field(owner, field, name)?;
        }
        Edit::SetType(table, row, field_type) => {
            check_key(types, table, row, Some(&field_type))?;
            let (owner, field) = owner(table, row).ok_or(NOT_YOURS)?;
            types.set_field_type(owner, field, field_type)?;
        }
        Edit::MoveRow(TableId::Enum(id), RowId::Variant(variant), down) => {
            if let Some(def) = types.enums.get_mut(&id) {
                shift(&mut def.variants, |v| v.id == variant, down);
            }
        }
        Edit::MoveRow(table, row, down) => {
            let (owner, field) = owner(table, row).ok_or(NOT_YOURS)?;
            shift(types.fields_mut(owner)?, |f| f.id == field, down);
        }
        Edit::RemoveRow(TableId::Enum(id), RowId::Variant(variant)) => {
            types.remove_variant(id, variant)?;
        }
        Edit::RemoveRow(table, row) => {
            check_key(types, table, row, None)?;
            let (owner, field) = owner(table, row).ok_or(NOT_YOURS)?;
            types.remove_field(owner, field)?;
        }
        Edit::SetInitial(..) => return Err("Only state has a value to start with".to_string()),
        Edit::Keep(id, false) if types.linked().contains(&id) => {
            return Err("Something links to its rows".to_string());
        }
        Edit::ShownAs(id, field) => {
            let table = types.structs.get_mut(&id).and_then(|def| def.table.as_mut());
            table.ok_or("The struct has no table")?.shown = Some(field);
        }
        Edit::Keep(id, kept) => {
            types.keep(id, kept)?;
            keep_a_list(types, views, id);
        }
        Edit::KeepList(..) => return Err("Only a list in the state can be kept".to_string()),
    }
    Ok(None)
}

/// Has the first list there is of a struct be the one in its table, unless
/// one is already.
pub fn keep_a_list(types: &TypeSystem, views: &mut BTreeMap<Uuid, AppView>, id: Uuid) {
    if kept(views, types).iter().any(|kept| kept.of == id) {
        return;
    }
    let mut views: Vec<_> = views.values_mut().collect();
    views.sort_by_key(|view| view.order);
    let mut fields = views.into_iter().flat_map(|view| &mut view.custom_state);
    if let Some(field) = fields.find(|f| could_keep(&f.field_type, types) == Some(id)) {
        field.kept = true;
    }
}

/// The key of a table has to stay one.
fn check_key(types: &TypeSystem, table: TableId, row: RowId, to: Option<&FieldType>) -> Result<(), String> {
    let (TableId::Struct(id), RowId::Field(field)) = (table, row) else { return Ok(()) };
    let is_key = types.get_struct(id).and_then(crate::database::key).is_some_and(|key| key.id == field);
    match is_key && !to.is_some_and(crate::database::can_be_key) {
        true => Err("The database tells the rows apart by this. It can be a UUID, a text or \
                     a whole number"
            .to_string()),
        false => Ok(()),
    }
}

fn add_field(types: &mut TypeSystem, owner: FieldOwner) -> Result<Uuid, String> {
    let fields = types.fields(owner).ok_or("The type is gone")?;
    let name = unused("field", |name| fields.iter().any(|f| f.name == name));
    types.add_field(owner, name, FieldType::String)
}

fn edit_state(
    types: &TypeSystem,
    view: &mut AppView,
    flows: &[AppFlow],
    rows: &[Row],
    row: Option<RowId>,
    edit: Edit,
    kept_elsewhere: Option<String>,
) -> Result<(), String> {
    let id = match row {
        None => None,
        Some(RowId::Field(id)) => Some(id),
        Some(_) => return Err(NOT_YOURS.to_string()),
    };
    let field = view
        .custom_state
        .iter_mut()
        .find(|field| Some(field.id) == id)
        .ok_or("The state is gone");

    match edit {
        Edit::AddRow(_) => {
            let name = unused("field", |name| rows.iter().any(|row| row.name == name));
            view.custom_state.push(CustomStateField::new(name));
        }
        Edit::RenameRow(_, _, name) => {
            check_state_name(&name, row, rows)?;
            let field = field?;
            field.display_name = name.replace('_', " ");
            field.name = name;
        }
        Edit::SetType(_, _, field_type) => {
            let field = field?;
            if field.field_type != field_type {
                field.default_expr.clear();
                field.field_type = field_type;
            }
        }
        Edit::SetInitial(_, _, value) => {
            let field = field?;
            // Only worth keeping when it says something the type does not.
            field.default_expr = if value == field.field_type.default_value(types) {
                String::new()
            } else {
                value
            };
        }
        Edit::KeepList(_, _, kept) => {
            let field = field?;
            if kept
                && let Some(other) = kept_elsewhere
            {
                return Err(format!("The rows of this table are in {other} already"));
            }
            field.kept = kept;
        }
        Edit::Keep(..) | Edit::ShownAs(..) => return Err("Only a struct can have a table".to_string()),
        Edit::MoveRow(_, _, down) => {
            shift(&mut view.custom_state, |field| Some(field.id) == id, down);
        }
        Edit::RemoveRow(..) => {
            let id = field?.id.to_string();
            let used = flows.iter().find(|flow| {
                serde_json::to_string(flow).is_ok_and(|json| json.contains(&id))
            });
            if let Some(flow) = used {
                return Err(format!("Still used by Flow: {}", flow.name));
            }
            view.custom_state.retain(|field| field.id.to_string() != id);
        }
        Edit::RemoveTable(_) => return Err("A view's state goes with the view".to_string()),
        Edit::RenameTable(..) => return Err("A view's state goes by the view's name".to_string()),
        Edit::AddStruct | Edit::AddEnum | Edit::AddVariantField(..) => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order_tables() -> Vec<Table> {
        let (types, order, _) = crate::code_gen_version_two::order_types();
        let mut view = AppView::with_id(Uuid::new_v4(), "Main".to_string(), 0);
        let mut field = crate::action_system::CustomStateField::new("draft".to_string());
        field.field_type = order;
        view.custom_state.push(field);
        let made = (WidgetId(4), "search_value".to_string(), "String".to_string());
        let made = BTreeMap::from([(view.id, vec![made])]);

        tables(&types, &BTreeMap::from([(view.id, view)]), &made)
    }

    fn size(table: &Table) -> [f32; 2] {
        [300.0, 40.0 + 24.0 * table.rows.len() as f32]
    }

    #[test]
    fn rows_point_at_the_types_they_use() {
        let tables = order_tables();
        let names: Vec<&str> = tables.iter().map(|table| table.name.as_str()).collect();
        assert_eq!(names, ["Main", "Item", "Order", "Status"]);

        let points_at = |table: usize| -> Vec<(&str, TableId)> {
            tables[table]
                .rows
                .iter()
                .filter_map(|row| Some((row.name.as_str(), row.target()?)))
                .collect()
        };
        let (item, order, status) = (tables[1].id, tables[2].id, tables[3].id);
        assert_eq!(points_at(0), [("draft", order)]);
        assert_eq!(points_at(1), [("parts", item)]);
        assert_eq!(points_at(2), [("status", status), ("items", item)]);
        assert_eq!(points_at(3), [("receipt", item)]);
        assert_eq!(tables[0].rows[1].id, RowId::Widget(WidgetId(4), 0));
    }

    #[test]
    fn lines_run_from_left_to_right_and_nothing_overlaps() {
        let tables = order_tables();
        let at = arrange(&tables, size);
        let [main, item, order, status] = [0, 1, 2, 3].map(|i| at[i][0]);
        assert!(main < order && order < status && status < item, "{at:?}");

        // One put by hand stays; the others make way for it.
        let mut layout = Layout::default();
        layout.place(tables[1].id, at[2]);
        let at = layout.positions(&tables, size);
        assert_eq!(at[1], layout.at(tables[1].id).unwrap());
        for a in 0..at.len() {
            for b in 0..a {
                let (sa, sb) = (size(&tables[a]), size(&tables[b]));
                let apart = (0..2).any(|axis| {
                    at[a][axis] >= at[b][axis] + sb[axis] || at[b][axis] >= at[a][axis] + sa[axis]
                });
                assert!(apart, "{} and {}", tables[a].name, tables[b].name);
            }
        }
    }
}
