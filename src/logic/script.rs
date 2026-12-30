//! The Rust the preview runs.
//!
//! It is the exported project's own state, one module for each view, with the
//! stand-ins before it and a way in and out after it. What draws the
//! interface is left out: the preview does that itself.

use super::parts::{self, Field, WidgetEvent};
use super::stand_ins;
use crate::code_gen_version_two::builder::CodeBuilder;
use crate::code_gen_version_two::events::{self, TitleBarInfo, ViewRefInfo};
use crate::code_gen_version_two::{CodeGeneratorV2, generated_view_type_name, types};
use crate::data_structures::types::types::{Widget, WidgetId};
use crate::enum_builder::{EnumVariant, FieldDef, TypeSystem};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use uuid::Uuid;

/// Where a line of the script comes from, so that what rawr says about it can
/// be shown there.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Origin {
    /// The value a field of a view's state starts as.
    Field { view: Uuid, name: String },
    /// A piece of Rust a widget shows or decides by.
    Shown { view: Uuid, code: String },
}

/// A value read back after every event.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub view: Uuid,
    /// The field, or the piece of Rust.
    pub key: String,
    /// Its type, for a field.
    pub ty: Option<String>,
}

/// Which event of which widget.
pub type EventKey = (Uuid, WidgetId, &'static str);

/// Everything a run needs to know about a project.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Program {
    pub source: String,
    /// What the state looks like and starts as. While this stays the same a
    /// run can go on with new logic.
    pub shape: String,
    /// The function that handles each event.
    pub events: HashMap<EventKey, String>,
    pub reads: Vec<Read>,
    /// The view the application starts on.
    pub main: Option<Uuid>,
    /// Where each line comes from, by its number.
    origins: Vec<Option<Origin>>,
}

impl Program {
    pub fn origin(&self, line: usize) -> Option<&Origin> {
        self.origins.get(line.checked_sub(1)?)?.as_ref()
    }
}

/// Collects lines and remembers where they came from.
#[derive(Default)]
struct Writer {
    text: String,
    origins: Vec<Option<Origin>>,
}

impl Writer {
    fn push(&mut self, code: &str) {
        self.push_from(None, code);
    }

    fn push_from(&mut self, origin: Option<Origin>, code: &str) {
        for line in code.lines() {
            self.text.push_str(line);
            self.text.push('\n');
            self.origins.push(origin.clone());
        }
    }
}

/// `Debug` for the project's types, written out the way Rust would.
fn debug_impls(types: &TypeSystem) -> String {
    let fields = |fields: &[FieldDef], place: &str| -> String {
        let field = |field: &FieldDef| format!(".field(\"{0}\", {place}{0})", field.name);
        fields.iter().map(field).collect()
    };
    let structs = types.all_structs().into_iter().map(|def| {
        let fields = fields(&def.fields, "&self.");
        (&def.name, format!("__f.debug_struct(\"{}\"){fields}.finish()", def.name))
    });
    let enums = types.all_enums().into_iter().map(|def| {
        let arm = |variant: &EnumVariant| {
            let name = &variant.name;
            if variant.fields.is_empty() {
                return format!("Self::{name} => write!(__f, \"{name}\"),");
            }
            let names: Vec<_> = variant.fields.iter().map(|field| field.name.as_str()).collect();
            let fields = fields(&variant.fields, "");
            let names = names.join(", ");
            format!("Self::{name} {{ {names} }} => __f.debug_struct(\"{name}\"){fields}.finish(),")
        };
        let arms: Vec<_> = def.variants.iter().map(arm).collect();
        (&def.name, format!("match self {{ {} }}", arms.join(" ")))
    });
    structs
        .chain(enums)
        .map(|(name, body)| {
            format!(
                "impl std::fmt::Debug for {name} {{ fn fmt(&self, __f: &mut \
                 std::fmt::Formatter<'_>) -> std::fmt::Result {{ {body} }} }}\n"
            )
        })
        .collect()
}

/// How a value of a type gets into the script. rawr takes whole numbers,
/// fractions, yes/no and text, and nothing narrower or richer.
fn way_in(ty: &str, name: &str, types: &TypeSystem) -> Option<(&'static str, String)> {
    Some(match ty {
        "String" | "markdown::Uri" => ("String", name.to_string()),
        "bool" => ("bool", name.to_string()),
        "usize" => ("i64", format!("{name} as usize")),
        "f32" => ("f64", format!("{name} as f32")),
        "std::collections::BTreeSet<usize>" => (
            "Vec<i64>",
            format!("{name}.into_iter().map(|at| at as usize).collect::<{ty}>()"),
        ),
        "widgets::date_picker::DateSelection" => ("String", format!("{ty}::read({name})")),
        "widgets::date_picker::TimeSelection" => ("i64", format!("{ty}::read({name})")),
        _ if types.all_enums().iter().any(|def| def.name == ty) => {
            ("String", format!("{ty}::all().into_iter().find(|it| it.to_string() == {name}).unwrap_or_default()"))
        }
        _ => return None,
    })
}

/// Rust that turns a field into the text the preview gets.
fn way_out(field: &Field) -> String {
    let place = format!("self.{}", field.name);
    match field.ty.as_str() {
        "String" => format!("{place}.clone()"),
        "widgets::date_picker::DateSelection" | "widgets::date_picker::TimeSelection" => {
            format!("{place}.write()")
        }
        _ => format!("format!(\"{{:?}}\", {place})"),
    }
}

/// One view, as the script needs it.
struct View {
    id: Uuid,
    /// The module it is in, which need not be what the export calls it.
    module: String,
    struct_name: String,
    fields: Vec<(Field, bool)>,
    refs: Vec<ViewRefInfo>,
    title_bar: Option<TitleBarInfo>,
}

impl CodeGeneratorV2<'_> {
    /// Writes the project for the preview to run, leaving out what turned out
    /// not to work.
    pub fn program(&mut self, without: &BTreeSet<Origin>) -> Program {
        let Some(views) = self.views else {
            return Program::default();
        };
        let types = self.type_system;
        let main = views.values().find(|view| view.is_main).map(|view| view.id);

        let mut all = Vec::new();
        let mut reported: Vec<(EventKey, WidgetEvent)> = Vec::new();
        let mut shown: BTreeMap<Uuid, BTreeSet<String>> = BTreeMap::new();
        for (index, view) in views.values().enumerate() {
            self.name_widgets(view);
            let refs = events::collect_view_refs(view.hierarchy.root(), views);
            let mut fields = Vec::new();
            crate::schema::each_widget(view.hierarchy.root(), &mut |widget: &Widget| {
                fields.extend(
                    parts::fields(widget, &self.widget_names, types, &refs)
                        .into_iter()
                        .map(|field| (field, false)),
                );
                reported.extend(
                    parts::events(widget, &self.widget_names, types)
                        .into_iter()
                        .map(|event| ((view.id, widget.id, event.name), event)),
                );
                if let Some(condition) = condition(widget) {
                    shown.entry(view.id).or_default().insert(condition);
                }
            });
            fields.extend(view.custom_state.iter().map(|field| {
                let initial = field.initial(types);
                let ty = field.field_type.rust_type(types);
                (Field { name: field.name.clone(), ty, initial, public: true }, true)
            }));
            fields.retain(|(field, _)| field.is_plain());

            all.push(View {
                id: view.id,
                module: format!("view_{index}"),
                struct_name: match view.is_main {
                    true => "App".to_string(),
                    false => generated_view_type_name(&view.name),
                },
                fields,
                refs,
                title_bar: self.title_bar_of(view),
            });
        }

        let places = places(&all, main);
        let modules: HashMap<&str, &str> = all
            .iter()
            .map(|view| (view.struct_name.as_str(), view.module.as_str()))
            .collect();

        // The state.
        let mut out = Writer::default();
        let mut b = CodeBuilder::new();
        types::generate_enum_definitions(&mut b, types);
        types::generate_struct_definitions(&mut b, types);
        let mut bodies = Writer::default();
        bodies.push("mod types {");
        // rawr's own `Debug` does not ask a field how it wants to be written.
        bodies.push(&b.build().replace("#[derive(Debug, ", "#[derive("));
        bodies.push(&debug_impls(types));
        bodies.push("}");
        for view in &all {
            write_state(&mut bodies, view, &modules, without, types);
        }
        bodies.push("pub struct Run {");
        for (id, place) in &places.roots {
            let view = all.iter().find(|view| view.id == *id).expect("it was placed");
            bodies.push(&format!("pub {place}: {}::{},", view.module, view.struct_name));
        }
        bodies.push("}\nfn start() -> Run { Run {");
        for (id, place) in &places.roots {
            let view = all.iter().find(|view| view.id == *id).expect("it was placed");
            bodies.push(&format!("{place}: {}::{}::new().0,", view.module, view.struct_name));
        }
        bodies.push("} }");
        let shape = bodies.text.clone();

        // What is shown, and read back.
        let mut reads = Vec::new();
        for view in &all {
            let shown = shown.remove(&view.id).unwrap_or_default();
            write_reads(&mut bodies, view, &shown, without, &mut reads);
        }
        bodies.push("fn read(run: &mut Run) -> Vec<String> {\nlet mut all = Vec::new();");
        for view in &all {
            if let Some(path) = places.paths.get(&view.id) {
                bodies.push(&format!("all.extend({path}.read());"));
            }
        }
        bodies.push("all\n}");

        // What the widgets report.
        let mut handlers = HashMap::new();
        for (index, (key, event)) in reported.into_iter().enumerate() {
            let Some(path) = places.paths.get(&key.0) else {
                continue;
            };
            let name = format!("event_{index}");
            if write_event(&mut bodies, &name, &event, path, types) {
                handlers.insert(key, name);
            }
        }

        // The stand-ins, now that it is known which are used.
        let stand_ins = stand_ins::needed_by(&bodies.text);
        for (_, code) in &stand_ins {
            out.push(code);
        }
        let crates: Vec<_> = stand_ins.iter().map(|(name, _)| *name).collect();
        let imports = match crates.is_empty() {
            true => String::new(),
            false => format!("use crate::{{{}}}; ", crates.join(", ")),
        };
        for (line, origin) in bodies.text.lines().zip(bodies.origins) {
            // On the same line, so that the numbers stay as they are.
            match line.strip_prefix("mod ").filter(|line| line.ends_with('{')) {
                Some(rest) => out.push_from(origin, &format!("mod {rest} {imports}")),
                None if line.is_empty() => out.push_from(origin, " "),
                None => out.push_from(origin, line),
            }
        }

        Program {
            source: out.text,
            shape,
            events: handlers,
            reads,
            main,
            origins: out.origins,
        }
    }
}

/// Where in a run each view is: inside the application, or on its own if
/// nothing shows it yet.
struct Places {
    /// The views a run holds itself, and the fields they are in.
    roots: Vec<(Uuid, String)>,
    paths: BTreeMap<Uuid, String>,
}

fn places(views: &[View], main: Option<Uuid>) -> Places {
    fn place(views: &[View], id: Uuid, path: String, paths: &mut BTreeMap<Uuid, String>) {
        // A view that is shown twice is two things in the application, and
        // one in the preview.
        if paths.contains_key(&id) {
            return;
        }
        paths.insert(id, path.clone());
        let Some(view) = views.iter().find(|view| view.id == id) else {
            return;
        };
        let held = view.refs.iter().flat_map(|vr| {
            let ids = std::iter::once(vr.referenced_view_id).chain(vr.extra_view_ids.clone());
            ids.zip(vr.views().map(|(field, ..)| field))
        });
        let title_bar = view.title_bar.iter().map(|bar| (bar.view_id, bar.field_name.clone()));
        for (held, field) in held.chain(title_bar) {
            place(views, held, format!("{path}.{field}"), paths);
        }
    }

    let mut places = Places { roots: Vec::new(), paths: BTreeMap::new() };
    let others = views.iter().filter(|view| Some(view.id) != main).map(|view| view.id);
    for id in main.into_iter().chain(others) {
        if places.paths.contains_key(&id) {
            continue;
        }
        let field = match Some(id) == main {
            true => "app".to_string(),
            false => format!("loose_{}", places.roots.len()),
        };
        place(views, id, format!("run.{field}"), &mut places.paths);
        places.roots.push((id, field));
    }
    places
}

fn write_state(
    out: &mut Writer,
    view: &View,
    modules: &HashMap<&str, &str>,
    without: &BTreeSet<Origin>,
    types: &TypeSystem,
) {
    out.push(&format!("mod {} {{", view.module));
    out.push("use crate::types::*;");
    let bar = view.title_bar.iter().map(|bar| bar.struct_name.clone());
    let held: BTreeSet<String> = view
        .refs
        .iter()
        .flat_map(|vr| vr.views().map(|(_, name, _)| name))
        .chain(bar)
        .collect();
    for name in held {
        if let Some(module) = modules.get(name.as_str()) {
            out.push(&format!("use crate::{module}::{name};"));
        }
    }
    let mut b = CodeBuilder::new();
    events::generate_view_selection_enums(&mut b, &view.refs);
    out.push(&b.build());

    out.push(&format!("pub struct {} {{", view.struct_name));
    for (field, _) in &view.fields {
        out.push(&format!("pub {}: {},", field.name, field.ty));
    }
    if let Some(bar) = &view.title_bar {
        out.push(&format!("pub {}: {},", bar.field_name, bar.struct_name));
    }
    out.push("}");

    out.push(&format!("impl {} {{", view.struct_name));
    out.push("pub fn new() -> (Self, i64) { (Self {");
    for (field, custom) in &view.fields {
        let origin = Origin::Field { view: view.id, name: field.name.clone() };
        match *custom && without.contains(&origin) {
            true => out.push(&format!("{}: {},", field.name, starting_over(field, types))),
            false => out.push_from(Some(origin), &field.initializer()),
        }
    }
    if let Some(bar) = &view.title_bar {
        out.push(&format!("{}: {}::new().0,", bar.field_name, bar.struct_name));
    }
    out.push("}, 0) }\n}\n}");
}

/// What a field starts as when its own starting value does not work.
fn starting_over(field: &Field, types: &TypeSystem) -> String {
    use crate::enum_builder::FieldType;

    FieldType::choices(types)
        .iter()
        .find(|ty| ty.rust_type(types) == field.ty)
        .map(|ty| ty.default_value(types))
        .unwrap_or_else(|| match field.ty.split('<').next() {
            Some("Option") => "None".to_string(),
            Some("Vec") => "Vec::new()".to_string(),
            _ => "Default::default()".to_string(),
        })
}

fn write_reads(
    out: &mut Writer,
    view: &View,
    shown: &BTreeSet<String>,
    without: &BTreeSet<Origin>,
    reads: &mut Vec<Read>,
) {
    let mut body = Writer::default();
    let held = |field: &Field| {
        view.refs.iter().any(|vr| vr.views().any(|(name, ..)| name == field.name))
    };
    for (field, _) in view.fields.iter().filter(|(field, _)| !held(field)) {
        body.push(&format!("{},", way_out(field)));
        reads.push(Read { view: view.id, key: field.name.clone(), ty: Some(field.ty.clone()) });
    }
    for code in shown {
        let origin = Origin::Shown { view: view.id, code: code.clone() };
        if !without.contains(&origin) {
            body.push_from(Some(origin), &format!("({code}).to_string(),"));
            reads.push(Read { view: view.id, key: code.clone(), ty: None });
        }
    }

    // Beside the state, so that the state's own text does not depend on it.
    out.push(&format!("mod read_{} {{", view.module));
    out.push(&format!("use crate::types::*;\nuse crate::{}::*;", view.module));
    out.push(&format!("impl {} {{\npub fn read(&self) -> Vec<String> {{\nvec![", view.struct_name));
    for (line, origin) in body.text.lines().zip(body.origins) {
        out.push_from(origin, line);
    }
    out.push("]\n}\n}\n}");
}

/// Writes the function that takes an event in. Not every event has one: what
/// carries something only the interface understands and changes nothing has
/// no business here.
fn write_event(
    out: &mut Writer,
    name: &str,
    event: &WidgetEvent,
    path: &str,
    types: &TypeSystem,
) -> bool {
    let mut params = Vec::new();
    let mut values = Vec::new();
    for carried in &event.carries {
        let Some((ty, value)) = way_in(&carried.ty, carried.name, types) else {
            return false;
        };
        params.push(format!(", {}: {ty}", carried.name));
        values.push(format!("let {} = {value};", carried.name));
    }
    out.push(&format!("fn {name}(run: &mut Run{}) {{", params.concat()));
    // The types are named the way the project names them.
    out.push("use crate::types::*;");
    out.push(&values.join("\n"));
    for statement in &event.store_plain {
        out.push(&statement.replace("self.", &format!("{path}.")));
    }
    out.push("}");
    true
}

/// What decides whether a widget wears its other style, as the export writes
/// it.
pub fn condition(widget: &Widget) -> Option<String> {
    let props = &widget.properties;
    props.active_style_name.as_ref()?;
    let filled = |text: &Option<String>| {
        text.as_deref().map(str::trim).filter(|text| !text.is_empty()).map(str::to_string)
    };
    let field = filled(&props.style_condition_field)?;
    let value = filled(&props.style_condition_value)?;
    Some(format!("self.{field} == {value}"))
}
