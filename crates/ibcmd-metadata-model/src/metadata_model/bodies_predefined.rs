//! Predefined data bodies, base-free: `Ext/Predefined.xml` and the owner's
//! own XML -> the stored row.
//!
//! - Catalog `<uuid>.1c`: `{0,<tree>}`, the tree's one root row `Элементы`
//!   holding the items;
//! - ChartOfCharacteristicTypes `<uuid>.7`: `{1,<tree>}`, root
//!   `Характеристики`;
//! - ChartOfAccounts `<uuid>.9`: `{2,<tree>}`, root `Счета`;
//! - ChartOfCalculationTypes `<uuid>.2`: a value table, one row per item.
//!
//! An object without `Ext/Predefined.xml` has no row: the export writes the
//! file for every row that holds an item, and the rows of the four corpora
//! without one are item tables emptied by deletions the source does not
//! record.
//!
//! What the source cannot give: the row indexes (a row keeps its index when
//! items are reordered or deleted) and the values an old root row carries
//! (a code and a description set by an earlier platform). The writer numbers
//! rows in document order and writes the root the way every freshly numbered
//! tree of the corpora stores it.

pub use file_delta::verify_file_predefined;

#[cfg(test)]
mod file_delta_tests;

use ibcmd_metadata_blob::MetadataSource;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};

use super::DescriptorContext;
use super::bodies_value_table::{
    Column, Row, bool_value, number_value, pattern, string_value, undefined_value, value_table,
    value_table_value, value_tree,
};
use super::brace::{Brace, NIL_UUID};
use super::types::{predefined_item_id, type_pattern};
use super::xml::{Element, parse_element_tree};
use ibcmd_restructure::brace_list;

/// `{"#",<this>,{1,<uuid>}}`: a reference to a predefined item.
pub const PREDEFINED_REF_TYPE: &str = "ae135932-4f94-44df-92c1-c91f15a92848";
/// `{"#",<this>,{"Pattern",...}}`: a type description value.
const TYPE_DESCRIPTION_TYPE: &str = "f5c65050-3bbb-11d5-b988-0050bae0a95d";

/// The row suffix each predefined-data owner kind stores its items under.
pub fn predefined_suffix(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "Catalog" => "1c",
        "ChartOfCharacteristicTypes" => "7",
        "ChartOfAccounts" => "9",
        "ChartOfCalculationTypes" => "2",
        _ => return None,
    })
}

/// `Ext/Predefined.xml` next to the owner's XML.
pub fn predefined_path(owner_xml: &Path) -> std::path::PathBuf {
    owner_xml
        .with_extension("")
        .join("Ext")
        .join("Predefined.xml")
}

/// The stored row of an owner's predefined data, `None` when it has none.
pub fn predefined_row(
    kind: &str,
    owner: &Element,
    owner_xml: &Path,
    context: &DescriptorContext,
) -> Result<Option<Brace>> {
    let path = predefined_path(owner_xml);
    if predefined_suffix(kind).is_none() || !path.is_file() {
        return Ok(None);
    }
    let bytes = context
        .source
        .read_source(&path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let document = parse_element_tree(&bytes)
        .with_context(|| format!("failed to parse {}", path.display()))?;
    let items = document.children_named("Item").collect::<Vec<_>>();
    predefined_tree(kind, owner, &items, false, context)
}

/// The row of an owner whose predefined items were all deleted: the tree
/// with its root alone. A configuration that had items keeps this row (its
/// `ConfigDumpInfo.xml` lists it) while the export writes no
/// `Predefined.xml` for it, so a load writes it from that list. A catalog's
/// root then carries the six values an edited tree stores -- the empty code
/// and description too -- as 10 of the 11 such rows of ERP УХ do (the
/// eleventh was never edited: four values). The next row index the platform
/// keeps (`-1,<n>` after the rows) counts the deleted items, which the
/// source does not record; the writer gives the fresh tree's 0.
pub fn emptied_predefined_row(
    kind: &str,
    owner: &Element,
    context: &DescriptorContext,
) -> Result<Option<Brace>> {
    if predefined_suffix(kind).is_none() {
        return Ok(None);
    }
    predefined_tree(kind, owner, &[], true, context)
}

fn predefined_tree(
    kind: &str,
    owner: &Element,
    items: &[&Element],
    emptied: bool,
    context: &DescriptorContext,
) -> Result<Option<Brace>> {
    let properties = owner
        .child("Properties")
        .ok_or_else(|| anyhow!("{kind} has no <Properties>"))?;
    let owner_name = properties.child_text("Name").unwrap_or_default();
    let row = match kind {
        "Catalog" => catalog_row(properties, items, emptied)?,
        "ChartOfCharacteristicTypes" => characteristic_row(properties, items, context)?,
        "ChartOfAccounts" => account_row(owner, owner_name, items, context)?,
        "ChartOfCalculationTypes" => calculation_row(properties, owner_name, items, context)?,
        _ => return Ok(None),
    };
    Ok(Some(row))
}

// ---------------------------------------------------------------------------
// Shared pieces
// ---------------------------------------------------------------------------

fn predefined_ref(uuid: &str) -> Brace {
    brace_list![
        Brace::str("#"),
        Brace::atom(PREDEFINED_REF_TYPE),
        brace_list![Brace::num(1), Brace::uuid(uuid)],
    ]
}

fn nil_ref() -> Brace {
    predefined_ref(NIL_UUID)
}

fn ref_pattern() -> Brace {
    pattern(vec![brace_list![
        Brace::str("#"),
        Brace::atom(PREDEFINED_REF_TYPE)
    ]])
}

fn simple_pattern(code: &str) -> Brace {
    pattern(vec![brace_list![Brace::str(code)]])
}

fn text<'a>(element: &'a Element, name: &str) -> &'a str {
    element.child_text(name).unwrap_or_default()
}

fn number_prop(properties: &Element, name: &str) -> Result<i64> {
    let value = text(properties, name).trim();
    if value.is_empty() {
        return Ok(0);
    }
    value
        .parse::<i64>()
        .with_context(|| format!("<{name}> is not a number: {value:?}"))
}

fn flag(element: &Element, name: &str) -> bool {
    text(element, name).trim() == "true"
}

fn item_id(item: &Element) -> Result<String> {
    item.attr("id")
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| anyhow!("predefined <Item> without id"))
}

fn child_items(item: &Element) -> Vec<&Element> {
    item.child("ChildItems")
        .map(|children| children.children_named("Item").collect())
        .unwrap_or_default()
}

/// The owner's code column type: `{"S"}` / `{"S",<length>,<1 variable | 0
/// fixed>}` for a string code, `{"N",<length>,0,1}` for a number code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CodeType {
    String { length: i64, variable: bool },
    Number { length: i64 },
}

impl CodeType {
    fn of(properties: &Element) -> Result<Self> {
        let length = number_prop(properties, "CodeLength")?;
        Ok(match text(properties, "CodeType").trim() {
            "Number" => CodeType::Number { length },
            _ => CodeType::String {
                length,
                variable: text(properties, "CodeAllowedLength").trim() != "Fixed",
            },
        })
    }

    fn pattern(self) -> Brace {
        match self {
            CodeType::String { length: 0, .. } => simple_pattern("S"),
            CodeType::String { length, variable } => pattern(vec![brace_list![
                Brace::str("S"),
                Brace::num(length),
                Brace::flag(variable)
            ]]),
            CodeType::Number { length } => pattern(vec![brace_list![
                Brace::str("N"),
                Brace::num(length),
                Brace::num(0),
                Brace::num(1)
            ]]),
        }
    }

    /// The empty code: `{"S",""}`, a fixed-length string code padded to its
    /// length with spaces, or `{"N",0}`.
    fn empty(self) -> Brace {
        match self {
            CodeType::String {
                length,
                variable: false,
            } if length > 0 => string_value(&" ".repeat(length as usize)),
            CodeType::String { .. } => string_value(""),
            CodeType::Number { .. } => number_value("0"),
        }
    }

    fn length(self) -> i64 {
        match self {
            CodeType::String { length, .. } | CodeType::Number { length } => length,
        }
    }

    /// An item's `<Code>`.
    fn value(self, item: &Element) -> Brace {
        let code = item.child("Code");
        let spelled = code.map(|code| code.text.as_str()).unwrap_or_default();
        let decimal = code.and_then(|code| code.attr("type")) == Some("xs:decimal");
        match self {
            CodeType::Number { .. } if spelled.trim().is_empty() => number_value("0"),
            CodeType::Number { .. } => number_value(spelled.trim()),
            CodeType::String { .. } if decimal => number_value(spelled.trim()),
            CodeType::String { .. } => string_value(spelled),
        }
    }
}

/// `{"S",<length>,1}`, `{"S"}` when unlimited.
fn string_pattern(length: i64) -> Brace {
    if length == 0 {
        return simple_pattern("S");
    }
    pattern(vec![brace_list![
        Brace::str("S"),
        Brace::num(length),
        Brace::num(1)
    ]])
}

// ---------------------------------------------------------------------------
// Catalog
// ---------------------------------------------------------------------------

/// `{0,{1,<columns>,<rows>}}`: ref, IsFolder, parent, name, code,
/// description and a number column always 0. The root `Элементы` stores
/// four values, and a fifth, the empty code, when the code length is 0: 62
/// of the 63 freshly numbered such catalogs of ERP УХ and all 9 of BSP, and
/// 56 of the 77 with a code length. The other roots also store an empty
/// description (and a fixed code padded with spaces): every tree whose
/// items were reordered or deleted in the Designer stores six values, so
/// six is what an edit leaves, not what a load writes; an `emptied` tree
/// (every item deleted, see `emptied_predefined_row`) writes the six.
fn catalog_row(properties: &Element, items: &[&Element], emptied: bool) -> Result<Brace> {
    let code = CodeType::of(properties)?;
    let columns = catalog_columns(
        code.pattern(),
        string_pattern(number_prop(properties, "DescriptionLength")?),
    );
    let mut root_values = vec![
        nil_ref(),
        bool_value(true),
        nil_ref(),
        string_value("Элементы"),
    ];
    if emptied {
        root_values.push(code.empty());
        root_values.push(string_value(""));
    } else if code.length() == 0 {
        root_values.push(code.empty());
    }
    let mut root = Row::new(root_values);
    root.children = catalog_items(items, code)?;
    Ok(brace_list![Brace::num(0), value_tree(&columns, &[root])])
}

fn catalog_columns(code: Brace, description: Brace) -> Vec<Column> {
    vec![
        Column::new(0, "", ref_pattern(), 0),
        Column::new(1, "", simple_pattern("B"), 1),
        Column::new(2, "", ref_pattern(), 2),
        Column::new(3, "", simple_pattern("S"), 3),
        Column::new(4, "", code, 4),
        Column::new(5, "", description, 5),
        Column::new(6, "", simple_pattern("N"), 6),
    ]
}

mod file_delta {
    //! Evidence for a settled catalog Predefined delta in a File infobase.

    use std::collections::{BTreeMap, BTreeSet};

    use anyhow::{Context, Result, bail, ensure};
    use ibcmd_restructure::{
        brace::{Brace, parse_row_strict},
        extension_routing::FilePredefinedDelta,
    };
    use uuid::Uuid;

    use super::{
        PREDEFINED_REF_TYPE, bool_value, catalog_columns, nil_ref, number_value, string_pattern,
        string_value, value_tree,
    };

    #[derive(PartialEq, Eq)]
    struct Item<'a> {
        name: &'a str,
        code: &'a str,
        description: &'a str,
    }

    struct Catalog<'a> {
        root: &'a str,
        code_length: u64,
        description_length: u64,
        items: BTreeMap<Uuid, Item<'a>>,
        checked: BTreeSet<Uuid>,
    }

    /// A service tree contains the base items (including those not adopted)
    /// and the extension's additions. Only checked items have self-pairs.
    pub fn verify_file_predefined(
        base: &[u8],
        extension: &[u8],
        delta: &FilePredefinedDelta,
        adopted: &BTreeSet<Uuid>,
    ) -> Result<()> {
        let base = parse_row_strict(base)?;
        let extension = parse_row_strict(extension)?;
        let mut main = catalog(&base, false)?;
        let added = catalog(&extension, false)?;
        let merged = catalog(&delta.tree, true)?;
        ensure!(
            main.root == added.root
                && merged.root == main.root
                && main.code_length == added.code_length
                && added.code_length == delta.code_length
                && added.description_length == delta.description_length
                && if delta.description_extended {
                    main.description_length < added.description_length
                } else {
                    main.description_length == added.description_length
                },
            "predefined columns disagree with File schema or base"
        );
        ensure!(
            main.checked.is_empty()
                && merged.checked.is_empty()
                && &added.checked == adopted
                && added.items.len() > adopted.len(),
            "unexpected predefined item states or identity map"
        );
        for (id, item) in added.items {
            if adopted.contains(&id) {
                ensure!(
                    main.items.get(&id) == Some(&item),
                    "changed or missing checked predefined item"
                );
            } else {
                ensure!(
                    main.items.insert(id, item).is_none(),
                    "duplicate native predefined item"
                );
            }
        }
        ensure!(
            main.items == merged.items,
            "File predefined service differs from the selected trees"
        );
        Ok(())
    }

    fn string(node: &Brace) -> Result<&str> {
        let Some([tag, value]) = node.as_list() else {
            bail!("expected predefined string")
        };
        ensure!(tag.as_str() == Some("S"), "invalid predefined string type");
        value.as_str().context("invalid predefined string")
    }

    fn reference(node: &Brace) -> Result<Uuid> {
        let Some([tag, kind, target]) = node.as_list() else {
            bail!("expected predefined reference")
        };
        let Some([version, id]) = target.as_list() else {
            bail!("invalid predefined target")
        };
        let id = Uuid::parse_str(id.as_atom().context("missing predefined UUID")?)?;
        ensure!(
            tag.as_str() == Some("#")
                && kind.as_atom() == Some(PREDEFINED_REF_TYPE)
                && version.as_atom() == Some("1")
                && !id.is_nil(),
            "invalid predefined reference"
        );
        Ok(id)
    }

    fn width(column: &Brace) -> Result<u64> {
        let Some([_, _, pattern, _, _]) = column.as_list() else {
            bail!("invalid predefined column")
        };
        let Some([_, kind]) = pattern.as_list() else {
            bail!("invalid predefined pattern")
        };
        let Some([_, length, _]) = kind.as_list() else {
            bail!("expected bounded predefined string")
        };
        let n = length
            .as_atom()
            .context("missing predefined width")?
            .parse::<u64>()?;
        ensure!((1..0x8000_0000).contains(&n), "invalid predefined width");
        Ok(n)
    }

    fn catalog(body: &Brace, service: bool) -> Result<Catalog<'_>> {
        let tree = if service {
            body
        } else {
            let Some([kind, tree]) = body.as_list() else {
                bail!("missing predefined tree")
            };
            ensure!(
                kind.as_atom() == Some("0"),
                "expected catalog predefined body"
            );
            tree
        };
        let Some([version, columns, data]) = tree.as_list() else {
            bail!("invalid predefined tree")
        };
        let Some([_, _, _, _, _, code, description, _]) = columns.as_list() else {
            bail!("unexpected predefined columns")
        };
        let (code_length, description_length) = if service {
            (0, 0)
        } else {
            (width(code)?, width(description)?)
        };
        // Reuse the writer's exact column types and value-offset directory.
        let template = value_tree(
            &catalog_columns(
                string_pattern(i64::try_from(code_length)?),
                string_pattern(i64::try_from(description_length)?),
            ),
            &[],
        );
        let Some([kind, expected, layout]) = template.as_list() else {
            bail!("invalid catalog template")
        };
        let Some([prefix @ .., _, _, _]) = layout.as_list() else {
            bail!("invalid catalog layout")
        };
        let Some([actual @ .., roots, end, high]) = data.as_list() else {
            bail!("invalid predefined rows")
        };
        ensure!(
            version == kind
                && columns == expected
                && actual == prefix
                && end.as_atom() == Some("-1"),
            "unexpected predefined directory"
        );
        let Some([v, count, root]) = roots.as_list() else {
            bail!("expected one predefined root")
        };
        let Some([format, index, size, cells @ .., branch, children]) = root.as_list() else {
            bail!("invalid predefined root")
        };
        let [id, folder, parent, title, tail @ ..] = cells else {
            bail!("incomplete predefined root")
        };
        let start = usize::from(service);
        ensure!(
            v.as_atom() == Some("1")
                && count == v
                && format.as_atom() == Some("2")
                && *index == Brace::atom(start)
                && *size == Brace::atom(cells.len())
                && *id == nil_ref()
                && *folder == bool_value(true)
                && parent == id
                && branch == v
                && if service {
                    tail == [string_value(""), string_value(""), number_value("0")]
                } else {
                    tail.is_empty()
                },
            "unsupported predefined root"
        );
        let Some([list, n, rows @ ..]) = children.as_list() else {
            bail!("invalid predefined item list")
        };
        ensure!(
            list == v
                && !rows.is_empty()
                && *n == Brace::atom(rows.len())
                && *high == Brace::atom(start + rows.len()),
            "incomplete predefined tree"
        );
        let mut items = BTreeMap::new();
        let mut checked = BTreeSet::new();
        let mut indices = BTreeSet::new();
        for row in rows {
            let Some([kind, index, size, cells @ .., children]) = row.as_list() else {
                bail!("invalid predefined item")
            };
            let [id, folder, parent, name, code, description, state] = cells else {
                bail!("expected flat predefined item")
            };
            let index = index
                .as_atom()
                .context("missing predefined position")?
                .parse::<usize>()?;
            ensure!(
                kind == format
                    && index > start
                    && index <= start + rows.len()
                    && indices.insert(index)
                    && *size == Brace::atom(cells.len())
                    && *folder == bool_value(false)
                    && *parent == nil_ref()
                    && children.as_atom() == Some("0"),
                "unsupported predefined item"
            );
            let id = reference(id)?;
            if *state == number_value("2") {
                checked.insert(id);
            } else {
                ensure!(*state == number_value("0"), "unknown predefined item state");
            }
            let item = Item {
                name: string(name)?,
                code: string(code)?,
                description: string(description)?,
            };
            ensure!(
                !item.name.is_empty() && items.insert(id, item).is_none(),
                "ambiguous predefined item"
            );
        }
        Ok(Catalog {
            root: string(title)?,
            code_length,
            description_length,
            items,
            checked,
        })
    }
}

fn catalog_items(items: &[&Element], code: CodeType) -> Result<Vec<Row>> {
    items
        .iter()
        .map(|item| {
            let extension_state = match text(item, "ExtensionState") {
                "" | "Native" => "0",
                "AdoptedCheck" => "2",
                state => bail!("unsupported catalog predefined item extension state {state}"),
            };
            let mut row = Row::new(vec![
                predefined_ref(&item_id(item)?),
                bool_value(flag(item, "IsFolder")),
                nil_ref(),
                string_value(text(item, "Name")),
                code.value(item),
                string_value(text(item, "Description")),
                number_value(extension_state),
            ]);
            row.children = catalog_items(&child_items(item), code)?;
            Ok(row)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// ChartOfCharacteristicTypes
// ---------------------------------------------------------------------------

/// `{1,{1,<columns>,<rows>}}`: columns 1 to 7 are ref, IsFolder, name, code,
/// description, the value type and a number always 0. The root
/// `Характеристики` stores six values: the empty code (padded with spaces
/// for a fixed length), an empty description and the empty type.
fn characteristic_row(
    properties: &Element,
    items: &[&Element],
    context: &DescriptorContext,
) -> Result<Brace> {
    let code = CodeType::of(properties)?;
    characteristic_tree(
        properties,
        code,
        characteristic_items(items, code, context)?,
    )
}

fn characteristic_tree(properties: &Element, code: CodeType, children: Vec<Row>) -> Result<Brace> {
    let columns = vec![
        Column::new(1, "", ref_pattern(), 0),
        Column::new(2, "", simple_pattern("B"), 1),
        Column::new(3, "", simple_pattern("S"), 2),
        Column::new(4, "", code.pattern(), 3),
        Column::new(
            5,
            "",
            string_pattern(number_prop(properties, "DescriptionLength")?),
            4,
        ),
        Column::new(
            6,
            "",
            pattern(vec![brace_list![
                Brace::str("#"),
                Brace::atom(TYPE_DESCRIPTION_TYPE)
            ]]),
            5,
        ),
        Column::new(7, "", simple_pattern("N"), 6),
    ];
    let mut root = Row::new(vec![
        nil_ref(),
        bool_value(true),
        string_value("Характеристики"),
        code.empty(),
        string_value(""),
        type_description(brace_list![Brace::str("Pattern")]),
    ]);
    root.children = children;
    Ok(brace_list![Brace::num(1), value_tree(&columns, &[root])])
}

/// Wrap a value pattern in the predefined tree type-description envelope.
pub fn type_description(pattern: Brace) -> Brace {
    brace_list![Brace::str("#"), Brace::atom(TYPE_DESCRIPTION_TYPE), pattern]
}

fn characteristic_items(
    items: &[&Element],
    code: CodeType,
    context: &DescriptorContext,
) -> Result<Vec<Row>> {
    items
        .iter()
        .map(|item| {
            let type_el = item.child("Type").map(canonical_type_prefixes);
            let mut row = characteristic_item(
                &item_id(item)?,
                flag(item, "IsFolder"),
                text(item, "Name"),
                code.value(item),
                text(item, "Description"),
                type_pattern(type_el.as_ref(), context)?,
            );
            row.children = characteristic_items(&child_items(item), code, context)?;
            Ok(row)
        })
        .collect()
}

fn characteristic_item(
    id: &str,
    folder: bool,
    name: &str,
    code: Brace,
    description: &str,
    value_type: Brace,
) -> Row {
    Row::new(vec![
        predefined_ref(id),
        bool_value(folder),
        string_value(name),
        code,
        string_value(description),
        type_description(value_type),
        number_value("0"),
    ])
}

/// One predefined characteristic, using metadata identities for both ends of the parent link.
#[derive(Debug, PartialEq, Eq)]
pub struct PredefinedCharacteristic {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub code: String,
    pub description: String,
    pub folder: bool,
    pub pattern: Brace,
}

/// Read a freshly staged chart tree in parent-first order. Rebuild all columns,
/// row numbers, typed values and child counts with the same writer as XML import.
/// The caller binds each leaf pattern to the declared characteristic domain.
pub fn verified_characteristics(
    owner: &Element,
    row: &Brace,
) -> Result<Vec<PredefinedCharacteristic>> {
    fn fields(node: &Brace) -> Result<&[Brace]> {
        node.as_list()
            .context("missing predefined characteristic value list")
    }
    fn string(node: &Brace) -> Result<&str> {
        let [_, value] = fields(node)? else {
            bail!("invalid predefined characteristic text value")
        };
        value
            .as_str()
            .context("missing predefined characteristic text")
    }
    fn children(
        list: &Brace,
        parent: Option<&str>,
        out: &mut Vec<PredefinedCharacteristic>,
    ) -> Result<Vec<Row>> {
        let [_, _, items @ ..] = fields(list)? else {
            bail!("invalid predefined characteristic children")
        };
        let mut rows = Vec::with_capacity(items.len());
        for item in items {
            let [
                _,
                _,
                _,
                reference,
                folder,
                name,
                code,
                description,
                value_type,
                _,
                _,
                tail @ ..,
            ] = fields(item)?
            else {
                bail!("incomplete predefined characteristic")
            };
            let [_, _, value] = fields(reference)? else {
                bail!("missing predefined characteristic reference")
            };
            let [_, id] = fields(value)? else {
                bail!("invalid predefined characteristic reference")
            };
            let id = id
                .as_atom()
                .context("missing predefined characteristic UUID")?;
            if !super::types::is_uuid(id) || id == NIL_UUID {
                bail!("invalid predefined characteristic UUID")
            }
            let folder = folder == &bool_value(true);
            let name = string(name)?;
            super::common::validate_registry_identity(name, &[])?;
            let code = string(code)?;
            let description = string(description)?;
            let [_, _, stored] = fields(value_type)? else {
                bail!("invalid characteristic type description")
            };
            let pattern = match fields(stored)? {
                [_] if folder => pattern(Vec::new()),
                [_, member] if !folder => pattern(vec![member.clone()]),
                _ => bail!("invalid folder or leaf type pattern"),
            };
            let mut rebuilt = characteristic_item(
                id,
                folder,
                name,
                string_value(code),
                description,
                pattern.clone(),
            );
            out.push(PredefinedCharacteristic {
                id: id.into(),
                parent_id: parent.map(str::to_owned),
                name: name.into(),
                code: code.into(),
                description: description.into(),
                folder,
                pattern,
            });
            match tail {
                [] => {}
                [nested] if folder => rebuilt.children = children(nested, Some(id), out)?,
                _ => bail!("invalid predefined characteristic nesting"),
            }
            rows.push(rebuilt);
        }
        Ok(rows)
    }

    let [_, tree] = fields(row)? else {
        bail!("invalid predefined characteristic tree")
    };
    let [_, _, data] = fields(tree)? else {
        bail!("invalid predefined characteristic columns")
    };
    let [.., roots, _, _] = fields(data)? else {
        bail!("missing predefined characteristic roots")
    };
    let [_, _, root] = fields(roots)? else {
        bail!("expected one predefined characteristic root")
    };
    let list = fields(root)?
        .last()
        .context("empty predefined characteristic root")?;
    let props = owner
        .child("Properties")
        .context("missing chart properties")?;
    let mut items = Vec::new();
    let rows = children(list, None, &mut items)?;
    if &characteristic_tree(props, CodeType::of(props)?, rows)? != row {
        bail!("unrepresented predefined characteristic layout or value")
    }
    let mut ids = std::collections::BTreeSet::new();
    let mut names = std::collections::BTreeSet::new();
    for item in &items {
        if !ids.insert(&item.id) || !names.insert(item.name.to_lowercase()) {
            bail!("duplicate predefined characteristic identity")
        }
    }
    Ok(items)
}

/// A `<Type>` whose `v8:Type` names spell their namespace with a prefix of
/// their own (`xmlns:d4p1="...current-config"` -> `d4p1:CatalogRef.X`),
/// rewritten to the standard prefixes the type encoder reads (`cfg:`).
fn canonical_type_prefixes(type_el: &Element) -> Element {
    let mut out = type_el.clone();
    for child in &mut out.children {
        if !matches!(child.name.as_str(), "Type" | "TypeSet") {
            continue;
        }
        let trimmed = child.text.trim().to_string();
        let Some((prefix, local)) = trimmed.split_once(':') else {
            continue;
        };
        let declared = child
            .namespaces
            .iter()
            .chain(type_el.namespaces.iter())
            .find(|(name, _)| name == prefix)
            .map(|(_, uri)| uri.as_str());
        if let Some(standard) = declared.and_then(standard_prefix) {
            child.text = format!("{standard}:{local}");
        }
    }
    out
}

fn standard_prefix(uri: &str) -> Option<&'static str> {
    Some(match uri {
        "http://v8.1c.ru/8.1/data/enterprise/current-config" => "cfg",
        "http://www.w3.org/2001/XMLSchema" => "xs",
        "http://v8.1c.ru/8.1/data/core" => "v8",
        "http://v8.1c.ru/8.1/data/ui" => "v8ui",
        "http://v8.1c.ru/8.1/data/enterprise" => "ent",
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// ChartOfAccounts
// ---------------------------------------------------------------------------

/// One on-balance active root account in a legacy chart without extra
/// dimensions, account flags or ordering. Its UUID is the actual reference.
pub struct PredefinedAccount {
    pub id: String,
    pub code: String,
    pub description: String,
}

/// Decode only the data-bearing values. Rebuild the entire tree through
/// the source writer to prove the schema, root, types, row counters, flags
/// and absence of subaccounts before any application records are seeded.
pub fn verified_legacy_account(
    owner: &Element,
    context: &DescriptorContext,
    row: &Brace,
) -> Result<PredefinedAccount> {
    fn fields(node: &Brace) -> Result<&[Brace]> {
        node.as_list()
            .context("missing predefined account value list")
    }
    fn string(node: &Brace) -> Result<&str> {
        let [_, text] = fields(node)? else {
            bail!("invalid predefined account text value")
        };
        text.as_str().context("missing predefined account text")
    }
    let [_, tree] = fields(row)? else {
        bail!("invalid predefined account tree")
    };
    let [_, _, data] = fields(tree)? else {
        bail!("invalid predefined account columns")
    };
    let [.., roots, _, _] = fields(data)? else {
        bail!("missing predefined account root")
    };
    let [_, _, root] = fields(roots)? else {
        bail!("expected one predefined account root")
    };
    let children = fields(root)?
        .last()
        .context("empty predefined account root")?;
    let [_, _, item] = fields(children)? else {
        bail!("expected a single predefined account")
    };
    let [_, _, _, reference, name, code, description, ..] = fields(item)? else {
        bail!("incomplete predefined account row")
    };
    let [_, _, value] = fields(reference)? else {
        bail!("missing predefined account reference")
    };
    let [_, id] = fields(value)? else {
        bail!("invalid predefined account reference")
    };
    let id = id.as_atom().context("missing predefined account UUID")?;
    let name = string(name)?;
    super::common::validate_registry_identity(name, &[])?;
    let code = string(code)?;
    let description = string(description)?;
    let props = owner
        .child("Properties")
        .context("missing chart properties")?;
    if code.is_empty()
        || description.is_empty()
        || text(props, "PredefinedDataUpdate") != ibcmd_schema::account_chart::AUTOMATIC_UPDATE
        || number_prop(props, "OrderLength")? != 0
    {
        bail!("unmeasured legacy account initialization")
    }
    let element = Element {
        name: "Item".into(),
        attrs: vec![("id".into(), id.into())],
        children: [
            ("Name", name),
            ("Code", code),
            ("Description", description),
            ("AccountType", "Active"),
            ("OffBalance", "false"),
        ]
        .into_iter()
        .map(|(name, value)| Element {
            name: name.into(),
            text: value.into(),
            ..Default::default()
        })
        .collect(),
        ..Default::default()
    };
    if &account_row(owner, text(props, "Name"), &[&element], context)? != row {
        bail!("unrepresented predefined account layout or value")
    }
    Ok(PredefinedAccount {
        id: id.into(),
        code: code.into(),
        description: description.into(),
    })
}

/// `{2,{1,<columns>,<rows>}}`: ref, name, code, description, account type,
/// off-balance, the extra dimension types (a value table, or `{"U"}` when the
/// chart declares no `<ExtDimensionTypes>`), one boolean column per accounting
/// flag (named by the flag's uuid), the order (10000) and a number always 0
/// (20000). A row stores the order and the 20000 number right after the
/// dimension types and the flags last. The root `Счета` stores the first seven
/// values, plus an empty order as its eighth value when `OrderLength` is 0.
fn account_row(
    owner: &Element,
    owner_name: &str,
    items: &[&Element],
    context: &DescriptorContext,
) -> Result<Brace> {
    let properties = owner
        .child("Properties")
        .ok_or_else(|| anyhow!("ChartOfAccounts has no <Properties>"))?;
    let order_length = number_prop(properties, "OrderLength")?;
    let has_ext_dimensions = !text(properties, "ExtDimensionTypes").trim().is_empty();
    let flags = child_object_ids(owner, "AccountingFlag")?;
    let dimension_flags = child_object_ids(owner, "ExtDimensionAccountingFlag")?;
    let mut columns = vec![
        Column::new(0, "", ref_pattern(), 0),
        Column::new(1, "", simple_pattern("S"), 1),
        Column::new(
            2,
            "",
            string_pattern(number_prop(properties, "CodeLength")?),
            2,
        ),
        Column::new(
            3,
            "",
            string_pattern(number_prop(properties, "DescriptionLength")?),
            3,
        ),
        Column::new(4, "", simple_pattern("N"), 4),
        Column::new(5, "", simple_pattern("B"), 5),
        Column::new(6, "", pattern(Vec::new()), 6),
    ];
    for (position, (uuid, _)) in flags.iter().enumerate() {
        columns.push(Column::new(
            7 + position as i64,
            uuid.clone(),
            simple_pattern("B"),
            9 + position as i64,
        ));
    }
    columns.push(Column::new(10000, "", string_pattern(order_length), 7));
    columns.push(Column::new(20000, "", simple_pattern("N"), 8));

    let chart = AccountChart {
        owner_name,
        has_ext_dimensions,
        flags: &flags,
        dimension_flags: &dimension_flags,
        context,
    };
    let mut root_values = vec![
        nil_ref(),
        string_value("Счета"),
        string_value(""),
        string_value(""),
        number_value("0"),
        bool_value(false),
        chart.dimension_types(None)?,
    ];
    if order_length == 0 {
        root_values.push(string_value(""));
    }
    let mut root = Row::new(root_values);
    root.children = chart.items(items)?;
    Ok(brace_list![Brace::num(2), value_tree(&columns, &[root])])
}

/// `(uuid, name)` of every child object of one element name, in order.
fn child_object_ids(owner: &Element, name: &str) -> Result<Vec<(String, String)>> {
    owner
        .child("ChildObjects")
        .into_iter()
        .flat_map(|children| children.children_named(name))
        .map(|child| {
            let uuid = child
                .attr("uuid")
                .ok_or_else(|| anyhow!("<{name}> without uuid"))?
                .to_ascii_lowercase();
            let child_name = child
                .path(&["Properties", "Name"])
                .map(|name| name.text.clone())
                .unwrap_or_default();
            Ok((uuid, child_name))
        })
        .collect()
}

struct AccountChart<'a> {
    owner_name: &'a str,
    has_ext_dimensions: bool,
    flags: &'a [(String, String)],
    dimension_flags: &'a [(String, String)],
    context: &'a DescriptorContext,
}

const ACCOUNT_TYPES: &[(&str, &str)] = &[("Active", "0"), ("Passive", "1"), ("ActivePassive", "2")];

impl AccountChart<'_> {
    fn items(&self, items: &[&Element]) -> Result<Vec<Row>> {
        items
            .iter()
            .map(|item| {
                let account_type = text(item, "AccountType").trim();
                let account_type = ACCOUNT_TYPES
                    .iter()
                    .find_map(|(name, code)| (*name == account_type).then_some(*code))
                    .ok_or_else(|| anyhow!("unknown AccountType {account_type:?}"))?;
                let mut values = vec![
                    predefined_ref(&item_id(item)?),
                    string_value(text(item, "Name")),
                    string_value(text(item, "Code")),
                    string_value(text(item, "Description")),
                    number_value(account_type),
                    bool_value(flag(item, "OffBalance")),
                    self.dimension_types(item.child("ExtDimensionTypes"))?,
                    string_value(text(item, "Order")),
                    number_value("0"),
                ];
                let set = flag_values(
                    item.child("AccountingFlags"),
                    "AccountingFlag",
                    self.owner_name,
                );
                for (_, name) in self.flags {
                    values.push(bool_value(set.contains(&name.as_str())));
                }
                let mut row = Row::new(values);
                row.children = self.items(&child_items(item))?;
                Ok(row)
            })
            .collect()
    }

    /// The extra dimension types value table: the characteristic kind, the
    /// turnover flag, one column per extra-dimension accounting flag; or `{"U"}`
    /// when the chart declares no `<ExtDimensionTypes>`.
    fn dimension_types(&self, list: Option<&Element>) -> Result<Brace> {
        if !self.has_ext_dimensions {
            if list.is_some_and(|list| list.children_named("ExtDimensionType").next().is_some()) {
                bail!(
                    "ChartOfAccounts.{} predefined item lists ExtDimensionType without ExtDimensionTypes",
                    self.owner_name
                );
            }
            return Ok(undefined_value());
        }
        let mut columns = vec![
            Column::new(0, "", ref_pattern(), 0),
            Column::new(1, "", simple_pattern("B"), 1),
        ];
        for (position, (uuid, _)) in self.dimension_flags.iter().enumerate() {
            columns.push(Column::new(
                2 + position as i64,
                uuid.clone(),
                simple_pattern("B"),
                2 + position as i64,
            ));
        }
        let mut rows = Vec::new();
        for dimension in list
            .into_iter()
            .flat_map(|list| list.children_named("ExtDimensionType"))
        {
            let reference = dimension.attr("name").unwrap_or_default();
            let mut values = vec![
                predefined_ref(&predefined_reference_id(reference, self.context)?),
                bool_value(flag(dimension, "Turnover")),
            ];
            let set = flag_values(
                dimension.child("AccountingFlags"),
                "ExtDimensionAccountingFlag",
                self.owner_name,
            );
            for (_, name) in self.dimension_flags {
                values.push(bool_value(set.contains(&name.as_str())));
            }
            rows.push(Row::new(values));
        }
        Ok(value_table_value(&columns, &rows))
    }
}

/// The flag names an `<AccountingFlags>` list sets to `true`
/// (`<Flag ref="ChartOfAccounts.X.AccountingFlag.Name">true</Flag>`).
fn flag_values<'a>(list: Option<&'a Element>, kind: &str, owner_name: &str) -> Vec<&'a str> {
    let prefix = format!("ChartOfAccounts.{owner_name}.{kind}.");
    list.into_iter()
        .flat_map(|list| list.children_named("Flag"))
        .filter(|flag| flag.text.trim() == "true")
        .filter_map(|flag| flag.attr("ref")?.strip_prefix(prefix.as_str()))
        .collect()
}

/// `ChartOfCharacteristicTypes.X.Item` (or `...Calculation...`) -> the
/// predefined item's id; a bare uuid is itself.
fn predefined_reference_id(reference: &str, context: &DescriptorContext) -> Result<String> {
    let reference = reference.trim();
    if super::types::is_uuid(reference) {
        return Ok(reference.to_ascii_lowercase());
    }
    let parts = reference.splitn(3, '.').collect::<Vec<_>>();
    let [kind, name, item] = parts.as_slice() else {
        bail!("unsupported predefined item reference {reference:?}");
    };
    predefined_item_id(kind, name, item, context)
}

// ---------------------------------------------------------------------------
// ChartOfCalculationTypes
// ---------------------------------------------------------------------------

/// A value table, columns 1 to 9: ref, name, code, description, whether the
/// action period is the base, the displaced, base and leading calculation
/// types (each a value table of refs) and a number always 0.
fn calculation_row(
    properties: &Element,
    owner_name: &str,
    items: &[&Element],
    context: &DescriptorContext,
) -> Result<Brace> {
    let code = CodeType::of(properties)?;
    let list_pattern = pattern(vec![brace_list![
        Brace::str("#"),
        Brace::atom(super::bodies_value_table::VALUE_TABLE_TYPE)
    ]]);
    let columns = vec![
        Column::new(1, "", ref_pattern(), 0),
        Column::new(2, "", simple_pattern("S"), 1),
        Column::new(3, "", code.pattern(), 2),
        Column::new(
            4,
            "",
            string_pattern(number_prop(properties, "DescriptionLength")?),
            3,
        ),
        Column::new(5, "", simple_pattern("B"), 4),
        Column::new(6, "", list_pattern.clone(), 5),
        Column::new(7, "", list_pattern.clone(), 6),
        Column::new(8, "", list_pattern, 7),
        Column::new(9, "", simple_pattern("N"), 8),
    ];
    let mut rows = Vec::new();
    for item in items {
        rows.push(Row::new(vec![
            predefined_ref(&item_id(item)?),
            string_value(text(item, "Name")),
            code.value(item),
            string_value(text(item, "Description")),
            bool_value(flag(item, "ActionPeriodIsBase")),
            calculation_list(item.child("Displaced"), owner_name, context)?,
            calculation_list(item.child("Base"), owner_name, context)?,
            calculation_list(item.child("Leading"), owner_name, context)?,
            number_value("0"),
        ]));
    }
    Ok(value_table(&columns, &rows))
}

/// A list of calculation types: one ref column when it holds any, no
/// columns at all when empty.
fn calculation_list(
    list: Option<&Element>,
    _owner_name: &str,
    context: &DescriptorContext,
) -> Result<Brace> {
    let mut rows = Vec::new();
    for reference in list
        .into_iter()
        .flat_map(|list| list.children_named("CalculationType"))
    {
        rows.push(Row::new(vec![predefined_ref(&predefined_reference_id(
            &reference.text,
            context,
        )?)]));
    }
    let columns = if rows.is_empty() {
        Vec::new()
    } else {
        vec![Column::new(1, "", ref_pattern(), 0)]
    };
    Ok(value_table_value(&columns, &rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_predefined_items_preserve_extension_state() -> Result<()> {
        let items = parse_element_tree(
            br#"<PredefinedData>
                <Item id="e3b86488-72fb-4dcd-948f-69287e360543">
                    <Name>ControlledItem</Name>
                    <ExtensionState>AdoptedCheck</ExtensionState>
                    <ChildItems>
                        <Item id="6e4fdb56-8a2a-4ac4-9d71-6139cf5fdbe8">
                            <Name>NativeItem</Name>
                            <ExtensionState>Native</ExtensionState>
                        </Item>
                    </ChildItems>
                </Item>
            </PredefinedData>"#,
        )?;
        let rows = catalog_items(
            &items.children_named("Item").collect::<Vec<_>>(),
            CodeType::Number { length: 0 },
        )?;
        assert_eq!(rows[0].values.last(), Some(&number_value("2")));
        assert_eq!(rows[0].children[0].values.last(), Some(&number_value("0")));
        Ok(())
    }

    #[test]
    fn account_predefined_without_ext_dimensions_and_zero_order_length_stores_undefined()
    -> Result<()> {
        use crate::metadata_model::brace::serialize;

        let owner = parse_element_tree(
            br#"<ChartOfAccounts uuid="b7dffdc9-3b02-5d41-a766-95c4301bc3d8">
                <Properties>
                    <Name>CovLegacyCoa</Name>
                    <ExtDimensionTypes/>
                    <CodeLength>9</CodeLength>
                    <DescriptionLength>25</DescriptionLength>
                    <OrderLength>0</OrderLength>
                </Properties>
                <ChildObjects/>
            </ChartOfAccounts>"#,
        )?;
        let predefined = parse_element_tree(
            br#"<PredefinedData>
                <Item id="a6f3555c-177d-5bb3-b3ea-47f68561d0ec">
                    <Name>CovAccount</Name>
                    <Code>01</Code>
                    <Description>CovAccount</Description>
                    <AccountType>Active</AccountType>
                    <OffBalance>false</OffBalance>
                    <Order/>
                    <AccountingFlags/>
                </Item>
            </PredefinedData>"#,
        )?;
        let items = predefined.children_named("Item").collect::<Vec<_>>();
        let context = DescriptorContext::with_files(Path::new("."), "2.20", &[])?;
        let row = account_row(&owner, "CovLegacyCoa", &items, &context)?;
        let text = serialize(&row).replace("\r\n", "");

        assert!(
            text.contains(
                r##"{2,0,8,{"#",ae135932-4f94-44df-92c1-c91f15a92848,{1,00000000-0000-0000-0000-000000000000}},{"S","Счета"},{"S",""},{"S",""},{"N",0},{"B",0},{"U"},{"S",""},1,"##
            ),
            "{text}"
        );
        assert!(
            text.contains(
                r##"{2,1,9,{"#",ae135932-4f94-44df-92c1-c91f15a92848,{1,a6f3555c-177d-5bb3-b3ea-47f68561d0ec}},{"S","CovAccount"},{"S","01"},{"S","CovAccount"},{"N",0},{"B",0},{"U"},{"S",""},{"N",0},0}"##
            ),
            "{text}"
        );
        Ok(())
    }

    #[test]
    fn account_predefined_with_ext_dimensions_flags_and_subaccounts_encodes_value_tables()
    -> Result<()> {
        use crate::metadata_model::brace::serialize;

        let owner = parse_element_tree(
            br#"<ChartOfAccounts uuid="50000000-0000-4000-8000-000000000001">
                <Properties>
                    <Name>CoaFull</Name>
                    <ExtDimensionTypes>ChartOfCharacteristicTypes.DimKinds</ExtDimensionTypes>
                    <CodeLength>9</CodeLength>
                    <DescriptionLength>25</DescriptionLength>
                    <OrderLength>5</OrderLength>
                </Properties>
                <ChildObjects>
                    <AccountingFlag uuid="51000000-0000-4000-8000-000000000001">
                        <Properties><Name>Currency</Name></Properties>
                    </AccountingFlag>
                    <ExtDimensionAccountingFlag uuid="52000000-0000-4000-8000-000000000001">
                        <Properties><Name>Quantitative</Name></Properties>
                    </ExtDimensionAccountingFlag>
                </ChildObjects>
            </ChartOfAccounts>"#,
        )?;
        let predefined = parse_element_tree(
            br#"<PredefinedData>
                <Item id="53000000-0000-4000-8000-000000000001">
                    <Name>Receivables</Name>
                    <Code>62</Code>
                    <Description>Receivables</Description>
                    <AccountType>ActivePassive</AccountType>
                    <OffBalance>false</OffBalance>
                    <Order>00062</Order>
                    <AccountingFlags>
                        <Flag ref="ChartOfAccounts.CoaFull.AccountingFlag.Currency">true</Flag>
                    </AccountingFlags>
                    <ExtDimensionTypes>
                        <ExtDimensionType name="31000000-0000-4000-8000-000000000001">
                            <Turnover>true</Turnover>
                            <AccountingFlags>
                                <Flag ref="ChartOfAccounts.CoaFull.ExtDimensionAccountingFlag.Quantitative">true</Flag>
                            </AccountingFlags>
                        </ExtDimensionType>
                    </ExtDimensionTypes>
                    <ChildItems>
                        <Item id="53000000-0000-4000-8000-000000000002">
                            <Name>ReceivablesSub</Name>
                            <Code>62.01</Code>
                            <Description>Receivables Sub</Description>
                            <AccountType>Passive</AccountType>
                            <OffBalance>true</OffBalance>
                            <Order/>
                            <AccountingFlags>
                                <Flag ref="ChartOfAccounts.CoaFull.AccountingFlag.Currency">false</Flag>
                            </AccountingFlags>
                            <ExtDimensionTypes/>
                        </Item>
                    </ChildItems>
                </Item>
            </PredefinedData>"#,
        )?;
        let items = predefined.children_named("Item").collect::<Vec<_>>();
        let context = DescriptorContext::with_files(Path::new("."), "2.20", &[])?;
        let row = account_row(&owner, "CoaFull", &items, &context)?;
        let text = serialize(&row).replace("\r\n", "");

        // Positive OrderLength keeps 7 values on synthetic root and uses value tables for col 6.
        assert!(
            text.contains(
                r##"{2,0,7,{"#",ae135932-4f94-44df-92c1-c91f15a92848,{1,00000000-0000-0000-0000-000000000000}},{"S","Счета"},{"S",""},{"S",""},{"N",0},{"B",0},{"#",acf6192e-81ca-46ef-93a6-5a6968b78663,{9,"##
            ),
            "{text}"
        );
        assert!(!text.contains(r#"{"U"}"#), "{text}");
        assert!(
            text.contains(
                r##"{"#",ae135932-4f94-44df-92c1-c91f15a92848,{1,31000000-0000-4000-8000-000000000001}},{"B",1},{"B",1}"##
            ),
            "{text}"
        );
        assert!(
            text.contains(r#"{"S","00062"},{"N",0},{"B",1},1,"#),
            "{text}"
        );
        assert!(text.contains(r#"{"S","ReceivablesSub"}"#), "{text}");
        Ok(())
    }

    #[test]
    fn account_predefined_rejects_ext_dimension_type_when_owner_has_no_ext_dimension_types() {
        let owner = parse_element_tree(
            br#"<ChartOfAccounts uuid="40000000-0000-4000-8000-000000000001">
                <Properties>
                    <Name>CoaNoExt</Name>
                    <ExtDimensionTypes/>
                    <CodeLength>9</CodeLength>
                    <DescriptionLength>25</DescriptionLength>
                    <OrderLength>0</OrderLength>
                </Properties>
                <ChildObjects/>
            </ChartOfAccounts>"#,
        )
        .unwrap();
        let predefined = parse_element_tree(
            br#"<PredefinedData>
                <Item id="41000000-0000-4000-8000-000000000001">
                    <Name>BadAccount</Name>
                    <Code>50</Code>
                    <Description>BadAccount</Description>
                    <AccountType>Active</AccountType>
                    <OffBalance>false</OffBalance>
                    <Order/>
                    <AccountingFlags/>
                    <ExtDimensionTypes>
                        <ExtDimensionType name="31000000-0000-4000-8000-000000000001">
                            <Turnover>false</Turnover>
                            <AccountingFlags/>
                        </ExtDimensionType>
                    </ExtDimensionTypes>
                </Item>
            </PredefinedData>"#,
        )
        .unwrap();
        let items = predefined.children_named("Item").collect::<Vec<_>>();
        let context = DescriptorContext::with_files(Path::new("."), "2.20", &[]).unwrap();
        let error = account_row(&owner, "CoaNoExt", &items, &context)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("without ExtDimensionTypes"),
            "unexpected error: {error}"
        );
    }

    fn chart_tree(version: &str, value_type: &str) -> Result<(Element, Brace)> {
        let owner = parse_element_tree(format!(r#"<ChartOfCharacteristicTypes><Properties>
            <Name>CovTemplate</Name><CodeLength>9</CodeLength><DescriptionLength>25</DescriptionLength>
            <Hierarchical>true</Hierarchical><FoldersOnTop>true</FoldersOnTop>{value_type}
        </Properties></ChartOfCharacteristicTypes>"#).as_bytes())?;
        let tree = parse_element_tree(format!(r#"<PredefinedData>
            <Item id="a1000000-0000-4000-8000-000000001200">
                <Name>Root</Name><Code>01</Code><Description>Root</Description><IsFolder>true</IsFolder><Type/>
                <ChildItems><Item id="a1000000-0000-4000-8000-000000001211">
                    <Name>Group</Name><Code>02</Code><Description>Group</Description><IsFolder>true</IsFolder><Type/>
                    <ChildItems><Item id="a1000000-0000-4000-8000-000000001212">
                        <Name>Leaf</Name><Code>03</Code><Description>Leaf</Description>{value_type}
                    </Item></ChildItems>
                </Item></ChildItems>
            </Item>
        </PredefinedData>"#).as_bytes())?;
        let context = DescriptorContext::with_files(Path::new("."), version, &[])?;
        let items = tree.children_named("Item").collect::<Vec<_>>();
        let row = predefined_tree(
            "ChartOfCharacteristicTypes",
            &owner,
            &items,
            false,
            &context,
        )?
        .unwrap();
        Ok((owner, row))
    }

    const CHART_STRING: &str = r#"<Type><Type>xs:string</Type><StringQualifiers><Length>10</Length><AllowedLength>Variable</AllowedLength></StringQualifiers></Type>"#;

    #[test]
    fn verified_characteristics_preserve_parent_order_and_leaf_patterns() -> Result<()> {
        const REF: &str = "f913f451-ea5c-4121-8bab-fe671c485e2f";
        let reference = format!("<Type><TypeId>{REF}</TypeId></Type>");
        for version in ["2.20", "2.21"] {
            for (ty, expected) in [
                (CHART_STRING, string_pattern(10)),
                (
                    reference.as_str(),
                    pattern(vec![brace_list![Brace::str("#"), Brace::uuid(REF)]]),
                ),
            ] {
                let (owner, row) = chart_tree(version, ty)?;
                let items = verified_characteristics(&owner, &row)?;
                let [root, group, leaf] = items.as_slice() else {
                    panic!("incomplete hierarchy")
                };
                assert_eq!(root.parent_id, None);
                assert_eq!(group.parent_id.as_ref(), Some(&root.id));
                assert_eq!(leaf.parent_id.as_ref(), Some(&group.id));
                assert!(root.folder && group.folder && !leaf.folder);
                assert_eq!(group.pattern, pattern(Vec::new()));
                assert_eq!(
                    (&*leaf.name, &*leaf.code, &*leaf.description),
                    ("Leaf", "03", "Leaf")
                );
                assert_eq!(leaf.pattern, expected);
            }
        }
        Ok(())
    }

    #[test]
    fn verified_characteristics_reject_corrupt_tree_or_aliased_identities() -> Result<()> {
        use crate::metadata_model::brace::{parse_row_strict, serialize};
        let (owner, row) = chart_tree("2.21", CHART_STRING)?;
        let source = serialize(&row).replace("\r\n", "");
        for (before, after) in [
            ("{2,3,7,", "{2,7,7,"),
            ("{2,2,7,", "{2,2,6,"),
            (
                "a1000000-0000-4000-8000-000000001212",
                "a1000000-0000-4000-8000-000000001200",
            ),
            ("a1000000-0000-4000-8000-000000001212", NIL_UUID),
            (r#"{"B",1},{"S","Group"}"#, r#"{"B",0},{"S","Group"}"#),
            (r#"{"S",25,1}"#, r#"{"S",26,1}"#),
            (r#"{"S","Leaf"}"#, r#"{"S","Root"}"#),
            (r#"{"Pattern",{"S",10,1}}"#, r#"{"Pattern"}"#),
            (TYPE_DESCRIPTION_TYPE, PREDEFINED_REF_TYPE),
        ] {
            let altered = source.replacen(before, after, 1);
            assert_ne!(source, altered, "missing mutation {before}");
            let malformed = parse_row_strict(altered.as_bytes())?;
            assert!(
                verified_characteristics(&owner, &malformed).is_err(),
                "accepted change to {before}"
            );
        }
        Ok(())
    }
}
