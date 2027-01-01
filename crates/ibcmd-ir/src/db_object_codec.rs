//! Reusable schema-driven brace codec for heavy 1C DB metadata objects
//! (`BasicDbObject`, `BasicFeature`, `BasicTabularSection`, `BasicCommand`
//! owned commands, `BasicForm` descriptors, `BasicTemplate` descriptors).
//!
//! Pilot concrete classes (`Catalog`, `Document`) supply only declarative
//! [`DbObjectWireSpec`] tables; Wave 2 classes (`ExchangePlan`, charts,
//! `BusinessProcess`, `Task`, `Report`, `DataProcessor`, `Enum`) reuse this
//! engine directly.

pub(crate) mod deferred;
pub use deferred::{PendingField, resolve_indexed_fields};

use std::collections::HashMap;

use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::basic_db_object::{
    CHOICE_DATA_GET_MODE_VALUES, DbCollectionKind, DbCollectionSpec,
    F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING, F_DATA_HISTORY, F_DATA_LOCK_FIELDS,
    F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING, F_INPUT_BY_STRING,
    F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING, FIELD_REF_CLASS_ID, FULL_TEXT_SEARCH_ON_INPUT_VALUES,
    INPUT_MODES_GROUP, SEARCH_STRING_MODE_VALUES,
};
use ibcmd_format_schema::basic_feature::{
    self, F_CHOICE_FOLDERS_AND_ITEMS, F_CHOICE_FORM, F_CHOICE_PARAMETER_LINKS, F_CHOICE_PARAMETERS,
    F_CREATE_ON_INPUT, F_EDIT_FORMAT, F_EXTENDED_EDIT, F_FILL_CHECKING, F_FILL_FROM_FILLING_VALUE,
    F_FILL_VALUE, F_FORMAT, F_LINK_BY_TYPE, F_MARK_NEGATIVES, F_MASK, F_MAX_VALUE, F_MIN_VALUE,
    F_MULTI_LINE, F_PASSWORD_MODE, F_QUICK_CHOICE, F_TOOL_TIP, F_TYPE,
};
use ibcmd_format_schema::basic_form;
use ibcmd_format_schema::basic_register::{
    F_BINARY_DATA_STORAGE_LOCATION_USE, F_BINARY_DATA_STORAGE_LOCATION_USE_FIELD,
};
use ibcmd_format_schema::basic_tabular_section::{
    self, F_LINE_NUMBER_LENGTH, F_STANDARD_ATTRIBUTES as F_TS_STANDARD_ATTRIBUTES,
    F_USE as F_TS_USE,
};
use ibcmd_format_schema::common_command::{
    self, COMMON_COMMAND_CLASS, F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR,
};
use ibcmd_format_schema::extension_properties::tabular_section_inherits_line_number_length;
use ibcmd_format_schema::external_data_source as eds;
use ibcmd_format_schema::md_object::{
    F_ACTION_ON_CONFIGURATION_OBJECT_MISSING, F_COMMENT, F_EXTENDED_OBJECT, F_NAME,
    F_OBJECT_BELONGING, F_SYNONYM, MdHeaderRevision,
};
use ibcmd_format_schema::{
    BraceSlot, DESIGN_TIME_REFERENCE_CLASS_ID, FieldId, ObjectKind, ProducedTypeSpec, ProfileId,
    ResolvedSchema, RevisionSpec, SlotAccounting, ValueKind, catalog as catalog_schema,
    document as document_schema,
};
use ibcmd_restructure::brace::{Brace, NIL_UUID};
use ibcmd_restructure::brace_list;
use ibcmd_restructure::descriptor::LineNumberLength;

use crate::brace_codec::{
    InlineBrace, decode_tuple_with_revision, encode_tuple, parse_const_default,
};
use crate::ir::{
    DbWriteCompat, GeneratedTypeIr, IrObject, IrValue, OwnedChildRefIr, RefResolver, TypedValueIr,
};
use crate::md_header::{MdObjectHeader, ObjectBelonging, PropertyState};
use crate::typed_value::{
    OwnerContext, decode_bool_wire, decode_characteristics_brace,
    decode_choice_parameter_links_brace, decode_choice_parameters_brace, decode_enum_wire,
    decode_field_ref_list_brace, decode_link_by_type_brace, decode_localized_brace,
    decode_standard_attributes_brace, decode_stored_value, encode_characteristics_brace,
    encode_choice_parameter_links_brace, encode_choice_parameters_brace, encode_enum_wire,
    encode_field_ref_list_brace, encode_link_by_type_brace, encode_standard_attributes_brace,
    encode_typed_value_brace, line_number_marker, resolve_name_or_raw, resolve_uuid_or_explicit,
};
use crate::wire::{as_atom, as_i64, as_list, as_str, encode_localized, is_uuid, item};

/// Declarative wire layout binding for one concrete `BasicDbObject` subclass.
#[derive(Clone, Copy, Debug)]
pub struct DbObjectWireSpec {
    pub kind: ObjectKind,
    pub owner_revisions: &'static [RevisionSpec],
    pub legacy_owner_tag: &'static str,
    pub modern_owner_tag: &'static str,
    pub collections: &'static [DbCollectionSpec],
    pub child_xml_order: &'static [&'static str],
    pub standard_attributes: &'static [(&'static str, i64)],
    pub produced_types: &'static [ProducedTypeSpec],
}

pub const CATALOG_WIRE_SPEC: DbObjectWireSpec = DbObjectWireSpec {
    kind: ObjectKind::Catalog,
    owner_revisions: catalog_schema::OWNER_REVISIONS,
    legacy_owner_tag: "56",
    modern_owner_tag: "57",
    collections: catalog_schema::COLLECTIONS,
    child_xml_order: catalog_schema::CHILD_XML_ORDER,
    standard_attributes: catalog_schema::STANDARD_ATTRIBUTES,
    produced_types: catalog_schema::PRODUCED_TYPES,
};

pub const DOCUMENT_WIRE_SPEC: DbObjectWireSpec = DbObjectWireSpec {
    kind: ObjectKind::Document,
    owner_revisions: document_schema::OWNER_REVISIONS,
    legacy_owner_tag: "40",
    modern_owner_tag: "40",
    collections: document_schema::COLLECTIONS,
    child_xml_order: document_schema::CHILD_XML_ORDER,
    standard_attributes: document_schema::STANDARD_ATTRIBUTES,
    produced_types: document_schema::PRODUCED_TYPES,
};

/// Looks up the declarative [`DbObjectWireSpec`] for `kind`.
pub fn db_wire_spec(kind: ObjectKind) -> Option<&'static DbObjectWireSpec> {
    match kind {
        ObjectKind::Catalog => Some(&CATALOG_WIRE_SPEC),
        ObjectKind::Document => Some(&DOCUMENT_WIRE_SPEC),
        _ => crate::register_codec::db_wire_spec(kind)
            .or_else(|| crate::application_codec::db_wire_spec(kind)),
    }
}

/// Generated type name for `(kind, category, object_name, child_name)` derived
/// from [`ProducedTypeSpec::designer_type_prefix`].
pub fn generated_type_name(
    kind: ObjectKind,
    category: &str,
    object_name: &str,
    child_name: Option<&str>,
) -> String {
    let schema = ResolvedSchema::resolve_cached(kind, ProfileId::V8_3_27);
    let prefix = schema
        .produced_types
        .iter()
        .find(|pt| pt.category == category)
        .map_or(category, |pt| pt.designer_type_prefix);
    match child_name {
        Some(child) => format!("{prefix}.{object_name}.{child}"),
        None => format!("{prefix}.{object_name}"),
    }
}

// ---------------------------------------------------------------------------
// Generic BasicDbObject Row Decode / Encode
// ---------------------------------------------------------------------------

/// Fast identity-only decoder for building a configuration name index from a
/// standalone stored row without resolving cross-object references.
pub fn decode_db_object_names(row: &Brace, spec: &DbObjectWireSpec) -> Result<IrObject> {
    let kind_name = spec.kind.xml_name();
    let root = as_list(row, kind_name)?;
    if as_atom(item(root, 0, kind_name)?, kind_name)? != "1" {
        bail!("{kind_name}: row must start with 1");
    }
    let owner_items = as_list(item(root, 1, kind_name)?, kind_name)?;
    let owner_tag = as_atom(item(owner_items, 0, kind_name)?, kind_name)?;
    let slots = spec
        .owner_revisions
        .iter()
        .find(|rev| rev.revision_tag == owner_tag && rev.arity == owner_items.len())
        .map(|revision| revision.slots)
        .or_else(|| match spec.kind {
            ObjectKind::ExchangePlan => ibcmd_format_schema::exchange_plan::identity_only_slots(
                owner_tag,
                owner_items.len(),
            ),
            _ => None,
        })
        .ok_or_else(|| {
            anyhow!(
                "{kind_name}: unsupported owner revision {owner_tag} with {} slots",
                owner_items.len()
            )
        })?;

    let header_slot = slots
        .iter()
        .position(|slot| matches!(slot, SlotAccounting::Header | SlotAccounting::WrappedHeader))
        .ok_or_else(|| anyhow!("{kind_name}: revision missing Header slot"))?;
    let header = MdObjectHeader::decode(&owner_items[header_slot])?;

    let mut object = IrObject::new(spec.kind, &header.uuid);
    object.set(F_NAME, IrValue::Str(header.name.clone()));
    object.header = Some(header.clone());

    let mut gen_type_ids: HashMap<&'static str, String> = HashMap::new();
    let mut gen_value_ids: HashMap<&'static str, String> = HashMap::new();
    let mut gen_order: Vec<&'static str> = Vec::new();
    for (index, accounting) in slots.iter().enumerate() {
        match accounting {
            SlotAccounting::Field(id)
                if *id == ibcmd_format_schema::chart_of_characteristic_types::F_TYPE =>
            {
                object.set(*id, IrValue::TypePattern(owner_items[index].clone()));
            }
            SlotAccounting::GeneratedTypeId(category) => {
                if !gen_order.contains(category) {
                    gen_order.push(category);
                }
                gen_type_ids.insert(
                    category,
                    as_atom(&owner_items[index], category)?.to_ascii_lowercase(),
                );
            }
            SlotAccounting::GeneratedValueId(category) => {
                if !gen_order.contains(category) {
                    gen_order.push(category);
                }
                gen_value_ids.insert(
                    category,
                    as_atom(&owner_items[index], category)?.to_ascii_lowercase(),
                );
            }
            _ => {}
        }
    }
    for category in gen_order {
        object.generated_types.push(GeneratedTypeIr {
            category: category.to_owned(),
            type_id: gen_type_ids.remove(category).unwrap_or_default(),
            value_id: gen_value_ids.remove(category).unwrap_or_default(),
        });
    }

    let stored_collections = read_collections(root, kind_name)?;

    for coll_spec in spec.collections {
        let Some(&members) = stored_collections.get(coll_spec.class_uuid) else {
            continue;
        };
        match coll_spec.kind {
            DbCollectionKind::Attributes(attr_kind) => {
                for stored_item in members {
                    let wrapper = as_list(
                        item(as_list(stored_item, "attr")?, 0, "attr")?,
                        "attr wrapper",
                    )?;
                    let body = as_list(item(wrapper, 1, "attr body")?, "attr body")?;
                    let typed = as_list(item(body, 1, "typed header")?, "typed header")?;
                    let attr_head = MdObjectHeader::decode(item(typed, 1, "attr header")?)?;
                    let mut child = IrObject::new(attr_kind, &attr_head.uuid);
                    child.set(F_NAME, IrValue::Str(attr_head.name.clone()));
                    child.header = Some(attr_head);
                    object.children.push(child);
                }
            }
            DbCollectionKind::Commands {
                kind: cmd_kind,
                owner_wrapper,
            } => {
                for stored_item in members {
                    let inner_pair =
                        as_list(item(as_list(stored_item, "cmd")?, 0, "cmd")?, "cmd inner")?;
                    let payload = item(inner_pair, 1, "cmd payload")?;
                    let body = if owner_wrapper {
                        item(as_list(payload, "cmd wrapper")?, 3, "cmd body")?
                    } else {
                        payload
                    };
                    let details = as_list(
                        item(as_list(body, "cmd body")?, 2, "cmd details")?,
                        "cmd details",
                    )?;
                    let cmd_head = MdObjectHeader::decode(item(details, 9, "cmd header")?)?;
                    let mut child = IrObject::new(cmd_kind, &cmd_head.uuid);
                    child.set(F_NAME, IrValue::Str(cmd_head.name.clone()));
                    child.header = Some(cmd_head);
                    object.children.push(child);
                }
            }
            DbCollectionKind::TabularSections(ts_kind) => {
                for stored_item in members {
                    let (wrapped_node, stored_attrs) = section_parts(stored_item, ts_kind)?;
                    let wrapped = as_list(wrapped_node, "ts wrapper")?;
                    let record = as_list(item(wrapped, 1, "ts record")?, "ts record")?;
                    let ts_head = MdObjectHeader::decode(item(record, 5, "ts header")?)?;
                    let mut ts = IrObject::new(ts_kind, &ts_head.uuid);
                    ts.set(F_NAME, IrValue::Str(ts_head.name.clone()));
                    ts.generated_types.push(GeneratedTypeIr {
                        category: "TabularSection".to_owned(),
                        type_id: as_atom(item(record, 1, "ts type_id")?, "ts type_id")?
                            .to_ascii_lowercase(),
                        value_id: as_atom(item(record, 2, "ts value_id")?, "ts value_id")?
                            .to_ascii_lowercase(),
                    });
                    ts.generated_types.push(GeneratedTypeIr {
                        category: "TabularSectionRow".to_owned(),
                        type_id: as_atom(item(record, 3, "row type_id")?, "row type_id")?
                            .to_ascii_lowercase(),
                        value_id: as_atom(item(record, 4, "row value_id")?, "row value_id")?
                            .to_ascii_lowercase(),
                    });
                    ts.header = Some(ts_head);
                    for stored_attr in stored_attrs {
                        let wrapper = as_list(
                            item(as_list(stored_attr, "ts attr")?, 0, "ts attr")?,
                            "ts attr wrapper",
                        )?;
                        let body = as_list(item(wrapper, 1, "ts attr body")?, "ts attr body")?;
                        let typed =
                            as_list(item(body, 1, "ts attr typed header")?, "ts attr typed")?;
                        let attr_head = MdObjectHeader::decode(item(typed, 1, "ts attr header")?)?;
                        let mut child = IrObject::new(
                            basic_tabular_section::tabular_section_attribute_kind(ts_kind),
                            &attr_head.uuid,
                        );
                        child.set(F_NAME, IrValue::Str(attr_head.name.clone()));
                        child.header = Some(attr_head);
                        ts.children.push(child);
                    }
                    object.children.push(ts);
                }
            }
            DbCollectionKind::SimpleInline(kind) => {
                let schema = ResolvedSchema::resolve_cached(kind, ProfileId::V8_3_27);
                let (header_slot, is_typed_header) = schema
                    .revision
                    .slots
                    .iter()
                    .enumerate()
                    .find_map(|(i, slot)| match slot {
                        SlotAccounting::Header | SlotAccounting::WrappedHeader => Some((i, false)),
                        SlotAccounting::TypedHeader(_) => Some((i, true)),
                        _ => None,
                    })
                    .ok_or_else(|| anyhow!("missing child header"))?;
                for stored in members {
                    let tuple = inline_tuple(stored)?;
                    let slot_node = item(
                        as_list(tuple, kind.xml_name())?,
                        header_slot,
                        kind.xml_name(),
                    )?;
                    let header_node = if is_typed_header {
                        item(as_list(slot_node, "typed header")?, 1, "typed header")?
                    } else {
                        slot_node
                    };
                    let head = MdObjectHeader::decode(header_node)?;
                    let mut child = IrObject::new(kind, &head.uuid);
                    child.set(F_NAME, IrValue::Str(head.name.clone()));
                    child.header = Some(head);
                    object.children.push(child);
                }
            }
            DbCollectionKind::Forms(_)
            | DbCollectionKind::OwnedRefs { .. }
            | DbCollectionKind::Templates => {}
        }
    }

    Ok(object)
}

fn inline_tuple(stored: &Brace) -> Result<&Brace> {
    match as_list(stored, "inline child")? {
        [tuple, tail] if tail == &Brace::num(0) => Ok(tuple),
        _ => bail!("invalid inline child"),
    }
}

pub fn decode_db_object_row(
    row: &Brace,
    spec: &DbObjectWireSpec,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let kind_name = spec.kind.xml_name();
    let root = as_list(row, kind_name)?;
    if as_atom(item(root, 0, kind_name)?, kind_name)? != "1" {
        bail!("{kind_name}: row must start with 1");
    }
    let owner_items = as_list(item(root, 1, kind_name)?, kind_name)?;
    let owner_tag = as_atom(item(owner_items, 0, kind_name)?, kind_name)?;
    let revision = spec
        .owner_revisions
        .iter()
        .find(|rev| rev.revision_tag == owner_tag && rev.arity == owner_items.len())
        .ok_or_else(|| {
            anyhow!(
                "{kind_name}: unsupported owner revision {owner_tag} with {} slots",
                owner_items.len()
            )
        })?;

    // An 8.5 writer can store a newer report under 8.3.27 compatibility.
    // Decode its full row before projecting it to the requested dialect.
    let owner_profile = if matches!(spec.kind, ObjectKind::Report | ObjectKind::ExternalReport) {
        if spec.kind == ObjectKind::Report && owner_tag == "21" {
            profile.max(ibcmd_format_schema::report::MAIN_ANALYTICS_SYSTEM_SCHEMA_FIELD.min_profile)
        } else if (spec.kind == ObjectKind::Report && owner_tag == "20")
            || (spec.kind == ObjectKind::ExternalReport && owner_tag == spec.modern_owner_tag)
        {
            profile.max(ibcmd_format_schema::report::AUXILIARY_VARIANT_FORM_FIELD.min_profile)
        } else {
            profile
        }
    } else {
        profile
    };
    let schema = ResolvedSchema::resolve_cached(spec.kind, owner_profile);

    // Decode header first so OwnerContext is available for field refs, standard
    // attributes, and generated type names.
    let header_slot = revision
        .slots
        .iter()
        .position(|slot| matches!(slot, SlotAccounting::Header | SlotAccounting::WrappedHeader))
        .ok_or_else(|| anyhow!("{kind_name}: revision missing Header slot"))?;
    let header = MdObjectHeader::decode(&owner_items[header_slot])?;
    let full_name = resolver
        .name_of(&header.uuid)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{kind_name}.{}", header.name));
    let owner_ctx = OwnerContext {
        kind: kind_name,
        full_name: &full_name,
    };

    let mut object = IrObject::new(spec.kind, &header.uuid);
    populate_header_fields(&mut object, &header, schema);

    let mut gen_type_ids: HashMap<&'static str, String> = HashMap::new();
    let mut gen_value_ids: HashMap<&'static str, String> = HashMap::new();
    let mut gen_order: Vec<&'static str> = Vec::new();

    for (index, accounting) in revision.slots.iter().enumerate() {
        match accounting {
            SlotAccounting::RevisionTag
            | SlotAccounting::Header
            | SlotAccounting::WrappedHeader
            | SlotAccounting::IgnoredWithoutOutput
            | SlotAccounting::DeferredUnmodeled
            | SlotAccounting::TypedHeader(_)
            | SlotAccounting::AttributeBody
            | SlotAccounting::HandlerModule(_)
            | SlotAccounting::HandlerMethod(_)
            | SlotAccounting::IgnoredWithDefault(_)
            | SlotAccounting::FieldPairSecond(_) => {}
            SlotAccounting::GeneratedTypeId(category) => {
                let id = as_atom(&owner_items[index], category)?.to_ascii_lowercase();
                if !gen_order.contains(category) {
                    gen_order.push(category);
                }
                gen_type_ids.insert(category, id);
            }
            SlotAccounting::GeneratedValueId(category) => {
                let id = as_atom(&owner_items[index], category)?.to_ascii_lowercase();
                if !gen_order.contains(category) {
                    gen_order.push(category);
                }
                gen_value_ids.insert(category, id);
            }
            SlotAccounting::ThisNode => {
                let id = as_atom(&owner_items[index], "ThisNode")?;
                if !is_uuid(id) {
                    bail!("invalid ExchangePlan ThisNode");
                }
                object.this_node = Some(id.to_ascii_lowercase());
            }
            SlotAccounting::NilUuidDefault => {
                if !is_uuid(as_atom(&owner_items[index], "reserved UUID")?) {
                    bail!("invalid reserved UUID");
                }
            }
            SlotAccounting::ConstDefault(expected) => {
                let actual = owner_items[index].format_inline();
                if actual != *expected {
                    bail!("{kind_name} slot {index}: expected `{expected}`, got `{actual}`");
                }
            }
            SlotAccounting::FieldGroup(group) => {
                decode_field_group(&mut object, &owner_items[index], group, schema, kind_name)?;
            }
            SlotAccounting::Field(field_id) => {
                let field_spec = schema
                    .field(*field_id)
                    .ok_or_else(|| anyhow!("missing FieldSpec {}", field_id.0))?;
                if spec.kind == ObjectKind::AccountingRegister
                    && *field_id == ibcmd_format_schema::basic_db_object::F_STANDARD_ATTRIBUTES
                    && owner_items[index]
                        == brace_list![Brace::num(1), brace_list![Brace::num(1), Brace::num(0)]]
                {
                    use ibcmd_format_schema::accounting_register::{
                        F_CHART_OF_ACCOUNTS, F_CORRESPONDENCE, F_PERIOD_ADJUSTMENT_LENGTH,
                    };
                    let slot = |id| {
                        revision
                            .slots
                            .iter()
                            .position(|s| matches!(s,SlotAccounting::Field(value) if *value==id))
                            .and_then(|i| owner_items.get(i))
                    };
                    if owner_tag != "21"
                        || slot(F_CHART_OF_ACCOUNTS) != Some(&Brace::nil_uuid())
                        || slot(F_CORRESPONDENCE) != Some(&Brace::num(0))
                        || slot(F_PERIOD_ADJUSTMENT_LENGTH)
                            .is_some_and(|value| value != &Brace::num(0))
                    {
                        bail!("unknown empty standard attribute set for this accounting register")
                    }
                    object.set(
                        *field_id,
                        IrValue::StandardAttributes(
                            crate::register_codec::default_accounting_attributes(&full_name),
                        ),
                    );
                    continue;
                }
                let val = decode_db_field_value(
                    &owner_items[index],
                    field_spec,
                    schema.profile,
                    spec.standard_attributes,
                    owner_ctx,
                    resolver,
                )?;
                object.set(*field_id, val);
            }
        }
    }

    for category in gen_order {
        let type_id = gen_type_ids.remove(category).unwrap_or_default();
        let value_id = gen_value_ids.remove(category).unwrap_or_default();
        object.generated_types.push(GeneratedTypeIr {
            category: category.to_owned(),
            type_id,
            value_id,
        });
    }

    // Fill omitted slots from historical owner revisions declaratively.
    if revision.arity != schema.revision.arity
        || revision.revision_tag != schema.revision.revision_tag
    {
        fill_historical_db_defaults(&mut object, schema)?;
    }

    if spec.kind == ObjectKind::InformationRegister {
        use ibcmd_format_schema::information_register::{
            F_MAIN_FILTER_ON_PERIOD, F_PERIODICITY, F_WRITE_MODE,
        };
        let filter = ibcmd_schema::information_register_policy::main_filter_on_period(
            object
                .get(F_MAIN_FILTER_ON_PERIOD)
                .and_then(IrValue::as_bool)
                .ok_or_else(|| anyhow!("missing period filter"))?,
            object
                .get(F_PERIODICITY)
                .and_then(IrValue::as_str)
                .unwrap_or_default(),
            object
                .get(F_WRITE_MODE)
                .and_then(IrValue::as_str)
                .unwrap_or_default(),
        )
        .ok_or_else(|| anyhow!("unsupported information-register filter policy"))?;
        object.set(F_MAIN_FILTER_ON_PERIOD, IrValue::Bool(filter));
    }
    // Decode collections `{<class_uuid>, <count>, <items>...}`.
    let stored_collections = read_collections(root, kind_name)?;

    for &xml_tag in spec.child_xml_order {
        for coll_spec in spec.collections {
            if coll_spec.xml_tag != xml_tag {
                continue;
            }
            let Some(&members) = stored_collections.get(coll_spec.class_uuid) else {
                bail!(
                    "{kind_name}: row has no collection {}",
                    coll_spec.class_uuid
                );
            };
            match coll_spec.kind {
                DbCollectionKind::Attributes(attr_kind) => {
                    for stored_item in members {
                        object.children.push(decode_attribute_item(
                            stored_item,
                            attr_kind,
                            profile,
                            owner_ctx,
                            resolver,
                        )?);
                    }
                }
                DbCollectionKind::TabularSections(ts_kind) => {
                    for stored_item in members {
                        object.children.push(decode_tabular_section_item(
                            stored_item,
                            ts_kind,
                            profile,
                            owner_ctx,
                            &header.name,
                            resolver,
                        )?);
                    }
                }
                DbCollectionKind::Commands {
                    kind: cmd_kind,
                    owner_wrapper,
                } => {
                    for stored_item in members {
                        object.children.push(decode_owned_command_item(
                            stored_item,
                            cmd_kind,
                            owner_wrapper,
                            profile,
                            resolver,
                        )?);
                    }
                }
                DbCollectionKind::SimpleInline(kind) => {
                    use ibcmd_format_schema::enum_object::{
                        ENUM_VALUE_BASE, ENUM_VALUE_COLOR_FIELD,
                    };
                    let schema = ResolvedSchema::resolve_cached(kind, profile);
                    for stored in members {
                        let tuple = inline_tuple(stored)?;
                        let (schema, revision) = if kind != ObjectKind::EnumValue {
                            (schema, &schema.revision)
                        } else if tuple
                            .as_list()
                            .and_then(|v| v.first())
                            .and_then(Brace::as_atom)
                            == Some(ENUM_VALUE_BASE.revision.revision_tag)
                        {
                            (schema, &ENUM_VALUE_BASE.revision)
                        } else {
                            // The writer may store a colour even for a 2.20 export.
                            let writer = ResolvedSchema::resolve_cached(
                                kind,
                                profile.max(ENUM_VALUE_COLOR_FIELD.min_profile),
                            );
                            (writer, &writer.revision)
                        };
                        object.children.push(decode_tuple_with_revision(
                            tuple, schema, revision, resolver,
                        )?);
                    }
                }
                DbCollectionKind::Forms(form_kind)
                | DbCollectionKind::OwnedRefs {
                    kind: form_kind, ..
                } => {
                    for stored_item in members {
                        let uuid = as_atom(stored_item, xml_tag)?.to_ascii_lowercase();
                        let short_name = owned_short_name(xml_tag, &uuid, &full_name, resolver)?;
                        object.owned_refs.push(OwnedChildRefIr {
                            kind: form_kind,
                            xml_tag: xml_tag.to_owned(),
                            short_name,
                            uuid,
                        });
                    }
                }
                DbCollectionKind::Templates => {
                    for stored_item in members {
                        let uuid = as_atom(stored_item, "Template uuid")?.to_ascii_lowercase();
                        let short_name = owned_short_name("Template", &uuid, &full_name, resolver)?;
                        object.owned_refs.push(OwnedChildRefIr {
                            kind: ObjectKind::Template,
                            xml_tag: "Template".to_owned(),
                            short_name,
                            uuid,
                        });
                    }
                }
            }
        }
    }

    validate_table_field_lists(&object, revision, owner_items)?;
    Ok(object)
}

/// Check the list framing and yield each stored identity for strict reference
/// indexes. The caller resolves the ID and checks its permitted owner or kind.
pub fn checked_reference_ids(
    node: &Brace,
    field: FieldId,
) -> Result<impl Iterator<Item = Result<&str>>> {
    use ibcmd_format_schema::document_journal::F_REGISTERED_DOCUMENTS;
    let label = field.0;
    let catalog_or_journal = matches!(field, catalog_schema::F_OWNERS | F_REGISTERED_DOCUMENTS);
    let (list, class_id, ref_kind) = match field {
        _ if field == eds::F_KEY_FIELDS || catalog_or_journal => {
            (node, DESIGN_TIME_REFERENCE_CLASS_ID, 1)
        }
        F_INPUT_BY_STRING | F_DATA_LOCK_FIELDS => {
            let [tag, list] = as_list(node, label)? else {
                bail!("invalid {label} wrapper")
            };
            if tag != &Brace::num(1) {
                bail!("invalid {label} wrapper tag")
            }
            (list, FIELD_REF_CLASS_ID, 0)
        }
        _ => bail!("unsupported reference list {label}"),
    };
    let [tag, count, refs @ ..] = as_list(list, label)? else {
        bail!("missing {label} list")
    };
    if catalog_or_journal && !as_atom(count, label)?.bytes().all(|b| b.is_ascii_digit()) {
        bail!("invalid {label} count")
    }
    if tag != &Brace::num(0) || as_i64(count, label)? != refs.len() as i64 {
        bail!("invalid {label} count")
    }
    Ok(refs.iter().map(move |reference| {
        let [marker, class, body] = as_list(reference, label)? else {
            bail!("invalid {label} member")
        };
        let [kind, id] = as_list(body, label)? else {
            bail!("invalid {label} payload")
        };
        let class = as_atom(class, label)?;
        // The owner and journal indexes accept either case of the class UUID.
        let matches_class = if catalog_or_journal {
            class.eq_ignore_ascii_case(class_id)
        } else {
            class == class_id
        };
        if marker.as_str() != Some("#") || !matches_class || kind != &Brace::num(ref_kind) {
            bail!("invalid {label} reference")
        }
        as_atom(id, label)
    }))
}

// The resolver indexes all tables and may be lookup-only. Check the stored
// identities against the local collection after decoding every child.
fn validate_table_field_lists(
    object: &IrObject,
    revision: &RevisionSpec,
    owner: &[Brace],
) -> Result<()> {
    if object.kind != ObjectKind::ExternalDataSourceTable {
        return Ok(());
    }
    for (slot, node) in revision.slots.iter().zip(owner) {
        let SlotAccounting::Field(
            field @ (eds::F_KEY_FIELDS | F_INPUT_BY_STRING | F_DATA_LOCK_FIELDS),
        ) = *slot
        else {
            continue;
        };
        for id in checked_reference_ids(node, field)? {
            let id = id?;
            if !object.children.iter().any(|child| {
                child.kind == ObjectKind::ExternalDataSourceField
                    && child.uuid.eq_ignore_ascii_case(id)
            }) {
                bail!(
                    "{} reference {id} is not a field of {}",
                    field.0,
                    object.name()
                );
            }
        }
    }
    Ok(())
}

pub fn encode_db_object_row(
    object: &IrObject,
    spec: &DbObjectWireSpec,
    profile: ProfileId,
    compat: DbWriteCompat,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_db_object_row_with_builtins(object, spec, profile, compat, resolver, &[])
}

/// The cube dimension's implicit fields have physical identities that Designer
/// XML does not contain. Only their declared non-XML slots accept held values.
pub fn encode_db_object_row_with_builtins(
    object: &IrObject,
    spec: &DbObjectWireSpec,
    profile: ProfileId,
    compat: DbWriteCompat,
    resolver: &dyn RefResolver,
    builtins: &[(usize, Brace)],
) -> Result<Brace> {
    let kind_name = spec.kind.xml_name();
    let schema = ResolvedSchema::resolve_cached(spec.kind, profile);
    let adopted = object.is_adopted();
    let full_name = resolver
        .name_of(&object.uuid)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{kind_name}.{}", object.name()));
    crate::typed_value::validate_link_owners(object, &full_name)?;
    let target_tag = if object.kind == ObjectKind::AccountingRegister
        && object
            .get(ibcmd_format_schema::accounting_register::F_PERIOD_ADJUSTMENT_LENGTH)
            .and_then(IrValue::as_int)
            .is_some_and(|v| v > 0)
    {
        "22"
    } else if compat.is_modern() || spec.legacy_owner_tag == spec.modern_owner_tag {
        schema.revision.revision_tag
    } else {
        spec.legacy_owner_tag
    };
    let revision = if target_tag == schema.revision.revision_tag {
        &schema.revision
    } else {
        spec.owner_revisions
            .iter()
            .find(|r| r.revision_tag == target_tag)
            .ok_or_else(|| anyhow!("missing {kind_name} revision {target_tag}"))?
    };
    let mut owner_items = Vec::with_capacity(revision.arity);
    for (index, accounting) in revision.slots.iter().enumerate() {
        match accounting {
            SlotAccounting::RevisionTag => {
                owner_items.push(Brace::atom(revision.revision_tag));
            }
            SlotAccounting::Header => {
                owner_items.push(
                    build_header_from_ir(object, schema)?
                        .encode_to(MdHeaderRevision::for_profile(profile))?,
                );
            }
            SlotAccounting::WrappedHeader => {
                let header = build_header_from_ir(object, schema)?
                    .encode_to(MdHeaderRevision::for_profile(profile))?;
                owner_items.push(brace_list![Brace::num(0), header]);
            }
            SlotAccounting::GeneratedTypeId(category) => {
                let id = find_generated_type(object, category)?.type_id.as_str();
                owner_items.push(Brace::uuid(id));
            }
            SlotAccounting::GeneratedValueId(category) => {
                let id = find_generated_type(object, category)?.value_id.as_str();
                owner_items.push(Brace::uuid(id));
            }
            SlotAccounting::FieldGroup(group) => {
                owner_items.push(encode_field_group(object, group, schema, adopted)?);
            }
            SlotAccounting::Field(field_id) => {
                let field_spec = schema
                    .field(*field_id)
                    .ok_or_else(|| anyhow!("missing FieldSpec {}", field_id.0))?;
                // A standard marker carries no owner on the wire. Check its
                // qualified input before reducing it to that relative code.
                if object.kind != ObjectKind::ExternalDataSourceTable
                    && let Some(IrValue::FieldRefList(fields)) = object.get(*field_id)
                {
                    for field in fields {
                        // ConfigIndex only has a forward map for inline children.
                        // The descriptor already holds the declarations, even
                        // when InputByString precedes them in the source.
                        let text = field.trim();
                        let id = text.strip_prefix("0:").unwrap_or(text);
                        if is_uuid(id)
                            && object.children.iter().any(|child| {
                                let is_field = |member: &IrObject| {
                                    member.uuid.eq_ignore_ascii_case(id)
                                        && (basic_feature::attribute_wrapper_revisions(member.kind)
                                            .is_some()
                                            || member.kind == ObjectKind::DocumentJournalColumn)
                                };
                                is_field(child)
                                    || (child.kind.xml_name()
                                        == ibcmd_schema::metadata_kind::TABULAR_SECTION_KIND
                                        && child.children.iter().any(is_field))
                            })
                        {
                            continue;
                        }
                        crate::typed_value::validate_field_input(&full_name, field, resolver)?;
                    }
                }
                let val = encode_db_field_value(
                    object.get(*field_id),
                    field_spec,
                    spec.standard_attributes,
                    kind_name,
                    compat,
                    adopted,
                    resolver,
                )?;
                owner_items.push(val);
            }
            SlotAccounting::ThisNode => {
                let uuid = object
                    .this_node
                    .as_deref()
                    .filter(|v| is_uuid(v))
                    .ok_or_else(|| anyhow!("missing or invalid InternalInfo/ThisNode"))?;
                owner_items.push(Brace::uuid(uuid));
            }
            SlotAccounting::NilUuidDefault => owner_items.push(Brace::nil_uuid()),
            SlotAccounting::ConstDefault(raw) => {
                owner_items.push(crate::brace_codec::parse_const_default(raw)?);
            }
            SlotAccounting::IgnoredWithoutOutput
                if object.kind == ObjectKind::ExternalDataSourceCubeDimensionTable =>
            {
                let (_, value) = builtins
                    .iter()
                    .find(|(slot, _)| *slot == index)
                    .ok_or_else(|| {
                        anyhow!("{kind_name} requires retained built-in field at slot {index}")
                    })?;
                owner_items.push(value.clone());
            }
            SlotAccounting::IgnoredWithoutOutput
            | SlotAccounting::DeferredUnmodeled
            | SlotAccounting::TypedHeader(_)
            | SlotAccounting::AttributeBody
            | SlotAccounting::HandlerModule(_)
            | SlotAccounting::HandlerMethod(_)
            | SlotAccounting::IgnoredWithDefault(_)
            | SlotAccounting::FieldPairSecond(_) => {
                bail!("{kind_name} slot {index} cannot be encoded");
            }
        }
    }

    validate_table_field_lists(object, revision, &owner_items)?;
    // Encode collections in UUID-sorted wire order.
    let mut collections = Vec::with_capacity(spec.collections.len());
    for coll_spec in spec.collections {
        let items: Vec<Brace> = match coll_spec.kind {
            DbCollectionKind::Attributes(attr_kind) => object
                .children
                .iter()
                .filter(|c| c.kind == attr_kind)
                .map(|c| encode_attribute_item(c, profile, compat, resolver))
                .collect::<Result<Vec<_>>>()?,
            DbCollectionKind::TabularSections(ts_kind) => object
                .children
                .iter()
                .filter(|c| c.kind == ts_kind)
                .map(|c| encode_tabular_section_item(c, kind_name, profile, compat, resolver))
                .collect::<Result<Vec<_>>>()?,
            DbCollectionKind::Commands {
                kind: cmd_kind,
                owner_wrapper,
            } => object
                .children
                .iter()
                .filter(|c| c.kind == cmd_kind)
                .map(|c| encode_owned_command_item(c, owner_wrapper, profile, resolver))
                .collect::<Result<Vec<_>>>()?,
            DbCollectionKind::SimpleInline(kind) => {
                let schema = ResolvedSchema::resolve_cached(kind, profile);
                object
                    .children
                    .iter()
                    .filter(|child| child.kind == kind)
                    .map(|child| {
                        Ok(brace_list![
                            encode_tuple(child, schema, resolver)?,
                            Brace::num(0)
                        ])
                    })
                    .collect::<Result<Vec<_>>>()?
            }
            DbCollectionKind::Forms(_) | DbCollectionKind::OwnedRefs { .. } => {
                encode_owned_refs(object, coll_spec.xml_tag, &full_name, resolver)?
            }
            DbCollectionKind::Templates => {
                encode_owned_refs(object, "Template", &full_name, resolver)?
            }
        };
        collections.push(make_collection(coll_spec.class_uuid, items));
    }

    let mut root = Vec::with_capacity(3 + collections.len());
    root.push(Brace::num(1));
    root.push(Brace::List(owner_items));
    root.push(Brace::num(collections.len() as i64));
    root.extend(collections);
    Ok(Brace::List(root))
}

fn fill_historical_db_defaults(object: &mut IrObject, schema: &ResolvedSchema) -> Result<()> {
    for accounting in schema.revision.slots {
        match accounting {
            SlotAccounting::Field(field_id) => {
                if object.get(*field_id).is_some() {
                    continue;
                }
                let spec = schema
                    .field(*field_id)
                    .ok_or_else(|| anyhow!("missing FieldSpec {}", field_id.0))?;
                let val = if *field_id == F_DATA_HISTORY
                    && object.kind == ObjectKind::InformationRegister
                {
                    IrValue::Enum(Some("DontUse".to_owned()))
                } else if *field_id
                    == ibcmd_format_schema::basic_db_object::F_DATA_LOCK_CONTROL_MODE
                    && object.kind == ObjectKind::Recalculation
                {
                    IrValue::Enum(Some("Automatic".to_owned()))
                } else if *field_id == F_DATA_LOCK_FIELDS {
                    IrValue::FieldRefList(Vec::new())
                } else if matches!(spec.value_kind, ValueKind::Characteristics) {
                    IrValue::Characteristics(Vec::new())
                } else if matches!(spec.value_kind, ValueKind::DesignTimeRef { .. }) {
                    IrValue::Ref(String::new())
                } else if let Some(default_xml) = spec.xml.default_xml {
                    IrValue::parse_text(spec.value_kind, Some(default_xml))?
                } else {
                    bail!(
                        "{:?}: omitted historical field {} has no declarative default",
                        schema.kind,
                        field_id.0
                    );
                };
                object.set(*field_id, val);
            }
            SlotAccounting::FieldGroup(group) => {
                for &field_id in *group {
                    if object.get(field_id).is_some() {
                        continue;
                    }
                    let spec = schema
                        .field(field_id)
                        .ok_or_else(|| anyhow!("missing FieldSpec {}", field_id.0))?;
                    let default_xml = spec.xml.default_xml.ok_or_else(|| {
                        anyhow!(
                            "{:?}: omitted group field {} has no default",
                            schema.kind,
                            field_id.0
                        )
                    })?;
                    object.set(
                        field_id,
                        IrValue::parse_text(spec.value_kind, Some(default_xml))?,
                    );
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn decode_field_group(
    object: &mut IrObject,
    node: &Brace,
    group: &[FieldId],
    schema: &ResolvedSchema,
    kind_name: &str,
) -> Result<()> {
    let items = as_list(node, kind_name)?;
    if group == eds::TABLE_SEARCH_MODES_GROUP {
        let [search, marker, choice] = items else {
            bail!("invalid table search modes")
        };
        if marker != &Brace::num(2) {
            bail!("invalid table search mode marker")
        }
        object.set(
            F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING,
            IrValue::Enum(decode_enum_wire(search, &SEARCH_STRING_MODE_VALUES)?),
        );
        object.set(
            F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING,
            IrValue::Enum(decode_enum_wire(choice, &CHOICE_DATA_GET_MODE_VALUES)?),
        );
        return Ok(());
    }
    if group == INPUT_MODES_GROUP {
        let maps = [
            (
                F_SEARCH_STRING_MODE_ON_INPUT_BY_STRING,
                &SEARCH_STRING_MODE_VALUES,
            ),
            (
                F_FULL_TEXT_SEARCH_ON_INPUT_BY_STRING,
                &FULL_TEXT_SEARCH_ON_INPUT_VALUES,
            ),
            (
                F_CHOICE_DATA_GET_MODE_ON_INPUT_BY_STRING,
                &CHOICE_DATA_GET_MODE_VALUES,
            ),
        ];
        for (idx, (field_id, map)) in maps.into_iter().enumerate() {
            let val = decode_enum_wire(item(items, idx, field_id.0)?, map)?;
            object.set(field_id, IrValue::Enum(val));
        }
        return Ok(());
    }
    for (idx, &field_id) in group.iter().enumerate() {
        let spec = schema
            .field(field_id)
            .ok_or_else(|| anyhow!("missing FieldSpec {}", field_id.0))?;
        let ValueKind::Enum(map) = spec.value_kind else {
            bail!("unsupported FieldGroup member {}", field_id.0);
        };
        let val = decode_enum_wire(item(items, idx, field_id.0)?, map)?;
        object.set(field_id, IrValue::Enum(val));
    }
    Ok(())
}

fn encode_field_group(
    object: &IrObject,
    group: &[FieldId],
    schema: &ResolvedSchema,
    adopted: bool,
) -> Result<Brace> {
    let mut out = Vec::with_capacity(group.len());
    for &field_id in group {
        let spec = schema
            .field(field_id)
            .ok_or_else(|| anyhow!("missing FieldSpec {}", field_id.0))?;
        let ValueKind::Enum(map) = spec.value_kind else {
            bail!("unsupported FieldGroup member {}", field_id.0);
        };
        match object.get(field_id) {
            Some(IrValue::Enum(Some(text))) => {
                out.push(encode_enum_wire(text, map, field_id.0)?);
            }
            None if adopted => {
                out.push(Brace::atom(map.entries[0].brace));
            }
            other => bail!("{}: missing or invalid value {other:?}", field_id.0),
        }
    }
    if group == eds::TABLE_SEARCH_MODES_GROUP {
        out.insert(1, Brace::num(2));
    }
    Ok(Brace::List(out))
}

fn decode_db_field_value(
    node: &Brace,
    spec: &ibcmd_format_schema::FieldSpec,
    profile: ProfileId,
    standard_codes: &[(&'static str, i64)],
    owner: OwnerContext<'_>,
    resolver: &dyn RefResolver,
) -> Result<IrValue> {
    // Both owner fields and child wrapper fields can point to objects
    // whose names have not yet been indexed.
    if resolver.defer_indexed_fields()
        && match spec.value_kind {
            ValueKind::WrappedDesignTimeRef { .. } => {
                deferred::attribute_needs_index(spec.value_kind, node)
            }
            ValueKind::TypedValue
            | ValueKind::DesignTimeRef { .. }
            | ValueKind::DesignTimeRefList { .. }
            | ValueKind::FieldRefList
            | ValueKind::StandardTabularSections
            | ValueKind::StandardAttributes
            | ValueKind::Characteristics => true,
            _ => false,
        }
    {
        return deferred::Source::Db(profile).retain_field(spec, node);
    }
    let label = spec.id.0;
    if matches!(
        spec.id,
        eds::F_FUNCTION_EXPRESSION | eds::F_TABLE_EXPRESSION_IN_DATA_SOURCE
    ) {
        let [code, expression, _, _] = as_list(node, label)? else {
            bail!("invalid {label} wrapper")
        };
        if code != &Brace::num(0) {
            bail!("invalid {label} tag")
        }
        return Ok(IrValue::Str(
            as_str(expression, label)?.replace("\r\n", "\n"),
        ));
    }
    if spec.id == eds::F_KEY_FIELDS {
        let mut names = Vec::new();
        for id in checked_reference_ids(node, spec.id)? {
            names.push(
                resolver
                    .name_of(id?)
                    .ok_or_else(|| anyhow!("unknown key field"))?
                    .to_owned(),
            );
        }
        return Ok(IrValue::FieldRefList(names));
    }
    match spec.value_kind {
        ValueKind::Bool => Ok(IrValue::Bool(decode_bool_wire(node)?)),
        ValueKind::Int => Ok(IrValue::Int(as_i64(node, label)?)),
        ValueKind::UInt => Ok(IrValue::UInt(as_atom(node, label)?.parse()?)),
        ValueKind::TypedValue => Ok(IrValue::TypedValue(decode_stored_value(node)?)),
        ValueKind::Str => Ok(IrValue::Str(as_str(node, label)?.replace("\r\n", "\n"))),
        ValueKind::Localized => Ok(IrValue::Localized(decode_localized_brace(node, label)?)),
        ValueKind::Uuid => Ok(IrValue::Uuid(as_atom(node, label)?.to_ascii_lowercase())),
        ValueKind::Enum(map) => Ok(IrValue::Enum(decode_enum_wire(node, map)?)),
        ValueKind::WrappedDesignTimeRef { .. } => {
            crate::brace_codec::decode_field_value(node, spec.value_kind, resolver, label)
        }
        ValueKind::DesignTimeRef { .. } => {
            let uuid = as_atom(node, label)?;
            let resolved = resolve_name_or_raw(uuid, resolver)?;
            if let Some(prefix) =
                ibcmd_schema::descriptor_values::expected_reference_family_prefix(spec.xml.tag)
                && !resolved.is_empty()
                && !resolved.starts_with(prefix)
                && resolver.absent_object(&resolved) != Some(true)
            {
                bail!(
                    "{} reference {resolved} does not belong to {prefix}",
                    spec.xml.tag
                );
            }
            Ok(IrValue::Ref(resolved))
        }
        ValueKind::DesignTimeRefList { .. } => {
            let fields = as_list(node, label)?;
            let count = usize::try_from(as_i64(item(fields, 1, label)?, label)?)
                .map_err(|_| anyhow!("{label}: negative reference count"))?;
            if count.checked_add(2) != Some(fields.len()) {
                bail!(
                    "{label}: declared {count} references, got {}",
                    fields.len().saturating_sub(2)
                );
            }
            let mut uuids = Vec::with_capacity(count);
            for reference in &fields[2..] {
                let payload = as_list(item(as_list(reference, label)?, 2, label)?, label)?;
                uuids.push(as_atom(item(payload, 1, label)?, label)?);
            }
            // A document's RegisterRecords is a set sorted by UUID on export.
            if spec.xml.tag == "RegisterRecords" {
                uuids.sort_unstable();
            }
            let expected_prefix =
                ibcmd_schema::descriptor_values::expected_reference_family_prefix(spec.xml.tag);
            let mut out = Vec::with_capacity(count);
            for uuid in uuids {
                let resolved = resolve_name_or_raw(uuid, resolver)?;
                if let Some(prefix) = expected_prefix
                    && !resolved.starts_with(prefix)
                    && resolver.absent_object(&resolved) != Some(true)
                {
                    bail!(
                        "{} reference {resolved} does not belong to {prefix}",
                        spec.xml.tag
                    );
                }
                out.push(resolved);
            }
            Ok(IrValue::RefList(out))
        }
        ValueKind::FieldRefList => Ok(IrValue::FieldRefList(decode_field_ref_list_brace(
            node,
            owner.full_name,
            resolver,
            label,
        )?)),
        ValueKind::StandardTabularSections => {
            crate::application_codec::decode_sections(node, owner, resolver)
        }
        ValueKind::StandardAttributes => Ok(IrValue::StandardAttributes(
            decode_standard_attributes_brace(node, standard_codes, owner, resolver)?,
        )),
        ValueKind::Characteristics => Ok(IrValue::Characteristics(decode_characteristics_brace(
            node, resolver,
        )?)),
        ValueKind::TypeDescription => {
            let items = as_list(node, label)?;
            if items.first().and_then(Brace::as_str) != Some("Pattern") {
                bail!("{label}: type description must start with Pattern");
            }
            Ok(IrValue::TypePattern(node.clone()))
        }
        other => bail!("{label}: unsupported DB object value kind {other:?}"),
    }
}

#[allow(clippy::too_many_arguments)]
fn encode_db_field_value(
    value: Option<&IrValue>,
    spec: &ibcmd_format_schema::FieldSpec,
    standard_codes: &[(&'static str, i64)],
    owner_kind: &str,
    compat: DbWriteCompat,
    adopted: bool,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    let label = spec.id.0;
    if matches!(
        spec.id,
        eds::F_FUNCTION_EXPRESSION | eds::F_TABLE_EXPRESSION_IN_DATA_SOURCE
    ) {
        let expression = Brace::str(
            value
                .and_then(IrValue::as_str)
                .unwrap_or_default()
                .replace('\n', "\r\n"),
        );
        return Ok(brace_list![
            Brace::num(0),
            expression.clone(),
            expression,
            brace_list![Brace::num(0), Brace::num(0), Brace::num(0)]
        ]);
    }
    let reference_list = |names: &[String]| {
        crate::typed_value::encode_metadata_ref_list(names, |name| {
            resolve_uuid_or_explicit(name, resolver)
        })
    };
    if spec.id == eds::F_KEY_FIELDS {
        let fields = match value {
            Some(IrValue::FieldRefList(fields)) => fields.as_slice(),
            None => &[],
            _ => bail!("invalid KeyFields"),
        };
        return reference_list(fields);
    }
    match (value, spec.value_kind) {
        (Some(IrValue::Bool(b)), ValueKind::Bool) => Ok(Brace::flag(*b)),
        (None, ValueKind::Bool) if adopted => Ok(Brace::num(0)),
        (Some(IrValue::Int(n)), ValueKind::Int) => Ok(Brace::num(*n)),
        (Some(IrValue::UInt(n)), ValueKind::UInt) => Ok(Brace::atom(*n)),
        (None, ValueKind::UInt) if adopted => {
            let default = spec
                .xml
                .default_xml
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0);
            Ok(Brace::atom(default))
        }
        (Some(IrValue::TypedValue(v)), ValueKind::TypedValue) => {
            encode_typed_value_brace(v, resolver)
        }
        (None, ValueKind::Int) if adopted => Ok(Brace::num(0)),
        (Some(IrValue::Str(s)), ValueKind::Str) => Ok(Brace::str(s.replace('\n', "\r\n"))),
        (None, ValueKind::Str) => Ok(Brace::str("")),
        (Some(IrValue::Localized(l)), ValueKind::Localized) => Ok(encode_localized(l)),
        (None, ValueKind::Localized) => Ok(encode_localized(&[])),
        (Some(IrValue::Enum(Some(s))), ValueKind::Enum(map)) => encode_enum_wire(s, map, label),
        (None, ValueKind::Enum(map)) if adopted => Ok(Brace::atom(map.entries[0].brace)),
        (Some(IrValue::Ref(r)), ValueKind::DesignTimeRef { .. }) => {
            if r.trim().is_empty() {
                Ok(Brace::nil_uuid())
            } else {
                Ok(Brace::uuid(&resolve_uuid_or_explicit(r, resolver)?))
            }
        }
        (None, ValueKind::DesignTimeRef { .. }) => Ok(Brace::nil_uuid()),
        (Some(IrValue::RefList(refs)), ValueKind::DesignTimeRefList { .. }) => reference_list(refs),
        (None, ValueKind::DesignTimeRefList { .. }) => reference_list(&[]),
        (Some(IrValue::Pending(field)), ValueKind::FieldRefList) => {
            field.write_paths(spec.value_kind)
        }
        (Some(IrValue::FieldRefList(fields)), ValueKind::FieldRefList) => {
            encode_field_ref_list_brace(fields, resolver)
        }
        (None, ValueKind::FieldRefList) => encode_field_ref_list_brace(&[], resolver),
        (Some(IrValue::StandardAttributes(attrs)), ValueKind::StandardAttributes) => {
            encode_standard_attributes_brace(attrs, standard_codes, owner_kind, compat, resolver)
        }
        (Some(IrValue::StandardTabularSections(sections)), ValueKind::StandardTabularSections) => {
            crate::application_codec::encode_sections(sections, owner_kind, compat, resolver)
        }
        (None, ValueKind::StandardTabularSections | ValueKind::StandardAttributes) => {
            Ok(brace_list![Brace::num(0)])
        }
        (Some(IrValue::Characteristics(items)), ValueKind::Characteristics) => {
            encode_characteristics_brace(items, resolver)
        }
        (None, ValueKind::Characteristics) => encode_characteristics_brace(&[], resolver),
        (Some(IrValue::TypePattern(pattern)), ValueKind::TypeDescription) => Ok(pattern.clone()),
        (None, ValueKind::TypeDescription) => Ok(Brace::List(vec![Brace::str("Pattern")])),
        (None, _) => bail!("{owner_kind}: missing required property <{}>", spec.xml.tag),
        (Some(other), kind) => {
            bail!("{label}: value {other:?} does not match schema kind {kind:?}")
        }
    }
}

// ---------------------------------------------------------------------------
// BasicFeature / Attribute Codec (CatalogAttribute, DocumentAttribute, TS Attribute)
// ---------------------------------------------------------------------------

// The measured wrappers carry either an explicit mode or a reference.
fn validate_storage_tail(object: &IrObject, revision: &RevisionSpec) -> Result<()> {
    let explicit = |id| object.get(id).is_some_and(|v| !v.matches_default(Some("")));
    let mode = explicit(F_BINARY_DATA_STORAGE_LOCATION_USE);
    let reference = explicit(F_BINARY_DATA_STORAGE_LOCATION_USE_FIELD);
    if mode && reference {
        bail!(
            "{:?} {}: unmeasured binary storage mode and reference together",
            object.kind,
            object.name()
        );
    }
    let stores = |id| revision.slots.contains(&SlotAccounting::Field(id));
    if (mode && !stores(F_BINARY_DATA_STORAGE_LOCATION_USE))
        || (reference && !stores(F_BINARY_DATA_STORAGE_LOCATION_USE_FIELD))
    {
        bail!(
            "{:?} {}: binary storage settings require a modern attribute wrapper",
            object.kind,
            object.name()
        );
    }
    Ok(())
}

pub fn decode_attribute_item(
    stored: &Brace,
    kind: ObjectKind,
    profile: ProfileId,
    owner: OwnerContext<'_>,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let outer = as_list(stored, "Attribute item")?;
    let wrapper = as_list(item(outer, 0, "Attribute wrapper")?, "Attribute wrapper")?;
    let wrapper_tag = as_atom(
        item(wrapper, 0, "Attribute wrapper tag")?,
        "Attribute wrapper",
    )?;
    let wrapper_rev = basic_feature::attribute_wrapper_revision(kind, wrapper_tag, wrapper.len())
        .ok_or_else(|| {
        anyhow!(
            "{kind:?}: unsupported attribute wrapper revision {wrapper_tag} with {} slots",
            wrapper.len()
        )
    })?;

    let schema = ResolvedSchema::resolve_cached(kind, profile);
    let mut object = decode_attribute_body(
        item(wrapper, 1, "Attribute body")?,
        kind,
        schema,
        owner,
        resolver,
    )?;

    // Decode wrapper slots (`Indexing`, optional `Use`, `FullTextSearch`, `DataHistory`).
    for (index, accounting) in wrapper_rev.slots.iter().enumerate() {
        match accounting {
            SlotAccounting::Field(field_id) => {
                if kind == ObjectKind::AccumulationRegisterDimension
                    && let Some(expected) =
                        ibcmd_format_schema::accumulation_register::measured_dimension_flag(
                            wrapper_tag,
                            *field_id,
                        )
                    && wrapper[index].as_atom() != Some(expected)
                {
                    bail!("unmeasured revision 6 dimension flag {}", field_id.0);
                }
                let field_spec = schema
                    .field(*field_id)
                    .ok_or_else(|| anyhow!("missing FieldSpec {}", field_id.0))?;
                object.set(
                    *field_id,
                    decode_db_field_value(
                        &wrapper[index],
                        field_spec,
                        profile,
                        &[],
                        owner,
                        resolver,
                    )?,
                );
            }
            SlotAccounting::ConstDefault(expected)
                if wrapper[index].format_inline() != *expected =>
            {
                bail!("{kind:?} wrapper slot {index}: expected {expected}");
            }
            _ => {}
        }
    }

    validate_storage_tail(&object, wrapper_rev)?;
    // Historical attribute wrappers (`3` for Catalog/Document, `6` for TS) omit `DataHistory` -> `Use`.
    if object.get(F_DATA_HISTORY).is_none() && schema.field(F_DATA_HISTORY).is_some() {
        object.set(F_DATA_HISTORY, IrValue::Enum(Some("Use".to_owned())));
    }

    Ok(object)
}

/// Decodes a shared `{27, {2, <header>, <Type>}, ...}` (or historical `{25,...}`)
/// attribute body into a fresh [`IrObject`] (reused by DB attributes, `Constant`,
/// and `CommonAttribute`).
pub(crate) fn decode_attribute_body(
    body_node: &Brace,
    kind: ObjectKind,
    schema: &ResolvedSchema,
    owner: OwnerContext<'_>,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let body = as_list(body_node, "Attribute body")?;
    let body_tag = as_atom(item(body, 0, "Attribute body tag")?, "Attribute body")?;
    let body_rev =
        basic_feature::attribute_body_revision(body_tag, body.len()).ok_or_else(|| {
            anyhow!(
                "{kind:?}: unsupported attribute body revision {body_tag} with {} slots",
                body.len()
            )
        })?;

    let typed = body_rev
        .slot(body, SlotAccounting::TypedHeader(F_TYPE))
        .ok_or_else(|| anyhow!("missing Attribute typed header"))?;
    let typed_header = as_list(typed, "Attribute typed header")?;
    let layout = basic_feature::TYPED_HEADER;
    if as_atom(item(typed_header, 0, "typed header tag")?, "typed header")? != layout.revision_tag {
        bail!("not a typed attribute header");
    }
    let header = MdObjectHeader::decode(
        layout
            .slot(typed_header, SlotAccounting::Header)
            .ok_or_else(|| anyhow!("missing Attribute header"))?,
    )?;
    let type_pattern = layout
        .slot(typed_header, SlotAccounting::Field(F_TYPE))
        .ok_or_else(|| anyhow!("missing Attribute Type"))?;

    let mut object = IrObject::new(kind, &header.uuid);
    populate_header_fields(&mut object, &header, schema);
    object.set(F_TYPE, IrValue::TypePattern(type_pattern.clone()));

    let with_fill = schema.field(F_FILL_VALUE).is_some();

    for (index, accounting) in body_rev.slots.iter().enumerate() {
        let SlotAccounting::Field(field_id) = accounting else {
            continue;
        };
        if kind == ObjectKind::ExternalDataSourceFunction
            || (kind == ObjectKind::ExternalDataSourceCubeResource
                && !schema.xml_order.contains(field_id))
        {
            continue;
        }
        if !with_fill && (*field_id == F_FILL_VALUE || *field_id == F_FILL_FROM_FILLING_VALUE) {
            continue;
        }
        if *field_id == F_CREATE_ON_INPUT && !schema.xml_order.contains(&F_CREATE_ON_INPUT) {
            continue;
        }
        let field_spec = schema
            .field(*field_id)
            .ok_or_else(|| anyhow!("missing FieldSpec {}", field_id.0))?;
        if resolver.defer_indexed_fields()
            && deferred::attribute_needs_index(field_spec.value_kind, &body[index])
        {
            object.set(
                *field_id,
                deferred::Source::Attribute(schema.profile)
                    .retain_field(field_spec, &body[index])?,
            );
            continue;
        }
        // Paths and inherited field semantics need the completed index.
        // Choice parameters already carry their stored identities.
        if matches!(kind, ObjectKind::Constant | ObjectKind::CommonAttribute)
            && matches!(
                field_spec.value_kind,
                ValueKind::TypedValue | ValueKind::LinkByType | ValueKind::ChoiceParameterLinks
            )
            && resolver.defer_attribute_field(*field_id, &body[index])
        {
            continue;
        }
        let val = decode_attribute_field(&body[index], field_spec, owner, type_pattern, resolver)?;
        object.set(*field_id, val);
    }

    // Historical `{25,...}` body omits `CreateOnInput` and `ChoiceHistoryOnInput` -> `Auto`.
    if body_rev.revision_tag == "25" {
        if schema.xml_order.contains(&F_CREATE_ON_INPUT) {
            object.set(F_CREATE_ON_INPUT, IrValue::Enum(Some("Auto".to_owned())));
        }
        object.set(
            ibcmd_format_schema::basic_db_object::F_CHOICE_HISTORY_ON_INPUT,
            IrValue::Enum(Some("Auto".to_owned())),
        );
    }

    Ok(object)
}

/// Encodes the shared `{27, {2, <header>, <Type>}, ...}` attribute body from
/// [`IrObject`] (reused by DB attributes, `Constant`, and `CommonAttribute`).
pub fn encode_attribute_body(
    object: &IrObject,
    schema: &ResolvedSchema,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    encode_attribute_body_to(
        object,
        schema,
        resolver,
        MdHeaderRevision::for_profile(schema.profile),
    )
}

/// Encodes the shared attribute body with an explicit header wire revision.
pub fn encode_attribute_body_to(
    object: &IrObject,
    schema: &ResolvedSchema,
    resolver: &dyn RefResolver,
    header_revision: MdHeaderRevision,
) -> Result<Brace> {
    let header = build_header_from_ir(object, schema)?.encode_to(header_revision)?;
    let pattern = match object.get(F_TYPE).and_then(IrValue::as_type_pattern) {
        Some(p) => p.clone(),
        None if object.kind == ObjectKind::Constant && object.is_adopted() => {
            bail!(
                "adopted Constant '{}' has no evidenced inherited Type; compile with its base configuration",
                object.name()
            );
        }
        None => Brace::List(vec![Brace::str("Pattern")]),
    };
    let typed_header = brace_list![
        Brace::atom(basic_feature::TYPED_HEADER.revision_tag),
        header,
        pattern
    ];

    let bool_val = |id: FieldId| -> Brace {
        Brace::flag(object.get(id).and_then(IrValue::as_bool).unwrap_or(false))
    };
    let loc_val = |id: FieldId| -> Brace {
        encode_localized(
            object
                .get(id)
                .and_then(IrValue::as_localized)
                .unwrap_or(&[]),
        )
    };
    let str_val = |id: FieldId| -> Brace {
        let s = object.get(id).and_then(IrValue::as_str).unwrap_or("");
        Brace::str(s.replace('\n', "\r\n"))
    };
    let typed_val = |id: FieldId| -> Result<Brace> {
        match object.get(id) {
            Some(IrValue::TypedValue(v)) => encode_typed_value_brace(v, resolver),
            None => Ok(brace_list![Brace::str("U")]),
            other => bail!("{}: expected TypedValue, got {other:?}", id.0),
        }
    };
    let fill_value = match object.get(F_FILL_VALUE) {
        Some(IrValue::TypedValue(v)) => encode_typed_value_brace(v, resolver)?,
        // TabularSectionAttribute, Constant, and owners without `<FillValue>` store `{"S",""}`.
        None => brace_list![Brace::str("S"), Brace::str("")],
        other => bail!("FillValue: expected TypedValue, got {other:?}"),
    };
    let body_enum = |id: FieldId, default_xml: &str| -> Result<Brace> {
        // Functions and cube resources expose only a subset of the common
        // EDS field body. Its remaining enum slots still need their wire codes.
        let layout = match object.kind {
            ObjectKind::ExternalDataSourceFunction | ObjectKind::ExternalDataSourceCubeResource => {
                ResolvedSchema::resolve_cached(ObjectKind::ExternalDataSourceField, schema.profile)
            }
            _ => schema,
        };
        let spec = layout
            .field(id)
            .ok_or_else(|| anyhow!("missing FieldSpec {}", id.0))?;
        let ValueKind::Enum(map) = spec.value_kind else {
            bail!("{} is not enum", id.0);
        };
        let text = object
            .get(id)
            .and_then(IrValue::as_str)
            .unwrap_or(default_xml);
        encode_enum_wire(text, map, id.0)
    };
    let choice_form_uuid = match object.get(F_CHOICE_FORM).and_then(IrValue::as_str) {
        Some(r) if !r.trim().is_empty() => resolve_uuid_or_explicit(r, resolver)?,
        _ => NIL_UUID.to_owned(),
    };
    let links = match object.get(F_CHOICE_PARAMETER_LINKS) {
        Some(IrValue::Pending(field)) => field.write_paths(ValueKind::ChoiceParameterLinks)?,
        Some(IrValue::ChoiceParameterLinks(v)) => encode_choice_parameter_links_brace(v, resolver)?,
        None => encode_choice_parameter_links_brace(&[], resolver)?,
        other => bail!("ChoiceParameterLinks: unexpected {other:?}"),
    };
    let link_by_type = match object.get(F_LINK_BY_TYPE) {
        Some(IrValue::Pending(field)) => field.write_paths(ValueKind::LinkByType)?,
        Some(IrValue::LinkByType(v)) => encode_link_by_type_brace(v.as_ref(), resolver)?,
        None => encode_link_by_type_brace(None, resolver)?,
        other => bail!("LinkByType: unexpected {other:?}"),
    };
    let params = match object.get(F_CHOICE_PARAMETERS) {
        Some(IrValue::ChoiceParameters(v)) => encode_choice_parameters_brace(v, resolver)?,
        None => encode_choice_parameters_brace(&[], resolver)?,
        other => bail!("ChoiceParameters: unexpected {other:?}"),
    };

    Ok(brace_list![
        Brace::num(27),
        typed_header,
        bool_val(F_PASSWORD_MODE),
        loc_val(F_FORMAT),
        loc_val(F_TOOL_TIP),
        bool_val(F_MARK_NEGATIVES),
        str_val(F_MASK),
        bool_val(F_MULTI_LINE),
        typed_val(F_MIN_VALUE)?,
        typed_val(F_MAX_VALUE)?,
        body_enum(F_CHOICE_FOLDERS_AND_ITEMS, "Items")?,
        Brace::uuid(&choice_form_uuid),
        body_enum(F_QUICK_CHOICE, "Auto")?,
        body_enum(F_FILL_CHECKING, "DontCheck")?,
        links,
        link_by_type,
        params,
        bool_val(F_EXTENDED_EDIT),
        loc_val(F_EDIT_FORMAT),
        fill_value,
        bool_val(F_FILL_FROM_FILLING_VALUE),
        body_enum(F_CREATE_ON_INPUT, "Auto")?,
        body_enum(
            ibcmd_format_schema::basic_db_object::F_CHOICE_HISTORY_ON_INPUT,
            "Auto"
        )?,
    ])
}

fn decode_fill_value_brace(
    node: &Brace,
    type_pattern: &Brace,
    resolver: &dyn RefResolver,
) -> Result<IrValue> {
    let empty_string = matches!(
        node.as_list(),
        Some([tag, text]) if tag.as_str() == Some("S") && text.as_str() == Some("")
    );
    if empty_string && resolver.type_excludes_string(type_pattern) == Some(true) {
        return Ok(IrValue::TypedValue(TypedValueIr::Undefined));
    }
    Ok(IrValue::TypedValue(decode_stored_value(node)?))
}

/// Decode the structured fields retained by a names-first descriptor reader.
/// This is the same owner context used for inline AttributeBody slots.
pub fn finish_attribute_fields(
    object: &mut IrObject,
    profile: ProfileId,
    fields: &[(FieldId, Brace)],
    resolver: &dyn RefResolver,
) -> Result<()> {
    let schema = ResolvedSchema::resolve_cached(object.kind, profile);
    let owner = OwnerContext {
        kind: object.kind.xml_name(),
        full_name: "",
    };
    for (id, node) in fields {
        let spec = schema
            .field(*id)
            .ok_or_else(|| anyhow!("missing FieldSpec {}", id.0))?;
        let Some(IrValue::TypePattern(pattern)) = object.get(F_TYPE) else {
            bail!("missing attribute type for {}", id.0);
        };
        let value = decode_attribute_field(node, spec, owner, pattern, resolver)?;
        object.set(*id, value);
    }
    Ok(())
}

fn decode_attribute_field(
    node: &Brace,
    spec: &ibcmd_format_schema::FieldSpec,
    owner: OwnerContext<'_>,
    type_pattern: &Brace,
    resolver: &dyn RefResolver,
) -> Result<IrValue> {
    if spec.id == F_FILL_VALUE {
        return decode_fill_value_brace(node, type_pattern, resolver);
    }
    let label = spec.id.0;
    match spec.value_kind {
        ValueKind::Bool => Ok(IrValue::Bool(decode_bool_wire(node)?)),
        ValueKind::Str => Ok(IrValue::Str(as_str(node, label)?.replace("\r\n", "\n"))),
        ValueKind::Localized => Ok(IrValue::Localized(decode_localized_brace(node, label)?)),
        ValueKind::Enum(map) => Ok(IrValue::Enum(decode_enum_wire(node, map)?)),
        ValueKind::DesignTimeRef { .. } => Ok(IrValue::Ref(resolve_name_or_raw(
            as_atom(node, label)?,
            resolver,
        )?)),
        ValueKind::TypedValue => Ok(IrValue::TypedValue(decode_stored_value(node)?)),
        ValueKind::LinkByType => Ok(IrValue::LinkByType(decode_link_by_type_brace(
            node, owner, resolver,
        )?)),
        ValueKind::ChoiceParameterLinks => Ok(IrValue::ChoiceParameterLinks(
            decode_choice_parameter_links_brace(node, owner, resolver)?,
        )),
        ValueKind::ChoiceParameters => Ok(IrValue::ChoiceParameters(
            decode_choice_parameters_brace(node, resolver)?,
        )),
        other => bail!("{label}: unsupported attribute body value kind {other:?}"),
    }
}

pub fn encode_attribute_item(
    object: &IrObject,
    profile: ProfileId,
    compat: DbWriteCompat,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    let schema = ResolvedSchema::resolve_cached(object.kind, profile);
    let adopted = object.is_adopted();
    let body = encode_attribute_body(object, schema, resolver)?;

    let revisions = basic_feature::attribute_wrapper_revisions(object.kind)
        .ok_or_else(|| anyhow!("unsupported attribute kind {:?}", object.kind))?;
    // A register dimension gained TypeReductionMode without a binary-storage tail.
    // Storage tails can have either a field or a reserved nil reference.
    let storage = revisions[0]
        .slots
        .contains(&SlotAccounting::Field(F_BINARY_DATA_STORAGE_LOCATION_USE));
    let revision = if !compat.is_modern()
        && revisions.len() > 1
        && (object.kind == ObjectKind::InformationRegisterDimension
            || storage
            || revisions[0]
                .slots
                .iter()
                .any(|s| matches!(s, SlotAccounting::ConstDefault(_))))
    {
        &revisions[1]
    } else {
        &revisions[0]
    };
    validate_storage_tail(object, revision)?;
    let mut record = vec![Brace::atom(revision.revision_tag), body];
    for slot in &revision.slots[record.len()..] {
        record.push(match slot {
            SlotAccounting::Field(id) => {
                let field = schema
                    .field(*id)
                    .ok_or_else(|| anyhow!("missing FieldSpec {}", id.0))?;
                use ibcmd_format_schema::information_register::F_TYPE_REDUCTION_MODE;
                let default;
                let value = match object.get(*id) {
                    None if matches!(
                        *id,
                        F_TYPE_REDUCTION_MODE | F_BINARY_DATA_STORAGE_LOCATION_USE
                    ) =>
                    {
                        default = IrValue::parse_text(field.value_kind, field.xml.default_xml)?;
                        Some(&default)
                    }
                    value => value,
                };
                if matches!(field.value_kind, ValueKind::WrappedDesignTimeRef { .. }) {
                    crate::brace_codec::encode_field_value(
                        value.unwrap_or(&IrValue::Ref(String::new())),
                        field.value_kind,
                        profile,
                        resolver,
                        field.id.0,
                    )?
                } else {
                    encode_db_field_value(
                        value,
                        field,
                        &[],
                        object.kind.xml_name(),
                        compat,
                        adopted,
                        resolver,
                    )?
                }
            }
            SlotAccounting::ConstDefault(value) => parse_const_default(value)?,
            _ => bail!("unexpected attribute wrapper slot {slot:?}"),
        });
    }
    Ok(brace_list![Brace::List(record), Brace::num(0)])
}

// ---------------------------------------------------------------------------
// BasicTabularSection Codec (CatalogTabularSection, DocumentTabularSection)
// ---------------------------------------------------------------------------

fn section_parts(stored: &Brace, kind: ObjectKind) -> Result<(&Brace, &[Brace])> {
    let parts = as_list(stored, "TabularSection item")?;
    let [wrapped_node, count_node, attrs_coll] = parts else {
        bail!("expected a single tabular section attribute collection");
    };
    if count_node.as_atom() != Some("1") {
        bail!("invalid tabular section collection count");
    }
    let (attr_class, stored_attrs) = collection_members(attrs_coll)?;
    let expected = basic_tabular_section::tabular_section_attribute_class(kind);
    if attr_class != expected {
        bail!("unexpected tabular section attribute class {attr_class}, expected {expected}");
    }

    Ok((wrapped_node, stored_attrs))
}

fn inherits_tabular_line_length(header: &MdObjectHeader, resolver: &dyn RefResolver) -> bool {
    // The CFE projection normalizes headers before decoding and indexes adoption
    // separately. A direct row decode still has the original property controls.
    if header.belonging != ObjectBelonging::Adopted {
        return resolver.inherits_tabular_line_length(&header.uuid);
    }
    tabular_section_inherits_line_number_length(
        header
            .property_states
            .iter()
            .filter(|(_, state)| *state != PropertyState::NotControlled)
            .map(|(guid, _)| guid.as_str()),
    )
}

pub fn decode_tabular_section_item(
    stored: &Brace,
    kind: ObjectKind,
    profile: ProfileId,
    owner: OwnerContext<'_>,
    _owner_name: &str,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let (wrapped_node, stored_attrs) = section_parts(stored, kind)?;
    let wrapped = as_list(wrapped_node, "TabularSection wrapper")?;
    let wrapper_tag = as_atom(
        item(wrapped, 0, "TabularSection wrapper tag")?,
        "TabularSection",
    )?;
    let wrapper_table = basic_tabular_section::wrapper_revisions(kind)
        .ok_or_else(|| anyhow!("unsupported tabular section kind {kind:?}"))?;
    let wrapper_rev = wrapper_table
        .iter()
        .find(|rev| rev.revision_tag == wrapper_tag && rev.arity == wrapped.len())
        .ok_or_else(|| {
            anyhow!(
                "{kind:?}: unsupported tabular section wrapper rev {wrapper_tag} with {} slots",
                wrapped.len()
            )
        })?;

    let record = as_list(
        item(wrapped, 1, "TabularSection inner record")?,
        "TabularSection",
    )?;
    if as_atom(item(record, 0, "TabularSection rev")?, "TabularSection")? != "11" {
        bail!("not a tabular section record (expected rev 11)");
    }

    let schema = ResolvedSchema::resolve_cached(kind, profile);
    let header = MdObjectHeader::decode(item(record, 5, "TabularSection header")?)?;
    let mut object = IrObject::new(kind, &header.uuid);
    populate_header_fields(&mut object, &header, schema);

    object.generated_types.push(GeneratedTypeIr {
        category: "TabularSection".to_owned(),
        type_id: as_atom(item(record, 1, "TS TypeId")?, "TS TypeId")?.to_ascii_lowercase(),
        value_id: as_atom(item(record, 2, "TS ValueId")?, "TS ValueId")?.to_ascii_lowercase(),
    });
    object.generated_types.push(GeneratedTypeIr {
        category: "TabularSectionRow".to_owned(),
        type_id: as_atom(item(record, 3, "Row TypeId")?, "Row TypeId")?.to_ascii_lowercase(),
        value_id: as_atom(item(record, 4, "Row ValueId")?, "Row ValueId")?.to_ascii_lowercase(),
    });

    object.set(
        basic_tabular_section::F_FILL_CHECKING,
        IrValue::Enum(decode_enum_wire(
            item(record, 6, "TS FillChecking")?,
            &basic_feature::FILL_CHECKING_VALUES,
        )?),
    );
    let standard = item(record, 7, "TS StandardAttributes")?;
    if resolver.defer_indexed_fields() {
        object.set(
            F_TS_STANDARD_ATTRIBUTES,
            deferred::Source::SectionAttributes.retain(standard),
        );
    } else {
        let line_codes = [("LineNumber", line_number_marker(owner.kind))];
        let std_attrs = decode_standard_attributes_brace(standard, &line_codes, owner, resolver)?;
        if !std_attrs.is_empty() {
            object.set(
                F_TS_STANDARD_ATTRIBUTES,
                IrValue::StandardAttributes(std_attrs),
            );
        }
    }
    object.set(
        basic_tabular_section::F_TOOL_TIP,
        IrValue::Localized(decode_localized_brace(
            item(record, 8, "TS ToolTip")?,
            "TS ToolTip",
        )?),
    );

    // Wrapper fields (`Use` on CatalogTabularSection, `LineNumberLength` on rev 2).
    let mut has_line_length_slot = false;
    for (index, accounting) in wrapper_rev.slots.iter().enumerate() {
        let SlotAccounting::Field(field_id) = accounting else {
            continue;
        };
        if *field_id == F_TS_USE {
            object.set(
                F_TS_USE,
                IrValue::Enum(decode_enum_wire(
                    &wrapped[index],
                    &basic_feature::ATTRIBUTE_USE_VALUES,
                )?),
            );
        } else if *field_id == F_LINE_NUMBER_LENGTH {
            has_line_length_slot = true;
            let raw = as_i64(&wrapped[index], "LineNumberLength")?;
            if raw == 0 && inherits_tabular_line_length(&header, resolver) {
                object.inherited_line_length_zero = true;
                continue;
            }
            let digits =
                u64::try_from(raw).map_err(|_| anyhow!("invalid LineNumberLength {raw}"))?;
            let validated = LineNumberLength::new(digits)?;
            object.set(
                F_LINE_NUMBER_LENGTH,
                IrValue::Int(i64::from(validated.digits())),
            );
        }
    }
    if !has_line_length_slot && basic_tabular_section::has_line_number_length(kind) {
        // Legacy rev-1 tabular section exports default LineNumberLength = 5.
        object.set(F_LINE_NUMBER_LENGTH, IrValue::Int(5));
    }

    for stored_attr in stored_attrs {
        object.children.push(decode_attribute_item(
            stored_attr,
            basic_tabular_section::tabular_section_attribute_kind(kind),
            profile,
            owner,
            resolver,
        )?);
    }

    Ok(object)
}

pub fn encode_tabular_section_item(
    object: &IrObject,
    owner_kind: &str,
    profile: ProfileId,
    compat: DbWriteCompat,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    let schema = ResolvedSchema::resolve_cached(object.kind, profile);
    let adopted = object.is_adopted();
    let ts_gen = find_generated_type(object, "TabularSection")?;
    let row_gen = find_generated_type(object, "TabularSectionRow")?;
    let header = build_header_from_ir(object, schema)?;

    let fill_checking = match object
        .get(basic_tabular_section::F_FILL_CHECKING)
        .and_then(IrValue::as_str)
    {
        Some(text) => encode_enum_wire(text, &basic_feature::FILL_CHECKING_VALUES, "FillChecking")?,
        None if adopted => Brace::num(0),
        None => bail!("TabularSection missing <FillChecking>"),
    };
    let line_codes = [("LineNumber", line_number_marker(owner_kind))];
    let std_attrs = match object.get(F_TS_STANDARD_ATTRIBUTES) {
        Some(IrValue::StandardAttributes(attrs)) => {
            encode_standard_attributes_brace(attrs, &line_codes, owner_kind, compat, resolver)?
        }
        None => brace_list![Brace::num(0)],
        other => bail!("TabularSection StandardAttributes: unexpected {other:?}"),
    };
    let tool_tip = encode_localized(
        object
            .get(basic_tabular_section::F_TOOL_TIP)
            .and_then(IrValue::as_localized)
            .unwrap_or(&[]),
    );

    let record = brace_list![
        Brace::num(11),
        Brace::uuid(&ts_gen.type_id),
        Brace::uuid(&ts_gen.value_id),
        Brace::uuid(&row_gen.type_id),
        Brace::uuid(&row_gen.value_id),
        brace_list![
            Brace::num(0),
            header.encode_to(MdHeaderRevision::for_profile(profile))?
        ],
        fill_checking,
        std_attrs,
        tool_tip,
    ];

    let line_length = || -> Result<Brace> {
        let Some(value) = object.get(F_LINE_NUMBER_LENGTH) else {
            if object.inherited_line_length_zero && inherits_tabular_line_length(&header, resolver)
            {
                return Ok(Brace::num(0));
            }
            // Native 8.3.27/8.5.1 stores 9 when `<LineNumberLength>` is omitted.
            return Ok(Brace::num(9));
        };
        let n = value
            .as_int()
            .ok_or_else(|| anyhow!("LineNumberLength must be an integer"))?;
        let digits = u64::try_from(n).map_err(|_| anyhow!("LineNumberLength {n} out of range"))?;
        let validated = LineNumberLength::new(digits)?;
        Ok(Brace::num(i64::from(validated.digits())))
    };

    // Validate supplied precision even if the legacy wrapper has no slot.
    let line_length = line_length()?;
    let revisions = basic_tabular_section::wrapper_revisions(object.kind)
        .ok_or_else(|| anyhow!("unsupported tabular section kind {:?}", object.kind))?;
    let revision = if compat.is_modern() {
        &revisions[0]
    } else {
        revisions.last().unwrap()
    };
    let mut wrapped = vec![Brace::atom(revision.revision_tag), record];
    for slot in &revision.slots[wrapped.len()..] {
        wrapped.push(match slot {
            SlotAccounting::Field(F_TS_USE) => match object.get(F_TS_USE).and_then(IrValue::as_str)
            {
                Some(text) => encode_enum_wire(text, &basic_feature::ATTRIBUTE_USE_VALUES, "Use")?,
                None if adopted => Brace::num(0),
                None => bail!("TabularSection missing <Use>"),
            },
            SlotAccounting::Field(F_LINE_NUMBER_LENGTH) => line_length.clone(),
            _ => bail!("unexpected tabular section wrapper slot {slot:?}"),
        });
    }

    let attrs = object
        .children
        .iter()
        .filter(|c| c.kind == basic_tabular_section::tabular_section_attribute_kind(object.kind))
        .map(|c| encode_attribute_item(c, profile, compat, resolver))
        .collect::<Result<Vec<_>>>()?;

    Ok(brace_list![
        Brace::List(wrapped),
        Brace::num(1),
        make_collection(
            basic_tabular_section::tabular_section_attribute_class(object.kind),
            attrs
        ),
    ])
}

// ---------------------------------------------------------------------------
// Owned Command Codec (reuses BasicCommand + common_command::OWNED_RECORD_REVISIONS)
// ---------------------------------------------------------------------------

pub fn decode_owned_command_item(
    stored: &Brace,
    kind: ObjectKind,
    owner_wrapper: bool,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let outer = as_list(stored, "owned command")?;
    let inner_pair = as_list(item(outer, 0, "owned command inner")?, "owned command")?;
    let payload = item(inner_pair, 1, "owned command payload")?;
    let body = if owner_wrapper {
        item(
            as_list(payload, "owned command wrapper")?,
            3,
            "owned command body",
        )?
    } else {
        payload
    };
    let body_items = as_list(body, "owned command body")?;
    let identity = as_list(item(body_items, 1, "command identity")?, "command identity")?;
    let identity_uuid =
        as_atom(item(identity, 1, "command uuid")?, "command uuid")?.to_ascii_lowercase();
    let details = item(body_items, 2, "command details")?;
    let details_items = as_list(details, "command details")?;
    let details_tag = as_atom(item(details_items, 0, "command rev")?, "command details")?;
    let rev = common_command::owned_record_revision(details_tag, details_items.len()).ok_or_else(
        || {
            anyhow!(
                "{kind:?}: unsupported owned command revision {details_tag} with {} slots",
                details_items.len()
            )
        },
    )?;
    let schema = ResolvedSchema::resolve_cached(kind, profile);
    let mut object = decode_tuple_with_revision(details, schema, rev, resolver)?;
    if object.uuid != identity_uuid {
        bail!(
            "{kind:?}: identity uuid `{identity_uuid}` disagrees with header uuid `{}`",
            object.uuid
        );
    }
    if rev.arity < 13 && object.get(F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR).is_none() {
        object.set(
            F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR,
            IrValue::Enum(Some("Auto".to_owned())),
        );
    }
    Ok(object)
}

pub fn encode_owned_command_item(
    object: &IrObject,
    owner_wrapper: bool,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    let schema = ResolvedSchema::resolve_cached(object.kind, profile);
    // Fill adopted defaults if this owned command is adopted and omitted uncontrolled props.
    let mut prepared;
    let obj_ref = if object.is_adopted() {
        prepared = object.clone();
        fill_adopted_owned_command_defaults(&mut prepared);
        &prepared
    } else {
        object
    };
    let details = encode_tuple(obj_ref, schema, resolver)?;
    let body = brace_list![
        Brace::num(1),
        brace_list![
            Brace::num(2),
            Brace::uuid(&obj_ref.uuid),
            Brace::uuid(COMMON_COMMAND_CLASS),
        ],
        details,
    ];
    let inner = if owner_wrapper {
        brace_list![Brace::num(0), Brace::num(0), Brace::num(0), body]
    } else {
        body
    };
    Ok(brace_list![
        brace_list![Brace::num(0), inner],
        Brace::num(0)
    ])
}

fn fill_adopted_owned_command_defaults(object: &mut IrObject) {
    use ibcmd_format_schema::common_command as cc;
    if object.get(cc::F_GROUP).is_none() {
        object.set(cc::F_GROUP, IrValue::Ref(format!("0:{NIL_UUID}")));
    }
    if object.get(cc::F_REPRESENTATION).is_none() {
        object.set(cc::F_REPRESENTATION, IrValue::Enum(Some("Text".to_owned())));
    }
    if object.get(cc::F_TOOLTIP).is_none() {
        object.set(cc::F_TOOLTIP, IrValue::Localized(Vec::new()));
    }
    if object.get(cc::F_PICTURE).is_none() {
        object.set(cc::F_PICTURE, IrValue::Picture(crate::ir::PictureIr::Empty));
    }
    if object.get(cc::F_SHORTCUT).is_none() {
        object.set(cc::F_SHORTCUT, IrValue::Str(String::new()));
    }
    if object.get(cc::F_COMMAND_PARAMETER_TYPE).is_none() {
        object.set(
            cc::F_COMMAND_PARAMETER_TYPE,
            IrValue::TypePattern(Brace::List(vec![Brace::str("Pattern")])),
        );
    }
    if object.get(cc::F_PARAMETER_USE_MODE).is_none() {
        object.set(
            cc::F_PARAMETER_USE_MODE,
            IrValue::Enum(Some("Single".to_owned())),
        );
    }
    if object.get(cc::F_MODIFIES_DATA).is_none() {
        object.set(cc::F_MODIFIES_DATA, IrValue::Bool(false));
    }
    if object
        .get(cc::F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR)
        .is_none()
    {
        object.set(
            cc::F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR,
            IrValue::Enum(Some("Auto".to_owned())),
        );
    }
}

// ---------------------------------------------------------------------------
// BasicForm Descriptor-Only Codec (`{1, {12|13|14|15, <header>, ...}, 0}`)
// ---------------------------------------------------------------------------

/// The record itself is also used inside the owner-specific form wrappers.
fn descriptor_payload(row: &Brace) -> Result<&Brace> {
    match as_list(row, "descriptor")? {
        [tag, payload, zero] if tag.as_atom() == Some("1") && zero.as_atom() == Some("0") => {
            Ok(payload)
        }
        [tag, ..] if tag.as_atom() == Some("1") => bail!("malformed descriptor wrapper"),
        _ => Ok(row),
    }
}

pub fn decode_form_descriptor_row(
    row: &Brace,
    kind: ObjectKind,
    profile: ProfileId,
) -> Result<IrObject> {
    let inner = descriptor_payload(row)?;
    let items = as_list(inner, "Form descriptor")?;
    let tag = as_atom(item(items, 0, "Form rev")?, "Form descriptor")?;
    let rev = basic_form::form_descriptor_revision(tag, items.len()).ok_or_else(|| {
        anyhow!(
            "{kind:?}: unsupported form descriptor rev {tag} with {} slots",
            items.len()
        )
    })?;
    // A newer stored descriptor can be exported to 2.20 only if its
    // interface mode can be omitted without loss. The rev-15 trailing action
    // is declared only by the V8_5_4 schema, so decode it before projecting.
    let stored_profile = profile.max(ProfileId::V8_5_4);
    let schema = ResolvedSchema::resolve_cached(kind, stored_profile);
    let mut object =
        decode_tuple_with_revision(inner, schema, rev, &crate::ir::MapResolver::default())?;
    if profile < ProfileId::V8_5_1 {
        check_implicit_form_mode(&object)?;
        object
            .fields
            .remove(&basic_form::F_USE_IN_INTERFACE_COMPATIBILITY_MODE);
    }
    crate::brace_codec::project_extension_actions(&mut object, profile);
    Ok(object)
}

fn check_implicit_form_mode(object: &IrObject) -> Result<()> {
    if let Some(value) = object.get(basic_form::F_USE_IN_INTERFACE_COMPATIBILITY_MODE)
        && value.as_str()
            != Some(ibcmd_schema::external_named::FORM_INTERFACE_COMPATIBILITY_DEFAULT)
    {
        bail!("UseInInterfaceCompatibilityMode requires a revision 14 form record for {value:?}");
    }
    Ok(())
}

/// The inner BasicForm record. The owner supplies the outer envelope.
pub fn encode_form_record(object: &IrObject, profile: ProfileId) -> Result<Brace> {
    if profile < ProfileId::V8_5_1 {
        check_implicit_form_mode(object)?;
    }
    let schema = ResolvedSchema::resolve_cached(object.kind, profile);
    encode_tuple(object, schema, &crate::ir::MapResolver::default())
}

pub fn encode_form_descriptor_row(object: &IrObject, profile: ProfileId) -> Result<Brace> {
    let inner = encode_form_record(object, profile)?;
    Ok(brace_list![Brace::num(1), inner, Brace::num(0)])
}

// ---------------------------------------------------------------------------
// BasicTemplate descriptor revisions 2 and 3
// ---------------------------------------------------------------------------

pub fn decode_template_descriptor_row(row: &Brace, profile: ProfileId) -> Result<IrObject> {
    use ibcmd_format_schema::basic_template;

    let inner = descriptor_payload(row)?;
    let items = as_list(inner, "Template descriptor")?;
    let revision_tag = items
        .first()
        .ok_or_else(|| anyhow!("missing Template revision"))?;
    let tag = as_atom(revision_tag, "Template revision")?;
    let revision = basic_template::record_revision(tag)
        .ok_or_else(|| anyhow!("unsupported Template record revision `{tag}`"))?;
    let stored_profile = if revision == &basic_template::REV_3_SPEC {
        profile.max(ProfileId::V8_5_4)
    } else {
        profile
    };
    let schema = ResolvedSchema::resolve_cached(ObjectKind::Template, stored_profile);
    let mut object =
        decode_tuple_with_revision(inner, schema, revision, &crate::ir::MapResolver::default())?;
    crate::brace_codec::project_extension_actions(&mut object, profile);
    Ok(object)
}

pub fn encode_template_descriptor_row(object: &IrObject, profile: ProfileId) -> Result<Brace> {
    let schema = ResolvedSchema::resolve_cached(ObjectKind::Template, profile);
    let inner = encode_tuple(object, schema, &crate::ir::MapResolver::default())?;
    Ok(brace_list![Brace::num(1), inner, Brace::num(0)])
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn populate_header_fields(object: &mut IrObject, header: &MdObjectHeader, schema: &ResolvedSchema) {
    object.uuid = header.uuid.clone();
    for spec in &schema.fields {
        match spec.brace {
            BraceSlot::HeaderName => {
                object.set(spec.id, IrValue::Str(header.name.clone()));
            }
            BraceSlot::HeaderSynonym => {
                object.set(spec.id, IrValue::Localized(header.synonym.clone()));
            }
            BraceSlot::HeaderComment => {
                object.set(spec.id, IrValue::Str(header.comment.clone()));
            }
            BraceSlot::HeaderBelonging if header.belonging == ObjectBelonging::Adopted => {
                object.set(spec.id, IrValue::Str("Adopted".to_owned()));
            }
            BraceSlot::HeaderExtendedObject => {
                if let Some(base) = &header.extended_configuration_object {
                    object.set(spec.id, IrValue::Uuid(base.clone()));
                }
            }
            BraceSlot::HeaderActionOnConfigurationObjectMissing
                if header.belonging == ObjectBelonging::Adopted =>
            {
                object.set(
                    spec.id,
                    IrValue::Enum(Some(
                        header
                            .action_on_configuration_object_missing
                            .xml_name()
                            .to_owned(),
                    )),
                );
            }
            _ => {}
        }
    }
    object.header = Some(header.clone());
}

fn build_header_from_ir(object: &IrObject, schema: &ResolvedSchema) -> Result<MdObjectHeader> {
    let name = object
        .get(F_NAME)
        .and_then(IrValue::as_str)
        .unwrap_or_else(|| object.name());
    let syn = object
        .get(F_SYNONYM)
        .and_then(IrValue::as_localized)
        .unwrap_or(&[]);
    let comment = object
        .get(F_COMMENT)
        .and_then(IrValue::as_str)
        .unwrap_or("");
    let mut header = object
        .header
        .clone()
        .unwrap_or_else(|| crate::ir::header_from_fields(object, schema, &object.uuid));
    header.uuid = object.uuid.clone();
    header.name = name.to_owned();
    header.synonym = syn.to_vec();
    header.comment = comment.to_owned();
    for spec in &schema.fields {
        match spec.brace {
            BraceSlot::HeaderBelonging => {
                if let Some(value) = object.get(F_OBJECT_BELONGING).and_then(IrValue::as_str) {
                    header.belonging = match value {
                        "0" | "Native" | "native" => ObjectBelonging::Native,
                        "1" | "Adopted" | "adopted" => ObjectBelonging::Adopted,
                        other => bail!("unknown ObjectBelonging {other:?}"),
                    };
                }
            }
            BraceSlot::HeaderExtendedObject => {
                if let Some(value) = object.get(F_EXTENDED_OBJECT).and_then(IrValue::as_str)
                    && !value.is_empty()
                    && !value.eq_ignore_ascii_case(NIL_UUID)
                {
                    header.extended_configuration_object = Some(value.to_ascii_lowercase());
                }
            }
            BraceSlot::HeaderActionOnConfigurationObjectMissing => {
                if let Some(value) = object
                    .get(F_ACTION_ON_CONFIGURATION_OBJECT_MISSING)
                    .and_then(IrValue::as_str)
                {
                    header.action_on_configuration_object_missing =
                        crate::md_header::ActionOnConfigurationObjectMissing::from_xml(value)
                            .ok_or_else(|| {
                                anyhow!("unknown ActionOnConfigurationObjectMissing {value:?}")
                            })?;
                }
            }
            _ => {}
        }
    }
    Ok(header)
}

fn find_generated_type<'a>(object: &'a IrObject, category: &str) -> Result<&'a GeneratedTypeIr> {
    object
        .generated_types
        .iter()
        .find(|gt| gt.category == category)
        .ok_or_else(|| {
            anyhow!(
                "{} {}: no generated type of category {category}",
                object.kind.xml_name(),
                object.name()
            )
        })
}

/// Borrow a descriptor's collections by class ID, checking both levels of
/// counts and duplicate classes. Callers that need a closed set of classes
/// also check these keys against the owner's wire specification.
pub fn read_collections<'a>(
    root: &'a [Brace],
    kind_name: &str,
) -> Result<HashMap<&'a str, &'a [Brace]>> {
    let declared_collections = usize::try_from(as_i64(item(root, 2, kind_name)?, kind_name)?)
        .map_err(|_| anyhow!("{kind_name}: negative collection count"))?;
    if declared_collections.checked_add(3) != Some(root.len()) {
        bail!(
            "{kind_name}: declared {declared_collections} collections, got {}",
            root.len().saturating_sub(3)
        );
    }
    let mut stored_collections: HashMap<&str, &[Brace]> =
        HashMap::with_capacity(declared_collections);
    for coll in &root[3..] {
        let (class_uuid, members) = collection_members(coll)?;
        if stored_collections.insert(class_uuid, members).is_some() {
            bail!("{kind_name}: duplicate collection {class_uuid}");
        }
    }

    Ok(stored_collections)
}

pub(crate) fn collection_members(collection: &Brace) -> Result<(&str, &[Brace])> {
    let items = as_list(collection, "collection")?;
    let [class, count, members @ ..] = items else {
        bail!("incomplete collection header");
    };
    let class = as_atom(class, "collection class")?;
    let declared = usize::try_from(as_i64(count, "collection count")?)
        .map_err(|_| anyhow!("negative collection item count"))?;
    if declared != members.len() {
        bail!(
            "member collection count mismatch in {class}: declared {declared} items, got {}",
            members.len()
        );
    }
    Ok((class, members))
}

pub(crate) fn make_collection(class_uuid: &str, items: Vec<Brace>) -> Brace {
    let mut list = Vec::with_capacity(items.len() + 2);
    list.push(Brace::uuid(class_uuid));
    list.push(Brace::num(items.len() as i64));
    list.extend(items);
    Brace::List(list)
}

pub(crate) fn owned_short_name(
    tag: &str,
    uuid: &str,
    owner_full_name: &str,
    resolver: &dyn RefResolver,
) -> Result<String> {
    if resolver.defer_indexed_fields() {
        // The reference keeps its UUID. The child's name is indexed separately.
        return Ok(String::new());
    }
    let Some(full) = resolver.name_of(uuid) else {
        bail!("no name for {tag} {uuid}");
    };
    let prefix = format!("{owner_full_name}.{tag}.");
    full.strip_prefix(&prefix)
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("{tag} {full} is not owned by {owner_full_name}"))
}

pub(crate) fn encode_owned_refs(
    object: &IrObject,
    xml_tag: &str,
    owner_full_name: &str,
    resolver: &dyn RefResolver,
) -> Result<Vec<Brace>> {
    object
        .owned_refs
        .iter()
        .filter(|r| r.xml_tag == xml_tag)
        .map(|r| {
            let uuid = if !r.uuid.is_empty() && is_uuid(&r.uuid) {
                r.uuid.to_ascii_lowercase()
            } else {
                let full_ref = format!("{owner_full_name}.{xml_tag}.{}", r.short_name);
                resolve_uuid_or_explicit(&full_ref, resolver)?
            };
            Ok(Brace::uuid(&uuid))
        })
        .collect()
}
