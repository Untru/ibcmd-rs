//! ExternalDataSource child descriptors (`Cube`, `Table`, `DimensionTable`):
//! native row -> Designer XML.
//!
//! The schema and IR codecs own the body layout, identities and field lists.
//! This adapter binds nested owner paths and checks retained descriptors.

use std::collections::HashMap;

use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::{ObjectKind, basic_db_object::DbCollectionKind};
use ibcmd_ir::{
    db_object_codec::{DbObjectWireSpec, db_wire_spec, decode_db_object_names, read_collections},
    ir::IrObject,
};
use ibcmd_schema::external_data_source_children as schema;

use super::brace::{Brace, parse_row};
use super::export::values::{Header, header};
use super::export::{ExportContext, GeneratedTypeName, NameIndex, ObjectNames, atom, item, list};
use super::xml::Element;

/// The owner payload of a child descriptor: `{<code>,<header>,<types...>,...}`.
struct Row<'a> {
    root: &'a [Brace],
    payload: &'a [Brace],
    spec: &'static DbObjectWireSpec,
}

fn child_spec(payload: &[Brace]) -> Option<&'static DbObjectWireSpec> {
    let tag = payload.first()?.as_atom()?;
    [
        ObjectKind::ExternalDataSourceCube,
        ObjectKind::ExternalDataSourceCubeDimensionTable,
        ObjectKind::ExternalDataSourceTable,
    ]
    .into_iter()
    .filter_map(db_wire_spec)
    .find(|spec| {
        spec.owner_revisions
            .iter()
            .any(|rev| rev.arity == payload.len() && rev.revision_tag == tag)
    })
}

impl<'a> Row<'a> {
    fn recognize(row: &'a Brace) -> Result<Self> {
        let root = list(row)?;
        if atom(item(root, 0)?)? != "1" {
            bail!("not an EDS descriptor row");
        }
        let payload = list(item(root, 1)?)?;
        let spec = child_spec(payload).ok_or_else(|| anyhow!("unknown EDS child body layout"))?;
        Ok(Self {
            root,
            payload,
            spec,
        })
    }

    fn parse(row: &'a Brace, kind: &str) -> Result<Self> {
        let parsed = Self::recognize(row)?;
        if parsed.spec.kind.xml_name() != kind {
            bail!("{kind}: unexpected body layout");
        }
        Ok(parsed)
    }

    fn header(&self) -> Result<Header> {
        let wrapper = list(item(self.payload, 1)?)?;
        header(item(wrapper, 1)?)
    }

    // Generic IR readers accept extra collections. Reject them for EDS
    // before projecting names or publishing a descriptor.
    fn check_collection_classes(&self) -> Result<()> {
        for node in self.root.iter().skip(schema::ROW_COLLECTIONS_START) {
            let id = list(node)?
                .first()
                .and_then(Brace::as_atom)
                .ok_or_else(|| anyhow!("missing EDS child collection class"))?;
            if !self
                .spec
                .collections
                .iter()
                .any(|entry| entry.class_uuid == id)
            {
                bail!("unknown {id} child collection");
            }
        }
        Ok(())
    }

    fn collections(&self) -> Result<HashMap<&'a str, &'a [Brace]>> {
        self.check_collection_classes()?;
        read_collections(self.root, self.spec.kind.xml_name())
    }

    fn items(&self, collection: &str) -> Result<&'a [Brace]> {
        self.collections()?
            .get(collection)
            .copied()
            .ok_or_else(|| anyhow!("no {collection} collection"))
    }
}

/// The path segments of an EDS child: root, cube and (for a dimension table)
/// the dimension-table name.
struct Path {
    root: String,
    cube: Option<String>,
    table: Option<String>,
    dimension: Option<String>,
}

impl Path {
    fn from_full(kind: &str, full: &str) -> Result<Self> {
        let parts = full.split('.').collect::<Vec<_>>();
        let expected = match kind {
            schema::CUBE_KIND => 4,
            schema::TABLE_KIND => 4,
            schema::DIMENSION_TABLE_KIND => 6,
            other => bail!("unknown EDS child kind {other}"),
        };
        if parts.len() != expected || parts.first().copied() != Some("ExternalDataSource") {
            bail!("{kind}: unexpected full name {full}");
        }
        Ok(match kind {
            schema::CUBE_KIND => Self {
                root: parts[1].to_string(),
                cube: Some(parts[3].to_string()),
                table: None,
                dimension: None,
            },
            schema::TABLE_KIND => Self {
                root: parts[1].to_string(),
                cube: None,
                table: Some(parts[3].to_string()),
                dimension: None,
            },
            schema::DIMENSION_TABLE_KIND => {
                if parts[2] != schema::CUBE_KIND || parts[4] != schema::DIMENSION_TABLE_KIND {
                    bail!("{kind}: unexpected full name {full}");
                }
                Self {
                    root: parts[1].to_string(),
                    cube: Some(parts[3].to_string()),
                    table: None,
                    dimension: Some(parts[5].to_string()),
                }
            }
            _ => unreachable!(),
        })
    }

    fn generated_name(&self, kind: &str, stem: &str) -> Result<String> {
        Ok(match kind {
            schema::CUBE_KIND => format!(
                "{stem}.{}.{}",
                self.root,
                self.cube.as_deref().ok_or_else(|| anyhow!("cube name"))?
            ),
            schema::TABLE_KIND => format!(
                "{stem}.{}.{}",
                self.root,
                self.table.as_deref().ok_or_else(|| anyhow!("table name"))?
            ),
            schema::DIMENSION_TABLE_KIND => format!(
                "{stem}.{}.{}.{}",
                self.root,
                self.cube.as_deref().ok_or_else(|| anyhow!("cube name"))?,
                self.dimension
                    .as_deref()
                    .ok_or_else(|| anyhow!("dimension-table name"))?
            ),
            other => bail!("unknown EDS child kind {other}"),
        })
    }
}

fn full_name(names: &NameIndex, uuid: &str) -> Result<String> {
    names
        .name(uuid)
        .map(str::to_string)
        .ok_or_else(|| anyhow!("no name for EDS child {uuid}"))
}

/// Decode one child row into its XML element.
#[doc(hidden)]
pub fn decode_row(kind: &str, row: &Brace, context: &ExportContext) -> Result<Element> {
    let parsed = Row::parse(row, kind)?;
    let head = parsed.header()?;
    let full = full_name(&context.names, &head.uuid)?;
    Path::from_full(kind, &full)?;
    parsed.check_collection_classes()?;
    super::ir_codec::export_element(super::ir_codec::IrCodec::Db(parsed.spec.kind), row, context)
}

/// Reconstruct one retained child from its full typed projection and compare
/// its complete AST. The original dimension field pair stays tied to this
/// stored descriptor. The caller verifies the closed owner graph.
#[doc(hidden)]
pub fn verify_staged_child(
    kind: &str,
    path: &std::path::Path,
    stored: &Brace,
    export: &ExportContext,
    context: &super::DescriptorContext,
) -> Result<()> {
    use super::external_data_source_children_compile as inverse;
    if export.version != context.version
        || export.compat != super::objects::parts::compatibility(context)
    {
        bail!("retained external-source child context differs from the decoded profile");
    }
    let element = decode_row(kind, stored, export)?;
    let object = super::ObjectXml {
        element: &element,
        kind,
        uuid: Element::attr(&element, "uuid")
            .ok_or_else(|| anyhow!("missing retained external-source child UUID"))?
            .to_owned(),
        name: Element::child(&element, schema::XML_PROPERTIES)
            .and_then(|properties| properties.child_text("Name"))
            .ok_or_else(|| anyhow!("missing retained external-source child name"))?
            .to_owned(),
        path,
    };
    let xml = super::export::write_document(&element, &export.version);
    let reconstructed = match kind {
        schema::TABLE_KIND => inverse::compile_table(&object, xml.as_bytes(), context, export)?,
        schema::CUBE_KIND => inverse::compile_cube(&object, xml.as_bytes(), context, export)?,
        schema::DIMENSION_TABLE_KIND => inverse::compile_dimension_table(
            &object,
            xml.as_bytes(),
            context,
            export,
            dimension_table_builtin_field_ids_from_row(stored)?,
        )?,
        _ => bail!("unrepresented staged external-source child kind {kind}"),
    };
    if reconstructed != *stored {
        bail!("stored {kind} differs from the complete staged EDS child projection");
    }
    Ok(())
}

/// Reconstruct a selected existing Table against the caller's closed source
/// graph, keeping the complete retained descriptor except for one tail Field.
#[doc(hidden)]
pub fn compile_retained_table_field(
    path: &std::path::Path,
    original: &[u8],
    stored: &Brace,
    export: &ExportContext,
    context: &super::DescriptorContext,
) -> Result<Option<(RetainedTableFieldChange, Brace)>> {
    use super::xml::MetadataXml;

    let document = MetadataXml::parse(original)?;
    anyhow::ensure!(
        document.version() == Some(&export.version)
            && context.version == export.version
            && export.compat == super::objects::parts::compatibility(context),
        "selected EDS Table XML dialect differs from the retained profile"
    );
    let entry = document.object()?;
    let table = Row::parse(stored, schema::TABLE_KIND)?.header()?;
    anyhow::ensure!(
        entry.name == schema::TABLE_KIND
            && Element::attr(entry, "uuid") == Some(&table.uuid)
            && Element::child(entry, schema::XML_PROPERTIES)
                .and_then(|properties| properties.child_text("Name"))
                == Some(&table.name),
        "selected EDS Table source identity differs from the retained descriptor"
    );
    let object = super::ObjectXml {
        element: entry,
        kind: schema::TABLE_KIND,
        uuid: table.uuid.clone(),
        name: table.name,
        path,
    };
    let compiled = super::external_data_source_children_compile::compile_table(
        &object, original, context, export,
    )?;
    if compiled == *stored {
        return Ok(None);
    }
    let field = retained_table_field_change(stored, &compiled, &table.uuid)?
        .ok_or_else(|| anyhow!("selected EDS Table is not one measured retained Field change"))?;
    Ok(Some((field, compiled)))
}

/// Separately stored forms and templates have their own name index entries.
#[doc(hidden)]
pub fn owned_source_members(kind: &str, text: &str) -> Result<Vec<(&'static str, String)>> {
    owned_source_members_from_row(kind, &parse_row(text.as_bytes())?)
}

#[doc(hidden)]
pub fn owned_source_members_from_row(
    kind: &str,
    row: &Brace,
) -> Result<Vec<(&'static str, String)>> {
    let parsed = Row::parse(row, kind)?;
    let stored = parsed.collections()?;
    let mut members = Vec::new();
    for collection in parsed.spec.collections {
        if matches!(
            collection.kind,
            DbCollectionKind::Forms(_) | DbCollectionKind::Templates
        ) && let Some(&entries) = stored.get(collection.class_uuid)
        {
            for member in entries {
                members.push((collection.xml_tag, atom(member)?.to_string()));
            }
        }
    }
    Ok(members)
}

/// The name index contribution of an owned child row.
#[doc(hidden)]
pub fn owned_names(kind: &str, row: &Brace, owner: &str) -> Result<ObjectNames> {
    let parsed = Row::parse(row, kind)?;
    let head = parsed.header()?;
    if owner.is_empty() {
        bail!("{kind}: owner is required for names");
    }
    let full_name = format!("{owner}.{kind}.{}", head.name);
    let path = Path::from_full(kind, &full_name)?;
    parsed.check_collection_classes()?;
    let object = decode_db_object_names(row, parsed.spec)?;
    let mut types = Vec::new();
    for category in parsed.spec.produced_types {
        let generated = object
            .generated_type(category.category)
            .ok_or_else(|| anyhow!("missing {kind} type {}", category.category))?;
        types.push(GeneratedTypeName {
            name: path.generated_name(kind, category.designer_type_prefix)?,
            category: generated.category.clone(),
            type_id: generated.type_id.clone(),
            value_id: generated.value_id.clone(),
        });
    }
    let children = inline_children(&object, &full_name);
    // Built-in member and parent fields have headers but no XML declarations.
    let unnamed_children = if kind == schema::DIMENSION_TABLE_KIND {
        dimension_table_builtin_field_ids_from_row(row)?.to_vec()
    } else {
        Vec::new()
    };
    Ok(ObjectNames {
        type_definition: None,
        uuid: head.uuid,
        full_name,
        children,
        unnamed_children,
        command_ids: ObjectNames::command_ids(&object),
        types,
        string_types: Vec::new(),
    })
}

/// Recognize the encoded Table family before resolving its declared EDS
/// owner. Publication must still bind the complete owner graph.
#[doc(hidden)]
pub fn is_retained_table_descriptor(stored: &Brace, table: &str) -> bool {
    let Ok(row) = Row::parse(stored, schema::TABLE_KIND) else {
        return false;
    };
    row.header().is_ok_and(|header| header.uuid == table)
        && row.collections().is_ok_and(|entries| {
            entries.contains_key(schema::TABLE_FORMS_COLLECTION)
                && entries.contains_key(schema::FIELDS_COLLECTION)
        })
}

/// Direction and identity of a single change at the end of the field list.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetainedTableFieldChange {
    Append(uuid::Uuid),
    Remove(uuid::Uuid),
}

impl RetainedTableFieldChange {
    pub fn field(self) -> uuid::Uuid {
        match self {
            Self::Append(id) | Self::Remove(id) => id,
        }
    }
}

/// Verify one appended or removed tail member with all prior tokens retained.
/// The caller binds the field type, enclosing owner and service preimages.
#[doc(hidden)]
pub fn retained_table_field_change(
    before: &Brace,
    after: &Brace,
    table: &str,
) -> Result<Option<RetainedTableFieldChange>> {
    if let Some(field) = appended_table_field(before, after, table)? {
        return Ok(Some(RetainedTableFieldChange::Append(field)));
    }
    if let Some(field) = appended_table_field(after, before, table)?
        && !Row::parse(after, schema::TABLE_KIND)?
            .items(schema::FIELDS_COLLECTION)?
            .is_empty()
    {
        return Ok(Some(RetainedTableFieldChange::Remove(field)));
    }
    Ok(None)
}

fn appended_table_field(before: &Brace, after: &Brace, table: &str) -> Result<Option<uuid::Uuid>> {
    let old = Row::parse(before, schema::TABLE_KIND)?;
    let new = Row::parse(after, schema::TABLE_KIND)?;
    anyhow::ensure!(
        old.header()?.uuid == table && new.header()?.uuid == table,
        "EDS Table identity differs from declared row"
    );
    let (Some(prior), Some(next)) = (
        old.collections()?.get(schema::FIELDS_COLLECTION).copied(),
        new.collections()?.get(schema::FIELDS_COLLECTION).copied(),
    ) else {
        return Ok(None);
    };
    if next.len().checked_sub(1) != Some(prior.len()) || !next.starts_with(prior) {
        return Ok(None);
    }

    let at = old.root[schema::ROW_COLLECTIONS_START..]
        .iter()
        .position(|entry| {
            entry
                .as_list()
                .and_then(|members| members.first())
                .and_then(Brace::as_atom)
                == Some(schema::FIELDS_COLLECTION)
        })
        .map(|offset| offset + schema::ROW_COLLECTIONS_START)
        .ok_or_else(|| anyhow!("bound EDS Table field collection is absent"))?;
    let same_non_field_tokens = old.root.len() == new.root.len()
        && old.root[..at] == new.root[..at]
        && old.root[at + 1..] == new.root[at + 1..]
        && new.root[at]
            .as_list()
            .and_then(|members| members.first())
            .and_then(Brace::as_atom)
            == Some(schema::FIELDS_COLLECTION);
    if !same_non_field_tokens {
        return Ok(None);
    }

    // This comparison covers only the field collection, never inline commands.
    let mut object = decode_db_object_names(after, new.spec)?;
    object
        .children
        .retain(|child| child.kind == ObjectKind::ExternalDataSourceField);
    let members = inline_children(&object, table);
    anyhow::ensure!(
        members.len() == next.len(),
        "EDS Table field census differs"
    );
    let table = uuid::Uuid::parse_str(table)?;
    let mut names = std::collections::BTreeSet::new();
    let mut identities = std::collections::BTreeSet::new();
    let mut added = None;
    for (index, (name, id)) in members.iter().enumerate() {
        let id = uuid::Uuid::parse_str(id)?;
        anyhow::ensure!(
            !id.is_nil()
                && id != table
                && identities.insert(id)
                && names.insert(name.to_lowercase()),
            "duplicate or invalid EDS Table field identity or name"
        );
        if index == prior.len() {
            added = Some(id);
        }
    }
    Ok(added)
}

/// Classify a coherent reissue of the two held DimensionTable hidden field
/// identities. Every other descriptor token participates in the comparison.
pub fn dimension_builtin_regeneration(before: &Brace, after: &Brace, owner: &str) -> Result<bool> {
    fn normalized(tree: &Brace, owner: &str) -> Result<(Brace, [uuid::Uuid; 2])> {
        let row = Row::parse(tree, schema::DIMENSION_TABLE_KIND)?;
        anyhow::ensure!(
            row.header()?.uuid == owner,
            "DimensionTable identity differs from its bound row"
        );
        row.collections()?;
        let [member, parent] = dimension_table_builtin_field_ids_from_row(tree)?;
        let ids = [
            uuid::Uuid::parse_str(&member)?,
            uuid::Uuid::parse_str(&parent)?,
        ];
        anyhow::ensure!(
            ids[0] != ids[1] && ids.iter().all(|id| id.get_version_num() == 4),
            "invalid DimensionTable generated field identities"
        );
        let typed_ref = |id| {
            Brace::List(vec![
                Brace::num(0),
                Brace::num(1),
                super::types::metadata_ref_uuid(id),
            ])
        };
        anyhow::ensure!(
            row.payload.get(schema::DIMENSION_MEMBER_TYPED_REF_SLOT) == Some(&typed_ref(&member))
                && row.payload.get(schema::DIMENSION_PARENT_FIELD_REF_SLOT)
                    == Some(&Brace::uuid(&parent)),
            "DimensionTable hidden field references do not bind the declared fields"
        );

        fn replace_owned_identity(node: &mut Brace, identity: &str) -> usize {
            if node.as_atom() == Some(identity) {
                *node = Brace::nil_uuid();
                1
            } else if let Some(children) = node.as_list_mut() {
                children
                    .iter_mut()
                    .map(|child| replace_owned_identity(child, identity))
                    .sum()
            } else {
                0
            }
        }

        let mut result = tree.clone();
        let Some([_, body, ..]) = result.as_list_mut().map(Vec::as_mut_slice) else {
            bail!("DimensionTable has no mutable payload");
        };
        let body = body
            .as_list_mut()
            .ok_or_else(|| anyhow!("invalid mutable DimensionTable body"))?;
        body[schema::DIMENSION_MEMBER_TYPED_REF_SLOT] =
            typed_ref(ibcmd_restructure::brace::NIL_UUID);
        body[schema::DIMENSION_PARENT_FIELD_REF_SLOT] = Brace::nil_uuid();
        for (slot, id) in [
            (schema::DIMENSION_MEMBER_FIELD_SLOT, member),
            (schema::DIMENSION_PARENT_FIELD_SLOT, parent),
        ] {
            anyhow::ensure!(
                replace_owned_identity(&mut body[slot], &id) == 1,
                "unrepresented use of DimensionTable hidden field identity in its field payload"
            );
        }
        Ok((result, ids))
    }

    let (old, old_ids) = normalized(before, owner)?;
    let (new, new_ids) = normalized(after, owner)?;
    Ok(old == new && old_ids.iter().all(|id| !new_ids.contains(id)))
}

/// IDs of the two built-in fields stored inside a dimension table payload.
#[doc(hidden)]
pub fn dimension_table_builtin_field_ids(text: &str) -> Result<[String; 2]> {
    dimension_table_builtin_field_ids_from_row(&parse_row(text.as_bytes())?)
}

#[doc(hidden)]
pub fn dimension_table_builtin_field_ids_from_row(stored: &Brace) -> Result<[String; 2]> {
    let row = Row::parse(stored, schema::DIMENSION_TABLE_KIND)?;
    let field_id = |slot| -> Result<String> {
        let wrapper = list(item(row.payload, slot)?)?;
        let field = list(item(wrapper, 0)?)?;
        let record = list(item(field, 1)?)?;
        let typed = list(item(record, 1)?)?;
        Ok(header(item(typed, 1)?)?.uuid)
    };
    Ok([
        field_id(schema::DIMENSION_MEMBER_FIELD_SLOT)?,
        field_id(schema::DIMENSION_PARENT_FIELD_SLOT)?,
    ])
}

// Include every inline collection decoded by the owner schema.
fn inline_children(object: &IrObject, full_name: &str) -> Vec<(String, String)> {
    object
        .children
        .iter()
        .map(|child| {
            (
                format!("{full_name}.{}.{}", child.kind.xml_name(), child.name()),
                child.uuid.clone(),
            )
        })
        .collect()
}

/// The cube and table UUIDs a root ExternalDataSource row lists.
#[doc(hidden)]
pub fn root_children(text: &str) -> Result<(Vec<String>, Vec<String>)> {
    root_children_from_row(&parse_row(text.as_bytes())?)
}

#[doc(hidden)]
pub fn root_children_from_row(row: &Brace) -> Result<(Vec<String>, Vec<String>)> {
    let mut cubes = Vec::new();
    let mut tables = Vec::new();
    for child in super::external_data_source::decode_owner(row)?.owned_refs {
        match child.kind {
            ObjectKind::ExternalDataSourceCube => cubes.push(child.uuid),
            ObjectKind::ExternalDataSourceTable => tables.push(child.uuid),
            other => bail!("unexpected EDS child {other:?}"),
        }
    }
    Ok((cubes, tables))
}

/// The dimension-table UUIDs a Cube row lists.
#[doc(hidden)]
pub fn dimension_table_refs(text: &str) -> Result<Vec<String>> {
    dimension_table_refs_from_row(&parse_row(text.as_bytes())?)
}

#[doc(hidden)]
pub fn dimension_table_refs_from_row(row: &Brace) -> Result<Vec<String>> {
    let parsed = Row::parse(row, schema::CUBE_KIND)?;
    parsed
        .items(schema::CUBE_DIMENSION_TABLES_COLLECTION)?
        .iter()
        .map(|member| Ok(atom(member)?.to_string()))
        .collect()
}

/// Recognise a child descriptor by its measured body layout. `None` is not an
/// error: the caller keeps its previous fallbacks.
#[doc(hidden)]
pub fn family(text: &str, uuid: &str) -> Option<(&'static str, &'static str)> {
    family_from_row(&parse_row(text.as_bytes()).ok()?, uuid)
}

#[doc(hidden)]
pub fn family_from_row(row: &Brace, uuid: &str) -> Option<(&'static str, &'static str)> {
    let parsed = Row::recognize(row).ok()?;
    let kind = parsed.spec.kind.xml_name();
    if parsed.header().ok()?.uuid != uuid {
        return None;
    }
    Some((kind, schema::collection(kind)))
}

/// Whether the row has a measured EDS-child body shape but failed `family`.
/// The caller refuses it instead of letting it fall into `IntegrationService`.
#[doc(hidden)]
pub fn looks_like_eds_child(text: &str) -> bool {
    parse_row(text.as_bytes()).is_ok_and(|row| looks_like_eds_child_row(&row))
}

#[doc(hidden)]
pub fn looks_like_eds_child_row(row: &Brace) -> bool {
    let Ok(root) = list(row) else {
        return false;
    };
    let Ok(payload) = item(root, 1) else {
        return false;
    };
    payload.as_list().and_then(child_spec).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_table_recognition_requires_its_schema_owned_collections_and_bound_uuid()
    -> Result<()> {
        let mut table = parse_row(include_bytes!(
            "../../../../tests/fixtures/eds-matrix/table.txt"
        ))?;
        let id = Row::parse(&table, schema::TABLE_KIND)?.header()?.uuid;
        assert!(is_retained_table_descriptor(&table, &id));
        assert!(!is_retained_table_descriptor(
            &table,
            &uuid::Uuid::new_v4().to_string()
        ));
        let forms = table.as_list_mut().unwrap()[schema::ROW_COLLECTIONS_START..]
            .iter_mut()
            .filter_map(Brace::as_list_mut)
            .find(|members| {
                members.first().and_then(Brace::as_atom) == Some(schema::TABLE_FORMS_COLLECTION)
            })
            .unwrap();
        forms[0] = Brace::atom(schema::DIMENSION_TABLE_FORMS_COLLECTION);
        assert!(!is_retained_table_descriptor(&table, &id));
        Ok(())
    }

    #[test]
    fn table_append_preserves_the_complete_old_descriptor_and_owns_one_new_identity() -> Result<()>
    {
        // The verified compact Table fixture uses an ordinary metadata header.
        const IDENTITY: usize = 1;
        const IDENTITY_UUID: usize = 2;
        const NAME: usize = 2;
        const COMMENT: usize = 4;
        use uuid::Uuid;

        fn field_header(field: &mut Brace) -> &mut Vec<Brace> {
            let mut node = field;
            for slot in [0, 1, 1, 1] {
                node = &mut node.as_list_mut().unwrap()[slot];
            }
            node.as_list_mut().unwrap()
        }

        let before = parse_row(include_bytes!(
            "../../../../tests/fixtures/eds-matrix/table.txt"
        ))?;
        let table = Row::parse(&before, schema::TABLE_KIND)?.header()?.uuid;
        let collection = list(&before)?
            .iter()
            .enumerate()
            .skip(schema::ROW_COLLECTIONS_START)
            .find(|(_, entry)| {
                entry.as_list().is_some_and(|values| {
                    values.first().and_then(Brace::as_atom) == Some(schema::FIELDS_COLLECTION)
                })
            })
            .ok_or_else(|| anyhow!("fixture Table has no field collection"))?
            .0;
        let mut after = before.clone();
        let fields = after.as_list_mut().unwrap()[collection]
            .as_list_mut()
            .unwrap();
        let mut added = fields[schema::COLLECTION_ITEMS_START].clone();
        let header = field_header(&mut added);
        let id = Uuid::new_v4();
        header[IDENTITY].as_list_mut().unwrap()[IDENTITY_UUID] = Brace::uuid(&id.to_string());
        header[NAME] = Brace::str("Appended");
        fields.push(added);
        fields[schema::COLLECTION_COUNT_SLOT] =
            Brace::atom(fields.len() - schema::COLLECTION_ITEMS_START);
        assert_eq!(appended_table_field(&before, &after, &table)?, Some(id));
        assert_eq!(
            retained_table_field_change(&before, &after, &table)?,
            Some(RetainedTableFieldChange::Append(id))
        );
        assert_eq!(
            retained_table_field_change(&after, &before, &table)?,
            Some(RetainedTableFieldChange::Remove(id))
        );

        let mut altered = after.clone();
        let fields = altered.as_list_mut().unwrap()[collection]
            .as_list_mut()
            .unwrap();
        field_header(&mut fields[schema::COLLECTION_ITEMS_START])[COMMENT] =
            Brace::str("Changed state before append");
        assert_eq!(appended_table_field(&before, &altered, &table)?, None);
        assert_eq!(appended_table_field(&after, &before, &table)?, None);
        assert_eq!(
            retained_table_field_change(&altered, &before, &table)?,
            None
        );
        assert!(appended_table_field(&before, &after, &Uuid::new_v4().to_string()).is_err());

        let mut empty = before.clone();
        let fields = empty.as_list_mut().unwrap()[collection]
            .as_list_mut()
            .unwrap();
        fields.truncate(schema::COLLECTION_ITEMS_START);
        fields[schema::COLLECTION_COUNT_SLOT] = Brace::atom(0);
        assert_eq!(retained_table_field_change(&before, &empty, &table)?, None);
        assert_eq!(retained_table_field_change(&after, &empty, &table)?, None);

        let mut aliased = after;
        let fields = aliased.as_list_mut().unwrap()[collection]
            .as_list_mut()
            .unwrap();
        let previous = fields[schema::COLLECTION_ITEMS_START].clone();
        let mut previous = previous;
        let prior_identity = field_header(&mut previous)[IDENTITY].clone();
        field_header(fields.last_mut().unwrap())[IDENTITY] = prior_identity;
        assert!(appended_table_field(&before, &aliased, &table).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "requires the independently captured compact child descriptors on both profiles"]
    fn captured_children_reconstruct_with_the_held_dimension_fields() -> Result<()> {
        let captures = std::env::var_os("IBCMD_TEST_EDS_CHILDREN_CAPTURE")
            .ok_or_else(|| anyhow!("missing compact child fixture path"))?;
        reconstruct_children(Some(std::path::Path::new(&captures)))
    }

    #[test]
    fn external_data_source_matrix_reconstructs_both_profiles() -> Result<()> {
        reconstruct_children(None)
    }

    fn reconstruct_children(captures: Option<&std::path::Path>) -> Result<()> {
        use super::super::{DescriptorContext, export::write_document, external_data_source};
        use super::super::{objects::parts::Compat, root::ConfigurationShape};
        use std::{path::PathBuf, sync::Arc};

        for (profile, dialect, compat, shape, fixture_folder) in [
            (
                "27",
                "2.20",
                Compat(8, 3, 27),
                ConfigurationShape::V68,
                "empty-xml-8.3.27",
            ),
            (
                "85",
                "2.21",
                Compat(8, 5, 1),
                ConfigurationShape::V76,
                "empty-xml-8.5.1",
            ),
        ] {
            let read = |part: &str| -> Result<Brace> {
                let file = match captures {
                    Some(dir) => dir.join(profile).join(format!("eds-{part}.row")),
                    None => PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("../../tests/fixtures/eds-matrix")
                        .join(format!("{part}.txt")),
                };
                let bytes = std::fs::read(file)?;
                ibcmd_restructure::brace::parse_row_strict(&bytes)
            };
            let root = read("root")?;
            let table = read("table")?;
            let cube = read("cube")?;
            let dimension = read("dimension")?;

            let root_names = external_data_source::names(&root)?;
            let table_names = owned_names(schema::TABLE_KIND, &table, &root_names.full_name)?;
            let cube_names = owned_names(schema::CUBE_KIND, &cube, &root_names.full_name)?;
            let dimension_names = owned_names(
                schema::DIMENSION_TABLE_KIND,
                &dimension,
                &cube_names.full_name,
            )?;
            let mut names = NameIndex::default();
            for identities in [&root_names, &table_names, &cube_names, &dimension_names] {
                names.add(identities);
            }
            let export = ExportContext {
                names,
                version: dialect.into(),
                compat,
            };

            fn short_name(names: &ObjectNames) -> &str {
                names.full_name.rsplit('.').next().unwrap()
            }
            let virtual_root = PathBuf::from("compact-retained-eds-graph");
            let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/file-infobase")
                .join(fixture_folder);
            let eds_dir = virtual_root.join(ibcmd_schema::external_data_source::COLLECTION);
            let eds_name = short_name(&root_names);
            let owner_dir = eds_dir.join(eds_name);
            let cube_dir = owner_dir.join(schema::CUBE_COLLECTION);
            let cube_name = short_name(&cube_names);
            let dimension_path = cube_dir
                .join(cube_name)
                .join(schema::DIMENSION_TABLE_COLLECTION)
                .join(format!("{}.xml", short_name(&dimension_names)));
            let children = [
                (
                    schema::TABLE_KIND,
                    owner_dir
                        .join(schema::TABLE_COLLECTION)
                        .join(format!("{}.xml", short_name(&table_names))),
                    &table,
                ),
                (
                    schema::CUBE_KIND,
                    cube_dir.join(format!("{cube_name}.xml")),
                    &cube,
                ),
                (
                    schema::DIMENSION_TABLE_KIND,
                    dimension_path.clone(),
                    &dimension,
                ),
            ];
            let root_xml = external_data_source::decode(&root, &export.names)?;
            let mut files = vec![
                (
                    virtual_root.join("Configuration.xml"),
                    Arc::new(std::fs::read(fixtures.join("Configuration.xml"))?),
                ),
                (
                    eds_dir.join(format!("{eds_name}.xml")),
                    Arc::new(write_document(&root_xml, dialect).into_bytes()),
                ),
            ];
            for (kind, path, stored) in &children {
                let element = decode_row(kind, stored, &export)?;
                files.push((
                    path.clone(),
                    Arc::new(write_document(&element, dialect).into_bytes()),
                ));
            }
            let context =
                DescriptorContext::with_closed_files(&virtual_root, dialect, &files, shape)?;
            // The initial import has no stored row from which the generic
            // descriptor writer could infer the hidden member/parent IDs.
            let ids =
                dimension_table_builtin_field_ids(&super::super::brace::serialize(&dimension))?;
            let initial = super::super::compile_initial_external_source(
                schema::DIMENSION_TABLE_KIND,
                &dimension_path,
                &files[4].1,
                &context,
                Some(ids),
            )?;
            assert_eq!(super::super::brace::parse_row(&initial)?, dimension);
            let (source_path, source) = &files[1];
            let canonical = external_data_source::validate_initial_graph(source, dialect)?;
            let root_object = super::super::ObjectXml {
                element: &root_xml,
                kind: ibcmd_schema::external_data_source::KIND,
                uuid: root_names.uuid.clone(),
                name: eds_name.to_string(),
                path: source_path,
            };
            let rebuilt =
                external_data_source::compile_admitted(&root_object, &canonical, &context)?;
            assert!(rebuilt == root, "{profile}: external source graph changed");
            for (kind, path, stored) in &children {
                verify_staged_child(kind, path, stored, &export, &context)
                    .map_err(|error| anyhow!("{profile} {kind}: {error:#}"))?;
            }

            let mut changed_dimension = dimension.clone();
            let Brace::List(outer) = &mut changed_dimension else {
                unreachable!()
            };
            let Brace::List(payload) = &mut outer[1] else {
                unreachable!()
            };
            payload[schema::DIMENSION_PARENT_FIELD_REF_SLOT] =
                Brace::uuid(&uuid::Uuid::from_u128(1).to_string());
            assert!(
                verify_staged_child(
                    schema::DIMENSION_TABLE_KIND,
                    &dimension_path,
                    &changed_dimension,
                    &export,
                    &context,
                )
                .is_err(),
                "changed hidden parent field reference must be refused",
            );
        }
        Ok(())
    }

    // ServiceDesk 3.10.28 / 8.5.1.1529 row, independently documented by
    // `feat/rea-form-property-inventory-20261022`
    // (`docs/evidence/rea-external-data-source-20261022/README.md`). It has
    // non-empty KeyFields/InputByString and both N and S field types.
    const ROW: &str =
        include_str!("../../../../tests/fixtures/eds-branch/external_data_source_table_row.txt");

    #[test]
    fn branch_table_row_field_types_are_n_and_s() {
        let row = parse_row(ROW.as_bytes()).unwrap();
        let parsed = Row::parse(&row, schema::TABLE_KIND).unwrap();
        let mut patterns = Vec::new();
        for entry in parsed.items(schema::FIELDS_COLLECTION).unwrap() {
            let wrapper = list(entry).unwrap();
            let record = list(item(wrapper, 0).unwrap()).unwrap();
            let body = item(record, 1).unwrap();
            let typed = list(item(list(body).unwrap(), 1).unwrap()).unwrap();
            let pattern = list(item(typed, 2).unwrap()).unwrap();
            patterns.push(
                pattern[1].as_list().unwrap()[0]
                    .as_str()
                    .unwrap()
                    .to_string(),
            );
        }
        assert_eq!(patterns, ["N", "S"]);
    }
}

#[cfg(test)]
mod eds_guard_regressions {
    use super::*;
    const TABLE: &[u8] =
        include_bytes!("../../../../tests/fixtures/eds-branch/external_data_source_table_row.txt");

    fn export_context() -> ExportContext {
        ExportContext {
            names: NameIndex::default(),
            version: "2.20".to_string(),
            compat: super::super::objects::parts::Compat(8, 3, 27),
        }
    }

    #[test]
    fn external_data_source_matrix_matches_designer() -> Result<()> {
        use super::super::{export::write_document, external_data_source as eds};
        let mut context = export_context();
        let root = parse_row(include_bytes!(
            "../../../../tests/fixtures/eds-matrix/root.txt"
        ))?;
        let cube = parse_row(include_bytes!(
            "../../../../tests/fixtures/eds-matrix/cube.txt"
        ))?;
        let table = parse_row(include_bytes!(
            "../../../../tests/fixtures/eds-matrix/table.txt"
        ))?;
        let dimension = parse_row(include_bytes!(
            "../../../../tests/fixtures/eds-matrix/dimension.txt"
        ))?;
        let root_names = eds::names(&root)?;
        let cube_names = owned_names(schema::CUBE_KIND, &cube, &root_names.full_name)?;
        let table_names = owned_names(schema::TABLE_KIND, &table, &root_names.full_name)?;
        let dim_names = owned_names(
            schema::DIMENSION_TABLE_KIND,
            &dimension,
            &cube_names.full_name,
        )?;
        for names in [&root_names, &cube_names, &table_names, &dim_names] {
            context.names.add(names);
        }
        let expected_root = include_str!("../../../../tests/fixtures/eds-matrix/root.xml");
        let version = super::super::xml::MetadataXml::parse(expected_root.as_bytes())?
            .version()
            .unwrap()
            .to_owned();
        context.version = version.clone();
        for (element, expected) in [
            (eds::decode(&root, &context.names)?, expected_root),
            (
                decode_row(schema::CUBE_KIND, &cube, &context)?,
                include_str!("../../../../tests/fixtures/eds-matrix/cube.xml"),
            ),
            (
                decode_row(schema::TABLE_KIND, &table, &context)?,
                include_str!("../../../../tests/fixtures/eds-matrix/table.xml"),
            ),
            (
                decode_row(schema::DIMENSION_TABLE_KIND, &dimension, &context)?,
                include_str!("../../../../tests/fixtures/eds-matrix/dimension.xml"),
            ),
        ] {
            let actual = write_document(&element, &version);
            let mut lines = actual.lines().zip(expected.lines());
            if let Some((left, right)) = lines.find(|(l, r)| l != r) {
                bail!("{}: {left:?} vs {right:?}", element.name);
            }
            assert!(actual == expected, "{}", element.name);
        }
        let branch = parse_row(TABLE)?;
        context.names.add(&owned_names(
            schema::TABLE_KIND,
            &branch,
            "ExternalDataSource.Review",
        )?);
        let rendered = decode_row(schema::TABLE_KIND, &branch, &context)?;
        assert!(write_document(&rendered, &version).contains(".Field.product_id"));
        Ok(())
    }

    #[test]
    fn branch_table_row_names_key_fields_and_input_by_string() -> Result<()> {
        let row = parse_row(TABLE)?;
        let names = owned_names(schema::TABLE_KIND, &row, "ExternalDataSource.Review")?;
        let mut context = export_context();
        context.names.add(&names);
        let product = format!("{}.Field.product_id", names.full_name);
        let other = format!("{}.Field._c_id", names.full_name);
        assert_eq!(
            context.names.name("a9a45781-332e-4c72-ac04-579e8e11e6c5"),
            Some(product.as_str())
        );
        assert_eq!(
            context.names.name("b35dfac3-6d64-4c5f-8feb-2758776bec94"),
            Some(other.as_str())
        );
        let table = decode_row(schema::TABLE_KIND, &row, &context)?;
        for property in ["KeyFields", "InputByString"] {
            let field = table.path(&["Properties", property, "Field"]).unwrap();
            assert_eq!(field.text, product);
        }
        Ok(())
    }

    #[test]
    fn eds_guard_rejects_malformed_and_foreign_field_references() -> Result<()> {
        let mut row = parse_row(TABLE)?;
        let body = row.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        body[schema::TABLE_DATA_LOCK_FIELDS_SLOT] =
            body[schema::TABLE_INPUT_BY_STRING_SLOT].clone();
        let mut context = export_context();
        context.names.add(&owned_names(
            schema::TABLE_KIND,
            &row,
            "ExternalDataSource.Review",
        )?);
        // The global resolver knows this field, but the table does not own it.
        let foreign = uuid::Uuid::from_u128(1).to_string();
        context.names.add_named_child(
            "ExternalDataSource.Review.Table.Other.Field.product_id",
            foreign.clone(),
        );
        decode_row(schema::TABLE_KIND, &row, &context)?;
        for slot in [
            schema::TABLE_KEY_FIELDS_SLOT,
            schema::TABLE_INPUT_BY_STRING_SLOT,
            schema::TABLE_DATA_LOCK_FIELDS_SLOT,
        ] {
            let rejects = |path: &[usize], value: Brace| {
                let mut changed = row.clone();
                let body = changed.as_list_mut().unwrap()[1].as_list_mut().unwrap();
                let mut node = &mut body[slot];
                if slot != schema::TABLE_KEY_FIELDS_SLOT {
                    node = &mut node.as_list_mut().unwrap()[schema::INPUT_BY_STRING_ITEMS_SLOT];
                }
                for &index in path {
                    node = &mut node.as_list_mut().unwrap()[index];
                }
                *node = value;
                assert!(
                    decode_row(schema::TABLE_KIND, &changed, &context).is_err(),
                    "slot {slot}, path {path:?}"
                );
            };
            rejects(&[0], Brace::num(1));
            rejects(&[1], Brace::num(0));
            rejects(&[2, 0], Brace::str("!"));
            rejects(&[2, 1], Brace::nil_uuid());
            rejects(&[2, 2, 0], Brace::num(2));
            rejects(&[2, 2, 1], Brace::uuid(&foreign));
        }
        Ok(())
    }

    #[test]
    fn eds_guard_refuses_malformed_presentation() {
        let mut row = parse_row(TABLE).unwrap();
        row.as_list_mut().unwrap()[1].as_list_mut().unwrap()
            [schema::TABLE_OBJECT_PRESENTATION_SLOT] =
            parse_row(br#"{2,"ru","only one pair"}"#).unwrap();
        let mut context = export_context();
        context
            .names
            .add(&owned_names(schema::TABLE_KIND, &row, "ExternalDataSource.Review").unwrap());
        assert!(decode_row(schema::TABLE_KIND, &row, &context).is_err());
    }

    #[test]
    fn eds_guard_refuses_changed_unmodeled_scalar() {
        let mut row = parse_row(TABLE).unwrap();
        row.as_list_mut().unwrap()[1].as_list_mut().unwrap()[38] =
            parse_row(br#"{11111111-1111-4111-8111-111111111111}"#).unwrap();
        let mut context = export_context();
        context
            .names
            .add(&owned_names(schema::TABLE_KIND, &row, "ExternalDataSource.Review").unwrap());
        assert!(decode_row(schema::TABLE_KIND, &row, &context).is_err());
    }

    #[test]
    fn eds_guard_refuses_malformed_child_collections_at_name_boundary() {
        for bad_count in ["invalid", "999", "18446744073709551615"] {
            let mut row = parse_row(TABLE).unwrap();
            let outer = row.as_list_mut().unwrap();
            let fields = outer
                .iter_mut()
                .skip(3)
                .find_map(|node| {
                    let fields = node.as_list_mut()?;
                    (fields.first()?.as_atom()? == schema::FIELDS_COLLECTION).then_some(fields)
                })
                .unwrap();
            fields[1] = Brace::atom(bad_count);
            assert!(
                owned_names(schema::TABLE_KIND, &row, "ExternalDataSource.Review").is_err(),
                "{bad_count}"
            );
        }
    }

    #[test]
    fn eds_guard_refuses_collection_members_after_declared_count() {
        let mut row = parse_row(TABLE).unwrap();
        let outer = row.as_list_mut().unwrap();
        let fields = outer
            .iter_mut()
            .skip(3)
            .find_map(|node| {
                let fields = node.as_list_mut()?;
                (fields.first()?.as_atom()? == schema::FIELDS_COLLECTION).then_some(fields)
            })
            .unwrap();
        fields[1] = Brace::num(0);
        assert!(owned_names(schema::TABLE_KIND, &row, "ExternalDataSource.Review").is_err());
    }

    #[test]
    fn eds_guard_checks_every_declared_default_structurally() -> Result<()> {
        let kind = schema::DIMENSION_TABLE_KIND;
        let valid = parse_row(include_bytes!(
            "../../../../tests/fixtures/eds-matrix/dimension.txt"
        ))?;
        let mut context = export_context();
        context.names.add(&owned_names(
            kind,
            &valid,
            "ExternalDataSource.Review.Cube.Sales",
        )?);
        decode_row(kind, &valid, &context)?;
        for expected in schema::unmodeled_defaults(kind) {
            let mut changed = valid.clone();
            changed.as_list_mut().unwrap()[1].as_list_mut().unwrap()[expected.body_slot] =
                Brace::str("changed");
            assert!(
                decode_row(kind, &changed, &context).is_err(),
                "{kind} slot {}",
                expected.body_slot
            );
        }
        Ok(())
    }

    #[test]
    fn eds_guard_distinguishes_absent_from_malformed_collections() {
        let mut row = parse_row(include_bytes!(
            "../../../../tests/fixtures/eds-matrix/table.txt"
        ))
        .unwrap();
        let outer = row.as_list_mut().unwrap();
        let at = outer
            .iter()
            .position(|n| {
                n.as_list().and_then(|v| v.first()).and_then(Brace::as_atom)
                    == Some(schema::FIELDS_COLLECTION)
            })
            .unwrap();
        outer[at].as_list_mut().unwrap()[0] = Brace::nil_uuid();
        assert!(owned_names(schema::TABLE_KIND, &row, "ExternalDataSource.Review").is_err());
        let outer = row.as_list_mut().unwrap();
        outer.remove(at);
        outer[schema::ROW_COLLECTION_COUNT_SLOT] =
            Brace::num((outer.len() - schema::ROW_COLLECTIONS_START) as i64);
        assert!(
            owned_names(schema::TABLE_KIND, &row, "ExternalDataSource.Review")
                .unwrap()
                .children
                .is_empty()
        );
    }
}
