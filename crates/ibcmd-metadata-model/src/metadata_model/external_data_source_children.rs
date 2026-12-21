//! ExternalDataSource child descriptors (`Cube`, `Table`, `DimensionTable`):
//! native row -> Designer XML.
//!
//! The native body layouts and generated-type slots are measured on the target
//! matrix configuration and on the stepwise `_ВнешнийИсточникДанных` corpus.
//! Property values that are not yet decoded are written as the platform's
//! defaults only after the stored row was checked against the measured shape;
//! an unknown shape is refused instead of silently rewritten.

use anyhow::{Result, anyhow, bail};
use ibcmd_schema::external_data_source_children as schema;

use super::brace::{Brace, parse_row};
use super::export::values::{Header, header};
use super::export::{
    ExportContext, GeneratedTypeName, NameIndex, ObjectNames, atom, item, list, string,
};
use super::xml::Element;

/// The owner payload of a child descriptor: `{<code>,<header>,<types...>,...}`.
struct Row<'a> {
    root: &'a [Brace],
    payload: &'a [Brace],
}

impl<'a> Row<'a> {
    fn parse(row: &'a Brace, kind: &str) -> Result<Self> {
        let root = list(row)?;
        if atom(item(root, 0)?)? != "1" {
            bail!("{kind}: not a descriptor row");
        }
        let payload = list(item(root, 1)?)?;
        if payload.len() != schema::body_arity(kind)
            || atom(item(payload, 0)?)? != schema::record_code(kind)
        {
            bail!("{kind}: unexpected body layout");
        }
        Ok(Self { root, payload })
    }

    fn header(&self, kind: &str) -> Result<Header> {
        let wrapper = list(item(self.payload, 1)?)?;
        let head = list(item(wrapper, 1)?)?;
        let _ = kind;
        header(&Brace::List(head.to_vec()))
    }

    fn optional_items(&self, collection: &str) -> Result<Option<&'a [Brace]>> {
        let count = usize::try_from(super::export::number(item(
            self.root,
            schema::ROW_COLLECTION_COUNT_SLOT,
        )?)?)
        .map_err(|_| anyhow!("collection count does not fit"))?;
        if self.root.len().checked_sub(schema::ROW_COLLECTIONS_START) != Some(count) {
            bail!("descriptor collection count does not match its members");
        }
        let mut found = None;
        let mut seen = std::collections::BTreeSet::new();
        for node in &self.root[schema::ROW_COLLECTIONS_START..] {
            let fields = list(node)?;
            let id = atom(item(fields, 0)?)?;
            if !seen.insert(id) {
                bail!("duplicate {id} collection");
            }
            let count = usize::try_from(super::export::number(item(
                fields,
                schema::COLLECTION_COUNT_SLOT,
            )?)?)
            .map_err(|_| anyhow!("item count does not fit"))?;
            let end = schema::COLLECTION_ITEMS_START
                .checked_add(count)
                .ok_or_else(|| anyhow!("{id} count overflows"))?;
            if fields.len() != end {
                bail!("{id} count does not match its members");
            }
            // A non-inline collection (forms, templates, commands) holds its
            // members as separate descriptor rows; being non-empty is the
            // normal case, not content this row must render. Only a collection
            // the schema does not know at all is refused.
            schema::collection_is_rendered(parsed_kind(self.payload)?, id)
                .ok_or_else(|| anyhow!("unknown {id} child collection"))?;
            if id == collection {
                found = Some(&fields[schema::COLLECTION_ITEMS_START..]);
            }
        }
        Ok(found)
    }

    fn items(&self, collection: &str) -> Result<&'a [Brace]> {
        self.optional_items(collection)?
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

/// `KeyFields` and `InputByString` as field names, in stored order.
fn table_ref_lists(row: &Row<'_>) -> Result<(Vec<String>, Vec<String>)> {
    let names = field_names(row)?;
    let resolve = |ids: Vec<String>| -> Result<Vec<String>> {
        ids.into_iter()
            .map(|id| {
                names
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| anyhow!("Table: typed list names unknown field {id}"))
            })
            .collect()
    };
    let key_fields = resolve(typed_ref_list(
        item(row.payload, schema::TABLE_KEY_FIELDS_SLOT)?,
        schema::KEY_FIELD_REF_TYPE,
        "1",
    )?)?;
    let input = list(item(row.payload, schema::TABLE_INPUT_BY_STRING_SLOT)?)?;
    if input.len() != 2 || atom(item(input, 0)?)? != "1" {
        bail!("Table: invalid InputByString wrapper");
    }
    let input_by_string = resolve(typed_ref_list(
        item(input, schema::INPUT_BY_STRING_ITEMS_SLOT)?,
        schema::INPUT_BY_STRING_REF_TYPE,
        "0",
    )?)?;
    Ok((key_fields, input_by_string))
}

/// A `{1,{0,N,{"#",<ref>,{0,<field>}}...}}` field list as field names.
fn field_list_names(row: &Row<'_>, slot: usize) -> Result<Vec<String>> {
    let names = field_names(row)?;
    let wrapper = list(item(row.payload, slot)?)?;
    if wrapper.len() != 2 || atom(item(wrapper, 0)?)? != "1" {
        bail!("Table: invalid field-list wrapper at slot {slot}");
    }
    typed_ref_list(
        item(wrapper, schema::INPUT_BY_STRING_ITEMS_SLOT)?,
        schema::INPUT_BY_STRING_REF_TYPE,
        "0",
    )?
    .into_iter()
    .map(|id| {
        names
            .get(&id)
            .cloned()
            .ok_or_else(|| anyhow!("Table: field list names unknown field {id}"))
    })
    .collect()
}

fn field_names(row: &Row<'_>) -> Result<std::collections::BTreeMap<String, String>> {
    let mut names = std::collections::BTreeMap::new();
    for entry in row
        .optional_items(schema::FIELDS_COLLECTION)?
        .unwrap_or_default()
    {
        let wrapper = list(entry)?;
        let record = list(item(wrapper, 0)?)?;
        let body = item(record, 1)?;
        let typed = list(item(list(body)?, 1)?)?;
        let head = header(item(typed, 1)?)?;
        names.insert(head.uuid, head.name);
    }
    Ok(names)
}

/// `{0,<count>,{"#",<type>,{<kind>,<uuid>}}…}` -> field UUIDs of `type`.
fn typed_ref_list(node: &Brace, type_id: &str, reference_kind: &str) -> Result<Vec<String>> {
    let fields = list(node)?;
    if atom(item(fields, 0)?)? != "0" {
        bail!("invalid typed-reference list marker");
    }
    let count = usize::try_from(super::export::number(item(
        fields,
        schema::COLLECTION_COUNT_SLOT,
    )?)?)
    .map_err(|_| anyhow!("typed-reference count does not fit"))?;
    let end = schema::COLLECTION_ITEMS_START
        .checked_add(count)
        .ok_or_else(|| anyhow!("typed-reference count overflows"))?;
    if fields.len() != end {
        bail!("typed-reference count does not match members");
    }
    fields[schema::COLLECTION_ITEMS_START..]
        .iter()
        .map(|entry| {
            let typed = list(entry)?;
            if typed.len() != 3
                || string(item(typed, 0)?)? != "#"
                || atom(item(typed, 1)?)? != type_id
            {
                bail!("unexpected typed-reference member");
            }
            let inner = list(item(typed, 2)?)?;
            if inner.len() != 2 || atom(item(inner, 0)?)? != reference_kind {
                bail!("unexpected typed-reference identity");
            }
            Ok(atom(item(inner, 1)?)?.to_owned())
        })
        .collect()
}

/// DimensionTable properties, in Designer order, from the slots measured on
/// the matrix.
/// Refuse a row whose un-decoded property slots are not the measured defaults.
/// This keeps the exporter from silently publishing a default where the source
/// held something else until the slot is evidenced. A kind with every property
/// decoded (the cube) has no defaults to guard.
fn check_row_shape(row: &Row<'_>, kind: &str) -> Result<()> {
    for expected in schema::unmodeled_defaults(kind) {
        let wrapped = parse_row(expected.wrapped_value.as_bytes())?;
        let expected_value = item(list(&wrapped)?, 0)?;
        if item(row.payload, expected.body_slot)? != expected_value {
            bail!(
                "{kind}: unmodeled property at slot {} changed",
                expected.body_slot
            );
        }
    }
    // A malformed optional collection must not become an absent collection.
    let _ = row.optional_items(schema::FIELDS_COLLECTION)?;
    Ok(())
}

/// Decode one child row into its XML element.
#[doc(hidden)]
pub fn decode_row(kind: &str, row: &Brace, context: &ExportContext) -> Result<Element> {
    let parsed = Row::parse(row, kind)?;
    let head = parsed.header(kind)?;
    let full = full_name(&context.names, &head.uuid)?;
    Path::from_full(kind, &full)?;
    check_row_shape(&parsed, kind)?;
    use ibcmd_format_schema::ObjectKind;
    let object_kind = match kind {
        schema::CUBE_KIND => ObjectKind::ExternalDataSourceCube,
        schema::TABLE_KIND => {
            table_ref_lists(&parsed)?;
            field_list_names(&parsed, schema::TABLE_DATA_LOCK_FIELDS_SLOT)?;
            ObjectKind::ExternalDataSourceTable
        }
        schema::DIMENSION_TABLE_KIND => ObjectKind::ExternalDataSourceCubeDimensionTable,
        other => bail!("unknown EDS child kind {other}"),
    };
    super::ir_codec::export_element(super::ir_codec::IrCodec::Db(object_kind), row, context)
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
            dimension_field_ids(stored)?,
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
    let table = Row::parse(stored, schema::TABLE_KIND)?.header(schema::TABLE_KIND)?;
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

/// The separate-file child rows of one EDS child descriptor, as
/// `(XML tag, uuid)`: its forms, templates and commands. Each of those is its
/// own row, so the owner needs only their names to spell references.
#[doc(hidden)]
pub fn owned_source_members(kind: &str, text: &str) -> Result<Vec<(&'static str, String)>> {
    let row = parse_row(text.as_bytes())?;
    let parsed = Row::parse(&row, kind)?;
    let collections: &[(&str, &str)] = match kind {
        schema::CUBE_KIND => &[
            (schema::CUBE_FORMS_COLLECTION, "Form"),
            (schema::TEMPLATES_COLLECTION, "Template"),
        ],
        schema::TABLE_KIND => &[
            (schema::TABLE_FORMS_COLLECTION, "Form"),
            (schema::TEMPLATES_COLLECTION, "Template"),
        ],
        schema::DIMENSION_TABLE_KIND => &[
            (schema::DIMENSION_TABLE_FORMS_COLLECTION, "Form"),
            (schema::TEMPLATES_COLLECTION, "Template"),
        ],
        other => bail!("unknown EDS child kind {other}"),
    };
    let mut members = Vec::new();
    for (collection, tag) in collections {
        for member in parsed.optional_items(collection)?.unwrap_or_default() {
            members.push((*tag, atom(member)?.to_string()));
        }
    }
    Ok(members)
}

/// The name index contribution of an owned child row.
#[doc(hidden)]
pub fn owned_names(kind: &str, row: &Brace, owner: &str) -> Result<ObjectNames> {
    let parsed = Row::parse(row, kind)?;
    let head = parsed.header(kind)?;
    if owner.is_empty() {
        bail!("{kind}: owner is required for names");
    }
    let full_name = format!("{owner}.{kind}.{}", head.name);
    let path = Path::from_full(kind, &full_name)?;
    let mut types = Vec::new();
    for category in schema::categories(kind) {
        let type_id = atom(item(parsed.payload, category.body_slot)?)?.to_string();
        let value_id = atom(item(parsed.payload, category.body_slot + 1)?)?.to_string();
        types.push(GeneratedTypeName {
            name: path.generated_name(kind, category.name_stem)?,
            category: category.category.to_string(),
            type_id,
            value_id,
        });
    }
    let children = inline_children(kind, &parsed, &full_name)?;
    Ok(ObjectNames {
        type_definition: None,
        uuid: head.uuid,
        full_name,
        children,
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
    row.header(schema::TABLE_KIND)
        .is_ok_and(|header| header.uuid == table)
        && row.items(schema::TABLE_FORMS_COLLECTION).is_ok()
        && row.items(schema::FIELDS_COLLECTION).is_ok()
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
        old.header(schema::TABLE_KIND)?.uuid == table
            && new.header(schema::TABLE_KIND)?.uuid == table,
        "EDS Table identity differs from declared row"
    );
    let (Some(prior), Some(next)) = (
        old.optional_items(schema::FIELDS_COLLECTION)?,
        new.optional_items(schema::FIELDS_COLLECTION)?,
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

    let members = inline_children(schema::TABLE_KIND, &new, table)?;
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
            row.header(schema::DIMENSION_TABLE_KIND)?.uuid == owner,
            "DimensionTable identity differs from its bound row"
        );
        row.optional_items(schema::FIELDS_COLLECTION)?;
        let [member, parent] = dimension_field_ids(tree)?;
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
    dimension_field_ids(&parse_row(text.as_bytes())?)
}

fn dimension_field_ids(stored: &Brace) -> Result<[String; 2]> {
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

fn inline_children(kind: &str, row: &Row<'_>, full_name: &str) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    let mut add = |tag: &str, entry: &Brace| -> Result<()> {
        let wrapper = list(entry)?;
        let record = list(item(wrapper, 0)?)?;
        let body = item(record, 1)?;
        let typed = list(item(list(body)?, 1)?)?;
        let head = header(item(typed, 1)?)?;
        out.push((format!("{full_name}.{tag}.{}", head.name), head.uuid));
        Ok(())
    };
    match kind {
        schema::CUBE_KIND => {
            if let Some(entries) = row.optional_items(schema::CUBE_INLINE_DIMENSIONS_COLLECTION)? {
                for entry in entries {
                    add("Dimension", entry)?;
                }
            }
            if let Some(entries) = row.optional_items(schema::CUBE_INLINE_RESOURCES_COLLECTION)? {
                for entry in entries {
                    add("Resource", entry)?;
                }
            }
        }
        schema::TABLE_KIND | schema::DIMENSION_TABLE_KIND => {
            for entry in row
                .optional_items(schema::FIELDS_COLLECTION)?
                .unwrap_or_default()
            {
                add("Field", entry)?;
            }
        }
        _ => {}
    }
    Ok(out)
}

/// The cube and table UUIDs a root ExternalDataSource row lists.
#[doc(hidden)]
pub fn root_children(text: &str) -> Result<(Vec<String>, Vec<String>)> {
    root_children_from_row(&parse_row(text.as_bytes())?)
}

#[doc(hidden)]
pub fn root_children_from_row(row: &Brace) -> Result<(Vec<String>, Vec<String>)> {
    let root = list(row)?;
    let count = usize::try_from(super::export::number(item(root, 2)?)?)
        .map_err(|_| anyhow!("root collection count"))?;
    let mut cubes = Vec::new();
    let mut tables = Vec::new();
    for collection in root.iter().skip(3).take(count) {
        let fields = list(collection)?;
        let id = atom(item(fields, 0)?)?;
        let count = atom(item(fields, 1)?)?
            .parse::<usize>()
            .map_err(|_| anyhow!("root child count"))?;
        let members = fields
            .get(2..2 + count)
            .ok_or_else(|| anyhow!("root child collection is short"))?;
        let target = match id {
            id if id == schema::ROOT_CUBES_COLLECTION => &mut cubes,
            id if id == schema::ROOT_TABLES_COLLECTION => &mut tables,
            _ => continue,
        };
        for member in members {
            target.push(atom(member)?.to_string());
        }
    }
    Ok((cubes, tables))
}

/// The dimension-table UUIDs a Cube row lists.
#[doc(hidden)]
pub fn dimension_table_refs(text: &str) -> Result<Vec<String>> {
    let row = parse_row(text.as_bytes())?;
    let parsed = Row::parse(&row, schema::CUBE_KIND)?;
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
    let parsed = Row::parse(row, schema::CUBE_KIND)
        .ok()
        .or_else(|| Row::parse(row, schema::DIMENSION_TABLE_KIND).ok())
        .or_else(|| Row::parse(row, schema::TABLE_KIND).ok())?;
    let kind = parsed_kind(parsed.payload).ok()?;
    if parsed.header(kind).ok()?.uuid != uuid {
        return None;
    }
    Some((kind, schema::collection(kind)))
}

fn parsed_kind(payload: &[Brace]) -> Result<&'static str> {
    match (atom(item(payload, 0)?)?, payload.len()) {
        ("0", schema::CUBE_BODY_ARITY) => Ok(schema::CUBE_KIND),
        ("0", schema::DIMENSION_TABLE_BODY_ARITY) => Ok(schema::DIMENSION_TABLE_KIND),
        ("11", schema::TABLE_BODY_ARITY) => Ok(schema::TABLE_KIND),
        (code, len) => bail!("not an EDS child: code {code}, arity {len}"),
    }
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
    let Some(payload) = payload.as_list() else {
        return false;
    };
    matches!(
        (payload.first().and_then(Brace::as_atom), payload.len()),
        (Some("0"), schema::CUBE_BODY_ARITY)
            | (Some("0"), schema::DIMENSION_TABLE_BODY_ARITY)
            | (Some("11"), schema::TABLE_BODY_ARITY)
    )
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
        let id = Row::parse(&table, schema::TABLE_KIND)?
            .header(schema::TABLE_KIND)?
            .uuid;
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
        let table = Row::parse(&before, schema::TABLE_KIND)?
            .header(schema::TABLE_KIND)?
            .uuid;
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
    fn branch_table_row_names_key_fields_and_input_by_string() {
        let row = parse_row(ROW.as_bytes()).unwrap();
        let parsed = Row::parse(&row, schema::TABLE_KIND).unwrap();
        let (key_fields, input_by_string) = table_ref_lists(&parsed).unwrap();
        assert_eq!(key_fields, vec!["product_id".to_string()]);
        assert_eq!(input_by_string, vec!["product_id".to_string()]);

        let names = field_names(&parsed).unwrap();
        assert_eq!(
            names
                .get("a9a45781-332e-4c72-ac04-579e8e11e6c5")
                .map(String::as_str),
            Some("product_id")
        );
        assert_eq!(
            names
                .get("b35dfac3-6d64-4c5f-8feb-2758776bec94")
                .map(String::as_str),
            Some("_c_id")
        );
    }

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
}

#[cfg(test)]
mod eds_guard_additional {
    use super::*;
    #[test]
    fn eds_guard_checks_every_declared_default_structurally() {
        for (kind, bytes) in [
            (
                schema::CUBE_KIND,
                include_bytes!("../../../../tests/fixtures/eds-matrix/cube.txt").as_slice(),
            ),
            (
                schema::TABLE_KIND,
                include_bytes!("../../../../tests/fixtures/eds-matrix/table.txt").as_slice(),
            ),
            (
                schema::DIMENSION_TABLE_KIND,
                include_bytes!("../../../../tests/fixtures/eds-matrix/dimension.txt").as_slice(),
            ),
        ] {
            let valid = parse_row(bytes).unwrap();
            check_row_shape(&Row::parse(&valid, kind).unwrap(), kind).unwrap();
            for expected in schema::unmodeled_defaults(kind) {
                let mut changed = valid.clone();
                changed.as_list_mut().unwrap()[1].as_list_mut().unwrap()[expected.body_slot] =
                    Brace::str("changed");
                assert!(
                    check_row_shape(&Row::parse(&changed, kind).unwrap(), kind).is_err(),
                    "{kind} slot {}",
                    expected.body_slot
                );
            }
        }
    }
    #[test]
    fn eds_guard_rejects_malformed_typed_reference_counts() {
        let mut row = parse_row(include_bytes!(
            "../../../../tests/fixtures/eds-branch/external_data_source_table_row.txt"
        ))
        .unwrap();
        row.as_list_mut().unwrap()[1].as_list_mut().unwrap()[schema::TABLE_KEY_FIELDS_SLOT]
            .as_list_mut()
            .unwrap()[schema::COLLECTION_COUNT_SLOT] = Brace::num(0);
        assert!(table_ref_lists(&Row::parse(&row, schema::TABLE_KIND).unwrap()).is_err());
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
        outer.remove(at);
        outer[schema::ROW_COLLECTION_COUNT_SLOT] =
            Brace::num((outer.len() - schema::ROW_COLLECTIONS_START) as i64);
        assert!(
            Row::parse(&row, schema::TABLE_KIND)
                .unwrap()
                .optional_items(schema::FIELDS_COLLECTION)
                .unwrap()
                .is_none()
        );
    }
}
