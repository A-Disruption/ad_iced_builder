pub mod serde_iced;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use serde_json::{Value as Json, json};
use uuid::Uuid;

use crate::action_system::flow::AppFlow;
use crate::data_structures::types::types::{AppView, WindowConfig};
use crate::database::exported::Exported;
use crate::database::test_db::Starting;
use crate::design_system::Design;
use crate::enum_builder::TypeSystem;
use crate::project_file;
use crate::styles::style_enum::SavedStyleDefinition;
use crate::views::theme_and_stylefn_builder::ThemePaneEnum;

/// 2: a view's state refers to the user's types by ID rather than by name.
/// 3: the text of [`project_file`], which leaves out what is as it is anyway.
/// When a default it relies on changes, this has to go up.
pub const FORMAT_VERSION: u32 = 3;

/// The serializable subset of CustomThemes — only the parts we persist.
#[derive(serde::Serialize, serde::Deserialize, Debug, Default, Clone)]
pub struct SerializableThemes {
    #[serde(default)]
    pub theme_name: String,
    #[serde(default)]
    pub styles: BTreeMap<ThemePaneEnum, BTreeMap<String, SavedStyleDefinition>>,
}

/// The root of the save file. All fields use `#[serde(default)]` for forward compatibility.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ProjectData {
    #[serde(default = "default_format_version")]
    pub format_version: u32,

    #[serde(default)]
    pub app_name: String,

    /// App-level flows (not per-view).
    #[serde(default, deserialize_with = "crate::action_system::flow::saved")]
    pub flows: Vec<AppFlow>,

    /// All views, keyed by their UUID.
    #[serde(default)]
    pub views: BTreeMap<Uuid, AppView>,

    /// The view that was selected when saved.
    #[serde(default)]
    pub selected_view_id: Uuid,

    /// Custom style definitions (CustomThemes minus transient UI state).
    #[serde(default)]
    pub custom_styles: SerializableThemes,

    /// Enum and struct type definitions.
    #[serde(default)]
    pub type_system: TypeSystem,

    /// The active app theme name, e.g. "Dark" or "Light".
    #[serde(default = "default_theme_name")]
    pub theme_name: String,

    /// The window the generated application opens.
    ///
    /// This is the Visualizer's config, which is what describes the generated
    /// app: its title, and the custom title bar it asks for. `window::Settings`
    /// itself is `#[serde(skip)]` and does not round-trip -- only the fields
    /// serde carries are restored.
    #[serde(default)]
    pub window: Option<WindowConfig>,

    /// Roles, steps and the design system in use. `None` in a project saved
    /// before there were any, which is what tells loading to
    /// [adopt](crate::design_system::adopt) its widgets.
    #[serde(default)]
    pub design: Option<Design>,

    /// Where the tables are on the schema page.
    #[serde(default)]
    pub schema_layout: crate::schema::Layout,

    /// The rows a new database starts with.
    #[serde(default)]
    pub starting: Option<Starting>,

    /// Whether the exported application starts with them too.
    #[serde(default = "yes")]
    pub exports_starting: bool,

    /// What the applications exported so far have in their databases.
    #[serde(default)]
    pub exported: Exported,
}

fn yes() -> bool {
    true
}

fn default_format_version() -> u32 {
    FORMAT_VERSION
}

fn default_theme_name() -> String {
    "Dark".to_string()
}

impl ProjectData {
    pub fn new(app_name: impl Into<String>) -> Self {
        Self {
            format_version: FORMAT_VERSION,
            app_name: app_name.into(),
            flows: Vec::new(),
            views: BTreeMap::new(),
            selected_view_id: Uuid::nil(),
            custom_styles: SerializableThemes::default(),
            type_system: TypeSystem::default(),
            theme_name: "Dark".to_string(),
            window: None,
            design: None,
            schema_layout: Default::default(),
            starting: None,
            exports_starting: true,
            exported: Default::default(),
        }
    }
}

// ─── Save (reference-based, no Clone required on AppView) ────────────────────

/// Borrow-only view of SerializableThemes for zero-copy serialization.
#[derive(serde::Serialize)]
pub struct SerializableThemesRef<'a> {
    pub theme_name: &'a str,
    pub styles: &'a BTreeMap<ThemePaneEnum, BTreeMap<String, SavedStyleDefinition>>,
}

/// Borrow-only view of ProjectData for zero-copy serialization.
#[derive(serde::Serialize)]
pub struct ProjectDataRef<'a> {
    pub format_version: u32,
    pub app_name: &'a str,
    pub flows: &'a [AppFlow],
    pub views: &'a BTreeMap<Uuid, AppView>,
    pub selected_view_id: Uuid,
    pub custom_styles: SerializableThemesRef<'a>,
    pub type_system: &'a TypeSystem,
    pub theme_name: &'a str,
    pub window: Option<&'a WindowConfig>,
    pub design: &'a Design,
    pub schema_layout: &'a crate::schema::Layout,
    pub exports_starting: bool,
    pub exported: &'a Exported,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starting: Option<Starting>,
}

/// Writes a project down, and returns the text it wrote.
pub fn save_project_ref(data: &ProjectDataRef<'_>, path: &Path) -> Result<String, String> {
    keep_old_version(path)?;
    let mut text = project_file::write(data);
    if let Err(troubles) = project_file::read(&text) {
        // Better a file nobody can read than one that does not open.
        eprintln!("The project did not fit its format, so it is saved as JSON: {troubles:?}");
        text = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    } else {
        save_rows(data.starting.as_ref(), path)?;
    }
    replace(path, &text)?;
    Ok(text)
}

/// Writes a file in one go, so nobody ever reads half of it.
fn replace(path: &Path, text: &str) -> Result<(), String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let new = path.with_file_name(format!("{name}.new"));
    std::fs::write(&new, text)
        .and_then(|()| std::fs::rename(&new, path))
        .map_err(|error| {
            let _ = std::fs::remove_file(&new);
            error.to_string()
        })
}

/// The file with the rows a new database starts with.
pub fn rows_beside(project: &Path) -> PathBuf {
    project.with_extension("rows.json")
}

fn save_rows(starting: Option<&Starting>, project: &Path) -> Result<(), String> {
    let path = rows_beside(project);
    match starting {
        Some(starting) => {
            replace(&path, &serde_json::to_string_pretty(starting).map_err(|e| e.to_string())?)
        }
        // Emptied rather than deleted: it says that there are none any more.
        None if path.exists() => replace(&path, "null\n"),
        None => Ok(()),
    }
}

// ─── Load ────────────────────────────────────────────────────────────────────

pub fn load_project(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

/// Reads the text of a project, and the rows it has beside it.
pub fn open_project(path: &Path, text: &str) -> Result<ProjectData, String> {
    let mut data = deserialize_project(text)?;
    if data.starting.is_none() {
        data.starting = rows_of(path)?;
    }
    Ok(data)
}

/// The rows in the file beside a project, if there is one.
pub fn rows_of(project: &Path) -> Result<Option<Starting>, String> {
    match std::fs::read_to_string(rows_beside(project)) {
        Ok(rows) => rows_in(&rows),
        Err(_) => Ok(None),
    }
}

fn rows_in(rows: &str) -> Result<Option<Starting>, String> {
    serde_json::from_str(rows).map_err(|error| format!("The starting rows cannot be read: {error}"))
}

/// The project in the text of its file, and of the one with its rows.
pub fn project_of(text: &str, rows: Option<&str>) -> Result<ProjectData, String> {
    let mut data = deserialize_project(text)?;
    if data.starting.is_none() {
        data.starting = rows.map(rows_in).transpose()?.flatten();
    }
    Ok(data)
}

/// Reads the text of a project, in the format of today or the JSON of before.
pub fn deserialize_project(text: &str) -> Result<ProjectData, String> {
    if !text.trim_start().starts_with('{') {
        return project_file::read(text).map(|read| read.data).map_err(|troubles| {
            let lines = troubles.iter().map(|trouble| format!("line {}: {}", trouble.line, trouble.text));
            lines.collect::<Vec<_>>().join("\n")
        });
    }
    let json = text;
    let without_loops = |mut data: ProjectData| {
        crate::schema::break_loops(&mut data.views);
        data
    };
    let raw: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let version = raw
        .get("format_version")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    migrate_and_deserialize(raw, version).map(without_loops)
}

fn migrate_and_deserialize(
    mut val: serde_json::Value,
    from_version: u32,
) -> Result<ProjectData, String> {
    if from_version > FORMAT_VERSION {
        return Err("This project was saved by a newer version of the builder".to_string());
    }
    if from_version < 2 {
        state_types_by_id(&mut val);
    }
    serde_json::from_value(val).map_err(|e| e.to_string())
}

/// Turns the type names in every view's state into IDs.
fn state_types_by_id(project: &mut Json) {
    let ids = |kind: &str| -> BTreeMap<String, Json> {
        project["type_system"][kind]
            .as_object()
            .into_iter()
            .flat_map(|types| types.values())
            .filter_map(|def| Some((def["name"].as_str()?.to_string(), def["id"].clone())))
            .collect()
    };
    let (enums, structs) = (ids("enums"), ids("structs"));

    fn by_id(
        old: &Json,
        enums: &BTreeMap<String, Json>,
        structs: &BTreeMap<String, Json>,
    ) -> Json {
        let Some((kind, inner)) = old.as_object().and_then(|old| old.iter().next()) else {
            return old.clone();
        };
        let known = |ids: &BTreeMap<String, Json>, kind: &str| {
            inner
                .as_str()
                .and_then(|name| ids.get(name))
                .map_or_else(|| json!({ "Missing": inner }), |id| json!({ kind: id }))
        };
        match kind.as_str() {
            "Enum" => known(enums, "CustomEnum"),
            "Struct" => known(structs, "CustomStruct"),
            _ => json!({ kind: by_id(inner, enums, structs) }),
        }
    }

    /// The value the old version filled in by itself, which only says what
    /// the type already does.
    fn old_default(old: &Json) -> String {
        if let Some(name) = old["Enum"].as_str().or(old["Struct"].as_str()) {
            return format!("{name}::new()");
        }
        match old.as_str() {
            Some("Bool") => "false",
            Some("String") => "String::new()",
            Some("F32" | "F64") => "0.0",
            Some(_) => "0",
            None if old.get("Vec").is_some() => "Vec::new()",
            None => "None",
        }
        .to_string()
    }

    let views = project["views"].as_object_mut().into_iter();
    for view in views.flat_map(|views| views.values_mut()) {
        let fields = view.get_mut("custom_state").and_then(Json::as_array_mut);
        for field in fields.into_iter().flatten() {
            let old = field["field_type"].clone();
            if field["default_expr"].as_str() == Some(&old_default(&old)) {
                field["default_expr"] = json!("");
            }
            field["field_type"] = by_id(&old, &enums, &structs);
        }
    }
}

/// Keeps a file from an older version before it is written over, because that
/// version will not open the new one.
fn keep_old_version(path: &Path) -> Result<(), String> {
    #[derive(serde::Deserialize)]
    struct Version {
        #[serde(default)]
        format_version: u32,
    }

    let Some(old) = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Version>(&text).ok())
        .map(|version| version.format_version)
        .filter(|version| *version < FORMAT_VERSION)
    else {
        return Ok(());
    };

    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let kept = path.with_file_name(format!("{name}.v{old}.adui"));
    if !kept.exists() {
        std::fs::copy(path, &kept)
            .map_err(|error| format!("Could not keep a copy of the old file: {error}"))?;
    }
    Ok(())
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn test_roundtrip_empty_project() {
        let original = ProjectData::new("Test App");
        let json = serde_json::to_string(&original).unwrap();
        let loaded: ProjectData = serde_json::from_str(&json).unwrap();
        assert_eq!(original.app_name, loaded.app_name);
        assert_eq!(original.format_version, loaded.format_version);
        assert!(loaded.views.is_empty());
    }

    #[test]
    fn test_roundtrip_with_view() {
        use crate::data_structures::types::types::AppView;
        let mut data = ProjectData::new("View Test");
        let view = AppView::new("Main".to_string(), 0);
        let vid = view.id;
        data.views.insert(vid, view);
        data.selected_view_id = vid;

        let json = serde_json::to_string(&data).unwrap();
        let loaded: ProjectData = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.views.len(), 1);
        assert_eq!(loaded.selected_view_id, vid);
        assert!(loaded.views.contains_key(&vid));
    }

    #[test]
    fn test_missing_fields_use_defaults() {
        let json = r#"{"format_version": 1, "app_name": "OldApp"}"#;
        let loaded: ProjectData = serde_json::from_str(json).unwrap();
        assert_eq!(loaded.app_name, "OldApp");
        assert_eq!(loaded.format_version, 1);
        assert!(loaded.views.is_empty());
    }

    #[test]
    fn test_version_field_present_in_output() {
        let data = ProjectData::new("Test");
        let json = serde_json::to_string(&data).unwrap();
        let raw: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(raw["format_version"], FORMAT_VERSION);
    }

    #[test]
    fn flows_are_saved_and_old_ones_left_out() {
        use crate::action_system::flow::{Change, NodeKind, TRIGGER, Trigger};

        let mut flow = AppFlow::new("Save", Trigger::Start);
        flow.then(TRIGGER, 0, NodeKind::Set(vec![Change::default()]));
        let mut data = ProjectData::new("Test");
        data.flows = vec![flow.clone()];
        let mut json = serde_json::to_value(&data).unwrap();
        let old = json!({ "id": Uuid::new_v4(), "name": "old", "trigger": "Callable", "graph": {} });
        json["flows"].as_array_mut().unwrap().insert(0, old);

        assert_eq!(deserialize_project(&json.to_string()).unwrap().flows, [flow]);
    }

    #[test]
    fn test_roundtrip_properties_iced_types() {
        use crate::data_structures::properties::properties::Properties;
        use iced::{Color, Length, Padding, Vector};

        let mut props = Properties::default();
        props.width = Length::Fixed(200.0);
        props.height = Length::Shrink;
        props.padding = Padding {
            top: 5.0,
            bottom: 10.0,
            left: 8.0,
            right: 8.0,
        };
        props.background_color = Color {
            r: 0.2,
            g: 0.3,
            b: 0.8,
            a: 1.0,
        };
        props.shadow_offset = Vector { x: 2.0, y: 4.0 };

        let json = serde_json::to_string(&props).unwrap();
        let loaded: Properties = serde_json::from_str(&json).unwrap();

        assert_eq!(props.width, loaded.width);
        assert_eq!(props.height, loaded.height);
        // Compare padding fields individually (Padding doesn't impl PartialEq in older iced)
        assert_eq!(loaded.padding.top, 5.0);
        assert_eq!(loaded.padding.bottom, 10.0);
        assert_eq!(props.background_color.r, loaded.background_color.r);
        assert_eq!(props.shadow_offset.x, loaded.shadow_offset.x);
    }

    #[test]
    fn state_saved_with_type_names_finds_its_types() {
        use crate::enum_builder::FieldType;

        let mut types = TypeSystem::new();
        let status = types
            .add_enum("Status".to_string(), vec!["Open".to_string()])
            .unwrap();
        let order = types.add_struct("Order".to_string()).unwrap();

        let mut data = ProjectData::new("Old");
        data.type_system = types;
        let view = AppView::new("Main".to_string(), 0);
        let view_id = view.id;
        data.views.insert(view_id, view);

        let field = |name: &str, field_type: Json, default: &str| {
            json!({
                "id": Uuid::new_v4(), "name": name, "display_name": name,
                "field_type": field_type, "default_expr": default,
            })
        };
        let mut old = serde_json::to_value(&data).unwrap();
        old["format_version"] = json!(1);
        old["type_system"]["history"] = json!([]);
        old["views"][view_id.to_string()]["custom_state"] = json!([
            field("status", json!({ "Enum": "Status" }), "Status::new()"),
            field("orders", json!({ "Vec": { "Struct": "Order" } }), "Vec::new()"),
            field("gone", json!({ "Option": { "Struct": "Gone" } }), "Some(Gone::new())"),
            field("count", json!("I32"), "7"),
        ]);

        let loaded = deserialize_project(&old.to_string()).unwrap();
        let state: Vec<_> = loaded.views[&view_id]
            .custom_state
            .iter()
            .map(|field| (field.field_type.clone(), field.default_expr.as_str()))
            .collect();
        assert_eq!(
            state,
            [
                (FieldType::CustomEnum(status), ""),
                (FieldType::Vec(Box::new(FieldType::CustomStruct(order))), ""),
                (
                    FieldType::Option(Box::new(FieldType::Missing("Gone".to_string()))),
                    "Some(Gone::new())"
                ),
                (FieldType::I32, "7"),
            ]
        );
    }

    #[test]
    fn the_file_an_old_version_saved_is_kept() {
        let dir = std::env::temp_dir().join(format!("adui-{}", Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("shop.adui");
        let old = r#"{"format_version": 1}"#;
        std::fs::write(&path, old).unwrap();

        keep_old_version(&path).unwrap();
        std::fs::write(&path, format!(r#"{{"format_version": {FORMAT_VERSION}}}"#)).unwrap();
        keep_old_version(&path).unwrap();

        assert_eq!(std::fs::read_to_string(dir.join("shop.v1.adui")).unwrap(), old);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn test_roundtrip_custom_state() {
        use crate::action_system::custom_state::CustomStateField;
        use crate::enum_builder::FieldType;

        let mut field = CustomStateField::new("user_count".to_string());
        field.field_type = FieldType::I32;
        field.default_expr = "0".to_string();

        let json = serde_json::to_string(&field).unwrap();
        let loaded: CustomStateField = serde_json::from_str(&json).unwrap();
        assert_eq!(field.name, loaded.name);
        assert_eq!(field.field_type, loaded.field_type);
        assert_eq!(field.default_expr, loaded.default_expr);
    }
}
