//! ExternalDataSource roots and inline functions in both directions. The canonical
//! XML adapter admits namespaces/identities; the schema owns physical slots.

use std::collections::BTreeSet;

use anyhow::{Context, Result, anyhow, bail, ensure};
use ibcmd_core::artifact::ProfileId;
use ibcmd_core::diagnostic::ObjectPath;
use ibcmd_core::identity::ObjectUuid;
use ibcmd_format_schema::{ObjectKind, ProfileId as WireProfile, external_data_source as eds};
use ibcmd_ir::db_object_codec::{db_wire_spec, decode_db_object_row};
use ibcmd_ir::xml_codec::{decode_metadata_xml_with_resolver, encode_metadata_xml_with_resolver};
use ibcmd_ir::{GeneratedTypeIr, IrObject, IrValue};
use ibcmd_schema::external_data_source as schema;
use ibcmd_schema::external_data_source_children as child_schema;
use ibcmd_xml::{
    XmlReader, decode_external_data_source_graph, decode_external_data_source_with_functions,
    metadata::MetadataEnvelope,
};

use super::brace::{Brace, parse_row};
use super::common::Header;
use super::export::values::header_layout;
use super::export::{NameIndex, ObjectNames, write_document};
use super::ir_codec::{self, IrCodec};
use super::xml::Element;
use super::{ContextResolver, DescriptorContext, ExportResolver, ObjectXml};

const CODEC: IrCodec = IrCodec::Db(ObjectKind::ExternalDataSource);
pub(super) const PROFILE: WireProfile = WireProfile::V8_3_27;

/// Exact original source admission precedes the legacy local-name DOM.
pub(crate) fn validate_source(xml: &[u8], version: &str) -> Result<MetadataEnvelope> {
    let document = XmlReader::from_slice(xml)?;
    Ok(decode_external_data_source_with_functions(
        &document,
        ProfileId::parse(&format!("xml-{version}"))?,
        ObjectPath::root(),
    )?)
}

pub(super) fn validate_initial_graph(xml: &[u8], version: &str) -> Result<MetadataEnvelope> {
    let document = XmlReader::from_slice(xml)?;
    Ok(decode_external_data_source_graph(
        &document,
        ProfileId::parse(&format!("xml-{version}"))?,
        ObjectPath::root(),
    )?)
}

fn uuid(value: &str) -> Result<String> {
    let parsed = ObjectUuid::parse(value)?;
    if parsed.as_bytes().iter().all(|byte| *byte == 0) {
        bail!("ExternalDataSource identity is nil");
    }
    Ok(parsed.to_string())
}

pub(crate) fn compile(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Brace> {
    // Decoded host-owned DOMs have the established writer's own bindings.
    // Original source compilation instead retains its admitted envelope and
    // calls compile_admitted directly, without losing inherited namespaces.
    let bytes = write_document(object.element, &context.version);
    let document = XmlReader::from_slice(bytes.as_bytes())?;
    let canonical = decode_external_data_source_with_functions(
        &document,
        ProfileId::parse(&format!("xml-{}", context.version))?,
        ObjectPath::root(),
    )?;
    compile_admitted(object, &canonical, context)
}

/// Encode the same canonical envelope admitted from the original source.
/// Prefix bindings belong to that envelope, not the local-name object subtree.
pub(crate) fn compile_admitted(
    object: &ObjectXml<'_>,
    canonical: &MetadataEnvelope,
    context: &DescriptorContext,
) -> Result<Brace> {
    let head = Header::of(object)?;
    if head.uuid != canonical.root().identity().uuid().to_string() || head.name != object.name {
        bail!("ExternalDataSource descriptor identity differs");
    }
    let mut generated = Vec::with_capacity(eds::PRODUCED_TYPES.len());
    for category in eds::PRODUCED_TYPES {
        let item = canonical
            .root()
            .generated_types()
            .iter()
            .find(|item| item.kind().as_str() == category.category)
            .ok_or_else(|| anyhow!("ExternalDataSource missing generated category"))?;
        generated.push(GeneratedTypeIr {
            category: category.category.to_owned(),
            type_id: item.uuid().to_string(),
            value_id: item
                .value_id()
                .ok_or_else(|| anyhow!("ExternalDataSource missing generated ValueId"))?
                .to_string(),
        });
    }
    let lock_mode = object
        .properties()?
        .child_text("DataLockControlMode")
        .context("ExternalDataSource missing DataLockControlMode")?;
    let mut unclaimed: BTreeSet<_> = canonical
        .descendants()
        .iter()
        .map(|function| function.identity().uuid().to_string())
        .collect();
    let mut reserved = unclaimed.clone();
    reserved.insert(head.uuid.clone());
    for ty in &generated {
        reserved.insert(ty.type_id.clone());
        reserved.insert(ty.value_id.clone());
    }

    if let Some(children) = object.child_objects() {
        for child in &children.children {
            let kind = child.name.as_str();
            if matches!(kind, child_schema::TABLE_KIND | child_schema::CUBE_KIND) {
                let name = &child.text;
                ensure!(
                    ibcmd_1c_text::is_source_path_segment(name),
                    "invalid EDS child name"
                );
                let full = format!("{}.{}.{kind}.{name}", schema::KIND, head.name);
                let child_entry = context
                    .index
                    .objects
                    .get(&full)
                    .context("unbound EDS child")?;
                let path = object
                    .path
                    .with_extension("")
                    .join(child_schema::collection(kind))
                    .join(format!("{name}.xml"));
                let id = uuid(&child_entry.uuid)?;
                ensure!(
                    child_entry.kind == kind
                        && child_entry.name == *name
                        && child_entry.full_name == full
                        && child_entry.path == path
                        && context.index.objects_by_uuid.get(&id) == Some(&full)
                        && reserved.insert(id.clone()),
                    "inconsistent EDS child identity or owner"
                );
                continue;
            }
            ensure!(
                child.name == schema::function::KIND,
                "unsupported ExternalDataSource child {}",
                child.name
            );
            let name = child
                .path(&["Properties", "Name"])
                .context("ExternalDataSource Function has no name")?;
            ensure!(
                ibcmd_1c_text::is_source_path_segment(&name.text),
                "ExternalDataSource Function name is not a source name"
            );
            let identity = uuid(child.attr("uuid").context("missing function identity")?)?;
            ensure!(
                unclaimed.remove(&identity),
                "ExternalDataSource Function identity differs from the source envelope"
            );
        }
    }
    ensure!(
        unclaimed.is_empty(),
        "ExternalDataSource Function inventory differs from the source envelope"
    );
    let row = ir_codec::compile_row_from_object(CODEC, object, context)?;
    let actual = decode_owner(&row)?;
    ensure!(
        actual.generated_types == generated
            && actual
                .get(eds::F_EDS_DATA_LOCK_CONTROL_MODE)
                .and_then(IrValue::as_str)
                == Some(lock_mode),
        "ExternalDataSource envelope differs"
    );
    Ok(row)
}

/// Check what is stricter about an EDS root than a general DB descriptor.
/// The IR reader has already checked the revision, fields, collection counts
/// and duplicate classes. EDS also requires exactly the declared classes,
/// unsigned member counts and a wrapped native header with the literal tail.
fn admit_root(row: &Brace, object: &IrObject) -> Result<()> {
    let Some([_, _, count, collections @ ..]) = row.as_list() else {
        bail!("ExternalDataSource invalid outer layout");
    };
    ensure!(
        *count == Brace::atom(eds::COLLECTIONS.len())
            && collections.iter().all(|collection| {
                matches!(collection.as_list(), Some([class, count, ..])
                    if eds::COLLECTIONS.iter().any(|c| class.as_atom() == Some(c.class_uuid))
                    && count.as_atom().is_some_and(|n| n.parse::<usize>().is_ok()))
            }),
        "ExternalDataSource invalid child collection"
    );
    let header = row
        .at(&schema::HEADER_PATH)
        .and_then(Brace::as_list)
        .filter(|fields| header_layout(fields))
        .context("ExternalDataSource invalid identity wrapper")?;
    let decoded = ibcmd_ir::md_header::MdObjectHeader::decode(&Brace::List(header.to_vec()))?;
    ensure!(
        (decoded.belonging == ibcmd_ir::md_header::ObjectBelonging::Adopted
            && decoded.extended_configuration_object.is_some())
            || (decoded.belonging == ibcmd_ir::md_header::ObjectBelonging::Native
                && decoded.extended_configuration_object.is_none()
                && decoded.property_states.is_empty()
                && decoded.added_values.is_empty()
                && decoded.manual_check_properties.is_empty()
                && decoded.action_on_configuration_object_missing
                    == ibcmd_format_schema::md_object::ActionOnConfigurationObjectMissing::Auto),
        "ExternalDataSource invalid header identity/tail"
    );
    let head = object.header.as_ref().context("missing EDS header")?;
    ensure!(!head.name.is_empty(), "ExternalDataSource empty name");
    let mut languages = BTreeSet::new();
    ensure!(
        head.synonym
            .iter()
            .all(|(language, _)| !language.is_empty() && languages.insert(language)),
        "ExternalDataSource invalid synonym languages"
    );
    let mut identities = BTreeSet::new();
    for id in root_identities(object) {
        ensure!(
            identities.insert(uuid(id)?),
            "ExternalDataSource duplicate generated identity"
        );
    }
    Ok(())
}

fn root_identities(object: &IrObject) -> impl Iterator<Item = &str> {
    std::iter::once(object.uuid.as_str()).chain(
        object
            .generated_types
            .iter()
            .flat_map(|ty| [ty.type_id.as_str(), ty.value_id.as_str()]),
    )
}

/// Classification and graph discovery must not require inline function
/// values. The names reader can index their headers even on a partial row.
pub(super) fn decode_owner(row: &Brace) -> Result<IrObject> {
    let mut spec = *db_wire_spec(ObjectKind::ExternalDataSource).expect("registered EDS");
    spec.child_xml_order = &[child_schema::TABLE_KIND, child_schema::CUBE_KIND];
    let object = decode_db_object_row(row, &spec, PROFILE, &ir_codec::indexed_resolver())?;
    admit_root(row, &object)?;
    Ok(object)
}

/// Keep separate-file children as UUIDs until their names are indexed.
pub(super) fn decode_indexed(row: &Brace) -> Result<IrObject> {
    let object = ir_codec::decode_row_ir(CODEC, row, PROFILE, &ir_codec::indexed_resolver())?;
    admit_root(row, &object)?;
    Ok(object)
}

/// Reconstruct the complete retained root, including inline functions.
/// Publication separately binds its named child rows and generated types.
/// This validator neither imports source XML nor evaluates expressions.
#[doc(hidden)]
pub fn verify_staged_root(
    stored: &Brace,
    names: &NameIndex,
    context: &DescriptorContext,
) -> Result<()> {
    let mut object = decode_indexed(stored)?;
    let mut identities: BTreeSet<_> = root_identities(&object).map(str::to_owned).collect();
    for child in &object.owned_refs {
        ensure!(
            identities.insert(uuid(&child.uuid)?),
            "aliased external-source root identity"
        );
    }
    let profile = super::profile_for_version(&context.version)?;
    let resolver = ContextResolver(context);
    for function in &mut object.children {
        ensure!(
            identities.insert(uuid(&function.uuid)?),
            "aliased external-source Function identity"
        );
        ensure!(!function.is_adopted(), "adopted external-source Function");
        // A stored type pattern is opaque to the row codec. Project it through
        // the same XML type resolver as export, then bind it under the staged
        // compiler index before comparing the entire reconstructed row.
        let xml = encode_metadata_xml_with_resolver(function, profile, &ExportResolver(names))?;
        *function = decode_metadata_xml_with_resolver(
            xml.as_bytes(),
            function.kind,
            profile,
            true,
            &resolver,
        )?;
    }
    let mut reconstructed = ir_codec::encode_row_ir(CODEC, &object, profile, &resolver)?;
    super::objects::parts::restore_crlf(&mut reconstructed);
    ensure!(
        reconstructed == *stored,
        "stored external-source root differs from the complete staged projection"
    );
    Ok(())
}

#[doc(hidden)]
pub fn decode(row: &Brace, names: &NameIndex) -> Result<Element> {
    let resolver = ExportResolver(names);
    let object = ir_codec::decode_row_ir(CODEC, row, PROFILE, &resolver)?;
    admit_root(row, &object)?;
    xml_object(&encode_metadata_xml_with_resolver(
        &object, PROFILE, &resolver,
    )?)
}

pub(super) fn xml_object(xml: &str) -> Result<Element> {
    let root = ibcmd_metadata_blob::xml::parse_element_tree_raw_line_breaks(xml.as_bytes())?;
    root.children
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("encoded ExternalDataSource XML missing root object element"))
}

#[doc(hidden)]
pub fn names(row: &Brace) -> Result<ObjectNames> {
    decode_owner(row)?;
    ir_codec::names(CODEC, row)
}

#[doc(hidden)]
pub fn parse(text: &str) -> Result<Brace> {
    let row = parse_bounded(text)?;
    decode_owner(&row)?;
    Ok(row)
}

fn parse_bounded(text: &str) -> Result<Brace> {
    ibcmd_compiler_families::compiler::families::native::validate_descriptor_layout(
        text.as_bytes(),
        schema::MAX_VALUE_DEPTH,
    )?;
    parse_row(text.as_bytes())
}

/// A complete, validated EDS never enters code2's SettingsStorage or
/// ScheduledJob classification. Unsupported recognized shapes return no kind.
#[doc(hidden)]
pub fn source_family(text: &str, expected_uuid: &str) -> Option<(&'static str, &'static str)> {
    source_family_from_row(&parse_row(text.as_bytes()).ok()?, expected_uuid)
}

#[doc(hidden)]
pub fn source_family_from_row(
    row: &Brace,
    expected_uuid: &str,
) -> Option<(&'static str, &'static str)> {
    source_names_from_row(row, expected_uuid).map(|_| (schema::KIND, schema::COLLECTION))
}

/// Classify a root and retain its names from the same validated tree.
#[doc(hidden)]
pub fn source_names(text: &str, expected_uuid: &str) -> Option<ObjectNames> {
    source_names_from_row(&parse_row(text.as_bytes()).ok()?, expected_uuid)
}

#[doc(hidden)]
pub fn source_names_from_row(row: &Brace, expected_uuid: &str) -> Option<ObjectNames> {
    // A non-empty root carries an inline function body deeper than the empty
    // family's `MAX_VALUE_DEPTH`; `names` checks the owner before indexing.
    let found = names(row).ok()?;
    (found.uuid == expected_uuid).then_some(found)
}

/// The exact object name and complete canonical XML, from one parsed row.
#[doc(hidden)]
pub fn export_source(text: &str, expected_uuid: &str, version: &str) -> Result<(String, String)> {
    let row = parse_bounded(text)?;
    let object = decode_indexed(&row)?;
    if object.uuid != expected_uuid {
        bail!("ExternalDataSource row identity differs");
    }
    if !object.owned_refs.is_empty() || !object.children.is_empty() {
        bail!("ExternalDataSource children require the model exporter");
    }
    let result = write_document(
        &xml_object(&ibcmd_ir::xml_codec::encode_metadata_xml(&object, PROFILE)?)?,
        version,
    );
    validate_source(result.as_bytes(), version)?;
    Ok((object.name().to_owned(), result))
}

#[cfg(test)]
mod tests {
    use super::super::root::ConfigurationShape;
    use super::*;

    fn closed_context(
        dialect: &str,
        shape: ConfigurationShape,
        fixture_folder: &str,
    ) -> Result<DescriptorContext> {
        let root = std::path::Path::new("compact-staged-root");
        let configuration = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase")
            .join(fixture_folder)
            .join("Configuration.xml");
        DescriptorContext::with_closed_files(
            root,
            dialect,
            &[(
                root.join("Configuration.xml"),
                std::sync::Arc::new(std::fs::read(configuration)?),
            )],
            shape,
        )
    }

    fn root_fixture() -> Result<Brace> {
        parse_row(include_bytes!(
            "../../../../tests/fixtures/eds-matrix/root.txt"
        ))
    }

    fn field_mut<'a>(mut row: &'a mut Brace, path: &[usize]) -> &'a mut Brace {
        for &slot in path {
            row = &mut row.as_list_mut().unwrap()[slot];
        }
        row
    }

    fn change_function_presentation(row: &mut Brace) {
        *field_mut(row, &[4, 2, 0, 3, 2]) = Brace::str("changed presentation");
    }

    #[test]
    fn generated_source_comment_preserves_one_explicit_cr() -> Result<()> {
        let mut object = decode_owner(&root_fixture()?)?;
        object.owned_refs.clear();
        object.set(
            ibcmd_format_schema::md_object::F_COMMENT,
            IrValue::Str("A\r\nB".into()),
        );
        let row =
            ir_codec::encode_row_ir(CODEC, &object, PROFILE, &ibcmd_ir::MapResolver::default())?;
        assert_eq!(row.at(&[1, 1, 1, 4]), Some(&Brace::str("A\r\r\nB")));
        let element = decode(&row, &NameIndex::default())?;
        for version in ["2.20", "2.21"] {
            let xml = write_document(&element, version);
            assert!(xml.contains("<Comment>A&#xD;\nB</Comment>"), "{xml}");
        }
        Ok(())
    }

    #[test]
    fn partial_function_keeps_its_index_entry_but_cannot_be_published() -> Result<()> {
        let mut row = root_fixture()?;
        let indexed = names(&row)?;
        field_mut(&mut row, &[4, 2, 0]).as_list_mut().unwrap().pop();
        assert_eq!(names(&row)?.children, indexed.children);
        assert!(decode_indexed(&row).is_err());
        Ok(())
    }

    #[test]
    fn admission_keeps_the_native_header_and_class_inventory_closed() -> Result<()> {
        let valid = root_fixture()?;
        for (path, value) in [
            (vec![1, 1], valid.at(&schema::HEADER_PATH).unwrap().clone()),
            (vec![1, 1, 1, 1, 0], Brace::num(0)),
            (vec![1, 1, 1, 5], Brace::num(1)),
            (
                vec![1, 1, 1, 3],
                ibcmd_restructure::brace_list![
                    Brace::num(2),
                    Brace::str("en"),
                    Brace::str("A"),
                    Brace::str("en"),
                    Brace::str("B")
                ],
            ),
            (vec![1, 2], Brace::nil_uuid()),
            (vec![1, 3], valid.at(&[1, 2]).unwrap().clone()),
            (vec![1, 8], Brace::num(1)),
            (vec![1, 9], Brace::num(99)),
            (vec![4, 0], Brace::nil_uuid()),
            (vec![4, 1], Brace::num(0)),
        ] {
            let mut row = valid.clone();
            *field_mut(&mut row, &path) = value;
            assert!(names(&row).is_err(), "{path:?}");
            assert!(decode_indexed(&row).is_err(), "{path:?}");
        }
        Ok(())
    }

    #[test]
    fn staged_root_refuses_a_changed_function_tail_and_aliased_owners() -> Result<()> {
        let context = closed_context("2.20", ConfigurationShape::V68, "empty-xml-8.3.27")?;
        let names = NameIndex::default();
        let mut stored = root_fixture()?;
        *field_mut(&mut stored, &[4, 2, 0, 3, 1]) = Brace::str("1");
        *field_mut(&mut stored, &[4, 2, 0, 3, 2]) = Brace::str("1");
        verify_staged_root(&stored, &names, &context)?;

        let mut aliased = stored.clone();
        *field_mut(&mut aliased, &[5, 2]) = stored.at(&[3, 2]).unwrap().clone();
        assert!(verify_staged_root(&aliased, &names, &context).is_err());
        let mut function_alias = stored.clone();
        *field_mut(&mut function_alias, &[3, 2]) =
            stored.at(&[4, 2, 0, 1, 1, 1, 1, 2]).unwrap().clone();
        assert!(verify_staged_root(&function_alias, &names, &context).is_err());
        let mut changed = stored;
        change_function_presentation(&mut changed);
        assert!(verify_staged_root(&changed, &names, &context).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "requires the independently retained compact PostgreSQL EDS root descriptor"]
    fn captured_nested_root_reconstructs_all_child_collections() -> Result<()> {
        let path = std::env::var_os("IBCMD_TEST_EDS_ROOT_CAPTURE")
            .ok_or_else(|| anyhow!("missing compact root fixture path"))?;
        let original = ibcmd_restructure::brace::parse_row_strict(&std::fs::read(path)?)?;
        let parsed = decode_indexed(&original)?;
        for kind in [
            ObjectKind::ExternalDataSourceCube,
            ObjectKind::ExternalDataSourceTable,
        ] {
            assert_eq!(
                parsed
                    .owned_refs
                    .iter()
                    .filter(|child| child.kind == kind)
                    .count(),
                1
            );
        }
        assert_eq!(parsed.children.len(), 1);
        for (dialect, shape, fixture_folder) in [
            ("2.20", ConfigurationShape::V68, "empty-xml-8.3.27"),
            ("2.21", ConfigurationShape::V76, "empty-xml-8.5.1"),
        ] {
            let context = closed_context(dialect, shape, fixture_folder)?;
            let names = NameIndex::default();
            verify_staged_root(&original, &names, &context)?;

            let mut changed = original.clone();
            change_function_presentation(&mut changed);
            assert!(verify_staged_root(&changed, &names, &context).is_err());
        }
        Ok(())
    }
}
