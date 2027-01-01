//! Widgets as text: what kind it is, and what differs from a new one.
//!
//! Which settings there are, what they start as and what they take all comes
//! from [`Properties`] itself, so a setting that is added there is one here.

use super::tree::{Kind, Node, closest, is_literal};
use super::{Book, Troubles};
use crate::data_structures::properties::properties::Properties;
use crate::data_structures::types::type_implementations::DataTableColumn;
use crate::data_structures::types::types::{Widget, WidgetId, WidgetType};
use crate::design_system::resolve::Looks;
use crate::design_system::{
    Across, Design, DesignSystem, Prop, RoleId, SpaceStep, TypeStep, Value, Weight,
};
use serde_json::{Map, Value as Json, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock, Mutex};

/// What a widget has besides settings.
pub const PARTS: [&str; 7] =
    ["name", "tree_name", "role", "lead", "fields_of", "look", "children"];

/// Settings that go by a name of their own everywhere.
const ALIASES: [(&str, &str); 11] = [
    ("widget_name", "name"),
    ("text_content", "text"),
    ("align_items", "align"),
    ("custom_style_name", "style"),
    ("referenced_view_id", "page"),
    ("extra_view_ids", "more_pages"),
    ("referenced_enum", "choices_from"),
    ("picklist_linked", "rows_of"),
    ("table_referenced_struct", "of"),
    ("data_table_referenced_struct", "of"),
    ("mousearea_interaction", "cursor"),
];

/// What the editor keeps for itself.
fn is_private(key: &str) -> bool {
    key.starts_with("draft_") || key.ends_with("_picker_filter") || key == "show_widget_bounds"
}

/// Every kind there is, by the word for it.
pub static KINDS: LazyLock<Vec<(String, WidgetType)>> = LazyLock::new(|| {
    let error = serde_json::from_value::<WidgetType>(json!("?")).unwrap_err().to_string();
    options(&error)
        .into_iter()
        .filter_map(|name| Some((name.clone(), serde_json::from_value(json!(name)).ok()?)))
        .map(|(name, kind)| (word(&name), kind))
        // Not what one was called before.
        .filter(|(word, kind)| *word == word_for(*kind))
        .collect()
});

/// `TextInput` as `text_input`.
fn word(name: &str) -> String {
    if name == "QRCode" {
        return "qr_code".to_string();
    }
    let mut out = String::new();
    for c in name.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

pub fn word_for(kind: WidgetType) -> String {
    word(&format!("{kind:?}"))
}

/// What an error of serde's says would have been right.
pub fn options(error: &str) -> Vec<String> {
    let Some((_, expected)) = error.split_once("expected ") else { return Vec::new() };
    expected.split('`').skip(1).step_by(2).map(str::to_string).collect()
}

fn prefixes(kind: WidgetType) -> &'static [&'static str] {
    use WidgetType as W;
    match kind {
        W::Button => &["button_"],
        W::Text => &["text_"],
        W::TextEditor => &["text_editor_"],
        W::TextInput => &["text_input_"],
        W::Checkbox => &["checkbox_"],
        W::Radio => &["radio_"],
        W::Slider | W::VerticalSlider => &["slider_"],
        W::ProgressBar => &["progress_"],
        W::Toggler => &["toggler_"],
        W::PickList => &["picklist_"],
        W::Rule => &["rule_"],
        W::Image => &["image_"],
        W::Svg => &["svg_"],
        W::Tooltip => &["tooltip_"],
        W::ComboBox => &["combobox_"],
        W::Markdown => &["markdown_"],
        W::MouseArea => &["mousearea_"],
        W::QRCode => &["qrcode_"],
        W::Collapsible => &["collapsible_"],
        W::Popover => &["overlay_"],
        W::Menu => &["menu_", "overlay_"],
        W::Layer => &["layer_", "overlay_"],
        W::Toast => &["toast_", "overlay_"],
        W::DatePicker => &["date_picker_"],
        W::Split => &["split_"],
        W::PaneGrid => &["pane_"],
        W::Float => &["float_"],
        W::ImageViewer => &["image_", "viewer_"],
        W::Opaque => &["opaque_"],
        W::Badge => &["badge_"],
        W::Alert => &["alert_"],
        W::Spinner => &["spinner_"],
        W::Dialog => &["overlay_", "layer_"],
        W::Drawer => &["drawer_", "overlay_", "layer_"],
        W::Snackbar => &["snackbar_"],
        W::TabBar => &["picklist_"],
        W::Responsive => &["responsive_"],
        W::Sensor => &["sensor_"],
        W::Themer => &["themer_"],
        W::Grid => &["grid_"],
        W::Pin => &["pin_"],
        W::Table => &["table_"],
        W::DataTable => &["data_table_"],
        W::Icon => &["icon_"],
        _ => &[],
    }
}

/// The setting that is written right after what kind it is.
pub fn head(kind: WidgetType) -> Option<&'static str> {
    use WidgetType as W;
    Some(match kind {
        W::Button | W::Text | W::Popover | W::Menu | W::Toast | W::Badge | W::Alert => "text_content",
        W::TextEditor => "text_editor_placeholder",
        W::TextInput => "text_input_placeholder",
        W::Checkbox => "checkbox_label",
        W::Radio => "radio_label",
        W::Toggler => "toggler_label",
        W::PickList => "picklist_placeholder",
        W::ComboBox => "combobox_placeholder",
        W::Dialog | W::Drawer => "overlay_title",
        W::Image | W::ImageViewer => "image_path",
        W::Svg => "svg_path",
        W::Tooltip => "tooltip_text",
        W::Markdown => "markdown_source",
        W::QRCode => "qrcode_link",
        W::Collapsible => "collapsible_title",
        W::ViewReference => "referenced_view_id",
        W::Icon => "icon_name",
        _ => return None,
    })
}

/// One kind's settings: as they are when it is new, and what they are called.
pub struct Settings {
    pub start: Map<String, Json>,
    pub words: BTreeMap<String, String>,
    pub keys: HashMap<String, String>,
}

pub fn settings(kind: WidgetType) -> Arc<Settings> {
    static ALL: LazyLock<Mutex<HashMap<WidgetType, Arc<Settings>>>> = LazyLock::new(Default::default);
    ALL.lock()
        .unwrap()
        .entry(kind)
        .or_insert_with(|| {
            let start = serde_json::to_value(Properties::for_widget_type(kind)).unwrap_or_default();
            let Json::Object(start) = start else { unreachable!("it is a struct") };
            let (mut words, mut keys) = (BTreeMap::new(), HashMap::new());
            // Those it has a use for choose their words first.
            let used = |key: &str| super::used::is_used(kind, key);
            let mut all: Vec<&String> = start.keys().filter(|key| !is_private(key)).collect();
            all.sort_by_key(|key| !used(key));
            for key in all {
                let mut names = Vec::new();
                names.extend(ALIASES.iter().filter(|(long, _)| long == key).map(|(_, name)| *name));
                if names.is_empty() {
                    names.extend(prefixes(kind).iter().filter_map(|prefix| key.strip_prefix(prefix)));
                }
                let free = |name: &&str| {
                    let is_alias = ALIASES.iter().any(|(long, alias)| alias == name && long != key);
                    let mine = ALIASES.contains(&(key.as_str(), *name));
                    !(start.contains_key(*name) && used(name))
                        && !keys.contains_key(*name)
                        && !(is_alias && !mine)
                        && (mine || !PARTS.contains(name))
                        // It has to be a word by itself.
                        && !["x", "y", "at"].contains(name)
                };
                // The table of the other kind is not this one's.
                let other = key == "table_referenced_struct" && kind == WidgetType::DataTable
                    || key == "data_table_referenced_struct" && kind != WidgetType::DataTable;
                let name = names.into_iter().find(free).filter(|_| !other).unwrap_or(key).to_string();
                let name = if keys.contains_key(&name) { format!("unused_{name}") } else { name };
                words.insert(key.clone(), name.clone());
                keys.insert(name, key.clone());
            }
            Arc::new(Settings { start, words, keys })
        })
        .clone()
}

// ─── Values ──────────────────────────────────────────────────────────────────

/// A number the way it was typed: many are `f32`s, which JSON writes with
/// digits nobody asked for.
fn number(value: &serde_json::Number) -> String {
    match value.as_f64() {
        Some(wide) if value.is_f64() => match f64::from(wide as f32) == wide {
            true => (wide as f32).to_string(),
            false => wide.to_string(),
        },
        _ => value.to_string(),
    }
}

fn is_color(value: &Json) -> bool {
    value.as_array().is_some_and(|parts| parts.len() == 4 && parts.iter().all(Json::is_number))
}

pub fn is_padding_like(value: &Json) -> bool {
    is_padding(value)
}

pub fn is_length_like(value: &Json) -> bool {
    is_length(value)
}

fn is_padding(value: &Json) -> bool {
    value.as_object().is_some_and(|sides| {
        sides.len() == 4 && ["top", "right", "bottom", "left"].iter().all(|side| sides.contains_key(*side))
    })
}

const LENGTHS: [&str; 3] = ["Fill", "Fit", "Shrink"];

fn is_length(value: &Json) -> bool {
    match value {
        Json::String(text) => LENGTHS.contains(&text.as_str()),
        Json::Object(map) => {
            map.len() == 1
                && ["Fixed", "FillPortion", "Bounded", "Fluid"].iter().any(|key| map.contains_key(*key))
        }
        _ => false,
    }
}

fn hex(parts: &[Json]) -> Option<String> {
    let mut out = String::from("#");
    for (at, part) in parts.iter().enumerate() {
        let part = part.as_f64()? as f32;
        let byte = (part * 255.0).round();
        if !(0.0..=255.0).contains(&byte) || byte / 255.0 != part {
            return None;
        }
        if at < 3 || byte < 255.0 {
            out += &format!("{:02x}", byte as u8);
        }
    }
    Some(out)
}

/// Writes any value so that [`from_node`] finds it again.
pub fn to_node(value: &Json) -> Node {
    match value {
        Json::Null => Node::plain("none"),
        Json::Bool(yes) => Node::plain(yes),
        Json::Number(value) => Node::plain(number(value)),
        Json::String(text) => Node::text(text),
        Json::Array(parts) => match is_color(value).then(|| hex(parts)).flatten() {
            Some(hex) => Node::text(hex),
            None => Node::list(parts.iter().map(to_node).collect()),
        },
        Json::Object(map) => {
            let inside = |kind: &str, name: &str| match map.get(kind)?.get(name)? {
                Json::Number(value) if map.len() == 1 => Some(number(value)),
                _ => None,
            };
            if let Some(pixels) = inside("Fixed", "value") {
                return Node::plain(pixels);
            }
            if let Some(portion) = inside("FillPortion", "portion") {
                return Node::plain(format!("fill {portion}"));
            }
            if is_padding(value) {
                let [top, right, bottom, left] = ["top", "right", "bottom", "left"].map(|side| &map[side]);
                let sides = match (top == bottom && right == left, top == right) {
                    (true, true) => vec![top],
                    (true, false) => vec![top, right],
                    _ => vec![top, right, bottom, left],
                };
                let sides: Vec<_> = sides.into_iter().map(|side| to_node(side)).collect();
                return Node::plain(
                    sides.iter().filter_map(Node::as_text).collect::<Vec<_>>().join(" "),
                );
            }
            let mut out = Node::map();
            for (key, value) in map {
                out.put(key.clone(), to_node(value));
            }
            out
        }
    }
}

fn setting(value: &Json) -> Node {
    match value {
        // `fill` reads better, and is read either way.
        Json::String(text) if LENGTHS.contains(&text.as_str()) => Node::plain(text.to_lowercase()),
        Json::Object(map) if map.len() == 1 && map.contains_key("Relative") => to_node(&map["Relative"]),
        Json::Object(map) if map.len() == 1 && map.contains_key("Absolute") => {
            Node::plain(format!("{}px", to_node(&map["Absolute"]).as_text().unwrap_or_default()))
        }
        value => to_node(value),
    }
}

fn parsed(text: &str) -> Option<Json> {
    let whole = text.parse::<i64>().ok().map(Json::from);
    whole.or_else(|| text.parse::<f64>().ok().filter(|n| n.is_finite()).map(Json::from))
}

/// Everything a text can mean where a value like this one is kept, with the
/// likeliest first.
fn meanings(node: &Node, like: &Json) -> Vec<Json> {
    let mut all = Vec::new();
    match &node.kind {
        Kind::Nothing => match like {
            Json::String(_) => all.push(json!("")),
            Json::Array(_) => all.push(json!([])),
            _ => all.push(Json::Null),
        },
        Kind::Text(text, quoted) => {
            let text = text.as_str();
            let small = text.trim().to_lowercase();
            let numbers: Option<Vec<Json>> = small.split([' ', ',']).filter(|n| !n.is_empty()).map(parsed).collect();
            if is_length(like) || like.is_null() {
                let length = LENGTHS.iter().find(|length| length.to_lowercase() == small);
                all.extend(length.map(|length| json!(length)));
                if let Some(portion) = small.strip_prefix("fill ").and_then(|n| n.parse::<u16>().ok()) {
                    all.push(json!({ "FillPortion": { "portion": portion } }));
                }
                if let Some(pixels) = parsed(small.trim_end_matches("px")) {
                    all.push(json!({ "Fixed": { "value": pixels } }));
                }
            }
            if is_padding(like) && let Some(sides) = &numbers {
                let sides = match &sides[..] {
                    [all] => Some([all, all, all, all]),
                    [y, x] => Some([y, x, y, x]),
                    [top, right, bottom, left] => Some([top, right, bottom, left]),
                    _ => None,
                };
                all.extend(sides.map(|[top, right, bottom, left]| {
                    json!({ "top": top, "right": right, "bottom": bottom, "left": left })
                }));
            }
            if let Some(digits) = small.strip_prefix('#').or(is_color(like).then_some(small.as_str())) {
                let bytes: Vec<f32> = (0..digits.len() / 2)
                    .filter_map(|at| u8::from_str_radix(digits.get(at * 2..at * 2 + 2)?, 16).ok())
                    .map(|byte| f32::from(byte) / 255.0)
                    .collect();
                match (digits.len(), &bytes[..]) {
                    (6, [r, g, b]) => all.push(json!([r, g, b, 1.0])),
                    (8, [r, g, b, a]) => all.push(json!([r, g, b, a])),
                    _ => {}
                }
            }
            if like.get("Relative").is_some() || like.get("Absolute").is_some() {
                match small.strip_suffix("px").and_then(parsed) {
                    Some(pixels) => all.push(json!({ "Absolute": pixels })),
                    None => all.extend(parsed(&small).map(|times| json!({ "Relative": times }))),
                }
            }
            let words = |all: &mut Vec<Json>| {
                all.extend(parsed(&small));
                match small.as_str() {
                    "true" | "yes" => all.push(json!(true)),
                    "false" | "no" => all.push(json!(false)),
                    "none" => all.push(Json::Null),
                    _ => {}
                }
            };
            match like {
                Json::String(_) => all.push(json!(text)),
                Json::Null if *quoted => {
                    all.push(json!(text));
                    words(&mut all);
                }
                Json::Null => {
                    words(&mut all);
                    all.push(json!(text));
                }
                Json::Bool(_) | Json::Number(_) => words(&mut all),
                _ => {}
            }
        }
        Kind::List(items) => {
            let like = like.as_array().and_then(|items| items.first()).unwrap_or(&Json::Null);
            all.push(items.iter().map(|item| from_node(item, like)).collect());
        }
        Kind::Map(entries) => {
            let inside = |key: &str| like.get(key).unwrap_or(&Json::Null);
            let map = entries.iter().map(|entry| (entry.key.clone(), from_node(&entry.value, inside(&entry.key))));
            all.push(Json::Object(map.collect()));
        }
    }
    all
}

/// Reads what [`to_node`] wrote. `like` is the value that is there otherwise.
pub fn from_node(node: &Node, like: &Json) -> Json {
    let fallback = || node.as_text().map_or(Json::Null, |text| json!(text));
    // Without anything to go by, a text is only another thing if it says so.
    if like.is_null() && let Kind::Text(text, quoted) = &node.kind {
        return match text.as_str() {
            text if *quoted && !text.starts_with('#') => json!(text),
            "none" => Json::Null,
            "true" => json!(true),
            "false" => json!(false),
            text if text.starts_with('#') => {
                meanings(node, &json!([0, 0, 0, 0])).into_iter().next().unwrap_or(json!(text))
            }
            text if is_literal(text) => parsed(text).unwrap_or(json!(text)),
            text => json!(text),
        };
    }
    meanings(node, like).into_iter().next().unwrap_or_else(fallback)
}

// ─── Writing ─────────────────────────────────────────────────────────────────

pub fn prop_word(prop: Prop, system: DesignSystem) -> &'static str {
    match prop {
        Prop::Style | Prop::MoonStyle if prop == Prop::style_in(system) => "style",
        Prop::Style | Prop::MoonStyle => "other_style",
        Prop::PadY => "pad_y",
        Prop::PadX => "pad_x",
        Prop::Width => "width",
        Prop::MaxWidth => "max_width",
        Prop::Height => "height",
        Prop::Spacing => "spacing",
        Prop::Align => "align",
        Prop::TextSize => "text_size",
        Prop::Weight => "weight",
        Prop::Thickness => "thickness",
    }
}

const PROPS: [Prop; 12] = [
    Prop::Style,
    Prop::MoonStyle,
    Prop::PadY,
    Prop::PadX,
    Prop::Width,
    Prop::MaxWidth,
    Prop::Height,
    Prop::Spacing,
    Prop::Align,
    Prop::TextSize,
    Prop::Weight,
    Prop::Thickness,
];

/// The setting a widget keeps its own value for this in.
fn key_of(prop: Prop, kind: WidgetType) -> Option<&'static str> {
    Some(match prop {
        Prop::Style if kind == WidgetType::Text => "text_color",
        Prop::Style => "custom_style_name",
        Prop::MoonStyle | Prop::Weight => return None,
        Prop::PadY | Prop::PadX => "padding",
        Prop::Width => "width",
        Prop::MaxWidth => "max_width",
        Prop::Height => "height",
        Prop::Spacing => "spacing",
        Prop::Align => "align_items",
        Prop::TextSize => "text_size",
        Prop::Thickness => "rule_thickness",
    })
}

/// Whether a style by name is something the design system decides here, rather
/// than one of the widget's settings.
fn names_a_style(kind: WidgetType, system: DesignSystem) -> bool {
    Prop::governed(kind, system).contains(&Prop::style_in(system))
        && (kind == WidgetType::Text || system == DesignSystem::Moonveil)
}

pub fn value_text(value: &Value) -> String {
    match value {
        Value::Own => "own".to_string(),
        Value::Space(step) => step.to_string(),
        Value::Type(step) => step.to_string(),
        Value::Px(pixels) => pixels.to_string(),
        Value::Fit => "fit".to_string(),
        Value::Fill => "fill".to_string(),
        Value::Weight(weight) => weight.to_string(),
        Value::Across(across) => across.to_string(),
        Value::Style(name) => name.clone(),
    }
}

fn value_from(prop: Prop, text: &str) -> Result<Value, String> {
    fn step<T: Copy + ToString>(all: &[T], text: &str) -> Option<T> {
        all.iter().copied().find(|step| step.to_string().eq_ignore_ascii_case(text))
    }
    fn words<T: ToString>(all: &[T]) -> String {
        all.iter().map(T::to_string).collect::<Vec<_>>().join(", ")
    }
    if text == "own" {
        return Ok(Value::Own);
    }
    let pixels = text.parse::<f32>().ok().map(Value::Px);
    let space = || step(SpaceStep::ALL, text).map(Value::Space);
    let (value, known) = match prop {
        Prop::Style | Prop::MoonStyle => (Some(Value::style(text)), String::new()),
        Prop::Weight => (step(Weight::ALL, text).map(Value::Weight), words(Weight::ALL)),
        Prop::Align => (step(Across::ALL, text).map(Value::Across), words(Across::ALL)),
        Prop::TextSize => (
            pixels.or_else(|| step(TypeStep::ALL, text).map(Value::Type)),
            format!("a number, {}", words(TypeStep::ALL)),
        ),
        Prop::Width | Prop::Height | Prop::MaxWidth => (
            match text.to_lowercase().as_str() {
                "fill" => Some(Value::Fill),
                "fit" => Some(Value::Fit),
                _ => pixels.or_else(space),
            },
            format!("fill, fit, a number, {}", words(SpaceStep::ALL)),
        ),
        Prop::PadY | Prop::PadX | Prop::Spacing | Prop::Thickness => {
            (pixels.or_else(space), format!("a number, {}", words(SpaceStep::ALL)))
        }
    };
    value.ok_or_else(|| format!("`{text}` is not one of: {known}"))
}

/// The widget with nothing marked as its own, which is what the marks that go
/// without saying are worked out from.
fn unmarked(root: &Widget) -> Option<Widget> {
    fn unmark(widget: &mut Widget) {
        widget.design.overrides.retain(|_, value| *value != Value::Own);
        widget.children.iter_mut().for_each(unmark);
    }
    let mut copy = serde_json::from_value(serde_json::to_value(root).ok()?).ok()?;
    unmark(&mut copy);
    Some(copy)
}

pub fn write_tree(root: &Widget, book: &Book<'_>, fields: Option<(WidgetId, String)>) -> Node {
    let looks = unmarked(root).map(|root| Looks::resolve(&root, book.design)).unwrap_or_default();
    write_widget(root, book, &looks, &fields)
}

fn write_widget(
    widget: &Widget,
    book: &Book<'_>,
    looks: &Looks,
    fields: &Option<(WidgetId, String)>,
) -> Node {
    let kind = widget.widget_type;
    let system = book.design.system;
    let settings = settings(kind);
    let now = serde_json::to_value(&widget.properties).unwrap_or_default();
    let now = now.as_object().cloned().unwrap_or_default();
    let changed = |key: &str| now.get(key) != settings.start.get(key);
    let overrides = &widget.design.overrides;

    let mut out = Node::map();
    let first = match head(kind) {
        Some(key) if key == "referenced_view_id" => {
            book.refer(key, &now[key]).unwrap_or_else(Node::nothing)
        }
        // A layer has a text only if someone wrote one.
        Some(key) if kind == WidgetType::Layer && !changed(key) => Node::nothing(),
        Some(key) => setting(&now[key]),
        None => Node::nothing(),
    };
    out.put(word_for(kind), first);

    let props = &widget.properties;
    if !props.widget_name.is_empty() {
        out.put("name", Node::text(&props.widget_name));
    }
    if widget.name != format!("{kind:?}") {
        out.put("tree_name", Node::text(&widget.name));
    }
    if let Some(role) = widget.design.role.as_ref().and_then(|id| book.role_word(id)) {
        out.put("role", Node::text(role));
    }
    if widget.design.lead {
        out.put("lead", Node::plain(true));
    }
    if let Some((id, name)) = fields && *id == widget.id {
        out.put("fields_of", Node::text(name));
    }

    // What the look says beyond what the settings already do.
    let mut look = Node::map();
    let mut steps = Vec::new();
    let mut shown = Vec::new();
    for prop in PROPS {
        let own_key = key_of(prop, kind);
        let decided = looks.auto(widget.id, prop).is_some();
        match overrides.get(&prop) {
            Some(Value::Own) => match own_key {
                Some(key) if decided => shown.push(key),
                _ => look.put(prop_word(prop, system), Node::plain("own")),
            },
            None => {
                // Said for the other half of a padding, perhaps.
                let half = own_key == Some("padding")
                    && [Prop::PadY, Prop::PadX].iter().any(|half| {
                        overrides.get(half) == Some(&Value::Own) && looks.auto(widget.id, *half).is_some()
                    });
                if decided && (half || own_key.is_some_and(changed)) {
                    look.put(prop_word(prop, system), Node::plain("role"));
                }
            }
            Some(value) => {
                let own = own_key.is_some_and(changed);
                let node = Node::text(value_text(value));
                let is_style = matches!(prop, Prop::Style | Prop::MoonStyle);
                let outside = match prop {
                    Prop::PadY | Prop::PadX | Prop::Weight => true,
                    Prop::Style | Prop::MoonStyle => {
                        prop == Prop::style_in(system) && names_a_style(kind, system) && value_text(value) != "own"
                    }
                    _ => !own && matches!(value, Value::Space(_) | Value::Type(_)),
                };
                let node = if is_style { node } else { Node::plain(value_text(value)) };
                let word = own_key
                    .filter(|_| !is_style && !matches!(prop, Prop::PadY | Prop::PadX))
                    .map_or(prop_word(prop, system).to_string(), |key| settings.words[key].clone());
                match outside && !value_text(value).is_empty() {
                    true => steps.push((word, node)),
                    false => look.put(prop_word(prop, system), node),
                }
            }
        }
    }

    for (key, word) in &settings.words {
        let value = &now[key];
        let wanted = changed(key) || shown.contains(&key.as_str());
        if !wanted || Some(key.as_str()) == head(kind) || key == "widget_name" {
            continue;
        }
        let node = match key.as_str() {
            "padding_mode" if *value == mode(&now["padding"]) && changed("padding") => continue,
            key if key.ends_with("_codepoint") && now[key] == code_of(&now, key) => continue,
            "custom_style_name" if names_a_style(kind, system) => {
                out.put("iced_style", setting(value));
                continue;
            }
            "data_table_columns" => columns(value),
            key => book.refer(key, value).unwrap_or_else(|| setting(value)),
        };
        out.put(word.clone(), node);
    }
    for (word, node) in steps {
        out.put(word, node);
    }
    if !look.is_empty() {
        out.put("look", look);
    }
    if !widget.children.is_empty() {
        let children = widget.children.iter();
        out.put("children", Node::list(children.map(|child| write_widget(child, book, looks, fields)).collect()));
    }
    out
}

/// The simplest way to edit a padding.
fn mode(padding: &Json) -> Json {
    let side = |side: &str| &padding[side];
    json!(match side("top") == side("bottom") && side("left") == side("right") {
        true if side("top") == side("left") => "Uniform",
        true => "Symmetric",
        false => "Individual",
    })
}

/// The character of the icon that is named beside a setting.
fn code_of(settings: &Map<String, Json>, key: &str) -> Json {
    let icon = key.trim_end_matches("codepoint");
    let part = |part: &str| settings.get(&format!("{icon}{part}")).and_then(Json::as_str).unwrap_or_default();
    match crate::icon::find_in(part("family"), part("name")) {
        Some(icon) => json!(crate::icon::codepoint_of(icon)),
        None => json!(0xFFFD),
    }
}

fn columns(value: &Json) -> Node {
    let start = serde_json::to_value(DataTableColumn::default()).unwrap_or_default();
    let columns = value.as_array().into_iter().flatten().map(|column| {
        let mut out = Node::map().with("field", Node::text(column["field"].as_str().unwrap_or_default()));
        for (key, value) in column.as_object().into_iter().flatten() {
            if key != "field" && *value != start[key] {
                out.put(key.clone(), setting(value));
            }
        }
        match out.entries() {
            [only] => only.value.clone(),
            _ => out,
        }
    });
    Node::list(columns.collect())
}

// ─── Reading ─────────────────────────────────────────────────────────────────

pub struct Tree {
    pub root: Widget,
    pub lines: Vec<(WidgetId, usize)>,
    /// The widget that says the fields of its page's type are in it.
    pub fields: Option<WidgetId>,
}

struct Reader<'b> {
    book: &'b Book<'b>,
    troubles: &'b mut Troubles,
    next: usize,
    lines: Vec<(WidgetId, usize)>,
    fields: Option<WidgetId>,
    /// What each widget says itself, and that it says so in so many words.
    said: HashMap<WidgetId, Vec<Prop>>,
    marked: HashMap<WidgetId, Vec<(Prop, bool)>>,
}

pub fn read_tree(node: &Node, book: &Book<'_>, troubles: &mut Troubles) -> Option<Tree> {
    let mut reader = Reader {
        book,
        troubles,
        next: 0,
        lines: Vec::new(),
        fields: None,
        said: HashMap::new(),
        marked: HashMap::new(),
    };
    let mut root = reader.widget(node)?;
    let looks = Looks::resolve(&root, book.design);
    reader.mark(&mut root, &looks);
    Some(Tree { root, lines: reader.lines, fields: reader.fields })
}

impl Reader<'_> {
    /// Marks what a widget says itself where a role would have decided.
    fn mark(&self, widget: &mut Widget, looks: &Looks) {
        let marked = self.marked.get(&widget.id).map(Vec::as_slice).unwrap_or_default();
        for prop in self.said.get(&widget.id).into_iter().flatten() {
            let told = marked.iter().any(|(marked, _)| marked == prop);
            if !told && looks.auto(widget.id, *prop).is_some() {
                widget.design.overrides.entry(*prop).or_insert(Value::Own);
            }
        }
        for (prop, _) in marked.iter().filter(|(_, own)| *own) {
            widget.design.overrides.insert(*prop, Value::Own);
        }
        widget.children.iter_mut().for_each(|child| self.mark(child, looks));
    }

    fn widget(&mut self, node: &Node) -> Option<Widget> {
        let Some(first) = node.entries().first() else {
            // `- column`, without anything about it.
            if let Some(word) = node.as_text().filter(|word| !word.is_empty())
                && let Some((_, kind)) = KINDS.iter().find(|(name, _)| name == word)
            {
                let id = self.id(node.line);
                return Some(Widget::new(*kind, id));
            }
            let text = "A widget begins with what it is, as in `button: Save`";
            self.troubles.add(node.line, text);
            return None;
        };
        let found = KINDS.iter().find(|(word, _)| *word == first.key);
        let Some((_, kind)) = found else {
            let known = KINDS.iter().map(|(word, _)| word.as_str());
            let is_setting = settings(WidgetType::Container).keys.contains_key(&first.key);
            let text = match closest(&first.key, known.clone()) {
                _ if is_setting || PARTS.contains(&first.key.as_str()) => format!(
                    "A widget begins with what it is, as in `button: Save`, and `{}` comes after that",
                    first.key
                ),
                Some(near) => format!("There is no widget `{}`. Did you mean `{near}`?", first.key),
                None => format!(
                    "There is no widget `{}`. There are: {}",
                    first.key,
                    known.collect::<Vec<_>>().join(", ")
                ),
            };
            self.troubles.add(first.line, text);
            return None;
        };
        let kind = *kind;
        let system = self.book.design.system;
        let id = self.id(first.line);
        let mut widget = Widget::new(kind, id);
        let settings = settings(kind);
        let mut now = settings.start.clone();
        let mut written: Vec<String> = Vec::new();
        let mut said = Vec::new();

        if !first.value.is_empty() || matches!(first.value.kind, Kind::Text(..)) {
            match head(kind) {
                Some(key) => self.set(&mut now, &settings, key, &first.value, &mut written),
                None => self.troubles.add(
                    first.line,
                    format!("Nothing goes after `{}:`; its settings are on lines of their own below it", first.key),
                ),
            }
        }
        for entry in &node.entries()[1..] {
            let (key, value) = (entry.key.as_str(), &entry.value);
            match key {
                "name" => {
                    now.insert("widget_name".to_string(), json!(self.text(value)));
                }
                "tree_name" => widget.name = self.text(value),
                "role" => {
                    let word = self.text(value);
                    match self.book.role(&word) {
                        _ if !kind.takes_role() => {
                            self.troubles.add(entry.line, "Only a container or a scrollable can have a role");
                        }
                        Ok(role) => widget.design.role = Some(role),
                        Err(problem) => self.troubles.add(entry.line, problem),
                    }
                }
                "lead" => widget.design.lead = self.yes(value),
                "fields_of" => self.fields = Some(id),
                "look" => {
                    for entry in value.entries() {
                        let prop = PROPS.iter().find(|prop| prop_word(**prop, system) == entry.key);
                        self.look(&mut widget, prop.copied(), &entry.key, &entry.value, entry.line);
                    }
                }
                "children" => match &value.kind {
                    Kind::List(children) => {
                        widget.children = children.iter().filter_map(|child| self.widget(child)).collect();
                    }
                    Kind::Nothing => {}
                    other => self.troubles.add(
                        value.line,
                        format!("`children` is a list, with a - before each, and not {}", other.what()),
                    ),
                },
                "iced_style" => {
                    self.set(&mut now, &settings, "custom_style_name", value, &mut written);
                    said.push(Prop::Style);
                }
                "style" if names_a_style(kind, system) => {
                    self.look(&mut widget, Some(Prop::style_in(system)), key, value, entry.line);
                }
                "pad_y" => self.look(&mut widget, Some(Prop::PadY), key, value, entry.line),
                "pad_x" => self.look(&mut widget, Some(Prop::PadX), key, value, entry.line),
                "weight" if kind == WidgetType::Text => {
                    self.look(&mut widget, Some(Prop::Weight), key, value, entry.line);
                }
                _ => {
                    let long = settings.keys.get(key).cloned();
                    let long = long.or_else(|| settings.words.contains_key(key).then(|| key.to_string()));
                    let Some(long) = long else {
                        let known = settings.keys.keys().map(String::as_str).chain(PARTS);
                        let hint = closest(key, known).map(|near| format!(". Did you mean `{near}`?"));
                        let word = word_for(kind);
                        let hint = hint.unwrap_or_else(|| {
                            format!(". The command `describe {word}` lists what there is")
                        });
                        self.troubles.add(entry.line, format!("A {word} has no setting `{key}`{hint}"));
                        continue;
                    };
                    let props = Prop::governed(kind, system);
                    let props: Vec<Prop> = props
                        .into_iter()
                        .filter(|prop| key_of(*prop, kind) == Some(long.as_str()))
                        .collect();
                    let step = value.as_text().and_then(|text| match props[..] {
                        [prop] => value_from(prop, text).ok(),
                        _ => None,
                    });
                    match step {
                        Some(step @ (Value::Space(_) | Value::Type(_))) => {
                            widget.design.overrides.insert(props[0], step);
                        }
                        _ => {
                            self.set(&mut now, &settings, &long, value, &mut written);
                            let theirs = PROPS.iter().filter(|prop| key_of(**prop, kind) == Some(long.as_str()));
                            said.extend(theirs);
                        }
                    }
                }
            }
        }

        for key in &written {
            if !super::used::is_used(kind, key) && now[key] != settings.start[key] {
                let word = settings.words.get(key).unwrap_or(key);
                let text = format!("`{word}` does nothing for a {}", word_for(kind));
                self.troubles.hint(first.line, text);
            }
        }

        if system == DesignSystem::Iced && crate::logic::parts::only_moonveils(kind) {
            let kind = word_for(kind);
            self.troubles.hint(first.line, format!("Only Moonveil has a {kind}. On iced a plain one takes its place"));
        }

        // A style by a name nobody knows is drawn as if there was none.
        let named = Prop::style_in(system);
        let named = widget.design.overrides.get(&named).map(value_text).filter(|style| style != "own");
        let set = |key: &str| now[key].as_str().map(str::to_string);
        let mut styles = vec![("active_style_name", set("active_style_name"))];
        match names_a_style(kind, system) {
            true => styles.push(("style", named)),
            false => styles.push(("style", set("custom_style_name"))),
        }
        for (word, style) in styles {
            let Some(style) = style.filter(|style| !style.is_empty()) else { continue };
            let known = crate::views::design_controls::style_names(kind, system, self.book.styles);
            if !known.is_empty() && !known.contains(&style) {
                let kind = word_for(kind);
                self.troubles.hint(
                    first.line,
                    format!("`{word}`: {system} has no style `{style}` for a {kind}. It has: {}", known.join(", ")),
                );
            }
        }

        // What follows from the rest.
        let has = |key: &str| written.iter().any(|written| written == key);
        if has("padding") && !has("padding_mode") {
            now.insert("padding_mode".to_string(), mode(&now["padding"]));
        }
        for key in settings.start.keys().filter(|key| key.ends_with("_codepoint")) {
            let icon = key.trim_end_matches("codepoint");
            let named = has(&format!("{icon}name")) || has(&format!("{icon}family"));
            if named && !has(key) {
                let code = code_of(&now, key);
                if code == json!(0xFFFD) {
                    let name = now[&format!("{icon}name")].as_str().unwrap_or_default();
                    let family = now[&format!("{icon}family")].as_str().unwrap_or_default();
                    let near = closest(name, crate::icon::in_family(family).map(|icon| icon.name));
                    let near = near.map(|near| format!(". Did you mean `{near}`?")).unwrap_or_default();
                    self.troubles.note(first.line, format!("There is no icon `{name}` in `{family}`{near}"));
                }
                now.insert(key.clone(), code);
            }
        }
        for (key, draft) in [("width", "draft_fixed_width"), ("height", "draft_fixed_height")] {
            if let Some(pixels) = now[key].pointer("/Fixed/value").and_then(Json::as_number) {
                let pixels = number(pixels);
                now.insert(draft.to_string(), json!(pixels));
            }
        }
        match serde_json::from_value::<Properties>(Json::Object(now)) {
            Ok(properties) => *widget.properties = properties,
            Err(error) => self.troubles.add(first.line, error.to_string()),
        }
        self.said.insert(id, said);
        Some(widget)
    }

    fn id(&mut self, line: usize) -> WidgetId {
        let id = WidgetId(self.next);
        self.next += 1;
        self.lines.push((id, line));
        id
    }

    fn text(&mut self, node: &Node) -> String {
        match node.as_text() {
            Some(text) => text.to_string(),
            None => {
                self.troubles.add(node.line, format!("A text was expected here, not {}", node.kind.what()));
                String::new()
            }
        }
    }

    fn yes(&mut self, node: &Node) -> bool {
        match node.as_text() {
            Some("true" | "yes") => true,
            Some("false" | "no") => false,
            _ => {
                self.troubles.add(node.line, "This is either true or false");
                false
            }
        }
    }

    fn look(&mut self, widget: &mut Widget, prop: Option<Prop>, word: &str, value: &Node, line: usize) {
        let governed = |prop: Prop| {
            [DesignSystem::Iced, DesignSystem::Moonveil]
                .iter()
                .any(|system| Prop::governed(widget.widget_type, *system).contains(&prop))
        };
        let Some(prop) = prop.filter(|prop| governed(*prop)) else {
            let known = Prop::governed(widget.widget_type, self.book.design.system);
            let known: Vec<_> = known.into_iter().map(|prop| prop_word(prop, self.book.design.system)).collect();
            let text = match known.is_empty() {
                true => format!("A {} takes nothing from the design", word_for(widget.widget_type)),
                false => format!("A look has no `{word}` here. It has: {}", known.join(", ")),
            };
            return self.troubles.add(line, text);
        };
        let text = self.text(value);
        if text == "role" {
            self.marked.entry(widget.id).or_default().push((prop, false));
            return;
        }
        match value_from(prop, &text) {
            Ok(Value::Own) => self.marked.entry(widget.id).or_default().push((prop, true)),
            Ok(value) => {
                widget.design.overrides.insert(prop, value);
            }
            Err(problem) => self.troubles.add(line, problem),
        }
    }

    fn set(
        &mut self,
        now: &mut Map<String, Json>,
        settings: &Settings,
        key: &str,
        node: &Node,
        written: &mut Vec<String>,
    ) {
        written.push(key.to_string());
        let like = &settings.start[key];
        let choices = match self.book.find(key, node) {
            Some(Ok(value)) => vec![value],
            Some(Err(problem)) => return self.troubles.add(node.line, problem),
            None if key == "data_table_columns" => vec![self.columns(node)],
            None => meanings(node, like),
        };
        let mut trial = settings.start.clone();
        let mut problem = None;
        for choice in choices {
            trial.insert(key.to_string(), choice.clone());
            let Err(error) = serde_json::from_value::<Properties>(Json::Object(trial.clone())) else {
                now.insert(key.to_string(), choice);
                return;
            };
            let error = error.to_string();
            // `left` for `Left`.
            let known = options(&error);
            let same = choice.as_str().and_then(|text| {
                let norm = |text: &str| text.to_lowercase().replace([' ', '_', '-'], "");
                known.iter().find(|known| norm(known) == norm(text))
            });
            if let Some(same) = same {
                now.insert(key.to_string(), json!(same));
                return;
            }
            problem = Some(match known.is_empty() || !error.contains("unknown variant") {
                true => None,
                false => Some(format!("one of: {}", known.join(", "))),
            });
        }
        let wanted = problem.flatten().unwrap_or_else(|| match like {
            Json::Bool(_) => "true or false".to_string(),
            Json::Number(_) => "a number".to_string(),
            like if is_length(like) => "fill, fit, shrink, a number, or `fill 2` for a share".to_string(),
            like if is_padding(like) => "one number, `5 10` for above and beside, or four from the top clockwise".to_string(),
            like if is_color(like) => "a color in quotes, like \"#33aa77\"".to_string(),
            Json::Array(_) => "a list".to_string(),
            _ => "something else".to_string(),
        });
        let what = node.as_text().map_or(node.kind.what().to_string(), |text| match text {
            "" => "nothing (a # begins a comment, unless it is in quotes)".to_string(),
            text => format!("`{text}`"),
        });
        let word = settings.words.get(key).map_or(key, String::as_str);
        self.troubles.add(node.line, format!("`{word}` takes {wanted}, and this is {what}"));
    }

    fn columns(&mut self, node: &Node) -> Json {
        let Kind::List(columns) = &node.kind else {
            self.troubles.add(node.line, "`columns` is a list of fields");
            return json!([]);
        };
        let start = serde_json::to_value(DataTableColumn::default()).unwrap_or_default();
        let mut all = Vec::new();
        for column in columns {
            let mut now = start.clone();
            match column.as_text() {
                Some(field) => now["field"] = json!(field),
                None => {
                    for entry in column.entries() {
                        if start.get(&entry.key).is_none() {
                            let known = start.as_object().into_iter().flat_map(|all| all.keys());
                            let known = known.cloned().collect::<Vec<_>>().join(", ");
                            let text = format!("A column has no `{}`. It has: {known}", entry.key);
                            self.troubles.add(entry.line, text);
                            continue;
                        }
                        let like = &start[&entry.key];
                        now[&entry.key] = meanings(&entry.value, like).into_iter().next().unwrap_or_default();
                    }
                }
            }
            match serde_json::from_value::<DataTableColumn>(now.clone()) {
                Ok(_) => all.push(now),
                Err(error) => self.troubles.add(column.line, format!("This column does not work: {error}")),
            }
        }
        Json::Array(all)
    }
}

/// Finds the role a word means, and the word for a role.
impl Book<'_> {
    fn role_word(&self, id: &RoleId) -> Option<String> {
        let role = self.design.current().role(id).or_else(|| {
            [&self.design.iced, &self.design.moonveil].into_iter().find_map(|system| system.role(id))
        })?;
        // An ID nobody can read stands for a role the user made.
        Some(match uuid::Uuid::parse_str(&id.0) {
            Ok(_) => role.name.clone(),
            Err(_) => id.0.clone(),
        })
    }

    fn role(&self, word: &str) -> Result<RoleId, String> {
        let Design { iced, moonveil, .. } = self.design;
        let all = || self.design.current().roles.iter().chain(&iced.roles).chain(&moonveil.roles);
        let role = all().find(|role| role.id.0 == word).or_else(|| all().find(|role| role.name == word));
        role.map(|role| role.id.clone()).ok_or_else(|| {
            let known = self.design.current().roles.iter().filter_map(|role| self.role_word(&role.id));
            format!("There is no role `{word}`. There are: {}", known.collect::<Vec<_>>().join(", "))
        })
    }
}
