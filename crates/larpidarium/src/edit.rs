//! Turning edits from the browser into changes of TOML files.
//!
//! Every function takes the current file text (or `None` for a new file) and returns the new text.
//! Files are changed with `toml_edit`, so comments and formatting of untouched keys survive, and
//! comments in front of a changed key or after its value are kept as well.

use larp_model::Id;
use serde::Deserialize;
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, Value};

/// Why an edit was refused.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct EditError(pub(crate) String);

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

type EditResult<T> = Result<T, EditError>;

fn refuse<T>(msg: impl Into<String>) -> EditResult<T> {
    Err(EditError(msg.into()))
}

/// Action or decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum NodeKind {
    /// `[action]`.
    Action,
    /// `[decision]`.
    Decision,
}

/// A whole action or decision as edited in the browser.
#[derive(Debug, Deserialize)]
pub(crate) struct NodeEdit {
    pub(crate) id: String,
    pub(crate) kind: NodeKind,
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) owners: Vec<String>,
    #[serde(default)]
    pub(crate) segment: String,
    /// A decision that can be made again.
    #[serde(default)]
    pub(crate) repeatable: bool,
    /// The place where it happens; `""` for none; absent keeps what the file has.
    #[serde(default)]
    pub(crate) room: Option<String>,
    /// Cycle id; when set, `segment` is ignored and `step` places the node.
    #[serde(default)]
    pub(crate) cycle: String,
    #[serde(default)]
    pub(crate) step: Option<u8>,
    #[serde(default)]
    pub(crate) needs: Vec<String>,
    #[serde(default)]
    pub(crate) uses: Vec<String>,
    #[serde(default)]
    pub(crate) gives: Vec<String>,
    #[serde(default)]
    pub(crate) brief: String,
    #[serde(default)]
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) options: Vec<OptionEdit>,
    /// `draft`, `review`, `done`, or empty to remove; absent (older page) keeps the file's value.
    #[serde(default)]
    pub(crate) status: Option<String>,
    /// Writer, or empty to remove; absent keeps the file's value.
    #[serde(default)]
    pub(crate) writer: Option<String>,
    /// `true` for a new node: refused if the id already exists.
    #[serde(default)]
    pub(crate) create: bool,
}

/// One option of a decision.
#[derive(Debug, Deserialize)]
pub(crate) struct OptionEdit {
    pub(crate) label: String,
    #[serde(default)]
    pub(crate) needs: Vec<String>,
    #[serde(default)]
    pub(crate) uses: Vec<String>,
    #[serde(default)]
    pub(crate) gives: Vec<String>,
    /// The option's index in the file before the edit; `None` for a new option. Its other keys
    /// (`change`, `require`, comments) stay with it when options are removed or reordered.
    #[serde(default)]
    pub(crate) from: Option<usize>,
    /// The label the option at `from` had when the form was loaded. When the file has changed
    /// since and that option is labelled differently, the edit is refused instead of moving
    /// `change`/`require` onto the wrong option.
    #[serde(default)]
    pub(crate) from_label: Option<String>,
}

/// Item or info.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ThingKind {
    /// `[[item]]` in `items.toml`.
    Item,
    /// `[[info]]` in `info.toml`.
    Info,
}

impl ThingKind {
    /// File the thing lives in.
    pub(crate) fn file(self) -> &'static str {
        match self {
            Self::Item => "items.toml",
            Self::Info => "info.toml",
        }
    }

    fn table(self) -> &'static str {
        match self {
            Self::Item => "item",
            Self::Info => "info",
        }
    }
}

/// An item or info entry.
#[derive(Debug, Deserialize)]
// The flags mirror the TOML keys one to one (`starting`, `ending`, `link`) plus `create`; an enum
// would not match what the form sends.
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct ThingEdit {
    pub(crate) kind: ThingKind,
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) category: String,
    #[serde(default)]
    pub(crate) owners: Vec<String>,
    #[serde(default)]
    pub(crate) starting: bool,
    #[serde(default)]
    pub(crate) ending: bool,
    /// Only a connection between actions in the graph.
    #[serde(default)]
    pub(crate) link: bool,
    #[serde(default)]
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) create: bool,
}

/// A segment entry.
#[derive(Debug, Deserialize)]
pub(crate) struct SegmentEdit {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) color: String,
    #[serde(default)]
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) create: bool,
}

/// A hero cycle in `cycles.toml` (`[[cycle]]`). `kind`, `to`, `color` and `text` are always
/// written (empty = removed).
#[derive(Debug, Deserialize)]
pub(crate) struct CycleEdit {
    pub(crate) id: String,
    pub(crate) name: String,
    /// A `[[kind]]` id; `""` for the game's own `steps`.
    #[serde(default)]
    pub(crate) kind: String,
    pub(crate) hero: String,
    pub(crate) from: String,
    #[serde(default)]
    pub(crate) to: String,
    #[serde(default)]
    pub(crate) color: String,
    #[serde(default)]
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) create: bool,
}

/// A kind of cycle in `cycles.toml` (`[[kind]]`) with its steps.
#[derive(Debug, Deserialize)]
pub(crate) struct CycleKindEdit {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) steps: Vec<String>,
    #[serde(default)]
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) create: bool,
}

/// A place in `rooms.toml`. `parent`, `opened_by` and `text` are always written (empty =
/// removed).
#[derive(Debug, Deserialize)]
pub(crate) struct RoomEdit {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) color: String,
    /// The place this one is part of; `""` for a top-level place.
    #[serde(default)]
    pub(crate) parent: String,
    /// The item or info that unlocks it; `""` for an open place.
    #[serde(default)]
    pub(crate) opened_by: String,
    #[serde(default)]
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) create: bool,
}

/// A person: `people/<id>.toml`. `played_by`, `segment` and `hints` are always written (absent =
/// removed); `color`, `goals` and `secrets` are kept when absent.
#[derive(Debug, Deserialize)]
pub(crate) struct PersonEdit {
    pub(crate) id: String,
    pub(crate) name: String,
    /// `player`, `organizer` or `npc`.
    pub(crate) role: String,
    /// `#rrggbb`, `""` to remove; absent keeps what the file has.
    #[serde(default)]
    pub(crate) color: Option<String>,
    /// Who plays the character; `""` for nobody.
    #[serde(default)]
    pub(crate) played_by: String,
    /// The character's segment, `"all"`, or `""` for none.
    #[serde(default)]
    pub(crate) segment: String,
    /// The character's place, `""` for none; absent keeps what the file has.
    #[serde(default)]
    pub(crate) room: Option<String>,
    #[serde(default)]
    pub(crate) hints: bool,
    /// One goal per entry; absent keeps what the file has.
    #[serde(default)]
    pub(crate) goals: Option<Vec<String>>,
    /// One secret per entry; absent keeps what the file has.
    #[serde(default)]
    pub(crate) secrets: Option<Vec<String>>,
    /// Every `[person.sheet]` section (backstory, appearance, …): sections left out or empty are
    /// removed; absent keeps what the file has.
    #[serde(default)]
    pub(crate) sheet: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default)]
    pub(crate) create: bool,
}

/// Checks that `raw` is a valid id.
pub(crate) fn id(raw: &str) -> EditResult<Id> {
    Id::parse(raw).map_err(|e| EditError(format!("invalid id `{raw}`: {e}")))
}

fn ids(raw: &[String]) -> EditResult<Vec<Id>> {
    raw.iter().map(|r| id(r)).collect()
}

fn parse(current: Option<&str>, file: &str) -> EditResult<DocumentMut> {
    current.unwrap_or("").parse::<DocumentMut>().map_err(|e| {
        EditError(format!(
            "{file} is not valid TOML, fix it by hand first: {e}"
        ))
    })
}

/// Replaces the value of `key`, keeping the comment after the old value.
/// Assigning through `get_mut` keeps the key, and with it the comment above the line.
fn set(table: &mut Table, key: &str, mut value: Value) {
    match table.get_mut(key) {
        Some(item) => {
            if let Some(old) = item.as_value() {
                *value.decor_mut() = old.decor().clone();
            }
            *item = Item::Value(value);
        }
        None => {
            table.insert(key, Item::Value(value));
        }
    }
}

fn set_text(table: &mut Table, key: &str, text: &str) {
    let text = text.trim_end();
    if text.is_empty() {
        table.remove(key);
    } else {
        set(table, key, Value::from(text));
    }
}

/// Like [`set_text`], but a text with line breaks is written as a `"""` multi-line string, so a
/// backstory stays readable in the file.
fn set_long_text(table: &mut Table, key: &str, text: &str) {
    let text = text.trim_end().replace("\r\n", "\n");
    if !text.contains('\n') {
        set_text(table, key, &text);
        return;
    }
    let body = text.replace('\\', "\\\\").replace("\"\"\"", "\"\"\\\"");
    match format!("\"\"\"\n{body}\"\"\"").parse::<Value>() {
        Ok(value) => set(table, key, value),
        Err(_) => set(table, key, Value::from(text)),
    }
}

fn set_list(table: &mut Table, key: &str, list: &[Id]) {
    if list.is_empty() {
        table.remove(key);
    } else {
        set(
            table,
            key,
            Value::Array(list.iter().map(Id::as_str).collect::<Array>()),
        );
    }
}

fn set_flag(table: &mut Table, key: &str, on: bool) {
    if on {
        set(table, key, Value::from(true));
    } else {
        table.remove(key);
    }
}

fn require(text: &str, what: &str) -> EditResult<()> {
    if text.trim().is_empty() {
        refuse(format!("{what} must not be empty"))
    } else {
        Ok(())
    }
}

/// New text of `actions/<id>.toml`.
/// Writes where a node happens: `None` keeps it, `""` removes it.
fn set_room(table: &mut Table, room: Option<&str>) -> EditResult<()> {
    match room.map(str::trim) {
        None => {}
        Some("") => {
            table.remove("room");
        }
        Some(room) => set(table, "room", Value::from(id(room)?.as_str())),
    }
    Ok(())
}

/// The keys only a decision has: its options and whether it can be made again.
fn decision_keys(table: &mut Table, edit: &NodeEdit) -> EditResult<()> {
    if edit.options.is_empty() {
        return refuse("a decision needs at least one option");
    }
    for key in ["needs", "uses", "gives"] {
        table.remove(key);
    }
    set_flag(table, "repeatable", edit.repeatable);
    options(table, &edit.options)
}

pub(crate) fn node(current: Option<&str>, edit: &NodeEdit) -> EditResult<String> {
    id(&edit.id)?;
    require(&edit.title, "title")?;
    if edit.create && current.is_some() {
        return refuse(format!("`{}` already exists", edit.id));
    }
    let mut doc = parse(current, "the action file")?;
    let (key, other) = match edit.kind {
        NodeKind::Action => ("action", "decision"),
        NodeKind::Decision => ("decision", "action"),
    };
    // Switching kind would lose counter keys the form does not carry.
    if let Some(old) = doc.get(other).and_then(Item::as_table)
        && has_counter_keys(old)
    {
        return refuse(format!(
            "`{}` has `change` or `require`; remove them in the file before turning it into {}",
            edit.id,
            if key == "action" {
                "an action"
            } else {
                "a decision"
            }
        ));
    }
    // Switching kind: the new table inherits the old one's comment and position.
    let old = doc.remove(other);
    let old_decor = old
        .as_ref()
        .and_then(|item| item.as_table().map(|t| t.decor().clone()));
    // An absent `room` keeps the place, also across a kind switch.
    let old_room = old
        .as_ref()
        .and_then(|item| item.as_table())
        .and_then(|t| t.get("room").cloned());
    if !doc.contains_table(key) {
        let mut table = Table::new();
        if let Some(decor) = old_decor {
            *table.decor_mut() = decor;
        }
        if let Some(room) = old_room {
            table.insert("room", room);
        }
        doc.insert(key, Item::Table(table));
    }
    let Some(table) = doc.get_mut(key).and_then(Item::as_table_mut) else {
        return refuse(format!("`{key}` in the action file is not a table"));
    };

    set(table, "title", Value::from(edit.title.trim()));
    set_list(table, "owners", &ids(&edit.owners)?);
    set_room(table, edit.room.as_deref())?;
    if edit.cycle.is_empty() {
        table.remove("cycle");
        table.remove("step");
        if edit.segment.is_empty() {
            table.remove("segment");
        } else {
            set(table, "segment", Value::from(id(&edit.segment)?.as_str()));
        }
    } else {
        table.remove("segment");
        set(table, "cycle", Value::from(id(&edit.cycle)?.as_str()));
        set(
            table,
            "step",
            Value::from(i64::from(edit.step.unwrap_or(1).max(1))),
        );
    }
    match edit.kind {
        NodeKind::Action => {
            set_list(table, "needs", &ids(&edit.needs)?);
            set_list(table, "uses", &ids(&edit.uses)?);
            set_list(table, "gives", &ids(&edit.gives)?);
            table.remove("option");
        }
        NodeKind::Decision => decision_keys(table, edit)?,
    }
    set_text(table, "brief", &edit.brief);
    set_text(table, "text", &edit.text);
    if let Some(status) = &edit.status {
        match status.as_str() {
            "" => {
                table.remove("status");
            }
            "draft" | "review" | "done" => set(table, "status", Value::from(status.as_str())),
            other => return refuse(format!("unknown status `{other}`")),
        }
    }
    if let Some(writer) = &edit.writer {
        if writer.trim().is_empty() {
            table.remove("writer");
        } else {
            set(table, "writer", Value::from(writer.trim()));
        }
    }
    Ok(doc.to_string())
}

/// True when a node table, or any of its options, has `change` or `require`.
fn has_counter_keys(table: &Table) -> bool {
    let own = table.contains_key("change") || table.contains_key("require");
    let in_options = match table.get("option") {
        Some(Item::ArrayOfTables(list)) => list
            .iter()
            .any(|o| o.contains_key("change") || o.contains_key("require")),
        Some(Item::Value(Value::Array(list))) => list
            .iter()
            .filter_map(Value::as_inline_table)
            .any(|o| o.contains_key("change") || o.contains_key("require")),
        _ => false,
    };
    own || in_options
}

/// Rewrites `[[decision.option]]`. An option edited from an existing one (`from`) starts from
/// that table, so its comments and keys the form does not show (`change`, `require`) follow it
/// when options are removed or reordered.
fn options(table: &mut Table, edits: &[OptionEdit]) -> EditResult<()> {
    let old: Vec<Table> = match table.get("option") {
        None => Vec::new(),
        Some(Item::ArrayOfTables(list)) => list.iter().cloned().collect(),
        Some(_) => {
            return refuse(
                "the options are not written as [[decision.option]] tables; edit this file by hand",
            );
        }
    };
    let mut used = vec![false; old.len()];
    let mut list = ArrayOfTables::new();
    for o in edits {
        require(&o.label, "option label")?;
        let mut t = match o.from {
            None => Table::new(),
            Some(i) => {
                let Some(t) = old.get(i) else {
                    return refuse("the options changed in the file since the form was opened");
                };
                let label = t.get("label").and_then(Item::as_str).unwrap_or_default();
                let moved = o.from_label.as_deref().is_some_and(|l| l != label);
                if moved || std::mem::replace(&mut used[i], true) {
                    return refuse("the options changed in the file since the form was opened");
                }
                t.clone()
            }
        };
        set(&mut t, "label", Value::from(o.label.trim()));
        set_list(&mut t, "needs", &ids(&o.needs)?);
        set_list(&mut t, "uses", &ids(&o.uses)?);
        set_list(&mut t, "gives", &ids(&o.gives)?);
        list.push(t);
    }
    table.insert("option", Item::ArrayOfTables(list));
    Ok(())
}

/// Finds the entry with `id` in the array of tables `name`, creating the array if needed.
fn entry<'a>(
    doc: &'a mut DocumentMut,
    name: &str,
    id_value: &str,
    create: bool,
) -> EditResult<&'a mut Table> {
    if doc.get(name).is_none() {
        doc.insert(name, Item::ArrayOfTables(ArrayOfTables::new()));
    }
    let Some(list) = doc.get_mut(name).and_then(Item::as_array_of_tables_mut) else {
        return refuse(format!("`{name}` is not a list of [[{name}]] tables"));
    };
    let found = list
        .iter()
        .position(|t| t.get("id").and_then(Item::as_str) == Some(id_value));
    match (found, create) {
        (Some(_), true) => refuse(format!("`{id_value}` already exists")),
        (None, false) => refuse(format!("`{id_value}` not found")),
        (Some(i), false) => list
            .get_mut(i)
            .ok_or_else(|| EditError("entry vanished".into())),
        (None, true) => {
            let mut t = Table::new();
            t.insert("id", Item::Value(Value::from(id_value)));
            list.push(t);
            let index = list.len() - 1;
            list.get_mut(index)
                .ok_or_else(|| EditError("cannot add an entry".into()))
        }
    }
}

/// One link drawn in the graph: `node` (or its decision option `option`, 0-based) gets `thing`
/// in its `gives` or `needs`.
#[derive(Debug, Deserialize)]
pub(crate) struct LinkEdit {
    pub(crate) node: String,
    #[serde(default)]
    pub(crate) option: Option<usize>,
    /// `gives`, `needs` or `uses`; `back` (the option leads back to its decision, no thing); or
    /// `room` (the place where it happens is `thing`, empty for none).
    pub(crate) key: String,
    pub(crate) thing: String,
    /// Take the thing out instead (deleting a link).
    #[serde(default)]
    pub(crate) remove: bool,
}

/// New text of an action file with `edit.thing` added to (or, with `remove`, taken out of)
/// `gives` or `needs` of the node or of one of its decision options; a thing already there is
/// not added twice, an emptied list goes away. With the key `back`, sets or removes `back = true`
/// on one option instead. Everything else is kept.
pub(crate) fn link(current: Option<&str>, edit: &LinkEdit) -> EditResult<String> {
    let Some(current) = current else {
        return refuse(format!("`{}` not found", edit.node));
    };
    if edit.key == "back" {
        return link_back(current, edit);
    }
    if edit.key == "room" {
        return link_room(current, edit);
    }
    if !matches!(edit.key.as_str(), "gives" | "needs" | "uses") {
        return refuse(format!("cannot link through `{}`", edit.key));
    }
    let thing = id(&edit.thing)?;
    let mut doc = parse(Some(current), "action")?;
    if let Some(t) = doc.get_mut("action").and_then(Item::as_table_mut) {
        if edit.option.is_some() {
            return refuse("an action has no options");
        }
        change_list(t, &edit.key, &thing, edit.remove);
        return Ok(doc.to_string());
    }
    let Some(options) = doc
        .get_mut("decision")
        .and_then(Item::as_table_mut)
        .and_then(|d| d.get_mut("option"))
        .and_then(Item::as_array_of_tables_mut)
    else {
        return refuse("a decision without options cannot be linked");
    };
    match edit.option {
        Some(i) => {
            let option = options
                .get_mut(i)
                .ok_or_else(|| EditError(format!("option {} not found", i + 1)))?;
            change_list(option, &edit.key, &thing, edit.remove);
        }
        // A decision gives through its options; what it needs or uses, every option does.
        None if edit.key != "gives" => {
            for option in options.iter_mut() {
                change_list(option, &edit.key, &thing, edit.remove);
            }
        }
        None => return refuse("pick the option that gives it"),
    }
    Ok(doc.to_string())
}

/// Sets where the node happens (`room`); an empty `thing` removes it.
fn link_room(current: &str, edit: &LinkEdit) -> EditResult<String> {
    let mut doc = parse(Some(current), "action")?;
    let Some(table) = ["action", "decision"]
        .into_iter()
        .find(|k| doc.get(k).is_some())
        .and_then(|k| doc.get_mut(k))
        .and_then(Item::as_table_mut)
    else {
        return refuse(format!("`{}` is not an action or decision", edit.node));
    };
    set_room(table, Some(&edit.thing))?;
    Ok(doc.to_string())
}

/// Sets (or removes) `back = true` on one option: after it, the decision comes again.
fn link_back(current: &str, edit: &LinkEdit) -> EditResult<String> {
    let mut doc = parse(Some(current), "decision")?;
    let Some(i) = edit.option else {
        return refuse("pick the option that leads back");
    };
    if doc.get("action").is_some() {
        return refuse("only a decision option can lead back");
    }
    let option = doc
        .get_mut("decision")
        .and_then(Item::as_table_mut)
        .and_then(|d| d.get_mut("option"))
        .and_then(Item::as_array_of_tables_mut)
        .and_then(|o| o.get_mut(i))
        .ok_or_else(|| EditError(format!("`{}` has no option {}", edit.node, i + 1)))?;
    set_flag(option, "back", !edit.remove);
    Ok(doc.to_string())
}

/// Adds `thing` to (or takes it out of) the list `key`; an emptied list goes away.
fn change_list(table: &mut Table, key: &str, thing: &Id, remove: bool) {
    let mut list: Vec<Id> = table
        .get(key)
        .and_then(Item::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .filter_map(|s| Id::parse(s).ok())
                .collect()
        })
        .unwrap_or_default();
    if remove {
        list.retain(|t| t != thing);
    } else if !list.contains(thing) {
        list.push(thing.clone());
    }
    if list.is_empty() {
        table.remove(key);
    } else {
        set_list(table, key, &list);
    }
}

/// New text of `items.toml` or `info.toml`.
pub(crate) fn thing(current: Option<&str>, edit: &ThingEdit) -> EditResult<String> {
    let thing_id = id(&edit.id)?;
    require(&edit.name, "name")?;
    let mut doc = parse(current, edit.kind.file())?;
    let t = entry(&mut doc, edit.kind.table(), thing_id.as_str(), edit.create)?;
    set(t, "name", Value::from(edit.name.trim()));
    if edit.category.is_empty() {
        t.remove("category");
    } else {
        set(t, "category", Value::from(id(&edit.category)?.as_str()));
    }
    set_list(t, "owners", &ids(&edit.owners)?);
    set_flag(t, "starting", edit.starting);
    set_flag(t, "ending", edit.ending);
    set_flag(t, "link", edit.link);
    set_text(t, "text", &edit.text);
    Ok(doc.to_string())
}

/// New text of `people/<id>.toml`. Keys the form does not show (sheet, relations, factions…) and
/// comments are kept.
pub(crate) fn person(current: Option<&str>, edit: &PersonEdit) -> EditResult<String> {
    id(&edit.id)?;
    require(&edit.name, "name")?;
    if !matches!(edit.role.as_str(), "player" | "organizer" | "npc") {
        return refuse(format!(
            "role `{}` is not player, organizer or npc",
            edit.role
        ));
    }
    match (edit.create, current.is_some()) {
        (true, true) => return refuse(format!("`{}` already exists", edit.id)),
        (false, false) => return refuse(format!("`{}` not found", edit.id)),
        _ => {}
    }
    let mut doc = parse(current, "the person file")?;
    match doc.get("person") {
        None => {
            doc.insert("person", Item::Table(Table::new()));
        }
        Some(Item::Table(_)) => {}
        Some(_) => {
            return refuse("`person` is not written as a [person] table; edit this file by hand");
        }
    }
    let Some(t) = doc.get_mut("person").and_then(Item::as_table_mut) else {
        return refuse("cannot edit [person]");
    };
    set(t, "name", Value::from(edit.name.trim()));
    set(t, "role", Value::from(edit.role.as_str()));
    if let Some(color) = &edit.color {
        let color = color.trim();
        if !color.is_empty() && !is_hex_color(color) {
            return refuse(format!("color `{color}` is not #rrggbb"));
        }
        set_text(t, "color", color);
    }
    let played_by = edit.played_by.trim();
    if played_by.is_empty() {
        t.remove("played_by");
    } else {
        set(t, "played_by", Value::from(id(played_by)?.as_str()));
    }
    let segment = edit.segment.trim();
    if segment.is_empty() {
        t.remove("segment");
    } else if segment == "all" {
        set(t, "segment", Value::from("all"));
    } else {
        set(t, "segment", Value::from(id(segment)?.as_str()));
    }
    if let Some(room) = &edit.room {
        let room = room.trim();
        if room.is_empty() {
            t.remove("room");
        } else {
            set(t, "room", Value::from(id(room)?.as_str()));
        }
    }
    set_flag(t, "hints", edit.hints);
    for (key, lines) in [("goals", &edit.goals), ("secrets", &edit.secrets)] {
        if let Some(lines) = lines {
            let lines: Vec<&str> = lines
                .iter()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .collect();
            if lines.is_empty() {
                t.remove(key);
            } else {
                set(t, key, Value::Array(lines.into_iter().collect::<Array>()));
            }
        }
    }
    if let Some(sheet) = &edit.sheet {
        person_sheet(t, sheet)?;
    }
    Ok(doc.to_string())
}

/// Writes the sections of `[person.sheet]`: those not in `sheet` or empty are removed, and so is the
/// table when nothing is left.
fn person_sheet(
    person: &mut Table,
    sheet: &std::collections::BTreeMap<String, String>,
) -> EditResult<()> {
    match person.remove("sheet") {
        None => {
            let mut table = Table::new();
            table.set_implicit(false);
            person.insert("sheet", Item::Table(table));
        }
        // `sheet = { … }` becomes a [person.sheet] table, so long texts can be written there.
        Some(Item::Value(Value::InlineTable(inline))) => {
            person.insert("sheet", Item::Table(inline.into_table()));
        }
        Some(other) => {
            person.insert("sheet", other);
        }
    }
    let Some(t) = person.get_mut("sheet").and_then(Item::as_table_mut) else {
        return refuse("`sheet` is not written as a [person.sheet] table; edit this file by hand");
    };
    let gone: Vec<String> = t
        .iter()
        .map(|(k, _)| k.to_owned())
        .filter(|k| sheet.get(k).is_none_or(|text| text.trim().is_empty()))
        .collect();
    for key in gone {
        t.remove(&key);
    }
    for (key, text) in sheet {
        let key = key.trim();
        if key.is_empty() {
            if text.trim().is_empty() {
                continue;
            }
            return refuse("a sheet section needs a name");
        }
        // An unchanged section keeps how the file writes it (quotes, a closing line break).
        let same = t
            .get(key)
            .and_then(Item::as_str)
            .is_some_and(|old| old.trim_end() == text.trim_end().replace("\r\n", "\n"));
        if !text.trim().is_empty() && !same {
            set_long_text(t, key, text);
        }
    }
    if t.is_empty() {
        person.remove("sheet");
    }
    Ok(())
}

/// New text of `segments.toml`.
pub(crate) fn segment(current: Option<&str>, edit: &SegmentEdit) -> EditResult<String> {
    let segment_id = id(&edit.id)?;
    require(&edit.name, "name")?;
    let color = edit.color.trim();
    if !color.is_empty() && !is_hex_color(color) {
        return refuse(format!("color `{color}` is not #rrggbb"));
    }
    let mut doc = parse(current, "segments.toml")?;
    let t = entry(&mut doc, "segment", segment_id.as_str(), edit.create)?;
    set(t, "name", Value::from(edit.name.trim()));
    set_text(t, "color", color);
    set_text(t, "text", &edit.text);
    Ok(doc.to_string())
}

/// New text of `cycles.toml` with the cycle added or changed (its other keys stay).
pub(crate) fn cycle(current: Option<&str>, edit: &CycleEdit) -> EditResult<String> {
    let cycle_id = id(&edit.id)?;
    require(&edit.name, "name")?;
    let color = edit.color.trim();
    if !color.is_empty() && !is_hex_color(color) {
        return refuse(format!("color `{color}` is not #rrggbb"));
    }
    let hero = id(edit.hero.trim()).map_err(|_| EditError("pick the hero".into()))?;
    let from = id(edit.from.trim()).map_err(|_| EditError("pick where it starts".into()))?;
    let mut doc = parse(current, "cycles.toml")?;
    let t = entry(&mut doc, "cycle", cycle_id.as_str(), edit.create)?;
    set(t, "name", Value::from(edit.name.trim()));
    set(t, "hero", Value::from(hero.as_str()));
    set(t, "from", Value::from(from.as_str()));
    for (key, value) in [("kind", edit.kind.trim()), ("to", edit.to.trim())] {
        if value.is_empty() {
            t.remove(key);
        } else {
            set(t, key, Value::from(id(value)?.as_str()));
        }
    }
    set_text(t, "color", color);
    set_text(t, "text", &edit.text);
    Ok(doc.to_string())
}

/// New text of `cycles.toml` with `thing` added to (or, with `remove`, taken from) what starts the
/// cycle `cycle_id` (its `needs`).
pub(crate) fn cycle_needs(
    current: &str,
    cycle_id: &Id,
    thing: &Id,
    remove: bool,
) -> EditResult<String> {
    let mut doc = parse(Some(current), "cycles.toml")?;
    let t = entry(&mut doc, "cycle", cycle_id.as_str(), false)?;
    let list = t
        .entry("needs")
        .or_insert_with(|| Item::Value(Value::Array(Array::new())));
    let Some(array) = list.as_array_mut() else {
        return refuse("`needs` of the cycle is not a list");
    };
    let at = array
        .iter()
        .position(|v| v.as_str() == Some(thing.as_str()));
    match (at, remove) {
        (None, false) => array.push(thing.as_str()),
        (Some(i), true) => {
            array.remove(i);
        }
        _ => {}
    }
    if array.is_empty() {
        t.remove("needs");
    }
    Ok(doc.to_string())
}

/// New text of `cycles.toml` with the kind of cycle added or changed.
pub(crate) fn cycle_kind(current: Option<&str>, edit: &CycleKindEdit) -> EditResult<String> {
    let kind_id = id(&edit.id)?;
    require(&edit.name, "name")?;
    let steps: Vec<&str> = edit
        .steps
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if steps.is_empty() {
        return refuse("a kind of cycle needs at least one step");
    }
    if steps.len() > usize::from(u8::MAX) {
        return refuse("at most 255 steps");
    }
    let mut doc = parse(current, "cycles.toml")?;
    let t = entry(&mut doc, "kind", kind_id.as_str(), edit.create)?;
    set(t, "name", Value::from(edit.name.trim()));
    set(t, "steps", Value::Array(steps.into_iter().collect()));
    set_text(t, "text", &edit.text);
    Ok(doc.to_string())
}

/// New text of `cycles.toml` without the `[[table]]` entry `entry_id`. A kind still named by a
/// cycle is refused.
pub(crate) fn cycles_without(current: &str, table: &str, entry_id: &Id) -> EditResult<String> {
    let mut doc = parse(Some(current), "cycles.toml")?;
    if table == "kind"
        && let Some(user) = doc
            .get("cycle")
            .and_then(Item::as_array_of_tables)
            .and_then(|l| {
                l.iter()
                    .find(|t| t.get("kind").and_then(Item::as_str) == Some(entry_id.as_str()))
            })
    {
        let name = user.get("name").and_then(Item::as_str).unwrap_or_default();
        return refuse(format!(
            "the cycle “{name}” is of this kind; change or delete it first"
        ));
    }
    let Some(list) = doc.get_mut(table).and_then(Item::as_array_of_tables_mut) else {
        return refuse(format!("`{entry_id}` not found"));
    };
    let Some(i) = list
        .iter()
        .position(|t| t.get("id").and_then(Item::as_str) == Some(entry_id.as_str()))
    else {
        return refuse(format!("`{entry_id}` not found"));
    };
    list.remove(i);
    Ok(doc.to_string())
}

/// New text of `rooms.toml` with the place added or changed.
pub(crate) fn room(current: Option<&str>, edit: &RoomEdit) -> EditResult<String> {
    let room_id = id(&edit.id)?;
    require(&edit.name, "name")?;
    let color = edit.color.trim();
    if !color.is_empty() && !is_hex_color(color) {
        return refuse(format!("color `{color}` is not #rrggbb"));
    }
    let parent = edit.parent.trim();
    if parent == room_id.as_str() {
        return refuse("a place cannot be inside itself");
    }
    let mut doc = parse(current, "rooms.toml")?;
    let t = entry(&mut doc, "room", room_id.as_str(), edit.create)?;
    set(t, "name", Value::from(edit.name.trim()));
    set_text(t, "color", color);
    for (key, value) in [("parent", parent), ("opened_by", edit.opened_by.trim())] {
        if value.is_empty() {
            t.remove(key);
        } else {
            set(t, key, Value::from(id(value)?.as_str()));
        }
    }
    set_text(t, "text", &edit.text);
    Ok(doc.to_string())
}

/// New text of `rooms.toml` without the place `room_id`. Refused while a subplace names it.
pub(crate) fn room_without(current: &str, room_id: &Id) -> EditResult<String> {
    let mut doc = parse(Some(current), "rooms.toml")?;
    let Some(list) = doc.get_mut("room").and_then(Item::as_array_of_tables_mut) else {
        return refuse(format!("`{room_id}` not found"));
    };
    let has = |t: &Table, key: &str| t.get(key).and_then(Item::as_str) == Some(room_id.as_str());
    if let Some(sub) = list.iter().find(|t| has(t, "parent")) {
        let name = sub.get("name").and_then(Item::as_str).unwrap_or_default();
        return refuse(format!("“{name}” is inside it; move or delete it first"));
    }
    let Some(i) = list.iter().position(|t| has(t, "id")) else {
        return refuse(format!("`{room_id}` not found"));
    };
    list.remove(i);
    Ok(doc.to_string())
}

/// New text of `info.toml` without the connection `info_id` (an info with `link = true`); other
/// info is refused, since it may be something players get.
pub(crate) fn link_info_without(current: &str, info_id: &Id) -> EditResult<String> {
    let mut doc = parse(Some(current), "info.toml")?;
    let Some(list) = doc.get_mut("info").and_then(Item::as_array_of_tables_mut) else {
        return refuse(format!("`{info_id}` not found"));
    };
    let Some(i) = list
        .iter()
        .position(|t| t.get("id").and_then(Item::as_str) == Some(info_id.as_str()))
    else {
        return refuse(format!("`{info_id}` not found"));
    };
    let link = list
        .get(i)
        .and_then(|t| t.get("link"))
        .and_then(Item::as_bool);
    if link != Some(true) {
        return refuse(format!("`{info_id}` is not a connection (`link = true`)"));
    }
    list.remove(i);
    Ok(doc.to_string())
}

/// New text of `info.toml` with the info `info_id` made only a connection (`link = true`): it is
/// then drawn as an arrow and left out of Dává/Potřebuje, sheets and lists.
pub(crate) fn info_as_link(current: &str, info_id: &Id) -> EditResult<String> {
    let mut doc = parse(Some(current), "info.toml")?;
    let Some(info) = doc
        .get_mut("info")
        .and_then(Item::as_array_of_tables_mut)
        .and_then(|l| {
            l.iter_mut()
                .find(|t| t.get("id").and_then(Item::as_str) == Some(info_id.as_str()))
        })
    else {
        return refuse(format!("`{info_id}` is not an info in info.toml"));
    };
    set_flag(info, "link", true);
    Ok(doc.to_string())
}

/// New text of `layout.toml` after the node `node_id` was deleted: its position and the bends
/// of its edges are removed.
pub(crate) fn layout_without(current: &str, node_id: &Id) -> EditResult<String> {
    let mut doc = parse(Some(current), "layout.toml")?;
    if let Some(nodes) = doc.get_mut("node").and_then(Item::as_table_like_mut) {
        nodes.remove(node_id.as_str());
    }
    for key in ["knees", "sides"] {
        if let Some(lines) = doc.get_mut(key).and_then(Item::as_table_like_mut) {
            let stale: Vec<String> = lines
                .iter()
                .map(|(k, _)| k.to_owned())
                .filter(|k| edge_touches(k, node_id.as_str()))
                .collect();
            for k in stale {
                lines.remove(&k);
            }
        }
    }
    Ok(doc.to_string())
}

/// Edge ids look like `from[.port]>to[.port]`.
fn edge_touches(edge: &str, node: &str) -> bool {
    edge.split('>')
        .any(|end| end.split('.').next() == Some(node))
}

/// Merges a layout sent by the viewer into the current `layout.toml`: positions in `new` replace
/// or add entries (other nodes and all comments stay), and `[knees]` and `[sides]` are replaced.
pub(crate) fn layout(current: Option<&str>, new: &str) -> EditResult<String> {
    let mut doc = parse(current, "layout.toml")?;
    let incoming = parse(Some(new), "the new layout")?;
    if let Some(nodes) = incoming.get("node").and_then(Item::as_table_like) {
        if doc.get("node").and_then(Item::as_table_like).is_none() {
            let mut table = Table::new();
            table.set_implicit(true);
            doc.insert("node", Item::Table(table));
        }
        if let Some(target) = doc.get_mut("node").and_then(Item::as_table_like_mut) {
            for (id_key, value) in nodes.iter() {
                target.insert(id_key, value.clone());
            }
        }
    }
    for key in ["knees", "sides"] {
        doc.remove(key);
        if let Some(lines) = incoming.get(key) {
            doc.insert(key, lines.clone());
        }
    }
    Ok(doc.to_string())
}

/// The tile map as edited in the browser.
#[derive(Debug, Deserialize)]
pub(crate) struct MapEdit {
    /// Grid rows: `.` empty, `=` corridor.
    pub(crate) cells: Vec<String>,
    /// Walls `[x1, y1, x2, y2]` along grid lines.
    #[serde(default)]
    pub(crate) walls: Vec<[u16; 4]>,
    /// Room placements by room id; empty for a preset.
    #[serde(default)]
    pub(crate) rooms: std::collections::BTreeMap<String, MapRoomEdit>,
}

/// One room's placement, in cells.
#[derive(Debug, Deserialize)]
pub(crate) struct MapRoomEdit {
    pub(crate) x: u16,
    pub(crate) y: u16,
    pub(crate) w: u16,
    pub(crate) h: u16,
}

/// A floor plan saved under a name into `map-presets/<name>.toml`.
#[derive(Debug, Deserialize)]
pub(crate) struct PresetEdit {
    /// Preset id (kebab-case), the file name.
    pub(crate) name: String,
    /// Walls and corridors; rooms are ignored.
    #[serde(flatten)]
    pub(crate) map: MapEdit,
}

impl PresetEdit {
    /// The preset's file name, after checking the id.
    pub(crate) fn file(&self) -> EditResult<String> {
        Ok(format!("map-presets/{}.toml", id(&self.name)?))
    }
}

/// New text of `map.toml` (the whole file is written by the browser's map editor).
pub(crate) fn map(edit: &MapEdit) -> EditResult<String> {
    use std::fmt::Write as _;
    let mut out = shape(edit, "Tile map of the places")?;
    out.push_str("\n[map.rooms]\n");
    for (room, r) in &edit.rooms {
        let room = id(room)?;
        let _ = writeln!(
            out,
            "{room} = {{ x = {}, y = {}, w = {}, h = {} }}",
            r.x,
            r.y,
            r.w.max(1),
            r.h.max(1)
        );
    }
    Ok(out)
}

/// New text of a preset file: the floor plan only.
pub(crate) fn preset(edit: &PresetEdit) -> EditResult<String> {
    shape(
        &edit.map,
        &format!("Floor plan preset `{}`", id(&edit.name)?),
    )
}

/// `[map]` with `cells` and `walls`.
fn shape(edit: &MapEdit, title: &str) -> EditResult<String> {
    use std::fmt::Write as _;
    if let Some(bad) = edit
        .cells
        .iter()
        .flat_map(|r| r.chars())
        .find(|c| !['.', '='].contains(c))
    {
        return refuse(format!("unknown tile `{bad}`"));
    }
    if edit
        .walls
        .iter()
        .any(|[x1, y1, x2, y2]| (x1 != x2 && y1 != y2) || (x1 == x2 && y1 == y2))
    {
        return refuse("a wall must be a horizontal or vertical line");
    }
    let mut out = format!(
        "# {title}, saved from the larpidarium map view.\n\
         # cells: `.` empty, `=` corridor; walls: [x1, y1, x2, y2] along grid lines.\n\
         [map]\ncells = [\n"
    );
    for row in &edit.cells {
        let _ = writeln!(out, "  \"{row}\",");
    }
    out.push_str("]\nwalls = [\n");
    for [x1, y1, x2, y2] in &edit.walls {
        let _ = writeln!(out, "  [{x1}, {y1}, {x2}, {y2}],");
    }
    out.push_str("]\n");
    Ok(out)
}

fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// A newspaper issue as the newspaper page's editor sends it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct IssueEdit {
    /// File name, `newspaper/<id>.toml`.
    pub(crate) id: String,
    /// True for a new issue: refused when the file exists.
    #[serde(default)]
    pub(crate) create: bool,
    /// [`text_version`] of the file when the form was opened; an edit is refused when the file
    /// changed since (an applied draft or a hand edit would otherwise be overwritten).
    #[serde(default)]
    pub(crate) version: String,
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) header: String,
    #[serde(default)]
    pub(crate) date: String,
    pub(crate) number: Option<u32>,
    #[serde(default)]
    pub(crate) segment: String,
    #[serde(default)]
    pub(crate) location: String,
    #[serde(default)]
    pub(crate) slogan: String,
    #[serde(default)]
    pub(crate) price: String,
    #[serde(default)]
    pub(crate) articles: Vec<ArticleEdit>,
}

/// One article of an [`IssueEdit`].
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ArticleEdit {
    /// Index of the `[[issue.article]]` it was loaded from (keeps that table's comments), or
    /// none for a new article.
    pub(crate) from: Option<usize>,
    /// The headline it had when the form was opened, to notice the file changed meanwhile.
    pub(crate) from_headline: Option<String>,
    pub(crate) headline: String,
    #[serde(default)]
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) author: String,
    #[serde(default)]
    pub(crate) lead: bool,
    #[serde(default)]
    pub(crate) image: String,
    #[serde(default)]
    pub(crate) caption: String,
}

/// New text of `newspaper/<id>.toml`. Keys the form does not know (`status`, `writer`) and
/// comments on kept tables stay.
pub(crate) fn issue(current: Option<&str>, edit: &IssueEdit) -> EditResult<String> {
    id(&edit.id)?;
    require(&edit.title, "title")?;
    if edit.create && current.is_some() {
        return refuse(format!("issue `{}` already exists", edit.id));
    }
    if !edit.create && current.map(text_version) != Some(edit.version.clone()) {
        return refuse(
            "the issue file changed since the form was opened (or is gone); reload the page and edit again",
        );
    }
    let mut doc = parse(current, "the issue file")?;
    match doc.get("issue") {
        None => {
            doc.insert("issue", Item::Table(Table::new()));
        }
        Some(Item::Table(_)) => {}
        Some(_) => {
            return refuse("`issue` is not written as an [issue] table; edit this file by hand");
        }
    }
    let Some(table) = doc.get_mut("issue").and_then(Item::as_table_mut) else {
        return refuse("`issue` in the issue file is not a table");
    };
    set(table, "title", Value::from(edit.title.trim()));
    set_text(table, "header", edit.header.trim());
    set_text(table, "date", edit.date.trim());
    match edit.number {
        Some(n) => set(table, "number", Value::from(i64::from(n))),
        None => {
            table.remove("number");
        }
    }
    if edit.segment.is_empty() {
        table.remove("segment");
    } else {
        set(table, "segment", Value::from(id(&edit.segment)?.as_str()));
    }
    set_text(table, "location", edit.location.trim());
    set_text(table, "slogan", edit.slogan.trim());
    set_text(table, "price", edit.price.trim());
    articles(table, &edit.articles)?;
    Ok(doc.to_string())
}

/// A short fingerprint of a file's text, to notice that it changed.
pub(crate) fn text_version(text: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Rebuilds `[[issue.article]]` from `edits`, reusing the tables they came from.
fn articles(table: &mut Table, edits: &[ArticleEdit]) -> EditResult<()> {
    let old: Vec<Table> = match table.get("article") {
        None => Vec::new(),
        Some(Item::ArrayOfTables(list)) => list.iter().cloned().collect(),
        Some(_) => {
            return refuse(
                "the articles are not written as [[issue.article]] tables; edit this file by hand",
            );
        }
    };
    let changed = || refuse("the articles changed in the file since the form was opened; reload");
    let mut used = vec![false; old.len()];
    let mut list = ArrayOfTables::new();
    for a in edits {
        require(&a.headline, "headline")?;
        let mut t = match a.from {
            None => Table::new(),
            Some(i) => {
                let Some(t) = old.get(i) else {
                    return changed();
                };
                let headline = t.get("headline").and_then(Item::as_str).unwrap_or_default();
                let moved = a.from_headline.as_deref() != Some(headline);
                if moved || std::mem::replace(&mut used[i], true) {
                    return changed();
                }
                t.clone()
            }
        };
        set(&mut t, "headline", Value::from(a.headline.trim()));
        set_text(&mut t, "text", &a.text);
        match a.kind.as_str() {
            // News is the default: drop the key, unless the file spells it out already.
            "" | "news" => {
                if t.get("kind").and_then(Item::as_str) != Some("news") {
                    t.remove("kind");
                }
            }
            "rumor" | "ad" => set(&mut t, "kind", Value::from(a.kind.as_str())),
            other => return refuse(format!("unknown article kind `{other}`")),
        }
        set_text(&mut t, "author", a.author.trim());
        set_flag(&mut t, "lead", a.lead);
        let image = a.image.trim();
        if !image.is_empty() && !larp_model::model::is_image_path(image) {
            return refuse(format!(
                "`{image}` is not a picture path (images/<name>.png or .jpg)"
            ));
        }
        set_text(&mut t, "image", image);
        set_text(&mut t, "caption", a.caption.trim());
        list.push(t);
    }
    // Kept tables remember where they stood in the file; number them anew so moved articles
    // are written in their new order, right after `[issue]`.
    let start = table.position().unwrap_or(0);
    for (k, t) in list.iter_mut().enumerate() {
        t.set_position(Some(
            start + 1 + isize::try_from(k).unwrap_or(isize::MAX - start - 1),
        ));
    }
    if list.is_empty() {
        table.remove("article");
    } else {
        table.insert("article", Item::ArrayOfTables(list));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_action_place_is_set_kept_or_removed() {
        let mut e = action("cist");
        e.create = true;
        e.room = Some("knihovna".into());
        let text = node(None, &e).unwrap();
        assert!(text.contains("room = \"knihovna\""), "{text}");
        e.create = false;
        e.room = None;
        assert!(
            node(Some(&text), &e)
                .unwrap()
                .contains("room = \"knihovna\""),
            "absent keeps it"
        );
        e.room = Some(String::new());
        assert!(
            !node(Some(&text), &e).unwrap().contains("room ="),
            "empty removes it"
        );
    }

    #[test]
    fn a_link_adds_to_an_option_or_a_node_once() {
        let decision = "[decision]\ntitle = \"Kudy\"\n\n[[decision.option]]\nlabel = \"A\"\n\n[[decision.option]]\nlabel = \"B\"\ngives = [\"x\"]\n";
        let to = |option, key: &str| LinkEdit {
            node: "kudy".into(),
            option,
            key: key.into(),
            thing: "dusledek".into(),
            remove: false,
        };
        let text = link_text(decision, &to(Some(1), "gives"));
        assert!(text.contains("gives = [\"x\", \"dusledek\"]"), "{text}");
        assert_eq!(link_text(&text, &to(Some(1), "gives")), text, "not twice");
        let action = "[action]\ntitle = \"Jdi\" # komentář\n";
        let text = link_text(action, &to(None, "needs"));
        assert!(
            text.contains("needs = [\"dusledek\"]") && text.contains("# komentář"),
            "{text}"
        );
        assert!(
            link(Some(action), &to(Some(0), "needs")).is_err(),
            "an action has no options"
        );
        assert!(link(Some(decision), &to(Some(5), "gives")).is_err());
        assert!(link(Some(action), &to(None, "keeps")).is_err());
        let linked = link_text(action, &to(None, "needs"));
        let removed = link_text(
            &linked,
            &LinkEdit {
                remove: true,
                ..to(None, "needs")
            },
        );
        assert!(!removed.contains("needs"), "{removed}");
        // Onto a decision: every option needs it; a decision itself gives nothing.
        let text = link_text(decision, &to(None, "needs"));
        assert_eq!(text.matches("needs = [\"dusledek\"]").count(), 2, "{text}");
        assert!(
            !text.contains("[decision]\ntitle = \"Kudy\"\nneeds"),
            "{text}"
        );
        assert!(link(Some(decision), &to(None, "gives")).is_err());
        let one = link_text(
            &text,
            &LinkEdit {
                remove: true,
                ..to(Some(0), "needs")
            },
        );
        assert_eq!(one.matches("needs = [\"dusledek\"]").count(), 1, "{one}");
    }

    fn link_text(current: &str, edit: &LinkEdit) -> String {
        link(Some(current), edit).unwrap()
    }

    #[test]
    fn an_absent_place_survives_switching_kind() {
        let mut e = action("read");
        e.kind = NodeKind::Decision;
        e.options = vec![option("Yes")];
        let text = node(
            Some("[action]\ntitle = \"x\"\nroom = \"knihovna\"\n"),
            &NodeEdit { create: false, ..e },
        )
        .unwrap();
        assert!(
            text.contains("[decision]") && text.contains("room = \"knihovna\""),
            "{text}"
        );
    }

    fn action(id: &str) -> NodeEdit {
        NodeEdit {
            id: id.into(),
            kind: NodeKind::Action,
            title: "Číst dopis".into(),
            owners: vec!["marta".into()],
            segment: String::new(),
            room: None,
            repeatable: false,
            cycle: String::new(),
            step: None,
            needs: vec!["letter".into()],
            uses: Vec::new(),
            gives: vec!["secret".into()],
            brief: "Přečti si to.".into(),
            text: String::new(),
            options: Vec::new(),
            status: None,
            writer: None,
            create: true,
        }
    }

    fn option(label: &str) -> OptionEdit {
        OptionEdit {
            label: label.into(),
            needs: Vec::new(),
            uses: Vec::new(),
            gives: vec!["end".into()],
            from: None,
            from_label: None,
        }
    }

    #[test]
    fn status_and_writer_are_set_kept_and_removed() {
        let e = NodeEdit {
            status: Some("review".into()),
            writer: Some(" Jana ".into()),
            ..action("read")
        };
        let text = node(None, &e).unwrap();
        assert!(text.contains("status = \"review\""), "{text}");
        assert!(text.contains("writer = \"Jana\""), "{text}");
        // An older page sends neither field: the file keeps them.
        let kept = node(
            Some(&text),
            &NodeEdit {
                create: false,
                ..action("read")
            },
        )
        .unwrap();
        assert!(kept.contains("status = \"review\"") && kept.contains("writer = \"Jana\""));
        let removed = node(
            Some(&text),
            &NodeEdit {
                create: false,
                status: Some(String::new()),
                writer: Some("  ".into()),
                ..action("read")
            },
        )
        .unwrap();
        assert!(
            !removed.contains("status") && !removed.contains("writer"),
            "{removed}"
        );
        let bad = NodeEdit {
            status: Some("finished".into()),
            ..action("read")
        };
        assert!(node(None, &bad).is_err());
    }

    #[test]
    fn new_action_has_only_filled_keys_in_order() {
        let text = node(None, &action("read")).unwrap();
        assert_eq!(
            text,
            "[action]\ntitle = \"Číst dopis\"\nowners = [\"marta\"]\nneeds = [\"letter\"]\ngives = [\"secret\"]\nbrief = \"Přečti si to.\"\n"
        );
    }

    #[test]
    fn editing_keeps_comments() {
        let current = "# Header comment\n[action]\n# about the title\ntitle = \"Old\" # trailing\nowners = [\"marta\"]\nneeds = [\"letter\"]\ngives = [\"secret\"]\n";
        let mut e = action("read");
        e.create = false;
        e.title = "New".into();
        let text = node(Some(current), &e).unwrap();
        assert!(text.starts_with("# Header comment\n[action]\n# about the title\n"));
        assert!(text.contains("title = \"New\" # trailing\n"), "{text}");
    }

    #[test]
    fn create_refuses_existing_file() {
        let err = node(Some("[action]\ntitle = \"x\"\n"), &action("read")).unwrap_err();
        assert!(err.0.contains("already exists"));
    }

    #[test]
    fn invalid_ids_are_refused() {
        assert!(node(None, &action("Not Valid")).is_err());
        let mut e = action("ok");
        e.needs = vec!["../etc".into()];
        assert!(node(None, &e).is_err());
    }

    #[test]
    fn an_info_becomes_only_a_connection() {
        let info = "[[info]]\nid = \"zasnit-se-2\"\nname = \"zasnit se\" # z tažení\n\n[[info]]\nid = \"x\"\nname = \"X\"\n";
        let text = info_as_link(info, &id("zasnit-se-2").unwrap()).unwrap();
        assert!(
            text.contains("link = true") && text.contains("# z tažení"),
            "{text}"
        );
        assert_eq!(
            text.matches("link = true").count(),
            1,
            "only that one: {text}"
        );
        assert_eq!(
            info_as_link(&text, &id("zasnit-se-2").unwrap()).unwrap(),
            text,
            "twice is once"
        );
        assert!(info_as_link(info, &id("nic").unwrap()).is_err());
    }

    #[test]
    fn a_node_is_put_in_a_place_and_taken_out() {
        let here = |node: &str, thing: &str| LinkEdit {
            node: node.into(),
            option: None,
            key: "room".into(),
            thing: thing.into(),
            remove: false,
        };
        let action = "[action]\ntitle = \"A\" # komentář\n";
        let text = link(Some(action), &here("a", "peklo")).unwrap();
        assert!(
            text.contains("room = \"peklo\"") && text.contains("# komentář"),
            "{text}"
        );
        assert!(!link(Some(&text), &here("a", "")).unwrap().contains("room"));
        let decision = "[decision]\ntitle = \"D\"\n\n[[decision.option]]\nlabel = \"X\"\n";
        let text = link(Some(decision), &here("d", "peklo")).unwrap();
        assert!(
            text.find("room") < text.find("[[decision.option]]"),
            "on the decision: {text}"
        );
        assert!(link(Some(action), &here("a", "Not An Id")).is_err());
    }

    #[test]
    fn cycles_and_their_kinds_are_written_and_deleted() {
        let kind = |create| CycleKindEdit {
            id: "cesta".into(),
            name: "Cesta hrdiny".into(),
            steps: vec!["Ty".into(), " ".into(), "Potřeba".into()],
            text: String::new(),
            create,
        };
        let text = cycle_kind(None, &kind(true)).unwrap();
        assert!(
            text.contains("steps = [\"Ty\", \"Potřeba\"]"),
            "empty steps dropped: {text}"
        );
        assert!(cycle_kind(Some(&text), &kind(true)).is_err(), "not twice");
        let none = CycleKindEdit {
            steps: vec![" ".into()],
            ..kind(false)
        };
        assert!(cycle_kind(Some(&text), &none).is_err(), "needs a step");
        let c = |kind: &str, to: &str| CycleEdit {
            id: "c-karel".into(),
            name: "Karlův cyklus".into(),
            kind: kind.into(),
            hero: "karel".into(),
            from: "noc-1".into(),
            to: to.into(),
            color: String::new(),
            text: String::new(),
            create: true,
        };
        let text = cycle(Some(&text), &c("cesta", "noc-2")).unwrap();
        assert!(
            text.contains("kind = \"cesta\"") && text.contains("to = \"noc-2\""),
            "{text}"
        );
        let plain = cycle(
            Some(&text),
            &CycleEdit {
                create: false,
                ..c("", "")
            },
        )
        .unwrap();
        assert!(
            !plain.contains("kind =") && !plain.contains("to ="),
            "empty removes: {plain}"
        );
        assert!(
            cycle(
                None,
                &CycleEdit {
                    hero: String::new(),
                    ..c("", "")
                }
            )
            .is_err()
        );
        let cesta = id("cesta").unwrap();
        assert!(cycles_without(&text, "kind", &cesta).is_err(), "still used");
        let left = cycles_without(&text, "cycle", &id("c-karel").unwrap()).unwrap();
        let left = cycles_without(&left, "kind", &cesta).unwrap();
        assert!(
            !left.contains("cesta") && !left.contains("c-karel"),
            "{left}"
        );
    }

    #[test]
    fn connections_are_written_kept_and_only_they_can_be_forgotten() {
        let mut e = info("po-a-b", true);
        e.link = true;
        let text = thing(None, &e).unwrap();
        assert!(text.contains("link = true"), "{text}");
        let saved = thing(
            Some(&text),
            &ThingEdit {
                create: false,
                ..info("po-a-b", false)
            },
        );
        assert!(
            !saved.unwrap().contains("link"),
            "the flag follows what is sent"
        );
        let both = format!("{text}\n[[info]]\nid = \"secret\"\nname = \"S\"\n");
        let left = link_info_without(&both, &id("po-a-b").unwrap()).unwrap();
        assert!(
            !left.contains("po-a-b") && left.contains("secret"),
            "{left}"
        );
        assert!(link_info_without(&both, &id("secret").unwrap()).is_err());
    }

    #[test]
    fn an_option_leads_back_to_its_decision_and_stops() {
        let decision = "[decision]\ntitle = \"Dál?\"\n\n[[decision.option]]\nlabel = \"Znovu\"\n\n[[decision.option]]\nlabel = \"Konec\"\n";
        let back = |option, remove| LinkEdit {
            node: "dal".into(),
            option,
            key: "back".into(),
            thing: String::new(),
            remove,
        };
        let text = link(Some(decision), &back(Some(0), false)).unwrap();
        assert_eq!(text.matches("back = true").count(), 1, "{text}");
        assert!(
            text.find("back = true") < text.find("Konec"),
            "on the first option: {text}"
        );
        let gone = link(Some(&text), &back(Some(0), true)).unwrap();
        assert!(!gone.contains("back"), "{gone}");
        assert!(
            link(Some(decision), &back(None, false)).is_err(),
            "needs an option"
        );
        assert!(link(Some(decision), &back(Some(5), false)).is_err());
    }

    #[test]
    fn a_decision_is_repeatable_only_when_asked() {
        let mut e = action("again");
        e.kind = NodeKind::Decision;
        e.options = vec![option("Yes")];
        e.create = true;
        assert!(!node(None, &e).unwrap().contains("repeatable"));
        e.repeatable = true;
        assert!(node(None, &e).unwrap().contains("repeatable = true"));
    }

    #[test]
    fn switching_to_decision_writes_options() {
        let mut e = action("read");
        e.kind = NodeKind::Decision;
        e.options = vec![option("Yes"), option("No")];
        e.segment = "act-one".into();
        let text = node(
            Some("[action]\ntitle = \"x\"\nneeds = [\"a\"]\n"),
            &NodeEdit { create: false, ..e },
        )
        .unwrap();
        assert!(!text.contains("[action]"));
        assert!(text.contains("segment = \"act-one\""));
        assert_eq!(text.matches("[[decision.option]]").count(), 2, "{text}");
        assert!(
            !text.contains("needs = [\"letter\"]"),
            "decision-level needs are dropped"
        );
    }

    #[test]
    fn cycle_replaces_segment() {
        let mut e = action("go");
        e.segment = "act-one".into();
        let with_segment = node(None, &e).unwrap();
        e.create = false;
        e.cycle = "c-ana".into();
        e.step = Some(4);
        let text = node(Some(&with_segment), &e).unwrap();
        assert!(text.contains("cycle = \"c-ana\""), "{text}");
        assert!(text.contains("step = 4"), "{text}");
        assert!(!text.contains("segment"), "{text}");
        e.cycle.clear();
        let back = node(Some(&text), &e).unwrap();
        assert!(!back.contains("cycle") && !back.contains("step"), "{back}");
        assert!(back.contains("segment = \"act-one\""), "{back}");
    }

    #[test]
    fn decision_options_keep_their_comments_and_shrink() {
        let current = "[decision]\ntitle = \"D\"\n\n# first option\n[[decision.option]]\nlabel = \"A\"\n\n[[decision.option]]\nlabel = \"B\"\n";
        let mut e = action("d");
        e.kind = NodeKind::Decision;
        e.create = false;
        e.options = vec![OptionEdit {
            from: Some(0),
            ..option("A2")
        }];
        let text = node(Some(current), &e).unwrap();
        assert!(
            text.contains("# first option\n[[decision.option]]\nlabel = \"A2\""),
            "{text}"
        );
        assert!(!text.contains("label = \"B\""));
    }

    #[test]
    fn removing_an_option_keeps_counter_keys_with_their_own_options() {
        let current = "[decision]\ntitle = \"D\"\n\n[[decision.option]]\nlabel = \"A\"\nrequire = { s = { at_least = 6 } }\n\n[[decision.option]]\nlabel = \"B\"\n\n[[decision.option]]\nlabel = \"C\"\nchange = { s = -2 }\n";
        let mut e = action("d");
        e.kind = NodeKind::Decision;
        e.create = false;
        e.options = vec![
            OptionEdit {
                from: Some(0),
                ..option("A")
            },
            OptionEdit {
                from: Some(2),
                ..option("C")
            },
            option("New"),
        ];
        let text = node(Some(current), &e).unwrap();
        let doc: toml::Value = toml::from_str(&text).unwrap();
        let opts = doc["decision"]["option"].as_array().unwrap();
        assert_eq!(opts.len(), 3, "{text}");
        assert_eq!(opts[0]["label"].as_str(), Some("A"));
        assert!(opts[0].get("require").is_some(), "{text}");
        assert_eq!(opts[1]["label"].as_str(), Some("C"));
        assert_eq!(opts[1]["change"]["s"].as_integer(), Some(-2), "{text}");
        assert!(opts[1].get("require").is_none(), "{text}");
        assert!(opts[2].get("change").is_none() && opts[2].get("require").is_none());
    }

    fn decision_edit(options: Vec<OptionEdit>) -> NodeEdit {
        let mut e = action("d");
        e.kind = NodeKind::Decision;
        e.create = false;
        e.options = options;
        e
    }

    const TWO_OPTIONS: &str = "[decision]\ntitle = \"D\"\n\n[[decision.option]]\nlabel = \"A\"\nchange = { s = 1 }\n\n[[decision.option]]\nlabel = \"B\"\n";

    #[test]
    fn option_whose_label_changed_in_the_file_is_refused() {
        let e = decision_edit(vec![OptionEdit {
            from: Some(0),
            from_label: Some("B".into()),
            ..option("B")
        }]);
        assert!(node(Some(TWO_OPTIONS), &e).is_err());
        let ok = decision_edit(vec![OptionEdit {
            from: Some(0),
            from_label: Some("A".into()),
            ..option("A2")
        }]);
        assert!(
            node(Some(TWO_OPTIONS), &ok)
                .unwrap()
                .contains("change = { s = 1 }")
        );
    }

    #[test]
    fn option_from_out_of_range_or_twice_is_refused() {
        let far = decision_edit(vec![OptionEdit {
            from: Some(2),
            ..option("X")
        }]);
        assert!(node(Some(TWO_OPTIONS), &far).is_err());
        let twice = decision_edit(vec![
            OptionEdit {
                from: Some(0),
                ..option("A")
            },
            OptionEdit {
                from: Some(0),
                ..option("A again")
            },
        ]);
        assert!(node(Some(TWO_OPTIONS), &twice).is_err());
    }

    #[test]
    fn inline_option_array_is_refused_not_dropped() {
        let current =
            "[decision]\ntitle = \"D\"\noption = [{ label = \"A\", change = { s = 1 } }]\n";
        let e = decision_edit(vec![option("A")]);
        assert!(node(Some(current), &e).is_err());
    }

    #[test]
    fn switching_kind_with_inline_option_counter_keys_is_refused() {
        let current =
            "[decision]\ntitle = \"D\"\noption = [{ label = \"A\", change = { s = 1 } }]\n";
        let mut e = action("d");
        e.create = false;
        assert!(node(Some(current), &e).is_err());
    }

    #[test]
    fn switching_kind_with_counter_keys_is_refused() {
        let current = "[action]\ntitle = \"A\"\nchange = { s = 1 }\n";
        let mut e = action("a");
        e.kind = NodeKind::Decision;
        e.create = false;
        e.options = vec![option("X")];
        assert!(node(Some(current), &e).is_err());
        let current = "[decision]\ntitle = \"D\"\n[[decision.option]]\nlabel = \"X\"\nrequire = { s = { at_most = 1 } }\n";
        let mut e = action("d");
        e.create = false;
        assert!(node(Some(current), &e).is_err());
    }

    #[test]
    fn decision_without_options_is_refused() {
        let mut e = action("d");
        e.kind = NodeKind::Decision;
        assert!(node(None, &e).is_err());
    }

    fn info(id: &str, create: bool) -> ThingEdit {
        ThingEdit {
            kind: ThingKind::Info,
            id: id.into(),
            name: "Konec".into(),
            category: String::new(),
            owners: Vec::new(),
            starting: false,
            ending: true,
            link: false,
            text: String::new(),
            create,
        }
    }

    #[test]
    fn things_are_added_and_updated_by_id() {
        let current = "# infos\n[[info]]\nid = \"a\"\nname = \"A\" # keep\n";
        let added = thing(Some(current), &info("end", true)).unwrap();
        assert!(added.starts_with("# infos\n"));
        assert!(added.contains("[[info]]\nid = \"end\"\nname = \"Konec\"\nending = true\n"));
        let mut e = info("a", false);
        e.name = "Á".into();
        e.ending = false;
        let updated = thing(Some(&added), &e).unwrap();
        assert!(updated.contains("name = \"Á\" # keep"), "{updated}");
        assert!(
            thing(Some(&updated), &info("a", true)).is_err(),
            "duplicate"
        );
        assert!(
            thing(Some(&updated), &info("zzz", false)).is_err(),
            "missing"
        );
    }

    #[test]
    fn segments_validate_colors() {
        let mut e = SegmentEdit {
            id: "act-one".into(),
            name: "Akt I".into(),
            color: "#aabbcc".into(),
            text: String::new(),
            create: true,
        };
        let text = segment(None, &e).unwrap();
        assert_eq!(
            text,
            "[[segment]]\nid = \"act-one\"\nname = \"Akt I\"\ncolor = \"#aabbcc\"\n"
        );
        e.color = "red".into();
        assert!(segment(None, &e).is_err());
    }

    fn room_edit(id: &str, parent: &str, opened_by: &str) -> RoomEdit {
        RoomEdit {
            id: id.into(),
            name: format!("Místo {id}"),
            color: String::new(),
            parent: parent.into(),
            opened_by: opened_by.into(),
            text: String::new(),
            create: true,
        }
    }

    #[test]
    fn places_and_subplaces_are_written_changed_and_deleted() {
        let text = room(None, &room_edit("patro-4", "", "vytah")).unwrap();
        let text = room(Some(&text), &room_edit("kancl", "patro-4", "")).unwrap();
        assert_eq!(
            text,
            "[[room]]\nid = \"patro-4\"\nname = \"Místo patro-4\"\nopened_by = \"vytah\"\n\n\
             [[room]]\nid = \"kancl\"\nname = \"Místo kancl\"\nparent = \"patro-4\"\n"
        );
        // Unlocked and moved to the top level: the keys go away.
        let mut open = room_edit("patro-4", "", "");
        open.create = false;
        let changed = room(Some(&text), &open).unwrap();
        assert!(!changed.contains("vytah"), "{changed}");
        // Not inside itself; a taken id is refused.
        assert!(room(Some(&text), &room_edit("x", "x", "")).is_err());
        assert!(room(Some(&text), &room_edit("kancl", "", "")).is_err());
        // A place with a subplace stays until the subplace is gone.
        let floor = Id::parse("patro-4").unwrap();
        let err = room_without(&text, &floor).unwrap_err().0;
        assert!(err.contains("Místo kancl"), "{err}");
        let text = room_without(&text, &Id::parse("kancl").unwrap()).unwrap();
        let text = room_without(&text, &floor).unwrap();
        assert!(!text.contains("[[room]]"), "{text}");
    }

    #[test]
    fn a_person_place_is_set_kept_or_removed() {
        let mut e = person_edit(true);
        e.room = Some("patro-1".into());
        let text = person(None, &e).unwrap();
        assert!(text.contains("room = \"patro-1\""), "{text}");
        e.create = false;
        e.room = None;
        assert!(
            person(Some(&text), &e)
                .unwrap()
                .contains("room = \"patro-1\""),
            "absent keeps it"
        );
        e.room = Some(String::new());
        assert!(
            !person(Some(&text), &e).unwrap().contains("room"),
            "empty removes it"
        );
    }

    #[test]
    fn deleting_a_node_removes_its_position() {
        let current = "[node.a]\nx = 1\ny = 2\n\n[node.b]\nx = 3\ny = 4\n";
        let current = format!(
            "{current}\n[knees]\n\"a.1>b\" = [{{ x = 1, y = 1 }}]\n\"b>c\" = [{{ x = 2, y = 2 }}]\n"
        );
        let text = layout_without(&current, &id("a").unwrap()).unwrap();
        assert!(!text.contains("node.a"));
        assert!(text.contains("[node.b]"));
        assert!(
            !text.contains("a.1>b"),
            "bends of the deleted node's edges go too"
        );
        assert!(text.contains("\"b>c\""));
    }

    #[test]
    fn sides_are_replaced_on_save_and_dropped_with_their_node() {
        let current = "[node.a]\nx = 1\ny = 2\n\n[sides]\n\"a>b\" = \"top\"\n\"c>d\" = \"top\"\n";
        let text = layout_without(current, &id("a").unwrap()).unwrap();
        assert!(!text.contains("a>b") && text.contains("c>d"), "{text}");
        let saved = layout(Some(current), "[sides]\n\"x>y\" = \"top\"\n").unwrap();
        assert!(saved.contains("x>y") && !saved.contains("c>d"), "{saved}");
        let cleared = layout(Some(current), "[node.a]\nx = 3\ny = 4\n").unwrap();
        assert!(!cleared.contains("[sides]"), "{cleared}");
    }

    #[test]
    fn saving_the_layout_merges_and_keeps_comments() {
        let current = "# my notes\n[node.a]\nx = 1\ny = 2\n\n[node.b]\nx = 3\ny = 4\n\n[knees]\n\"a>b\" = []\n";
        let new = "[node.b]\nx = 30\ny = 40\n\n[node.c]\nx = 5\ny = 6\n";
        let text = layout(Some(current), new).unwrap();
        assert!(text.starts_with("# my notes\n[node.a]\nx = 1"), "{text}");
        assert!(text.contains("x = 30"));
        assert!(text.contains("[node.c]"));
        assert!(
            !text.contains("knees"),
            "knees are replaced by the new (empty) set"
        );
        assert!(layout(None, new).unwrap().contains("[node.c]"));
    }

    #[test]
    fn switching_kind_keeps_the_comment_above_the_table() {
        let mut e = action("d");
        e.kind = NodeKind::Decision;
        e.create = false;
        e.options = vec![option("A")];
        let text = node(Some("# keep me\n[action]\ntitle = \"x\"\n"), &e).unwrap();
        assert!(text.starts_with("# keep me\n[decision]"), "{text}");
    }

    #[test]
    fn broken_files_are_not_overwritten() {
        let err = thing(Some("[[info]\n"), &info("a", true)).unwrap_err();
        assert!(err.0.contains("fix it by hand"));
        assert!(layout(None, "x = ").is_err());
    }

    #[test]
    fn map_writes_rooms_and_refuses_bad_ids() {
        let ok: MapEdit = serde_json::from_str(
            r#"{"cells":["=."],"walls":[[0,0,3,0]],"rooms":{"bar":{"x":1,"y":2,"w":0,"h":3}}}"#,
        )
        .unwrap();
        let text = map(&ok).unwrap();
        assert!(text.contains("  \"=.\","), "{text}");
        assert!(text.contains("  [0, 0, 3, 0],"), "{text}");
        assert!(
            text.contains("bar = { x = 1, y = 2, w = 1, h = 3 }"),
            "{text}"
        );
        let bad: MapEdit =
            serde_json::from_str(r#"{"cells":[],"rooms":{"a\" = 1 #":{"x":0,"y":0,"w":1,"h":1}}}"#)
                .unwrap();
        assert!(map(&bad).is_err());
        let diagonal: MapEdit =
            serde_json::from_str(r#"{"cells":[],"walls":[[0,0,1,1]]}"#).unwrap();
        assert!(map(&diagonal).is_err());
    }

    #[test]
    fn preset_has_shape_but_no_rooms() {
        let p: PresetEdit = serde_json::from_str(
            r#"{"name":"sal-a","cells":["=="],"walls":[[0,1,2,1]],"rooms":{"bar":{"x":0,"y":0,"w":1,"h":1}}}"#,
        )
        .unwrap();
        assert_eq!(p.file().unwrap(), "map-presets/sal-a.toml");
        let text = preset(&p).unwrap();
        assert!(
            text.contains("[0, 1, 2, 1]") && !text.contains("bar"),
            "{text}"
        );
        let bad: PresetEdit = serde_json::from_str(r#"{"name":"../x","cells":[]}"#).unwrap();
        assert!(bad.file().is_err());
    }

    // ---------- newspaper issues ----------

    fn article(headline: &str, from: Option<usize>) -> ArticleEdit {
        ArticleEdit {
            from,
            from_headline: from.map(|_| headline.to_owned()),
            headline: headline.into(),
            text: String::new(),
            kind: String::new(),
            author: String::new(),
            lead: false,
            image: String::new(),
            caption: String::new(),
        }
    }

    fn issue_edit(articles: Vec<ArticleEdit>) -> IssueEdit {
        IssueEdit {
            id: "uvod".into(),
            create: false,
            version: text_version(ISSUE),
            title: "Hlas: Podhradi".into(),
            header: String::new(),
            date: "13. března".into(),
            number: None,
            segment: String::new(),
            location: String::new(),
            slogan: String::new(),
            price: String::new(),
            articles,
        }
    }

    const ISSUE: &str = "# The intro issue\n[issue]\ntitle = \"Old\"\nstatus = \"review\" # check it\n\
        writer = \"Petra\"\nnumber = 3\n\n# the lead\n[[issue.article]]\nheadline = \"A\"\nkind = \"news\"\n\
        lead = true\n\n[[issue.article]]\nheadline = \"B\"\nkind = \"rumor\"\n";

    fn person_edit(create: bool) -> PersonEdit {
        PersonEdit {
            id: "anna".into(),
            name: "Anna".into(),
            role: "player".into(),
            color: None,
            played_by: String::new(),
            segment: String::new(),
            room: None,
            hints: false,
            goals: None,
            secrets: None,
            sheet: None,
            create,
        }
    }

    #[test]
    fn the_sheet_keeps_relations_phases_and_takes_inline_tables() {
        let file = "[person]\nname = \"A\"\nrole = \"player\"\nfactions = [\"rod\"]\n\n\
            [person.sheet]\n# minulost\nbackstory = \"B\"\n\n[[person.relation]]\nwith = \"b\"\ntext = \"R\"\n\n\
            [[person.phase]]\nfrom = \"s2\"\ngoals = [\"G2\"]\n";
        let mut change = person_edit(false);
        change.role = "player".into();
        change.sheet = Some(
            [
                ("backstory".to_owned(), "Nová\nminulost".to_owned()),
                ("appearance".to_owned(), "V".to_owned()),
            ]
            .into(),
        );
        let out = person(Some(file), &change).unwrap();
        let doc: toml::Table = toml::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
        let p = &doc["person"];
        assert_eq!(
            p["sheet"]["backstory"].as_str(),
            Some("Nová\nminulost"),
            "{out}"
        );
        assert_eq!(p["sheet"]["appearance"].as_str(), Some("V"), "{out}");
        assert_eq!(p["relation"][0]["text"].as_str(), Some("R"), "{out}");
        assert_eq!(p["phase"][0]["goals"][0].as_str(), Some("G2"), "{out}");
        assert_eq!(p["factions"][0].as_str(), Some("rod"), "{out}");

        let inline =
            "[person]\nname = \"A\"\nrole = \"npc\"\nsheet = { backstory = \"x\", look = \"y\" }\n";
        let mut change = person_edit(false);
        change.sheet = Some(
            [
                ("backstory".to_owned(), "x".to_owned()),
                ("look".to_owned(), "a\nb".to_owned()),
            ]
            .into(),
        );
        let out = person(Some(inline), &change).unwrap();
        let doc: toml::Table = toml::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
        assert_eq!(
            doc["person"]["sheet"]["look"].as_str(),
            Some("a\nb"),
            "{out}"
        );
        assert!(out.contains("[person.sheet]"), "{out}");
        let kept = "[person]\nname = \"Anna\"\nrole = \"player\"\n\n[person.sheet]\nbackstory = '''\nB\n'''\n";
        let mut change = person_edit(false);
        change.sheet = Some([("backstory".to_owned(), "B".to_owned())].into());
        assert_eq!(
            person(Some(kept), &change).unwrap(),
            kept,
            "an unchanged section is not rewritten"
        );
    }

    #[test]
    fn long_sheet_texts_survive_quotes_and_backslashes() {
        for text in [
            "ends with \\\nx\\",
            "two \"\"\nquotes\"\"",
            "tab\tand\u{1}\nctl",
            "lone\rcr\nx",
            "a\nb",
            "a\n\"\"\"b\"\"\"",
            "konec\"\n\"",
            "c:\\x\ny",
            "jedna řádka",
        ] {
            let mut change = person_edit(false);
            change.sheet = Some([("backstory".to_owned(), text.to_owned())].into());
            let out = person(Some("[person]\nname = \"A\"\nrole = \"npc\"\n"), &change).unwrap();
            let doc: toml::Table = toml::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
            assert_eq!(
                doc["person"]["sheet"]["backstory"].as_str(),
                Some(text),
                "{out}"
            );
        }
    }

    #[test]
    fn a_person_keeps_comments_and_what_the_form_does_not_show() {
        let mut new = person_edit(true);
        new.goals = Some(vec!["Najít klíč".into(), "  ".into()]);
        new.color = Some("#2980b9".into());
        let made = person(None, &new).unwrap();
        assert!(
            made.contains("[person]") && made.contains("role = \"player\""),
            "{made}"
        );
        assert!(
            made.contains("goals = [\"Najít klíč\"]") && made.contains("#2980b9"),
            "{made}"
        );

        let file = "# Anna\n[person]\nname = \"Anna\" # jméno\nrole = \"player\"\ncolor = \"#111111\"\ngoals = [\"G\"]\n\n[person.sheet]\nbackstory = \"B\"\n";
        let mut change = person_edit(false);
        change.name = "Anna Nová".into();
        change.role = "npc".into();
        change.played_by = "org-evzen".into();
        change.segment = "all".into();
        change.hints = true;
        let out = person(Some(file), &change).unwrap();
        for kept in [
            "# Anna",
            "# jméno",
            "color = \"#111111\"",
            "goals = [\"G\"]",
            "backstory = \"B\"",
        ] {
            assert!(out.contains(kept), "{kept} lost:\n{out}");
        }
        for set in [
            "name = \"Anna Nová\"",
            "role = \"npc\"",
            "played_by = \"org-evzen\"",
            "segment = \"all\"",
            "hints = true",
        ] {
            assert!(out.contains(set), "{set} missing:\n{out}");
        }
        // Clearing removes the keys again.
        let mut clear = person_edit(false);
        clear.color = Some(String::new());
        clear.goals = Some(Vec::new());
        let cleared = person(Some(&out), &clear).unwrap();
        assert!(
            !cleared.contains("color")
                && !cleared.contains("goals")
                && !cleared.contains("played_by"),
            "{cleared}"
        );
        assert!(
            !cleared.contains("hints") && !cleared.contains("segment"),
            "{cleared}"
        );
        // Without a color in the edit, a person without one stays without one.
        let plain = person(
            Some("[person]\nname = \"A\"\nrole = \"npc\"\n"),
            &person_edit(false),
        )
        .unwrap();
        assert!(!plain.contains("color"), "{plain}");
    }

    #[test]
    fn a_person_is_refused_when_the_input_is_bad() {
        assert!(
            person(Some("[person]\n"), &person_edit(true)).is_err(),
            "exists"
        );
        assert!(person(None, &person_edit(false)).is_err(), "missing");
        let mut bad = person_edit(true);
        bad.role = "boss".into();
        assert!(person(None, &bad).is_err());
        let mut bad = person_edit(true);
        bad.color = Some("red".into());
        assert!(person(None, &bad).is_err());
        let mut bad = person_edit(true);
        bad.segment = "Patro 1".into();
        assert!(person(None, &bad).is_err());
        let mut bad = person_edit(true);
        bad.name = " ".into();
        assert!(person(None, &bad).is_err());
        assert!(person(Some("person = 1\n"), &person_edit(false)).is_err());
        let inline = "person = { name = \"A\", role = \"npc\" }\n";
        assert!(
            person(Some(inline), &person_edit(false)).is_err(),
            "inline table"
        );
    }

    #[test]
    fn an_issue_keeps_comments_unknown_keys_and_moved_articles() {
        let mut b = article("B", Some(1));
        b.kind = "rumor".into();
        let mut a = article("A2", Some(0));
        a.from_headline = Some("A".into());
        a.kind = "news".into();
        a.image = "images/krypta.jpg".into();
        a.caption = " Krypta ".into();
        let text = issue(Some(ISSUE), &issue_edit(vec![b, a])).unwrap();
        for kept in [
            "# The intro issue",
            "status = \"review\" # check it",
            "writer = \"Petra\"",
        ] {
            assert!(text.contains(kept), "{kept}: {text}");
        }
        assert!(
            !text.contains("number"),
            "an empty number is removed: {text}"
        );
        // B comes first now; A keeps its comment, its spelled-out kind, and loses `lead`.
        let b_at = text.find("headline = \"B\"").unwrap();
        let a_at = text.find("headline = \"A2\"").unwrap();
        assert!(b_at < a_at, "{text}");
        assert!(text[b_at..].contains("# the lead"), "{text}");
        assert!(text.contains("kind = \"news\""), "{text}");
        assert!(!text.contains("lead = true"), "{text}");
        assert!(
            text.contains("image = \"images/krypta.jpg\"") && text.contains("caption = \"Krypta\"")
        );
        let game = larp_model::load(&[
            larp_model::SourceFile {
                path: "game.toml".into(),
                text: "[game]\ntitle = \"T\"\nlanguage = \"cs\"\n".into(),
            },
            larp_model::SourceFile {
                path: "newspaper/uvod.toml".into(),
                text,
            },
        ]);
        assert!(game.game.is_some(), "{:?}", game.diagnostics);
    }

    #[test]
    fn an_issue_is_refused_when_the_file_changed_or_the_input_is_bad() {
        // The article at index 0 is no longer "Z".
        let mut stale = article("A", Some(0));
        stale.from_headline = Some("Z".into());
        assert!(issue(Some(ISSUE), &issue_edit(vec![stale])).is_err());
        // The same file table used twice.
        let twice = vec![article("A", Some(0)), article("A", Some(0))];
        assert!(issue(Some(ISSUE), &issue_edit(twice)).is_err());
        assert!(issue(Some(ISSUE), &issue_edit(vec![article(" ", None)])).is_err());
        let mut odd = article("C", None);
        odd.kind = "poem".into();
        assert!(issue(Some(ISSUE), &issue_edit(vec![odd])).is_err());
        let mut picture = article("C", None);
        picture.image = "../secret.png".into();
        assert!(issue(Some(ISSUE), &issue_edit(vec![picture])).is_err());
        // An article said to come from the file must say which one it was.
        let mut unnamed = article("A", Some(0));
        unnamed.from_headline = None;
        assert!(issue(Some(ISSUE), &issue_edit(vec![unnamed])).is_err());
        // The file changed since the form was opened (an article was appended meanwhile).
        let appended = format!("{ISSUE}\n[[issue.article]]\nheadline = \"C\"\n");
        let stale_form = issue_edit(vec![article("A", Some(0)), article("B", Some(1))]);
        assert!(issue(Some(&appended), &stale_form).is_err());
        assert!(issue(None, &stale_form).is_err(), "the file is gone");
        let inline = "issue = { title = \"T\", article = [{ headline = \"A\" }] }\n";
        let mut on_inline = issue_edit(vec![article("A", Some(0))]);
        on_inline.version = text_version(inline);
        assert!(
            issue(Some(inline), &on_inline).is_err(),
            "inline tables are left to the hand"
        );
        let create = IssueEdit {
            create: true,
            ..issue_edit(Vec::new())
        };
        assert!(issue(Some(ISSUE), &create).is_err(), "it exists already");
        let made = issue(None, &create).unwrap();
        assert!(
            made.contains("[issue]") && !made.contains("article"),
            "{made}"
        );
    }
}
