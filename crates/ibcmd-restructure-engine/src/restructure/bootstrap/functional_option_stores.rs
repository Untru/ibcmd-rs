//! Closed logical store bindings for retained FunctionalOption membership
//! and Location changes. Physical backend verification is a separate fact.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    export::object_names, types::type_pattern, xml::MetadataXml,
};
use ibcmd_restructure::schema::information_register_layout as register;
use ibcmd_restructure::{
    brace::parse_row_strict,
    configuration_service::inflate_complete_row,
    names::{ATTRIBUTE_FIELD_KIND, DbNames},
    schema::{DbSchema, FieldEntry, PhysicalTable, SqlType, field_columns, physical_tables},
    service_cache::{
        CONSTANT_KIND, CONSTANT_TABLE_KIND, CONSTANT_VALUE_KIND, DEFINED_TYPE_KIND,
        configuration_rows, rows,
    },
};

use crate::restructure::{
    caches::names_tables::NamesTables, create, entry::attribute_pattern_types, plan::Inputs,
};

use super::closed_descriptors::Graph;

/// Exact published logical inputs. This proof cannot substitute for an
/// actual held backend table census.
pub struct FunctionalOptionStoreInputs<'a> {
    pub schema: &'a [u8],
    pub database_names: &'a [u8],
    pub names_tables: &'a [u8],
}

fn allocation(names: &DbNames, id: &str, kind: &str) -> Result<u64> {
    let entries = names
        .entries_of(id)
        .filter(|entry| entry.kind.eq_ignore_ascii_case(kind))
        .collect::<Vec<_>>();
    let [entry] = entries.as_slice() else {
        anyhow::bail!("FunctionalOption store allocation is missing or ambiguous: {kind}")
    };
    ensure!(
        entry.kind == kind
            && entry.number > 0
            && entry.number <= names.max
            && names
                .entries
                .iter()
                .filter(
                    |other| other.kind.eq_ignore_ascii_case(kind) && other.number == entry.number
                )
                .count()
                == 1,
        "FunctionalOption store allocation is invalid or aliased"
    );
    Ok(entry.number)
}

struct Store<'a> {
    owner: &'a str,
    kind: &'static str,
    full_name: String,
    types: Vec<ibcmd_restructure::schema::TypeEntry>,
}

fn store<'a>(
    graph: &'a Graph,
    packed: &BTreeMap<String, &Vec<u8>>,
    location: &'a str,
    refs: &crate::restructure::entry::RefTables,
) -> Result<Store<'a>> {
    let name = graph
        .export
        .names
        .name(location)
        .context("FunctionalOption Location has no declared metadata identity")?;
    let (kind, owner, member) = if name.starts_with(&format!("{CONSTANT_KIND}.")) {
        (CONSTANT_KIND, location, None)
    } else if let Some((owner_name, member)) = name
        .rsplit_once(".Resource.")
        .filter(|(name, _)| name.starts_with(&format!("{}.", register::KIND)))
    {
        let owner = graph
            .compiler
            .index
            .uuid_of(owner_name)
            .context("FunctionalOption register resource has no declared owner")?;
        (register::KIND, owner, Some(member))
    } else {
        anyhow::bail!(
            "FunctionalOption Location is not a Constant or InformationRegister resource"
        );
    };
    ensure!(
        graph
            .facts
            .children
            .iter()
            .any(|(family, ids)| family == kind && ids.iter().any(|id| id == owner)),
        "FunctionalOption store owner is not declared"
    );
    graph.exact_descriptor(packed, kind, owner)?;
    let (_, xml) = graph.descriptor(owner)?;
    let document = MetadataXml::parse(xml)?;
    let object = document.object()?;
    let properties = if let Some(member) = member {
        let matching = object
            .child("ChildObjects")
            .context("FunctionalOption resource owner has no members")?
            .children_named("Resource")
            .filter(|resource| resource.attr("uuid") == Some(location))
            .collect::<Vec<_>>();
        let [resource] = matching.as_slice() else {
            anyhow::bail!("FunctionalOption register resource is missing or ambiguous")
        };
        let properties = resource
            .child("Properties")
            .context("FunctionalOption register resource has no properties")?;
        ensure!(
            properties.child_text("Name") == Some(member),
            "FunctionalOption resource name differs from its declared identity"
        );
        properties
    } else {
        object
            .child("Properties")
            .context("FunctionalOption Constant has no properties")?
    };
    let pattern = type_pattern(properties.child("Type"), &graph.compiler)?;
    let types = attribute_pattern_types(name, &pattern, refs)?;
    let columns = field_columns(&FieldEntry::new("Value", false, types.clone()))?;
    let one_boolean = matches!(columns.as_slice(), [column] if column.sql_type == SqlType::Boolean);
    ensure!(
        one_boolean,
        "FunctionalOption Location is not a Boolean store"
    );
    let full_name = graph
        .export
        .names
        .name(owner)
        .context("FunctionalOption store owner has no declared name")?
        .to_owned();
    Ok(Store {
        owner,
        kind,
        full_name,
        types,
    })
}

fn context(
    graph: &Graph,
    packed: &BTreeMap<String, &Vec<u8>>,
    names_tables: &[u8],
) -> Result<create::Context> {
    // A defined type can lower to one Boolean column. Bind its stored
    // declaration, including its generated identity, before RefTables can
    // collapse duplicate generated ids into one type-pattern lookup.
    let mut generated = BTreeMap::<&str, usize>::new();
    for entry in graph.compiler.index.generated_types.values() {
        *generated.entry(&entry.type_id).or_default() += 1;
    }
    for id in graph
        .facts
        .children
        .iter()
        .filter(|(kind, _)| kind == DEFINED_TYPE_KIND)
        .flat_map(|(_, ids)| ids)
    {
        let tree = graph.exact_descriptor(packed, DEFINED_TYPE_KIND, id)?;
        for ty in object_names(DEFINED_TYPE_KIND, &tree)?.types {
            ensure!(
                generated.get(ty.type_id.as_str()) == Some(&1)
                    && !uuid::Uuid::parse_str(&ty.type_id)?.is_nil(),
                "FunctionalOption store has an ambiguous defined-type identity"
            );
        }
    }
    let ids = std::iter::once(&graph.facts.uuid).chain(
        graph
            .facts
            .children
            .iter()
            .filter(|(kind, _)| {
                matches!(
                    kind.as_str(),
                    DEFINED_TYPE_KIND | crate::restructure::common::COMMON_ATTRIBUTE_KIND
                )
            })
            .flat_map(|(_, ids)| ids),
    );
    let objects = ids
        .map(|id| {
            Ok((
                id.clone(),
                packed
                    .get(id)
                    .context("FunctionalOption store type context descriptor missing")?
                    .to_vec(),
            ))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    create::context(&Inputs {
        root_row: packed
            .get(configuration_rows::ROOT)
            .context("FunctionalOption store root missing")?
            .to_vec(),
        objects,
        cache_rows: vec![(rows::NAMES_TABLES.to_owned(), names_tables.to_vec())],
        ..Default::default()
    })
}

pub(super) fn plan(
    previous: &Graph,
    effective: &Graph,
    old: &BTreeMap<String, &Vec<u8>>,
    new: &BTreeMap<String, &Vec<u8>>,
    locations: &BTreeSet<String>,
    inputs: &FunctionalOptionStoreInputs<'_>,
) -> Result<Vec<PhysicalTable>> {
    let names_text = inflate_complete_row(inputs.database_names)?;
    parse_row_strict(&names_text)?;
    let names = DbNames::parse(&names_text)?;
    let names_tables_text = inflate_complete_row(inputs.names_tables)?;
    parse_row_strict(&names_tables_text)?;
    let names_tables = NamesTables::parse(&names_tables_text)?;
    parse_row_strict(inputs.schema)?;
    let schema = DbSchema::parse(inputs.schema)?;
    let old_context = context(previous, old, inputs.names_tables)?;
    let new_context = context(effective, new, inputs.names_tables)?;
    let mut definitions = BTreeMap::<String, PhysicalTable>::new();
    for location in locations {
        let prior = store(previous, old, location, &old_context.refs)?;
        let next = store(effective, new, location, &new_context.refs)?;
        ensure!(
            prior.owner == next.owner
                && prior.kind == next.kind
                && prior.full_name == next.full_name
                && prior.types == next.types
                && inflate_complete_row(old[prior.owner])?
                    == inflate_complete_row(new[next.owner])?,
            "FunctionalOption physical store descriptor changed"
        );
        let (table_kind, field_kind) = if prior.kind == CONSTANT_KIND {
            (CONSTANT_TABLE_KIND, CONSTANT_VALUE_KIND)
        } else {
            (register::TABLE_KIND, ATTRIBUTE_FIELD_KIND)
        };
        let number = allocation(&names, prior.owner, table_kind)?;
        let field_number = allocation(&names, location, field_kind)?;
        if prior.kind == CONSTANT_KIND {
            ensure!(
                number.checked_add(1) == Some(field_number),
                "FunctionalOption Constant allocation is not its measured value field"
            );
        }
        let main = format!("{table_kind}{number}");
        let table_aliases = names_tables
            .entries
            .iter()
            .filter(|entry| {
                entry.a == 1
                    && entry.b == 0
                    && (entry.object.eq_ignore_ascii_case(prior.owner)
                        || entry.name == prior.full_name
                        || entry
                            .table
                            .as_ref()
                            .is_some_and(|table| table.sql.eq_ignore_ascii_case(&main)))
            })
            .collect::<Vec<_>>();
        let [entry] = table_aliases.as_slice() else {
            anyhow::bail!("FunctionalOption store NamesTables binding missing or ambiguous")
        };
        ensure!(
            entry.object == prior.owner
                && entry.name == prior.full_name
                && entry.table.as_ref().is_some_and(|table| table.sql == main
                    && table.number == number
                    && table.type_id == ibcmd_restructure::brace::NIL_UUID),
            "FunctionalOption store NamesTables binding differs"
        );
        let mut tables = vec![(main, number)];
        if prior.kind == register::KIND {
            for kind in [register::SLICE_FIRST_KIND, register::SLICE_LAST_KIND] {
                if names
                    .entries_of(prior.owner)
                    .any(|entry| entry.kind.eq_ignore_ascii_case(kind))
                {
                    let number = allocation(&names, prior.owner, kind)?;
                    tables.push((format!("{kind}{number}"), number));
                }
            }
        }
        let field_name = format!("{field_kind}{field_number}");
        for (table, number) in tables {
            let mut positions = Vec::new();
            for i in 0..schema.len() {
                if schema.name_at(i)?.eq_ignore_ascii_case(&table) {
                    positions.push(i);
                }
            }
            let [position] = positions.as_slice() else {
                anyhow::bail!("FunctionalOption published store relation is missing or ambiguous")
            };
            let view = schema.view(*position)?;
            ensure!(
                view.name() == table && view.is_object_table() && view.number()? == number,
                "FunctionalOption published store relation differs from its allocation"
            );
            let matches = view
                .fields()?
                .into_iter()
                .filter(|field| field.name.eq_ignore_ascii_case(&field_name))
                .collect::<Vec<_>>();
            let [field] = matches.as_slice() else {
                anyhow::bail!(
                    "FunctionalOption published store value field is missing or ambiguous"
                )
            };
            let one_boolean = matches!(field_columns(field)?.as_slice(),[column] if column.sql_type==SqlType::Boolean);
            ensure!(
                field.name == field_name
                    && !field.nullable
                    && field.types == prior.types
                    && one_boolean,
                "FunctionalOption published store value field differs from the Boolean pattern"
            );
            for definition in physical_tables(&view)? {
                let key = definition.name.to_ascii_lowercase();
                ensure!(
                    definitions
                        .get(&key)
                        .is_none_or(|before| before == &definition),
                    "FunctionalOption store physical definition is ambiguous"
                );
                definitions.insert(key, definition);
            }
        }
    }
    ensure!(
        !definitions.is_empty(),
        "FunctionalOption membership/Location lacks a physical store"
    );
    Ok(definitions.into_values().collect())
}
