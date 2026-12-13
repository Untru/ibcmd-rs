//! Inverse of the measured external-source child descriptors for checking a
//! retained stage. Reuses the typed encoder from the compact graph reference.
//! Dimension identities are supplied by the held descriptor.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, anyhow, bail, ensure};
use ibcmd_restructure::brace_list;
use ibcmd_schema::external_data_source_children as schema;
use ibcmd_xml::{AttributeKind, QName, XmlElement, XmlNode, XmlReader};

use super::attribute::{attribute_body, bool_prop, string_prop};
use super::brace::{Brace, parse_row};
use super::export::{ExportContext, write_document};
use super::external_data_source_children::{decode_row, owned_names};
use super::objects::parts::{Obj, collection};
use super::types::{metadata_ref, typed_value};
use super::xml::Element;
use super::{DescriptorContext, ObjectXml, native_text};

/// Dimension and Resource share the same physical column namespace. The two
/// built-in dimension fields are implicit in XML but present in every EDB.
fn validate_column_names<'a>(kind: &str, names: impl Iterator<Item = &'a str>) -> Result<()> {
    let mut columns = BTreeSet::new();
    if kind == schema::DIMENSION_TABLE_KIND {
        columns.insert(schema::DIMENSION_MEMBER_BUILTIN_NAME.to_lowercase());
        columns.insert(schema::DIMENSION_PARENT_BUILTIN_NAME.to_lowercase());
    }
    for qualified in names {
        let (_, name) = qualified
            .rsplit_once('.')
            .ok_or_else(|| anyhow!("missing EDS column name"))?;
        ensure!(
            columns.insert(name.to_lowercase()),
            "ambiguous EDS projected column name"
        );
    }
    Ok(())
}

#[test]
fn projected_columns_have_one_namespace_per_virtual_relation() {
    let duplicate = ["Cube.Dimension.Amount", "Cube.Resource.amount"];
    assert!(validate_column_names(schema::CUBE_KIND, duplicate.into_iter()).is_err());
    for name in ["Field.member_unique_name", "Field.PARENT_UNIQUE_NAME"] {
        assert!(
            validate_column_names(schema::DIMENSION_TABLE_KIND, std::iter::once(name)).is_err()
        );
        assert!(validate_column_names(schema::TABLE_KIND, std::iter::once(name)).is_ok());
    }
}

fn identity(raw: &str) -> Result<String> {
    let id = uuid::Uuid::parse_str(raw)?;
    ensure!(!id.is_nil(), "nil EDS child identity");
    Ok(id.to_string())
}

fn complete_body(obj: &Obj<'_>, kind: &str) -> Result<Vec<Brace>> {
    let mut body = vec![Brace::List(vec![]); schema::body_arity(kind)];
    body[schema::BODY_RECORD_CODE_SLOT] = Brace::atom(schema::record_code(kind));
    body[schema::BODY_HEADER_SLOT] = obj.wrapped_header();
    let mut ids = BTreeSet::from([identity(&obj.xml.uuid)?]);
    for category in schema::categories(kind) {
        let [type_id, value_id] = obj.generated(category.category)?;
        for id in [&type_id, &value_id] {
            ensure!(
                ids.insert(identity(
                    id.as_atom()
                        .ok_or_else(|| anyhow!("invalid generated EDS identity"))?
                )?),
                "duplicate generated EDS identity"
            );
        }
        body[category.body_slot] = type_id;
        body[category.body_slot + 1] = value_id;
    }
    Ok(body)
}

fn logical_name<'a>(object: &ObjectXml<'_>, context: &'a DescriptorContext) -> Result<&'a str> {
    let full = context
        .index
        .objects_by_uuid
        .get(&object.uuid)
        .ok_or_else(|| anyhow!("EDS child missing from source graph"))?;
    let entry = context
        .index
        .objects
        .get(full)
        .ok_or_else(|| anyhow!("EDS child name has no bound source"))?;
    ensure!(
        entry.kind == object.kind && entry.name == object.name && entry.path == object.path,
        "EDS child path/identity differs from source graph"
    );
    Ok(full)
}

fn named_member(context: &DescriptorContext, full: &str, kind: &str, name: &str) -> Result<Brace> {
    let member = format!("{full}.{kind}.{name}");
    let entry = context
        .index
        .objects
        .get(&member)
        .ok_or_else(|| anyhow!("missing EDS child {member}"))?;
    ensure!(
        entry.kind == kind && entry.name == name,
        "invalid EDS child {member}"
    );
    Ok(Brace::uuid(&identity(&entry.uuid)?))
}

/// A form slot cannot name an arbitrary object or an inline field. Choice
/// forms may also refer to a common form; default owner-form slots name Form.
fn form_reference(context: &DescriptorContext, text: &str, allow_common: bool) -> Result<Brace> {
    if text.is_empty() {
        return Ok(Brace::nil_uuid());
    }
    let object = context
        .index
        .objects
        .get(text)
        .ok_or_else(|| anyhow!("missing EDS form {text}"))?;
    ensure!(
        object.kind == schema::FORM_KIND
            || (allow_common && object.kind == ibcmd_schema::configuration_root::COMMON_FORM_KIND),
        "EDS form slot names a non-form object: {text}"
    );
    Ok(Brace::uuid(&identity(&object.uuid)?))
}

fn field_id(context: &DescriptorContext, full: &str, text: &str) -> Result<String> {
    let prefix = format!("{full}.Field.");
    let name = text
        .strip_prefix(&prefix)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| anyhow!("EDS field reference is not owned by {full}: {text}"))?;
    ensure!(
        !name.contains('.'),
        "EDS field reference contains an unexpected descendant"
    );
    let uuid = context
        .index
        .children
        .get(text)
        .ok_or_else(|| anyhow!("missing EDS field {text}"))?;
    identity(uuid)
}

fn field_reference(obj: &Obj<'_>, full: &str, name: &str) -> Result<Brace> {
    let text = obj.text(name);
    if text.is_empty() {
        Ok(Brace::nil_uuid())
    } else {
        Ok(Brace::uuid(&field_id(obj.cx, full, text)?))
    }
}

fn field_refs(obj: &Obj<'_>, full: &str, name: &str, key: bool) -> Result<Brace> {
    let children = obj
        .props
        .child(name)
        .map(|container| container.children.as_slice())
        .unwrap_or_default();
    let mut seen = BTreeSet::new();
    let mut refs = vec![Brace::num(0), Brace::atom(children.len())];
    for child in children {
        ensure!(
            child.name == schema::FIELD_KIND,
            "unexpected EDS field reference member"
        );
        let id = field_id(obj.cx, full, &child.text)?;
        ensure!(seen.insert(id.clone()), "duplicate EDS field reference");
        refs.push(brace_list![
            Brace::str("#"),
            Brace::uuid(if key {
                schema::KEY_FIELD_REF_TYPE
            } else {
                schema::INPUT_BY_STRING_REF_TYPE
            }),
            brace_list![Brace::flag(key), Brace::uuid(&id)]
        ]);
    }
    let refs = Brace::List(refs);
    Ok(if key {
        refs
    } else {
        brace_list![Brace::num(1), refs]
    })
}

fn inline_field(context: &DescriptorContext, field: &Element) -> Result<Brace> {
    let id = identity(
        field
            .attr("uuid")
            .ok_or_else(|| anyhow!("EDS Field has no identity"))?,
    )?;
    let props = field
        .child("Properties")
        .ok_or_else(|| anyhow!("EDS Field has no Properties"))?;
    form_reference(
        context,
        props.child_text("ChoiceForm").unwrap_or_default(),
        true,
    )?;
    Ok(brace_list![
        brace_list![
            Brace::num(schema::INLINE_FIELD_RECORD_CODE),
            attribute_body(&id, props, context)?,
            string_prop(props, "NameInDataSource"),
            bool_prop(props, "ReadOnly")?,
            bool_prop(props, "AllowNull")?
        ],
        Brace::num(0)
    ])
}

fn owner_collections(obj: &Obj<'_>, full: &str, kind: &str) -> Result<Vec<Brace>> {
    let mut forms = Vec::new();
    let mut templates = Vec::new();
    let mut fields = Vec::new();
    let mut seen = BTreeSet::new();
    for child in obj
        .xml
        .child_objects()
        .ok_or_else(|| anyhow!("EDS child graph has no ChildObjects"))?
        .children
        .iter()
    {
        match child.name.as_str() {
            schema::FORM_KIND | schema::TEMPLATE_KIND => {
                let id = named_member(obj.cx, full, &child.name, &child.text)?;
                ensure!(
                    seen.insert(id.as_atom().expect("named member identity").to_owned()),
                    "duplicate EDS named child identity"
                );
                if child.name == schema::FORM_KIND {
                    forms.push(id);
                } else {
                    templates.push(id);
                }
            }
            schema::FIELD_KIND => {
                let id = identity(
                    child
                        .attr("uuid")
                        .ok_or_else(|| anyhow!("missing EDS Field identity"))?,
                )?;
                ensure!(seen.insert(id.clone()), "duplicate EDS field identity");
                let name = child
                    .path(&["Properties", "Name"])
                    .ok_or_else(|| anyhow!("EDS Field has no Name"))?;
                ensure!(
                    field_id(obj.cx, full, &format!("{full}.Field.{}", name.text))? == id,
                    "EDS Field identity differs from source graph"
                );
                fields.push(inline_field(obj.cx, child)?);
            }
            other => bail!("unrepresented EDS {kind} child {other}"),
        }
    }
    Ok(vec![
        collection(schema::forms_collection(kind), forms),
        collection(schema::TEMPLATES_COLLECTION, templates),
        collection(schema::commands_collection(kind), vec![]),
        collection(schema::FIELDS_COLLECTION, fields),
    ])
}

pub(super) fn compile_table(
    object: &ObjectXml<'_>,
    original: &[u8],
    context: &DescriptorContext,
    export: &ExportContext,
) -> Result<Brace> {
    let full = logical_name(object, context)?;
    ensure!(
        full.starts_with(ibcmd_schema::external_data_source::FULL_NAME_PREFIX)
            && full.split('.').count() == 4,
        "invalid external-source Table owner"
    );
    let obj = Obj::new(object, context)?;
    let mut body = complete_body(&obj, schema::TABLE_KIND)?;
    body[schema::TABLE_TYPE_SLOT] = obj.code("TableType", &[("Table", 0), ("Expression", 1)])?;
    let data_type = obj.text(schema::TABLE_DATA_TYPE_PROPERTY);
    let normalized = schema::normalize_table_data_type(
        data_type,
        obj.props
            .child("KeyFields")
            .map_or(0, |keys| keys.children.len()),
    );
    let data_type_normalized = data_type != normalized;
    let code = schema::TABLE_DATA_TYPE_CODES
        .iter()
        .find_map(|(name, code)| (*name == normalized).then_some(*code))
        .ok_or_else(|| anyhow!("unknown external-source TableDataType {data_type}"))?;
    body[schema::TABLE_TABLE_DATA_TYPE_SLOT] = Brace::num(code);
    body[schema::TABLE_NAME_IN_DATA_SOURCE_SLOT] = string_prop(obj.props, "NameInDataSource");
    body[schema::TABLE_EXPRESSION_IN_DATA_SOURCE_SLOT] = brace_list![
        Brace::num(0),
        string_prop(obj.props, "ExpressionInDataSource"),
        string_prop(obj.props, "ExpressionInDataSource"),
        brace_list![Brace::num(0), Brace::num(0), Brace::num(0)]
    ];
    body[schema::TABLE_KEY_FIELDS_SLOT] = field_refs(&obj, full, "KeyFields", true)?;
    body[schema::TABLE_INPUT_BY_STRING_SLOT] = field_refs(&obj, full, "InputByString", false)?;
    body[schema::TABLE_DATA_LOCK_FIELDS_SLOT] = field_refs(&obj, full, "DataLockFields", false)?;
    for (slot, name) in [
        (schema::TABLE_PRESENTATION_FIELD_SLOT, "PresentationField"),
        (schema::TABLE_PARENT_FIELD_SLOT, "ParentField"),
        (schema::TABLE_DATA_VERSION_FIELD_SLOT, "DataVersionField"),
    ] {
        body[slot] = field_reference(&obj, full, name)?;
    }
    body[schema::TABLE_UNFILLED_PARENT_VALUE_SLOT] =
        typed_value(obj.props.child("UnfilledParentValue"), context)?;
    body[schema::TABLE_CHARACTERISTICS_SLOT] = obj.characteristics()?;
    for (slot, name) in [
        (
            schema::TABLE_USE_STANDARD_COMMANDS_SLOT,
            "UseStandardCommands",
        ),
        (schema::TABLE_QUICK_CHOICE_SLOT, "QuickChoice"),
        (
            schema::TABLE_INCLUDE_HELP_IN_CONTENTS_SLOT,
            "IncludeHelpInContents",
        ),
        (schema::TABLE_READ_ONLY_SLOT, "ReadOnly"),
    ] {
        body[slot] = obj.flag(name)?;
    }
    for (slot, name) in [
        (schema::TABLE_DEFAULT_OBJECT_FORM_SLOT, "DefaultObjectForm"),
        (schema::TABLE_DEFAULT_RECORD_FORM_SLOT, "DefaultRecordForm"),
        (schema::TABLE_DEFAULT_LIST_FORM_SLOT, "DefaultListForm"),
        (schema::TABLE_DEFAULT_CHOICE_FORM_SLOT, "DefaultChoiceForm"),
    ] {
        body[slot] = form_reference(context, obj.text(name), false)?;
    }
    for (slot, name) in [
        (schema::TABLE_OBJECT_PRESENTATION_SLOT, "ObjectPresentation"),
        (
            schema::TABLE_EXTENDED_OBJECT_PRESENTATION_SLOT,
            "ExtendedObjectPresentation",
        ),
        (schema::TABLE_RECORD_PRESENTATION_SLOT, "RecordPresentation"),
        (
            schema::TABLE_EXTENDED_RECORD_PRESENTATION_SLOT,
            "ExtendedRecordPresentation",
        ),
        (schema::TABLE_LIST_PRESENTATION_SLOT, "ListPresentation"),
        (
            schema::TABLE_EXTENDED_LIST_PRESENTATION_SLOT,
            "ExtendedListPresentation",
        ),
        (schema::TABLE_EXPLANATION_SLOT, "Explanation"),
    ] {
        body[slot] = obj.loc(name);
    }
    body[schema::TABLE_CREATE_ON_INPUT_SLOT] =
        obj.code("CreateOnInput", &[("Auto", 0), ("DontUse", 1), ("Use", 2)])?;
    body[schema::TABLE_SEARCH_MODES_SLOT] = brace_list![
        obj.code(
            "SearchStringModeOnInputByString",
            &[("Begin", 1), ("AnyPart", 2)]
        )?,
        Brace::num(2),
        obj.code(
            "ChoiceDataGetModeOnInputByString",
            &[("Directly", 0), ("Background", 1)]
        )?
    ];
    body[schema::TABLE_CHOICE_HISTORY_ON_INPUT_SLOT] =
        obj.code("ChoiceHistoryOnInput", &[("Auto", 0), ("DontUse", 1)])?;
    body[schema::TABLE_TRANSACTIONS_ISOLATION_LEVEL_SLOT] = obj.code(
        "TransactionsIsolationLevel",
        &[
            ("Auto", 0),
            ("ReadUncommitted", 1),
            ("ReadCommitted", 2),
            ("RepeatableRead", 3),
            ("Serializable", 4),
        ],
    )?;
    body[schema::TABLE_EDIT_TYPE_SLOT] = obj.code(
        "EditType",
        &[("InList", 0), ("InDialog", 1), ("BothWays", 2)],
    )?;
    body[schema::TABLE_DATA_LOCK_CONTROL_MODE_SLOT] = obj.code(
        "DataLockControlMode",
        &[("Automatic", 0), ("Managed", 1), ("AutomaticAndManaged", 2)],
    )?;
    let based_on = obj
        .props
        .child("BasedOn")
        .map(|el| el.children.as_slice())
        .unwrap_or_default();
    let mut refs = vec![Brace::num(0), Brace::atom(based_on.len())];
    for entry in based_on {
        refs.push(metadata_ref(&entry.text, context)?);
    }
    body[schema::TABLE_BASED_ON_SLOT] = Brace::List(refs);
    finish_descriptor(
        &obj,
        schema::TABLE_KIND,
        body,
        owner_collections(&obj, full, schema::TABLE_KIND)?,
        original,
        data_type_normalized,
        export,
    )
}

fn inline_identity(obj: &Obj<'_>, full: &str, child: &Element) -> Result<String> {
    let id = identity(
        child
            .attr("uuid")
            .ok_or_else(|| anyhow!("EDS member has no identity"))?,
    )?;
    let name = child
        .path(&[schema::XML_PROPERTIES, "Name"])
        .ok_or_else(|| anyhow!("EDS member has no name"))?;
    let nested = format!("{full}.{}.{}", child.name, name.text);
    ensure!(
        obj.cx.index.children.get(&nested).map(String::as_str) == Some(id.as_str()),
        "EDS inline member identity differs from source graph: {nested}"
    );
    Ok(id)
}

/// Child descriptors in the source inventory and the owner's XML must name
/// exactly the same objects. A descriptor left on disk after removing its
/// reference must not create an unreachable Config row.
pub(super) fn verify_members(
    owner: &ObjectXml<'_>,
    context: &DescriptorContext,
    kinds: &[&str],
) -> Result<()> {
    let directory = owner.path.with_extension("");
    let mut paths = BTreeSet::new();
    if let Some(children) = owner.child_objects() {
        for child in &children.children {
            let kind = child.name.as_str();
            if !kinds.contains(&kind) {
                continue;
            }
            ensure!(
                ibcmd_1c_text::is_source_path_segment(&child.text),
                "invalid EDS member name"
            );
            let path = directory
                .join(schema::collection(kind))
                .join(format!("{}.xml", child.text));
            ensure!(paths.insert(path), "duplicate EDS member path");
        }
    }
    for entry in context
        .index
        .objects
        .values()
        .filter(|e| kinds.contains(&e.kind.as_str()))
    {
        if entry.path.parent().and_then(|p| p.parent()) == Some(directory.as_path()) {
            ensure!(
                paths.remove(&entry.path)
                    && context.index.objects_by_uuid.get(&entry.uuid) == Some(&entry.full_name),
                "unbound EDS member descriptor"
            );
        }
    }
    ensure!(paths.is_empty(), "incomplete EDS member inventory");
    Ok(())
}

fn cube_collections(obj: &Obj<'_>, full: &str) -> Result<Vec<Brace>> {
    let mut forms = Vec::new();
    let mut templates = Vec::new();
    let mut tables = Vec::new();
    let mut dimensions = Vec::new();
    let mut resources = Vec::new();
    let mut seen = BTreeSet::new();
    for child in &obj
        .xml
        .child_objects()
        .ok_or_else(|| anyhow!("EDS Cube has no ChildObjects"))?
        .children
    {
        match child.name.as_str() {
            schema::FORM_KIND | schema::TEMPLATE_KIND | schema::DIMENSION_TABLE_KIND => {
                let id = named_member(obj.cx, full, &child.name, &child.text)?;
                ensure!(
                    seen.insert(id.as_atom().expect("named member UUID").to_owned()),
                    "duplicate EDS named child identity"
                );
                match child.name.as_str() {
                    schema::FORM_KIND => forms.push(id),
                    schema::TEMPLATE_KIND => templates.push(id),
                    _ => tables.push(id),
                }
            }
            schema::DIMENSION_KIND | schema::RESOURCE_KIND => {
                let id = inline_identity(obj, full, child)?;
                ensure!(seen.insert(id.clone()), "duplicate EDS inline identity");
                let props = child
                    .child(schema::XML_PROPERTIES)
                    .ok_or_else(|| anyhow!("EDS inline member has no Properties"))?;
                form_reference(
                    obj.cx,
                    props.child_text("ChoiceForm").unwrap_or_default(),
                    true,
                )?;
                let body = attribute_body(&id, props, obj.cx)?;
                if child.name == schema::DIMENSION_KIND {
                    dimensions.push(brace_list![
                        brace_list![Brace::num(schema::INLINE_DIMENSION_RECORD_CODE), body],
                        Brace::num(0)
                    ]);
                } else {
                    resources.push(brace_list![
                        brace_list![
                            Brace::num(schema::INLINE_RESOURCE_RECORD_CODE),
                            body,
                            string_prop(props, "NameInDataSource")
                        ],
                        Brace::num(0)
                    ]);
                }
            }
            other => bail!("unrepresented EDS Cube child {other}"),
        }
    }
    Ok(vec![
        collection(schema::CUBE_FORMS_COLLECTION, forms),
        collection(schema::TEMPLATES_COLLECTION, templates),
        collection(schema::CUBE_COMMANDS_COLLECTION, vec![]),
        collection(schema::CUBE_DIMENSION_TABLES_COLLECTION, tables),
        collection(schema::CUBE_INLINE_DIMENSIONS_COLLECTION, dimensions),
        collection(schema::CUBE_INLINE_RESOURCES_COLLECTION, resources),
    ])
}

pub(super) fn compile_cube(
    object: &ObjectXml<'_>,
    original: &[u8],
    context: &DescriptorContext,
    export: &ExportContext,
) -> Result<Brace> {
    let full = logical_name(object, context)?;
    ensure!(
        full.starts_with(ibcmd_schema::external_data_source::FULL_NAME_PREFIX)
            && full.split('.').count() == 4,
        "invalid external-source Cube owner"
    );
    let obj = Obj::new(object, context)?;
    let mut body = complete_body(&obj, schema::CUBE_KIND)?;
    body[schema::CUBE_NAME_IN_DATA_SOURCE_SLOT] = string_prop(obj.props, "NameInDataSource");
    body[schema::CUBE_USE_STANDARD_COMMANDS_SLOT] = obj.flag("UseStandardCommands")?;
    body[schema::CUBE_INCLUDE_HELP_IN_CONTENTS_SLOT] = obj.flag("IncludeHelpInContents")?;
    body[schema::CUBE_DEFAULT_RECORD_FORM_SLOT] =
        form_reference(context, obj.text("DefaultRecordForm"), false)?;
    body[schema::CUBE_DEFAULT_LIST_FORM_SLOT] =
        form_reference(context, obj.text("DefaultListForm"), false)?;
    for (slot, name) in [
        (schema::CUBE_RECORD_PRESENTATION_SLOT, "RecordPresentation"),
        (
            schema::CUBE_EXTENDED_RECORD_PRESENTATION_SLOT,
            "ExtendedRecordPresentation",
        ),
        (schema::CUBE_LIST_PRESENTATION_SLOT, "ListPresentation"),
        (
            schema::CUBE_EXTENDED_LIST_PRESENTATION_SLOT,
            "ExtendedListPresentation",
        ),
        (schema::CUBE_EXPLANATION_SLOT, "Explanation"),
    ] {
        body[slot] = obj.loc(name);
    }
    body[schema::CUBE_CHARACTERISTICS_SLOT] = obj.characteristics()?;
    finish_descriptor(
        &obj,
        schema::CUBE_KIND,
        body,
        cube_collections(&obj, full)?,
        original,
        false,
        export,
    )
}

fn source_uuid_bound(context: &DescriptorContext, id: &str) -> bool {
    context.index.objects_by_uuid.contains_key(id)
        || context.index.children.values().any(|value| value == id)
        || context
            .index
            .generated_types
            .values()
            .any(|entry| entry.type_id == id || entry.value_id == id)
        || context.index.configuration_uuid.as_deref() == Some(id)
}

fn hidden_dimension_ids(context: &DescriptorContext, ids: [String; 2]) -> Result<[String; 2]> {
    ensure!(
        ids[0] != ids[1],
        "duplicate hidden EDS dimension field identities"
    );
    for id in &ids {
        let parsed = uuid::Uuid::parse_str(id)?;
        ensure!(
            parsed.get_version_num() == 4
                && parsed.get_variant() == uuid::Variant::RFC4122
                && parsed.to_string() == *id,
            "invalid hidden EDS dimension field identity"
        );
        ensure!(
            !source_uuid_bound(context, id),
            "hidden EDS dimension field collides with source graph"
        );
    }
    Ok(ids)
}

fn scalar(name: &str, value: impl ToString) -> Element {
    Element {
        name: name.to_owned(),
        text: value.to_string(),
        ..Element::default()
    }
}

fn container(name: &str, children: Vec<Element>) -> Element {
    Element {
        name: name.to_owned(),
        children,
        ..Element::default()
    }
}

/// Reuse the common attribute encoder for the two hidden Field records.
/// Their exact shape is measured native data, not a new XML-side identity.
fn hidden_dimension_field(
    context: &DescriptorContext,
    id: &str,
    name: &str,
    pattern: Element,
) -> Result<Brace> {
    let props = container(
        schema::XML_PROPERTIES,
        vec![
            scalar("Name", name),
            pattern,
            scalar("NameInDataSource", format!("[{name}]")),
            scalar("AllowNull", "true"),
        ],
    );
    let field = Element {
        name: schema::FIELD_KIND.to_owned(),
        attrs: vec![("uuid".to_owned(), id.to_owned())],
        children: vec![props],
        ..Element::default()
    };
    inline_field(context, &field)
}

pub(super) fn compile_dimension_table(
    object: &ObjectXml<'_>,
    original: &[u8],
    context: &DescriptorContext,
    export: &ExportContext,
    stored_ids: [String; 2],
) -> Result<Brace> {
    let full = logical_name(object, context)?;
    ensure!(
        full.starts_with(ibcmd_schema::external_data_source::FULL_NAME_PREFIX)
            && full.split('.').count() == 6,
        "invalid external-source DimensionTable owner"
    );
    let obj = Obj::new(object, context)?;
    let mut body = complete_body(&obj, schema::DIMENSION_TABLE_KIND)?;
    body[schema::DIMENSION_NAME_IN_DATA_SOURCE_SLOT] = string_prop(obj.props, "NameInDataSource");
    body[schema::DIMENSION_HIERARCHY_NAME_IN_DATA_SOURCE_SLOT] =
        string_prop(obj.props, "HierarchyNameInDataSource");
    body[schema::DIMENSION_PRESENTATION_FIELD_SLOT] =
        field_reference(&obj, full, "PresentationField")?;
    body[schema::DIMENSION_LEVEL_NUMBER_SLOT] =
        Brace::atom(obj.text("LevelNumber").parse::<u64>()?);
    body[schema::DIMENSION_UNFILLED_PARENT_VALUE_SLOT] =
        typed_value(obj.props.child("UnfilledParentValue"), context)?;
    for (slot, name) in [
        (schema::DIMENSION_HIERARCHICAL_SLOT, "Hierarchical"),
        (
            schema::DIMENSION_USE_STANDARD_COMMANDS_SLOT,
            "UseStandardCommands",
        ),
        (schema::DIMENSION_QUICK_CHOICE_SLOT, "QuickChoice"),
        (
            schema::DIMENSION_INCLUDE_HELP_IN_CONTENTS_SLOT,
            "IncludeHelpInContents",
        ),
    ] {
        body[slot] = obj.flag(name)?;
    }
    for (slot, name) in [
        (
            schema::DIMENSION_DEFAULT_OBJECT_FORM_SLOT,
            "DefaultObjectForm",
        ),
        (schema::DIMENSION_DEFAULT_LIST_FORM_SLOT, "DefaultListForm"),
        (
            schema::DIMENSION_DEFAULT_CHOICE_FORM_SLOT,
            "DefaultChoiceForm",
        ),
    ] {
        body[slot] = form_reference(context, obj.text(name), false)?;
    }
    for (slot, name) in [
        (
            schema::DIMENSION_OBJECT_PRESENTATION_SLOT,
            "ObjectPresentation",
        ),
        (
            schema::DIMENSION_EXTENDED_OBJECT_PRESENTATION_SLOT,
            "ExtendedObjectPresentation",
        ),
        (schema::DIMENSION_LIST_PRESENTATION_SLOT, "ListPresentation"),
        (
            schema::DIMENSION_EXTENDED_LIST_PRESENTATION_SLOT,
            "ExtendedListPresentation",
        ),
        (schema::DIMENSION_EXPLANATION_SLOT, "Explanation"),
    ] {
        body[slot] = obj.loc(name);
    }
    for default in schema::DIMENSION_TABLE_UNMODELED_DEFAULTS {
        let wrapped = parse_row(default.wrapped_value.as_bytes())?;
        let [value] = wrapped
            .as_list()
            .ok_or_else(|| anyhow!("invalid EDS schema default"))?
        else {
            bail!("invalid EDS schema default arity")
        };
        body[default.body_slot] = value.clone();
    }
    let [member, parent] = hidden_dimension_ids(context, stored_ids)?;
    let reference_type = body[schema::DIMENSION_REFERENCE_TYPE_SLOT]
        .as_atom()
        .ok_or_else(|| anyhow!("missing generated DimensionTable Ref TypeId"))?
        .to_owned();
    let member_pattern = container(
        "Type",
        vec![
            scalar("Type", "xs:string"),
            container(
                "StringQualifiers",
                vec![
                    scalar("Length", schema::DIMENSION_MEMBER_BUILTIN_LENGTH),
                    scalar("AllowedLength", "Variable"),
                ],
            ),
        ],
    );
    let parent_pattern = container("Type", vec![scalar("TypeId", reference_type)]);
    body[schema::DIMENSION_MEMBER_FIELD_SLOT] = hidden_dimension_field(
        context,
        &member,
        schema::DIMENSION_MEMBER_BUILTIN_NAME,
        member_pattern,
    )?;
    body[schema::DIMENSION_PARENT_FIELD_SLOT] = hidden_dimension_field(
        context,
        &parent,
        schema::DIMENSION_PARENT_BUILTIN_NAME,
        parent_pattern,
    )?;
    body[schema::DIMENSION_MEMBER_TYPED_REF_SLOT] = brace_list![
        Brace::num(0),
        Brace::num(1),
        super::types::metadata_ref_uuid(&member)
    ];
    body[schema::DIMENSION_PARENT_FIELD_REF_SLOT] = Brace::uuid(&parent);
    finish_descriptor(
        &obj,
        schema::DIMENSION_TABLE_KIND,
        body,
        owner_collections(&obj, full, schema::DIMENSION_TABLE_KIND)?,
        original,
        false,
        export,
    )
}

fn finish_descriptor(
    obj: &Obj<'_>,
    kind: &str,
    body: Vec<Brace>,
    collections: Vec<Brace>,
    original: &[u8],
    data_type_normalized: bool,
    export: &ExportContext,
) -> Result<Brace> {
    let mut row = vec![
        Brace::num(1),
        Brace::List(body),
        Brace::atom(collections.len()),
    ];
    row.extend(collections);
    let row = Brace::List(row);
    validate_identity_graph(obj, kind, &row)?;

    let rendered = write_document(&decode_row(kind, &row, export)?, &export.version);
    verify_roundtrip(original, rendered.as_bytes(), data_type_normalized)?;
    Ok(row)
}

/// Cross-check the exact descriptor identity graph against the captured
/// source index, before the decoder resolves any reference. A second logical
/// source binding must not reuse a local object, field, type or value ID.
fn validate_identity_graph(obj: &Obj<'_>, kind: &str, row: &Brace) -> Result<()> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Binding {
        Object,
        Child,
        Type,
        Value,
    }
    let context = obj.cx;
    let full = logical_name(obj.xml, context)?;
    let owner = full
        .rsplit_once('.')
        .and_then(|(stem, _)| stem.rsplit_once('.'))
        .map(|(owner, _)| owner)
        .ok_or_else(|| anyhow!("invalid EDS logical owner"))?;
    let names = owned_names(kind, row, owner)?;
    validate_column_names(kind, names.children.iter().map(|(name, _)| name.as_str()))?;
    ensure!(
        names.full_name == full && names.uuid == obj.xml.uuid,
        "EDS descriptor identity disagrees with source graph"
    );
    let mut expected = BTreeMap::new();
    let mut add = |id: &str, binding: Binding, name: &str| -> Result<()> {
        ensure!(
            expected
                .insert(identity(id)?, (binding, name.to_owned()))
                .is_none(),
            "duplicate EDS object, field or generated identity"
        );
        Ok(())
    };
    add(&names.uuid, Binding::Object, &names.full_name)?;
    for (name, id) in &names.children {
        ensure!(
            context.index.children.get(name) == Some(id),
            "EDS inline child identity differs from captured graph: {name}"
        );
        add(id, Binding::Child, name)?;
    }
    for generated in &names.types {
        let captured = context
            .index
            .generated_types
            .get(&generated.name)
            .ok_or_else(|| anyhow!("missing captured EDS generated type {}", generated.name))?;
        ensure!(
            captured.category == generated.category
                && captured.type_id == generated.type_id
                && captured.value_id == generated.value_id,
            "EDS generated type differs from captured graph: {}",
            generated.name
        );
        add(&generated.type_id, Binding::Type, &generated.name)?;
        add(&generated.value_id, Binding::Value, &generated.name)?;
    }
    let same_binding = |id: &str, binding: Binding, name: &str| -> Result<()> {
        if let Some((expected_kind, expected_name)) = expected.get(id) {
            ensure!(
                *expected_kind == binding && expected_name == name,
                "EDS identity is also bound by another source object: {name}"
            );
        }
        Ok(())
    };
    for (name, entry) in &context.index.objects {
        same_binding(&entry.uuid, Binding::Object, name)?;
    }
    for (name, id) in &context.index.children {
        same_binding(id, Binding::Child, name)?;
    }
    for (name, entry) in &context.index.generated_types {
        same_binding(&entry.type_id, Binding::Type, name)?;
        same_binding(&entry.value_id, Binding::Value, name)?;
    }
    Ok(())
}

/// Namespace-aware structural comparison against the row decoder. Ignore
/// only document formatting, unused namespace declarations and ordering of
/// named property/generated-type fields. Collection item order is retained.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Signature {
    name: (String, String),
    attrs: BTreeMap<(String, String), String>,
    text: String,
    children: Vec<Signature>,
}

type Namespaces = BTreeMap<String, String>;
fn expanded(name: &QName, namespaces: &Namespaces, attribute: bool) -> Result<(String, String)> {
    let uri = match name.prefix() {
        Some(prefix) => namespaces
            .get(prefix)
            .ok_or_else(|| anyhow!("undeclared XML prefix {prefix}"))?
            .clone(),
        None if !attribute => namespaces.get("").cloned().unwrap_or_default(),
        None => String::new(),
    };
    Ok((uri, name.local().to_owned()))
}

fn qname_value(text: &str, namespaces: &Namespaces) -> String {
    if let Some((prefix, local)) = text.split_once(':')
        && let Some(uri) = namespaces.get(prefix)
    {
        format!("{{{uri}}}{local}")
    } else {
        text.to_owned()
    }
}

fn signature(element: &XmlElement, inherited: &Namespaces) -> Result<Signature> {
    let mut namespaces = inherited.clone();
    for attribute in element.attributes() {
        if let AttributeKind::Namespace(prefix) = attribute.kind() {
            namespaces.insert(
                prefix.clone().unwrap_or_default(),
                attribute.value().to_owned(),
            );
        }
    }
    let name = expanded(element.name(), &namespaces, false)?;
    let mut attrs = BTreeMap::new();
    for attribute in element.attributes() {
        if let AttributeKind::Ordinary(key) = attribute.kind() {
            let key = expanded(key, &namespaces, true)?;
            let value = if key.0 == schema::XML_SCHEMA_INSTANCE_NAMESPACE
                && key.1 == schema::XML_TYPE_ATTRIBUTE
            {
                qname_value(attribute.value(), &namespaces)
            } else {
                attribute.value().to_owned()
            };
            ensure!(
                attrs.insert(key, value).is_none(),
                "duplicate EDS XML attribute"
            );
        }
    }
    let mut text = String::new();
    let mut children = Vec::new();
    for child in element.children() {
        match child {
            XmlNode::Element(child) => children.push(signature(child, &namespaces)?),
            XmlNode::Text(value) => text.push_str(value.value()),
            XmlNode::CData(value) => text.push_str(value.value()),
            XmlNode::Comment(_) => {}
            _ => bail!("unsupported EDS XML node"),
        }
    }
    if !children.is_empty() && text.trim().is_empty() {
        text.clear();
    }
    if matches!(
        name.1.as_str(),
        schema::XML_PROPERTIES | schema::XML_INTERNAL_INFO
    ) {
        children.sort();
    }
    let text = if name.0 == schema::XML_CORE_NAMESPACE && name.1 == schema::XML_TYPE_NAME {
        qname_value(&text, &namespaces)
    } else {
        native_text(&text)
    };
    Ok(Signature {
        name,
        attrs,
        text,
        children,
    })
}

fn verify_roundtrip(original: &[u8], rendered: &[u8], data_type_normalized: bool) -> Result<()> {
    let source = XmlReader::from_slice(original)?;
    let result = XmlReader::from_slice(rendered)?;
    let mut source = signature(source.root(), &Namespaces::new())?;
    let result = signature(result.root(), &Namespaces::new())?;
    if data_type_normalized {
        // Exactly one namespace-bound property may differ when the measured
        // native multi/zero-key normalization is selected by the compiler.
        let [table] = source.children.as_mut_slice() else {
            bail!("invalid EDS Table source envelope")
        };
        ensure!(
            table.name.0 == schema::XML_METADATA_NAMESPACE && table.name.1 == schema::TABLE_KIND,
            "invalid EDS Table source namespace"
        );
        let properties = table
            .children
            .iter_mut()
            .find(|node| {
                node.name.0 == schema::XML_METADATA_NAMESPACE
                    && node.name.1 == schema::XML_PROPERTIES
            })
            .ok_or_else(|| anyhow!("missing EDS Table properties"))?;
        let mut matching = properties.children.iter_mut().filter(|node| {
            node.name.0 == schema::XML_METADATA_NAMESPACE
                && node.name.1 == schema::TABLE_DATA_TYPE_PROPERTY
        });
        let prop = matching
            .next()
            .ok_or_else(|| anyhow!("missing EDS TableDataType"))?;
        ensure!(
            matching.next().is_none()
                && prop.attrs.is_empty()
                && prop.children.is_empty()
                && prop.text == schema::TABLE_DATA_TYPE_OBJECT,
            "invalid native EDS TableDataType normalization"
        );
        prop.text = schema::TABLE_DATA_TYPE_RECORD.to_owned();
    }
    ensure!(
        source == result,
        "EDS child source contains a property, identity, or child not represented by the native descriptor"
    );
    Ok(())
}
