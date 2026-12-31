//! What makes a saved template work: the flows, the state and the types that
//! go with its widgets, and the pages its flows lead to.
//!
//! It is kept as a project of its own, with the IDs it had. Going into a
//! project gives it new ones, but for the types that project has already.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use uuid::Uuid;

use super::{is_blank, page_name};
use crate::action_system::flow::{AppFlow, NodeKind, Trigger};
use crate::data_structures::types::types::{AppView, Widget, WidgetId};
use crate::design_system::{Design, Role, RoleId};
use crate::enum_builder::{FieldDef, FieldType, TypeSystem};
use crate::logic::flows::{formulas_mut, home};
use crate::logic::parts::mentions;
use crate::logic::project::Project;
use crate::code_gen_version_two::builder::to_snake_case;
use crate::project_file::flows::type_word;
use crate::schema::{Names, each_widget, each_widget_mut, shows};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Whole {
    /// The template's own page first. For a section it holds nothing else.
    views: Vec<Json>,
    flows: Vec<Json>,
    pub types: TypeSystem,
    /// The roles its widgets have in either design system.
    iced: Vec<Role>,
    moonveil: Vec<Role>,
}

/// A project to take a template from.
#[derive(Clone, Copy)]
pub struct From<'a> {
    pub views: &'a BTreeMap<Uuid, AppView>,
    pub types: &'a TypeSystem,
    pub flows: &'a [AppFlow],
    pub design: &'a Design,
}

/// A project to put one in.
pub struct Into<'a> {
    pub views: &'a mut BTreeMap<Uuid, AppView>,
    pub types: &'a mut TypeSystem,
    pub design: &'a mut Design,
    /// Those that are there already, for their names.
    pub flows: &'a [AppFlow],
}

/// What comes along, for the user to know before saving.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Brings {
    pub flows: usize,
    pub state: usize,
    pub types: usize,
    /// The other pages, by name.
    pub pages: Vec<String>,
}

fn json(value: impl Serialize) -> Result<Json, String> {
    serde_json::to_value(value).map_err(|error| error.to_string())
}

fn read<T: serde::de::DeserializeOwned>(value: Json) -> Result<T, String> {
    serde_json::from_value(value).map_err(|error| format!("This template can't be read: {error}"))
}

/// Every ID in something, wherever it is.
fn ids_in(value: &Json, into: &mut HashSet<Uuid>) {
    match value {
        Json::String(text) => into.extend(Uuid::parse_str(text)),
        Json::Array(all) => all.iter().for_each(|one| ids_in(one, into)),
        Json::Object(all) => all.iter().for_each(|(key, one)| {
            into.extend(Uuid::parse_str(key));
            ids_in(one, into);
        }),
        _ => {}
    }
}

fn with_ids(value: Json, new: &HashMap<Uuid, Uuid>) -> Json {
    let known = |text: &str| Uuid::parse_str(text).ok().and_then(|id| new.get(&id)).map(Uuid::to_string);
    match value {
        Json::String(text) => Json::String(known(&text).unwrap_or(text)),
        Json::Array(all) => all.into_iter().map(|one| with_ids(one, new)).collect(),
        Json::Object(all) => Json::Object(
            all.into_iter()
                .map(|(key, one)| (known(&key).unwrap_or(key), with_ids(one, new)))
                .collect(),
        ),
        other => other,
    }
}

/// Every widget of a view that a flow refers to, to look at or to change.
fn widgets_of(value: &mut Json, view: Uuid, visit: &mut impl FnMut(&mut Json)) {
    let is_view = |value: Option<&Json>| value.and_then(Json::as_str) == Some(&view.to_string());
    match value {
        Json::Array(all) => all.iter_mut().for_each(|one| widgets_of(one, view, visit)),
        Json::Object(all) => {
            let here = is_view(all.get("view"));
            // A field that comes with a widget.
            if here && let Some(id) = all.get_mut("source").and_then(|it| it.get_mut("Widget")?.get_mut(0)) {
                visit(id);
            }
            match all.get_mut("widget") {
                // What sets a flow off.
                Some(Json::Array(place)) if is_view(place.first()) => visit(&mut place[1]),
                // A page switcher.
                Some(id) if here && id.is_number() => visit(id),
                _ => {}
            }
            all.values_mut().for_each(|one| widgets_of(one, view, visit));
        }
        _ => {}
    }
}

/// A flow, and what it is about.
struct Known {
    flow: AppFlow,
    json: Json,
    ids: HashSet<Uuid>,
    /// The views it uses, itself or through the flows it runs.
    views: HashSet<Uuid>,
    /// Whether something on this view sets it off, or it is about it.
    starts: HashSet<Uuid>,
}

fn known(from: From<'_>) -> Result<Vec<Known>, String> {
    let main = from.views.values().find(|view| view.is_main).map(|view| view.id);
    let mut all = Vec::new();
    for flow in from.flows {
        let mut flow = flow.clone();
        let mut ids = HashSet::new();
        ids_in(&json(&flow)?, &mut ids);
        // `self` has to mean the same where the page is not the main one.
        let uses_self = flow.nodes.iter_mut().flat_map(formulas_mut).any(|code| mentions(code, "self"));
        let about = home(&flow, main);
        let mut starts = HashSet::new();
        if uses_self || flow.page.is_some() || !from.views.keys().any(|view| ids.contains(view)) {
            flow.page = Some(about);
            starts.insert(about);
            ids.insert(about);
        }
        if let Trigger::Events(rows) = &flow.trigger {
            starts.extend(rows.iter().filter_map(|row| row.widget).map(|(view, _)| view));
        }
        let views = from.views.keys().filter(|view| ids.contains(view)).copied().collect();
        all.push(Known { json: json(&flow)?, flow, ids, views, starts });
    }
    // What a flow runs is part of what it does.
    loop {
        let before: usize = all.iter().map(|known| known.views.len()).sum();
        for at in 0..all.len() {
            let more: Vec<Uuid> = all
                .iter()
                .filter(|other| all[at].ids.contains(&other.flow.id))
                .flat_map(|other| other.views.iter().copied())
                .collect();
            all[at].views.extend(more);
        }
        if before == all.iter().map(|known| known.views.len()).sum::<usize>() {
            return Ok(all);
        }
    }
}

/// Leaves out flows that run one that does not come along.
fn without_missing(from: From<'_>, mut flows: Vec<Known>) -> Vec<Known> {
    loop {
        let here: HashSet<Uuid> = flows.iter().map(|known| known.flow.id).collect();
        let missing: Vec<Uuid> =
            from.flows.iter().map(|flow| flow.id).filter(|id| !here.contains(id)).collect();
        let before = flows.len();
        flows.retain(|known| {
            !known.flow.nodes.iter().any(|node| match node.kind {
                NodeKind::Run(Some(id)) => missing.contains(&id),
                _ => false,
            })
        });
        if flows.len() == before {
            return flows;
        }
    }
}

/// The types that go with some things, and those that these are made of.
fn types_in(types: &TypeSystem, all: &[&Json]) -> TypeSystem {
    let mut ids = HashSet::new();
    let mut text = String::new();
    for one in all {
        ids_in(one, &mut ids);
        text += &one.to_string();
    }
    // Rust calls them by name.
    let named = |name: &str| mentions(&text, name) && [ "::", " {"].iter().any(|after| text.contains(&format!("{name}{after}")));
    ids.extend(types.structs.values().filter(|def| named(&def.name)).map(|def| def.id));
    ids.extend(types.enums.values().filter(|def| named(&def.name)).map(|def| def.id));

    let mut out = TypeSystem::new();
    loop {
        let before = out.structs.len() + out.enums.len();
        for id in ids.clone() {
            if let Some(def) = types.structs.get(&id).filter(|_| !out.structs.contains_key(&id)) {
                ids_in(&json(def).unwrap_or_default(), &mut ids);
                out.structs.insert(id, def.clone());
            }
            if let Some(def) = types.enums.get(&id).filter(|_| !out.enums.contains_key(&id)) {
                ids_in(&json(def).unwrap_or_default(), &mut ids);
                out.enums.insert(id, def.clone());
            }
        }
        if before == out.structs.len() + out.enums.len() {
            return out;
        }
    }
}

fn widget_ids(widget: &Widget) -> Vec<WidgetId> {
    let mut ids = Vec::new();
    each_widget(widget, &mut |widget| ids.push(widget.id));
    ids
}

/// The page a section is on, with only the section and the state it uses.
fn only_section(
    from: From<'_>,
    page: &AppView,
    section: &Widget,
    flows: &mut Vec<Known>,
) -> Result<AppView, String> {
    let ids: HashSet<usize> = widget_ids(section).into_iter().map(|id| id.0).collect();
    let project = Project::new(from.views, from.types, from.flows, None);
    let elsewhere: Vec<String> = project
        .state(page.id)
        .iter()
        .filter(|state| match &state.source {
            crate::action_system::flow::FieldSource::Widget(id, _) => !ids.contains(&id.0),
            _ => false,
        })
        .map(|state| state.field.name.clone())
        .collect();
    flows.retain_mut(|known| {
        let mut inside = !known.starts.is_empty() && !matches!(known.flow.trigger, Trigger::Start);
        widgets_of(&mut known.json, page.id, &mut |id| {
            inside &= id.as_u64().is_some_and(|id| ids.contains(&(id as usize)));
        });
        let mut formulas = known.flow.nodes.iter_mut().flat_map(formulas_mut);
        inside && !formulas.any(|code| elsewhere.iter().any(|name| mentions(code, &format!("self.{name}"))))
    });

    let mut view: AppView = read(json(page)?)?;
    let section: Widget = read(json(section)?)?;
    let mut used = json(&section)?.to_string();
    each_widget(&section, &mut |widget| used += &format!(" self.{}", widget.properties.style_condition_field.as_deref().unwrap_or("?")));
    flows.iter().for_each(|known| used += &known.json.to_string());
    view.custom_state.retain(|field| {
        mentions(&used, &format!("self.{}", field.name)) || used.contains(&field.id.to_string())
    });
    view.widget_state_names.retain(|id, _| ids.contains(&(*id as usize)));
    view.made_from = None;
    let root = view.hierarchy.root_mut();
    root.children = vec![section];
    Ok(view)
}

impl Whole {
    /// Takes a widget with what makes it work. A whole page brings the pages
    /// it leads to as well, if `others` says so.
    pub fn take(from: From<'_>, page: Uuid, widget: WidgetId, others: bool) -> Result<Self, String> {
        let own = from.views.get(&page).ok_or("That view is gone")?;
        let mut flows = known(from)?;
        let is_section = widget != own.hierarchy.root().id;
        let others = others && !is_section;
        let mut pages = vec![page];
        let mut at = 0;
        while others && let Some(page) = pages.get(at).copied() {
            at += 1;
            let mut next: Vec<Uuid> = flows
                .iter()
                .filter(|known| known.starts.contains(&page))
                .flat_map(|known| known.views.iter().copied())
                .collect();
            each_widget(from.views[&page].hierarchy.root(), &mut |widget| next.extend(shows(widget)));
            next.retain(|id| from.views.contains_key(id));
            next.sort_by_key(|id| from.views[id].order);
            for id in next {
                if !pages.contains(&id) {
                    pages.push(id);
                }
            }
        }
        flows.retain(|known| {
            !known.views.is_empty() && known.views.iter().all(|view| pages.contains(view))
        });

        let mut views = Vec::new();
        if is_section {
            let section = own.hierarchy.get_widget_by_id(widget).ok_or("That widget is gone")?;
            views.push(json(only_section(from, own, section, &mut flows)?)?);
        } else {
            for id in &pages {
                views.push(json(&from.views[id])?);
            }
        }
        let flows: Vec<Json> = without_missing(from, flows).into_iter().map(|known| known.json).collect();
        let types = types_in(from.types, &views.iter().chain(&flows).collect::<Vec<_>>());

        let mut roles: BTreeSet<RoleId> = BTreeSet::new();
        for view in &views {
            let view: AppView = read(view.clone())?;
            each_widget(view.hierarchy.root(), &mut |widget| roles.extend(widget.design.role.clone()));
        }
        let of = |all: &[Role]| all.iter().filter(|role| roles.contains(&role.id)).cloned().collect();
        let (iced, moonveil) = (of(&from.design.iced.roles), of(&from.design.moonveil.roles));
        Ok(Self { views, flows, types, iced, moonveil })
    }

    pub fn brings(&self) -> Brings {
        let named = |view: &Json| view["name"].as_str().unwrap_or_default().to_string();
        let state = |view: &Json| view["custom_state"].as_array().map_or(0, Vec::len);
        Brings {
            flows: self.flows.len(),
            state: self.views.iter().map(state).sum(),
            types: self.types.structs.len() + self.types.enums.len(),
            pages: self.views.iter().skip(1).map(named).collect(),
        }
    }

    /// Its types that the project has just the same, with the IDs they have
    /// there and those of what is in them.
    fn same_types(&self, types: &TypeSystem) -> HashMap<Uuid, Uuid> {
        type Shape = Vec<(String, String)>;
        let fields = |fields: &[FieldDef], of: &TypeSystem| -> Shape {
            fields.iter().map(|field| (field.name.clone(), type_word(&field.field_type, of))).collect()
        };
        let variants = |id: Uuid, of: &TypeSystem| -> Vec<(String, Shape)> {
            let def = &of.enums[&id];
            def.variants.iter().map(|it| (it.name.clone(), fields(&it.fields, of))).collect()
        };
        let key = |id: Uuid, of: &TypeSystem| {
            let def = &of.structs[&id];
            let key = def.table.as_ref()?.key;
            def.fields.iter().find(|field| field.id == key).map(|field| field.name.clone())
        };
        let mut same: BTreeMap<Uuid, Uuid> = BTreeMap::new();
        for (id, def) in &self.types.structs {
            let other = types.get_struct_by_name(&def.name).filter(|other| {
                fields(&def.fields, &self.types) == fields(&other.fields, types)
                    && key(*id, &self.types) == key(other.id, types)
            });
            same.extend(other.map(|other| (*id, other.id)));
        }
        for (id, def) in &self.types.enums {
            let other = types
                .get_enum_by_name(&def.name)
                .filter(|other| variants(*id, &self.types) == variants(other.id, types));
            same.extend(other.map(|other| (*id, other.id)));
        }
        // One made of a type that is not the same is not the same either.
        loop {
            let before = same.len();
            let known: BTreeSet<Uuid> = same.keys().copied().collect();
            same.retain(|id, _| {
                let def = self.types.structs.get(id).map(|def| json(&def.fields));
                let def = def.or_else(|| self.types.enums.get(id).map(|def| json(&def.variants)));
                let mut ids = HashSet::new();
                ids_in(&def.and_then(Result::ok).unwrap_or_default(), &mut ids);
                let is_type = |id: &Uuid| self.types.structs.contains_key(id) || self.types.enums.contains_key(id);
                ids.iter().filter(|id| is_type(id)).all(|id| known.contains(id))
            });
            if same.len() == before {
                break;
            }
        }

        let mut ids: HashMap<Uuid, Uuid> = HashMap::new();
        for (mine, theirs) in same {
            ids.insert(mine, theirs);
            if let (Some(mine), Some(theirs)) = (self.types.structs.get(&mine), types.structs.get(&theirs)) {
                ids.extend(mine.fields.iter().zip(&theirs.fields).map(|(a, b)| (a.id, b.id)));
            }
            if let (Some(mine), Some(theirs)) = (self.types.enums.get(&mine), types.enums.get(&theirs)) {
                for (a, b) in mine.variants.iter().zip(&theirs.variants) {
                    ids.insert(a.id, b.id);
                    ids.extend(a.fields.iter().zip(&b.fields).map(|(a, b)| (a.id, b.id)));
                }
            }
        }
        ids
    }

    /// Makes it part of a project: its types and roles where they are not
    /// there yet, and new IDs for everything else. `ids` has those that are
    /// decided.
    fn settle(
        &self,
        into: &mut Into<'_>,
        mut ids: HashMap<Uuid, Uuid>,
        // What the pages are called here, if they are new.
        name_pages: impl FnOnce(&mut Vec<AppView>, &Into<'_>),
    ) -> Result<(Vec<AppView>, Vec<AppFlow>), String> {
        ids.extend(self.same_types(into.types));
        let taken: HashSet<Uuid> = ids.keys().copied().collect();
        let whole = json((&self.views, &self.flows, &self.types))?;
        let mut own = HashSet::new();
        defined_in(&whole, &mut own);
        for id in own {
            ids.entry(id).or_insert_with(Uuid::new_v4);
        }

        let (mut views, mut flows, mut types): (Vec<AppView>, Vec<AppFlow>, TypeSystem) =
            read(with_ids(whole, &ids))?;
        let by_id = |views: Vec<AppView>| -> BTreeMap<Uuid, AppView> {
            views.into_iter().map(|view| (view.id, view)).collect()
        };
        // Everything that says a name has to follow. What is read of the views
        // for that is only what they are called and show.
        let before: Vec<AppView> = read(json(&views)?)?;
        let names = Names::new(&types, &by_id(before));

        // A type with a name that stands for something else here gets another.
        let is_new = |old: &Uuid| !taken.contains(old);
        let new: Vec<Uuid> = self.types.structs.keys().chain(self.types.enums.keys()).filter(|id| is_new(id)).map(|id| ids[id]).collect();
        let mut used: HashSet<String> = [&*into.types, &types]
            .into_iter()
            .flat_map(|types| {
                let structs = types.structs.values().map(|def| def.name.clone());
                structs.chain(types.enums.values().map(|def| def.name.clone())).collect::<Vec<_>>()
            })
            .collect();
        for id in &new {
            let name = match (types.structs.get_mut(id), types.enums.get_mut(id)) {
                (Some(def), _) => &mut def.name,
                (_, Some(def)) => &mut def.name,
                _ => continue,
            };
            let is_page = |view: &AppView| to_snake_case(&view.name) == to_snake_case(name);
            let there = into.types.get_struct_by_name(name).is_some()
                || into.types.get_enum_by_name(name).is_some()
                || into.views.values().any(is_page);
            if there {
                let free = (2..).map(|number| format!("{name}{number}")).find(|name| !used.contains(name));
                *name = free.expect("some number is free");
                used.insert(name.clone());
            }
        }
        for id in &new {
            into.types.structs.extend(types.structs.get(id).map(|def| (*id, def.clone())));
            into.types.enums.extend(types.enums.get(id).map(|def| (*id, def.clone())));
        }
        name_pages(&mut views, into);
        let order: Vec<Uuid> = views.iter().map(|view| view.id).collect();
        let mut views = by_id(views);
        names.follow(&types, &mut views, &mut flows);

        for (roles, all) in [
            (&self.iced, &mut into.design.iced.roles),
            (&self.moonveil, &mut into.design.moonveil.roles),
        ] {
            for role in roles {
                if !all.iter().any(|other| other.id == role.id) {
                    all.push(role.clone());
                }
            }
        }
        // Flows become methods, and are told apart by name in a file.
        let mut used: HashSet<String> = into.flows.iter().map(|flow| to_snake_case(&flow.name)).collect();
        for flow in &mut flows {
            if used.contains(&to_snake_case(&flow.name)) {
                let mut free = (2..).map(|number| format!("{} {number}", flow.name));
                flow.name = free.find(|name| !used.contains(&to_snake_case(name))).expect("some number is free");
            }
            used.insert(to_snake_case(&flow.name));
        }
        let views = order.iter().filter_map(|id| views.remove(id)).collect();
        Ok((views, flows))
    }

    /// Adds its pages, and shows the first. That one takes the place of the
    /// selected view while that is blank. Returns the flows to add.
    pub fn insert_pages(
        &self,
        mut into: Into<'_>,
        selected: &mut Uuid,
        name: &str,
    ) -> Result<Vec<AppFlow>, String> {
        let blank = into.views.get(selected).filter(|view| is_blank(view)).map(|view| view.id);
        let first: AppView = read(self.views.first().cloned().ok_or("This template is empty")?)?;
        let ids = blank.map(|blank| (first.id, blank)).into_iter().collect();
        let (views, flows) = self.settle(&mut into, ids, |new, into| {
            // The names that are taken, by views that stand for them.
            let mut taken: BTreeMap<Uuid, AppView> = into
                .views
                .values()
                .map(|view| (view.id, AppView::with_id(view.id, view.name.clone(), view.order)))
                .collect();
            for (at, view) in new.iter_mut().enumerate() {
                let old = taken.remove(&view.id);
                let named = |view: &AppView| !["Main View", "New View"].contains(&view.name.as_str());
                view.name = match old.filter(named) {
                    Some(old) => old.name,
                    None => {
                        let wanted = if at == 0 { name } else { &view.name };
                        page_name(&taken, &[&*into.types], wanted)
                    }
                };
                taken.insert(view.id, AppView::with_id(view.id, view.name.clone(), 0));
            }
        })?;

        for (at, mut view) in views.into_iter().enumerate() {
            view.hierarchy.post_load();
            (view.is_main, view.order) = match into.views.get(&view.id) {
                Some(old) => (old.is_main, old.order),
                None => {
                    let last = into.views.values().map(|view| view.order).max();
                    (last.is_none(), last.map_or(0, |last| last + 1))
                }
            };
            if at == 0 {
                *selected = view.id;
            }
            into.views.insert(view.id, view);
        }
        forget_missing_pages(into.views);
        Ok(flows)
    }

    /// Adds the section inside a widget. Returns the flows to add.
    pub fn insert_section(
        &self,
        mut into: Into<'_>,
        page: Uuid,
        parent: WidgetId,
    ) -> Result<Vec<AppFlow>, String> {
        let mine: AppView = read(self.views.first().cloned().ok_or("This template is empty")?)?;
        let theirs = into.views.get(&page).ok_or("That view is gone")?;
        let section = mine.hierarchy.root().children.first().ok_or("This template is empty")?;
        if !theirs.hierarchy.can_add_child(parent, section.widget_type) {
            return Err(format!("{:?} does not fit there", section.widget_type));
        }

        // State the page has already is the same, if its type is.
        let mut ids: HashMap<Uuid, Uuid> = HashMap::from([(mine.id, page)]);
        let same_types = self.same_types(into.types);
        for field in &mine.custom_state {
            let known = |ty: &FieldType| {
                let mut ids = HashSet::new();
                ids_in(&json(ty).unwrap_or_default(), &mut ids);
                ids.iter().all(|id| same_types.contains_key(id))
            };
            let same = theirs.custom_state.iter().find(|other| {
                other.name == field.name
                    && known(&field.field_type)
                    && type_word(&field.field_type, &self.types) == type_word(&other.field_type, into.types)
            });
            ids.extend(same.map(|other| (field.id, other.id)));
        }
        let (views, mut flows) = self.settle(&mut into, ids, |_, _| ())?;
        let mut views: BTreeMap<Uuid, AppView> = views.into_iter().map(|view| (view.id, view)).collect();

        // The rest gets a name that is free.
        let theirs = into.views.get_mut(&page).expect("looked at above");
        let names = Names::new(into.types, &views);
        let there: HashSet<Uuid> = theirs.custom_state.iter().map(|field| field.id).collect();
        let mut used: HashSet<String> = theirs.custom_state.iter().map(|field| field.name.clone()).collect();
        let mine = views.get_mut(&page).ok_or("This template is empty")?;
        for field in mine.custom_state.iter_mut().filter(|field| !there.contains(&field.id)) {
            if used.contains(&field.name) {
                let free = (2..).map(|number| format!("{}_{number}", field.name));
                field.name = free.into_iter().find(|name| !used.contains(name)).expect("some number is free");
            }
            used.insert(field.name.clone());
        }
        names.follow(into.types, &mut views, &mut flows);
        let mut mine = views.remove(&page).expect("looked at above");
        theirs.custom_state.extend(mine.custom_state.into_iter().filter(|field| !there.contains(&field.id)));

        let section = mine.hierarchy.root_mut().children.remove(0);
        let old = widget_ids(&section);
        let top = theirs.hierarchy.insert_subtree(parent, section, usize::MAX)?;
        let new = widget_ids(theirs.hierarchy.get_widget_by_id(top).expect("just added"));
        let new: HashMap<u64, u64> = old.iter().zip(&new).map(|(old, new)| (old.0 as u64, new.0 as u64)).collect();
        for (id, name) in mine.widget_state_names {
            if let Some(id) = new.get(&id) {
                theirs.widget_state_names.insert(*id, name);
            }
        }
        let mut whole = json(&flows)?;
        widgets_of(&mut whole, page, &mut |id| {
            if let Some(new) = id.as_u64().and_then(|id| new.get(&id)) {
                *id = Json::from(*new);
            }
        });
        forget_missing_pages(into.views);
        read(whole)
    }
}

/// The IDs of what is made in something, and not only referred to.
fn defined_in(value: &Json, into: &mut HashSet<Uuid>) {
    match value {
        Json::Array(all) => all.iter().for_each(|one| defined_in(one, into)),
        Json::Object(all) => {
            into.extend(all.get("id").and_then(Json::as_str).and_then(|id| Uuid::parse_str(id).ok()));
            all.values().for_each(|one| defined_in(one, into));
        }
        _ => {}
    }
}

/// Has no widget show a page that did not come along.
fn forget_missing_pages(views: &mut BTreeMap<Uuid, AppView>) {
    let there: HashSet<Uuid> = views.keys().copied().collect();
    for view in views.values_mut() {
        each_widget_mut(view.hierarchy.root_mut(), &mut |widget| {
            let props = &mut widget.properties;
            props.referenced_view_id = props.referenced_view_id.filter(|id| there.contains(id));
            props.extra_view_ids.retain(|id| there.contains(id));
        });
    }
}
