//! The Rust the preview runs.
//!
//! It is the exported project's own state, one module for each view, with the
//! stand-ins before it and a way in and out after it. What draws the
//! interface is left out: the preview does that itself.

use super::check;
use super::flows::{Logic, Method};
use super::parts::{self, Field, WidgetEvent};
use super::project::Project;
use super::stand_ins;
use crate::action_system::flow::{FieldSource, Trigger};
use crate::code_gen_version_two::builder::{CodeBuilder, to_snake_case};
use crate::code_gen_version_two::events::{self, HeldView, ViewRefInfo};
use crate::code_gen_version_two::{CodeGeneratorV2, generated_view_type_name, types};
use crate::data_structures::types::types::{Widget, WidgetId};
use crate::database::{self, Schema};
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
    /// A node of a flow, or what sets the flow off.
    Flow { flow: Uuid, node: u64 },
}

/// A value read back after every event.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub view: Uuid,
    /// The field, or the piece of Rust.
    pub key: String,
    /// Its type, for a field.
    pub ty: Option<String>,
    /// The function that reads it, if it is long enough to be read only when
    /// it may have changed.
    pub alone: Option<String>,
}

/// How many items of a list are written out for the panel.
const MOST_ITEMS: usize = 200;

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
    /// The functions that run the flows no widget sets off.
    pub flows: HashMap<Uuid, String>,
    /// The reads of their own that each function may change something about.
    pub touches: HashMap<String, BTreeSet<usize>>,
    /// How the lists that are kept in the database are asked for.
    pub kept: Vec<String>,
    /// The tables the last of those have the names of the rows from.
    pub named: Vec<String>,
    /// The tables that go with this script.
    pub schema: Schema,
    /// The pages the window can show, by their variants of `View`.
    pub pages: Vec<(Uuid, String)>,
    /// What is not finished in the flows.
    /// What is wrong that needs no compiler.
    pub notes: Vec<(Origin, String)>,
    /// The view the application starts on.
    pub main: Option<Uuid>,
    /// Where each line comes from, by its number.
    origins: Vec<Option<Origin>>,
}

impl Program {
    pub fn origin(&self, line: usize) -> Option<&Origin> {
        let at = line.checked_sub(1)?;
        self.origins.get(at)?.as_ref().or_else(|| {
            // An event brings a row of the list a table shows.
            let line = self.source.lines().nth(at)?;
            self.origins.iter().flatten().find(|origin| match origin {
                Origin::Shown { code, .. } => {
                    let code = code.trim();
                    code.len() > 12 && code.split("self.").all(|part| line.contains(part))
                }
                _ => false,
            })
        })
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
pub(crate) fn way_out(field: &Field) -> String {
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
    /// The views it holds without a page switcher.
    held: Vec<HeldView>,
    /// The page the window opens on, if it has several.
    page: Option<String>,
}

impl CodeGeneratorV2<'_> {
    /// Writes the project for the preview to run, leaving out what turned out
    /// not to work.
    pub fn program(&mut self, without: &BTreeSet<Origin>) -> Program {
        let Some(project) = self.project() else {
            return Program::default();
        };
        let types = self.type_system;
        let logic = Logic::new(&project, self.flows, without);

        let mut all = Vec::new();
        let mut reported: Vec<(EventKey, WidgetEvent)> = Vec::new();
        let mut shown: BTreeMap<Uuid, Vec<parts::Shown>> = BTreeMap::new();
        for (index, view) in project.views.values().enumerate() {
            crate::schema::each_widget(view.hierarchy.root(), &mut |widget: &Widget| {
                reported.extend(
                    parts::events(widget, &project.names[&view.id], types)
                        .into_iter()
                        .map(|event| ((view.id, widget.id, event.name), event)),
                );
                if let Some(condition) = condition(widget) {
                    shown.entry(view.id).or_default().push(parts::Shown {
                        key: condition.clone(),
                        text: format!("({condition}).to_string()"),
                        code: condition,
                    });
                }
                shown.entry(view.id).or_default().extend(parts::shown(widget, &project, view.id));
            });

            all.push(View {
                id: view.id,
                module: format!("view_{index}"),
                struct_name: match view.is_main {
                    true => "App".to_string(),
                    false => generated_view_type_name(&view.name),
                },
                fields: project
                    .state(view.id)
                    .iter()
                    .filter(|state| state.field.is_plain())
                    .map(|state| {
                        (state.field.clone(), matches!(state.source, FieldSource::Own(_)))
                    })
                    .collect(),
                refs: project.refs[&view.id].clone(),
                held: match view.is_main {
                    true => project.title_bar.iter().chain(&project.pages).cloned().collect(),
                    false => Vec::new(),
                },
                page: project.route(view.id).filter(|_| view.is_main),
            });
        }

        let places = places(&project);
        let modules: HashMap<&str, &str> = all
            .iter()
            .map(|view| (view.struct_name.as_str(), view.module.as_str()))
            .collect();

        // The state.
        let mut out = Writer::default();
        let mut b = CodeBuilder::new();
        types::generate_enum_definitions(&mut b, types);
        types::generate_struct_definitions(&mut b, types);
        let pages: Vec<_> = project
            .routes
            .iter()
            .map(|id| (*id, project.views[id].name.clone()))
            .collect();
        let mut bodies = Writer::default();
        bodies.push("mod types {");
        // rawr's own `Debug` does not ask a field how it wants to be written.
        bodies.push(&b.build().replace("#[derive(Debug, ", "#[derive("));
        bodies.push(&debug_impls(types));
        if !pages.is_empty() {
            let mut b = CodeBuilder::new();
            types::generate_view_enum(&mut b, &pages);
            bodies.push(&b.build());
        }
        bodies.push("}");
        let mut notes: Vec<_> = logic
            .notes
            .iter()
            .map(|note| (Origin::Flow { flow: note.flow, node: note.node }, note.text.clone()))
            .collect();
        for view in &all {
            write_state(&mut bodies, view, &modules, without, types, &mut notes);
        }
        bodies.push("pub struct Run {");
        for (id, place) in &places.roots {
            let view = all.iter().find(|view| view.id == *id).expect("it was placed");
            bodies.push(&format!("pub {place}: {}::{},", view.module, view.struct_name));
        }
        bodies.push("}\nfn start() -> Run { let mut run = Run {");
        for (id, place) in &places.roots {
            let view = all.iter().find(|view| view.id == *id).expect("it was placed");
            bodies.push(&format!("{place}: {}::{}::new().0,", view.module, view.struct_name));
        }
        // With a database, it only begins once the rows are there.
        let has_database = !project.kept.is_empty() || !types.linked().is_empty();
        let begins = if !has_database { "begin(&mut run); " } else { "" };
        bodies.push(&format!("}}; {begins}run }}"));
        let shape = bodies.text.clone();

        if has_database {
            bodies.push("mod database {\nuse crate::types::*;");
            bodies.push(&database::rust(types));
            bodies.push("}");
        }

        // What the flows do.
        let modules: Vec<(String, String)> = project
            .views
            .values()
            .zip(&all)
            .filter(|(view, _)| !view.is_main)
            .map(|(view, held)| (to_snake_case(&view.name), held.module.clone()))
            .collect();
        for view in &all {
            write_methods(&mut bodies, view, &logic, &modules);
        }
        let app = project.main.and_then(|main| places.paths.get(&main));
        let app = app.map(String::as_str).unwrap_or("run");
        bodies.push("fn begin(run: &mut Run) {");
        for method in logic.starts(self.flows) {
            bodies.push(&format!("{app}.{}", method.call()));
        }
        bodies.push("}");
        let schema = match has_database {
            true => Schema::of(types),
            false => Schema::default(),
        };
        let mut kept = Vec::new();
        let mut named = Vec::new();
        if has_database {
            bodies.push("fn loaded(run: &mut Run) {\nuse crate::types::*;");
            for list in &project.kept {
                let name = &types.get_struct(list.of).expect("it is kept").name;
                let place = format!("{}.{}", places.paths[&list.view], list.name);
                bodies.push(&format!(
                    "{{ let mut rows = Vec::new();\nstore::open({});\n\
                     while store::next() {{ rows.push({name}::from_row(&store::Row {{}})); }}\n\
                     for added in {place}.clone() {{ rows.push(added); }}\n{place} = rows; }}",
                    kept.len()
                ));
                kept.push(schema.read(schema.table(list.of).expect("it has a table")));
            }
            for table in types.linked().iter().filter_map(|id| schema.table(*id)) {
                kept.push(table.select_names());
                named.push(table.name.clone());
            }
            bodies.push("begin(run);\n}");
        }
        // What each function says, with all that it runs.
        let mut says: HashMap<String, String> = HashMap::new();
        let mut flows = HashMap::new();
        for (index, flow) in self.flows.iter().enumerate() {
            let signal = matches!(flow.trigger, Trigger::Timer { .. } | Trigger::Keys(_));
            if let Some(method) = logic.of_flow(flow.id).filter(|m| signal && !m.is_empty()) {
                let name = format!("flow_{index}");
                bodies.push(&format!("fn {name}(run: &mut Run) {{ {app}.{} }}", method.call()));
                let call = format!("{app}.{}", method.call());
                says.insert(name.clone(), everything(&call, &logic));
                flows.insert(flow.id, name);
            }
        }
        let pages: Vec<(Uuid, String)> = project
            .routes
            .iter()
            .filter_map(|id| Some((*id, project.route(*id)?)))
            .collect();
        bodies.push("fn look(run: &mut Run, page: String) {\nuse crate::types::*;");
        for (_, page) in &pages {
            bodies.push(&format!("if page == \"{page}\" {{ {app}.current_view = View::{page}; }}"));
        }
        bodies.push("}");

        // What is shown, and read back.
        let mut reads = Vec::new();
        for view in &all {
            let shown = shown.remove(&view.id).unwrap_or_default();
            write_reads(&mut bodies, view, &shown, without, &mut reads, &mut notes);
        }
        bodies.push("fn read(run: &mut Run) -> Vec<String> {\nlet mut all = Vec::new();");
        for view in &all {
            if let Some(path) = places.paths.get(&view.id) {
                bodies.push(&format!("all.extend({path}.read());"));
            }
        }
        bodies.push("all\n}");
        for read in &reads {
            if let (Some(name), Some(path)) = (&read.alone, places.paths.get(&read.view)) {
                bodies.push(&format!("fn {name}(run: &mut Run) -> Vec<String> {{ {path}.{name}() }}"));
            }
        }

        // What the widgets report.
        let mut handlers = HashMap::new();
        for (index, (key, event)) in reported.into_iter().enumerate() {
            let Some(path) = places.paths.get(&key.0) else {
                continue;
            };
            let name = format!("event_{index}");
            // A view does what its own flows say before the application does.
            let mut methods: Vec<&Method> = logic.on_event(key.0, key.1, key.2).collect();
            methods.sort_by_key(|method| method.owner != key.0);
            let calls: Vec<_> = methods
                .into_iter()
                .filter(|method| method.owner == key.0 || project.is_shown(key.0))
                .map(|method| format!("{}.{}", places.paths[&method.owner], method.call()))
                .collect();
            let calls = calls.join("\n");
            if write_event(&mut bodies, &name, &event, path, &calls, types) {
                let stored = event.store_plain.join("\n");
                says.insert(name.clone(), stored + "\n" + everything(&calls, &logic).as_str());
                handlers.insert(key, name);
            }
        }

        let alone = reads.iter().enumerate().filter(|(_, read)| read.alone.is_some());
        let alone: Vec<_> = alone.map(|(at, read)| (at, roots(read, &project))).collect();
        let touched = |says: &String| {
            let touches = |roots: &Vec<String>| {
                roots.is_empty()
                    || uses_itself(says)
                    || roots.iter().any(|root| names(says).any(|name| name == root))
            };
            alone.iter().filter(|(_, roots)| touches(roots)).map(|(at, _)| *at).collect()
        };
        let touches = says.iter().map(|(name, says)| (name.clone(), touched(says))).collect();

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
            flows,
            touches,
            kept,
            named,
            schema,
            pages,
            notes,
            main: project.main,
            origins: out.origins,
        }
    }
}

/// Some calls with the lines of every flow they lead to.
fn everything(calls: &str, logic: &Logic) -> String {
    let mut all = calls.to_string();
    let mut left: Vec<&Method> = logic.methods.iter().collect();
    loop {
        let runs = |method: &Method| all.contains(&format!(".{}(", method.name));
        let Some(at) = left.iter().position(|method| runs(method)) else {
            return all;
        };
        for line in &left.swap_remove(at).lines {
            all.push('\n');
            all.push_str(&line.text);
        }
    }
}

/// Every name in a piece of Rust.
fn names(code: &str) -> impl Iterator<Item = &str> {
    code.split(|c: char| !c.is_alphanumeric() && c != '_')
}

/// Whether a flow does something with all of its view at once.
fn uses_itself(code: &str) -> bool {
    code.match_indices("self").any(|(at, _)| {
        let part_of_name = |c: char| c.is_alphanumeric() || c == '_';
        let after = code[at + 4..].trim_start();
        !code[..at].ends_with(part_of_name)
            && !after.starts_with(part_of_name)
            && !after.starts_with('.')
    })
}

/// The fields a read looks at. Nothing if that cannot be told.
fn roots(read: &Read, project: &Project<'_>) -> Vec<String> {
    let code = match &read.ty {
        Some(_) => return vec![read.key.clone()],
        None => read.key.split_once(' ').map_or("", |(_, widget)| widget),
    };
    let mut roots = Vec::new();
    crate::schema::each_widget(project.views[&read.view].hierarchy.root(), &mut |widget| {
        if widget.id.0.to_string() == code {
            let name = project.names[&read.view].get(&widget.id).map(|name| to_snake_case(name));
            let rows = parts::rows(widget, &name.unwrap_or_default());
            let fields = rows.split("self.").skip(1).filter_map(|rest| names(rest).next());
            roots.extend(fields.map(str::to_string));
        }
    });
    roots
}

/// Where in a run each view is: inside the application, or on its own if
/// nothing shows it yet.
struct Places {
    /// The views a run holds itself, and the fields they are in.
    roots: Vec<(Uuid, String)>,
    paths: BTreeMap<Uuid, String>,
}

fn places(project: &Project<'_>) -> Places {
    let mut places = Places { roots: Vec::new(), paths: BTreeMap::new() };
    let others = project.views.keys().filter(|id| Some(**id) != project.main);
    for id in project.main.iter().chain(others) {
        if project.places[id].root == *id {
            let field = match Some(*id) == project.main {
                true => "app".to_string(),
                false => format!("loose_{}", places.roots.len()),
            };
            places.roots.push((*id, field));
        }
    }
    for (id, place) in &project.places {
        let (_, root) =
            places.roots.iter().find(|(id, _)| *id == place.root).expect("every root is listed");
        places.paths.insert(*id, format!("run.{root}{}", place.path));
    }
    places
}

/// Writes the flows that are methods of a view, beside its state.
fn write_methods(out: &mut Writer, view: &View, logic: &Logic, modules: &[(String, String)]) {
    out.push(&format!("mod flows_{} {{", view.module));
    out.push(&format!("use crate::types::*;\nuse crate::{}::*;", view.module));
    out.push(&format!("impl {} {{", view.struct_name));
    for method in logic.owned_by(view.id) {
        out.push(&method.signature());
        for line in method.lines.iter().filter(|line| !line.export_only) {
            // The modules go by other names here.
            let text = modules.iter().fold(line.text.clone(), |text, (name, module)| {
                text.replace(&format!("crate::{name}::"), &format!("crate::{module}::"))
            });
            out.push_from(Some(Origin::Flow { flow: method.flow, node: line.node }), &text);
        }
        out.push("}");
    }
    out.push("}\n}");
}

fn write_state(
    out: &mut Writer,
    view: &View,
    modules: &HashMap<&str, &str>,
    without: &BTreeSet<Origin>,
    types: &TypeSystem,
    notes: &mut Vec<(Origin, String)>,
) {
    out.push(&format!("mod {} {{", view.module));
    out.push("use crate::types::*;");
    let others = view.held.iter().map(|held| held.struct_name.clone());
    let held: BTreeSet<String> = view
        .refs
        .iter()
        .flat_map(|vr| vr.views().map(|(_, name, _)| name))
        .chain(others)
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
    for held in &view.held {
        out.push(&format!("pub {}: {},", held.field_name, held.struct_name));
    }
    if view.page.is_some() {
        out.push("pub current_view: View,");
    }
    out.push("}");

    out.push(&format!("impl {} {{", view.struct_name));
    out.push("pub fn new() -> (Self, i64) { (Self {");
    for (field, custom) in &view.fields {
        let origin = Origin::Field { view: view.id, name: field.name.clone() };
        let open = check::formula(&field.initial).err().filter(|_| *custom);
        match *custom && (open.is_some() || without.contains(&origin)) {
            true => out.push(&format!("{}: {},", field.name, starting_over(field, types))),
            false => out.push_from(Some(origin.clone()), &field.initializer()),
        }
        notes.extend(open.map(|why| (origin, why)));
    }
    for held in &view.held {
        out.push(&format!("{}: {}::new().0,", held.field_name, held.struct_name));
    }
    if let Some(page) = &view.page {
        out.push(&format!("current_view: View::{page},"));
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
    shown: &[parts::Shown],
    without: &BTreeSet<Origin>,
    reads: &mut Vec<Read>,
    notes: &mut Vec<(Origin, String)>,
) {
    let mut body = Writer::default();
    // The long ones, each with the function it gets.
    let mut alone = Writer::default();
    let held = |field: &Field| {
        view.refs.iter().any(|vr| vr.views().any(|(name, ..)| name == field.name))
    };
    for (field, _) in view.fields.iter().filter(|(field, _)| !held(field)) {
        let name = field.ty.starts_with("Vec<").then(|| format!("read_{}", reads.len()));
        match &name {
            // Nobody reads that many in the panel.
            Some(name) => alone.push(&format!(
                "pub fn {name}(&self) -> Vec<String> {{ vec![if self.{0}.len() > {MOST_ITEMS} \
                 {{ format!(\"[{{}} items]\", self.{0}.len()) }} else {{ {1} }}] }}",
                field.name,
                way_out(field)
            )),
            None => body.push(&format!("{},", way_out(field))),
        }
        let (key, ty) = (field.name.clone(), Some(field.ty.clone()));
        reads.push(Read { view: view.id, key, ty, alone: name });
    }
    if view.page.is_some() {
        body.push("format!(\"{:?}\", self.current_view),");
        let (key, ty) = ("current_view".to_string(), Some("View".to_string()));
        reads.push(Read { view: view.id, key, ty, alone: None });
    }
    for (index, parts::Shown { key, code, text }) in shown.iter().enumerate() {
        if shown[..index].iter().any(|other| other.key == *key) {
            continue;
        }
        let origin = Origin::Shown { view: view.id, code: code.clone() };
        if let Err(why) = check::formula(code) {
            notes.push((origin, why));
        } else if !without.contains(&origin) {
            // What stands for a row can change without the list that links to it.
            let is_long = key.starts_with("rows ") && !text.contains("store::name_of(");
            let name = is_long.then(|| format!("read_{}", reads.len()));
            match &name {
                Some(name) => alone.push_from(
                    Some(origin),
                    &format!("pub fn {name}(&self) -> Vec<String> {{ vec![{text}] }}"),
                ),
                None => body.push_from(Some(origin), &format!("{text},")),
            }
            reads.push(Read { view: view.id, key: key.clone(), ty: None, alone: name });
        }
    }

    // Beside the state, so that the state's own text does not depend on it.
    out.push(&format!("mod read_{} {{", view.module));
    out.push(&format!("use crate::types::*;\nuse crate::{}::*;", view.module));
    out.push(&format!("impl {} {{\npub fn read(&self) -> Vec<String> {{\nvec![", view.struct_name));
    for (line, origin) in body.text.lines().zip(body.origins) {
        out.push_from(origin, line);
    }
    out.push("]\n}");
    for (line, origin) in alone.text.lines().zip(alone.origins) {
        out.push_from(origin, line);
    }
    out.push("}\n}");
}

/// Writes the function that takes an event in. Not every event has one: what
/// carries something only the interface understands and changes nothing has
/// no business here.
fn write_event(
    out: &mut Writer,
    name: &str,
    event: &WidgetEvent,
    path: &str,
    calls: &str,
    types: &TypeSystem,
) -> bool {
    let mut params = Vec::new();
    let mut values = Vec::new();
    for carried in event.carries.iter().filter(|carried| !carried.maybe) {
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
    let calls = &events::where_there_is_one(event, calls, path);
    for statement in events::stored(&event.store_plain, event, calls) {
        out.push(&statement.replace("self.", &format!("{path}.")));
    }
    out.push(calls);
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
    let field = field.strip_prefix("self.").unwrap_or(&field);
    Some(match filled(&props.style_condition_value) {
        Some(value) => format!("self.{field} == {value}"),
        None => format!("self.{field}"),
    })
}
