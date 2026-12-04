//! The ExternalDataSource root native layout, both directions. The canonical
//! XML adapter admits namespaces/identities; the schema owns physical slots.

use std::collections::BTreeSet;

use anyhow::{Result, anyhow, bail};
use ibcmd_core::artifact::ProfileId;
use ibcmd_core::diagnostic::ObjectPath;
use ibcmd_core::identity::ObjectUuid;
use ibcmd_schema::external_data_source as schema;
use ibcmd_xml::{XmlReader, decode_external_data_source_root, metadata::MetadataEnvelope};

use super::brace::{Brace, NIL_UUID, parse_row};
use super::common::Header;
use super::export::values::{attribute_header, header, header_elements, type_element};
use super::export::{
    Build, GeneratedTypeName, NameIndex, ObjectNames, atom, el, item, leaf, list, string,
    write_document,
};
use super::xml::Element;
use super::{DescriptorContext, ObjectXml};
use ibcmd_restructure::brace_list;
use ibcmd_schema::external_data_source_children as child_schema;

#[derive(Debug)]
struct Record {
    head: Header,
    generated: [(String, String); 3],
    lock_mode: i64,
    cubes: Vec<String>,
    tables: Vec<String>,
    functions: Vec<Brace>,
}

/// Exact original source admission precedes the legacy local-name DOM.
pub(crate) fn validate_source(xml: &[u8], version: &str) -> Result<MetadataEnvelope> {
    let document = XmlReader::from_slice(xml)?;
    Ok(decode_external_data_source_root(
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
    let canonical = decode_external_data_source_root(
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
    let mut generated: [(String, String); 3] = Default::default();
    for (ordinal, category) in schema::GENERATED_CATEGORIES.iter().enumerate() {
        let item = canonical
            .root()
            .generated_types()
            .iter()
            .find(|item| item.kind().as_str() == category.category)
            .ok_or_else(|| anyhow!("ExternalDataSource missing generated category"))?;
        generated[ordinal] = (
            item.uuid().to_string(),
            item.value_id()
                .ok_or_else(|| anyhow!("ExternalDataSource missing generated ValueId"))?
                .to_string(),
        );
    }
    let properties = object.properties()?;
    let lock_mode = schema::data_lock_code(
        properties
            .child_text("DataLockControlMode")
            .unwrap_or_default(),
    )
    .ok_or_else(|| anyhow!("ExternalDataSource unknown DataLockControlMode"))?;
    let full_name = format!("{}.{}", schema::KIND, head.name);
    let mut identities = BTreeSet::from([head.uuid.clone()]);
    for (type_id, value_id) in &generated {
        identities.insert(type_id.clone());
        identities.insert(value_id.clone());
    }
    let mut cubes = Vec::new();
    let mut tables = Vec::new();
    let mut functions = Vec::new();
    let canonical_functions: BTreeSet<_> = canonical
        .descendants()
        .iter()
        .map(|function| function.identity().uuid().to_string())
        .collect();
    if let Some(children) = object.child_objects() {
        for child in &children.children {
            match child.name.as_str() {
                kind @ (child_schema::TABLE_KIND | child_schema::CUBE_KIND) => {
                    let name = &child.text;
                    let full = format!("{full_name}.{kind}.{name}");
                    let entry = context
                        .index
                        .objects
                        .get(&full)
                        .ok_or_else(|| anyhow!("ExternalDataSource unresolved child {full}"))?;
                    let collection = if kind == child_schema::TABLE_KIND {
                        child_schema::TABLE_COLLECTION
                    } else {
                        child_schema::CUBE_COLLECTION
                    };
                    let expected_path = object
                        .path
                        .with_extension("")
                        .join(collection)
                        .join(format!("{name}.xml"));
                    if !ibcmd_1c_text::is_source_path_segment(name)
                        || entry.kind != kind
                        || entry.name != *name
                        || entry.path != expected_path
                    {
                        bail!("ExternalDataSource child identity/path differs: {full}");
                    }
                    let child_id = uuid(&entry.uuid)?;
                    if !identities.insert(child_id.clone()) {
                        bail!("ExternalDataSource duplicate child identity: {full}");
                    }
                    if kind == child_schema::TABLE_KIND {
                        tables.push(child_id);
                    } else {
                        cubes.push(child_id);
                    }
                }
                schema::function::KIND => {
                    let function_head = Header::of_child(child)?;
                    let child_id = uuid(&function_head.uuid)?;
                    if !canonical_functions.contains(&child_id)
                        || !identities.insert(child_id.clone())
                    {
                        bail!("ExternalDataSource Function identity differs");
                    }
                    if !ibcmd_1c_text::is_source_path_segment(&function_head.name) {
                        bail!("ExternalDataSource Function name is not a source name");
                    }
                    functions.push(compile_function(child, &child_id, context)?);
                }
                other => bail!("ExternalDataSource unmeasured child {other}"),
            }
        }
    }
    anyhow::ensure!(
        functions.len() == canonical_functions.len(),
        "ExternalDataSource Function inventory differs from source envelope"
    );
    Ok(Record {
        head,
        generated,
        lock_mode,
        cubes,
        tables,
        functions,
    }
    .to_brace())
}

fn compile_function(element: &Element, uuid: &str, context: &DescriptorContext) -> Result<Brace> {
    use schema::function as layout;
    let props = element
        .child("Properties")
        .ok_or_else(|| anyhow!("ExternalDataSource Function lacks Properties"))?;
    let body = super::attribute::attribute_body(uuid, props, context)?;
    let returns = super::parse_bool(props.child_text("ReturnValue").unwrap_or_default())?;
    let expression = super::native_text(
        props
            .child_text("ExpressionInDataSource")
            .unwrap_or_default(),
    );
    let flags = Brace::List(
        layout::EXPRESSION_FLAGS
            .into_iter()
            .map(Brace::num)
            .collect(),
    );
    let tail = brace_list![
        Brace::num(layout::EXPRESSION_CODE),
        Brace::str(&expression),
        Brace::str(expression),
        flags
    ];
    Ok(brace_list![
        brace_list![
            Brace::num(layout::WRAPPER_CODE),
            body,
            Brace::flag(returns),
            tail
        ],
        Brace::num(layout::ITEM_TRAILER)
    ])
}

fn collection(id: &str, values: impl ExactSizeIterator<Item = Brace>) -> Brace {
    let mut fields = vec![Brace::uuid(id), Brace::num(values.len() as i64)];
    fields.extend(values);
    Brace::List(fields)
}

impl Record {
    fn to_brace(&self) -> Brace {
        let mut body = vec![
            Brace::atom(schema::RECORD_CODE),
            brace_list![Brace::num(0), self.head.to_brace()],
        ];
        for (type_id, value_id) in &self.generated {
            body.push(Brace::uuid(type_id));
            body.push(Brace::uuid(value_id));
        }
        body.push(Brace::num(0));
        body.push(Brace::num(self.lock_mode));
        let mut outer = vec![Brace::num(1), Brace::List(body), Brace::num(3)];
        outer.push(collection(
            child_schema::ROOT_CUBES_COLLECTION,
            self.cubes.iter().map(|id| Brace::uuid(id)),
        ));
        outer.push(collection(
            child_schema::ROOT_FORMULAS_COLLECTION,
            self.functions.iter().cloned(),
        ));
        outer.push(collection(
            child_schema::ROOT_TABLES_COLLECTION,
            self.tables.iter().map(|id| Brace::uuid(id)),
        ));
        Brace::List(outer)
    }

    fn from_brace(row: &Brace) -> Result<Self> {
        let outer = list(row)?;
        if outer.len() != schema::OUTER_ARITY || atom(&outer[0])? != "1" || atom(&outer[2])? != "3"
        {
            bail!("ExternalDataSource invalid outer layout");
        }
        let body = list(&outer[1])?;
        if body.len() != schema::BODY_ARITY
            || atom(&body[0])? != schema::RECORD_CODE
            || atom(&body[8])? != "0"
        {
            bail!("ExternalDataSource invalid body layout");
        }
        let identity = list(&body[1])?;
        if identity.len() != 2 || atom(&identity[0])? != "0" {
            bail!("ExternalDataSource invalid identity wrapper");
        }
        let stored_head = list(&identity[1])?;
        let decoded_head = header(&identity[1])?;
        let own_identity = list(&stored_head[1])?;
        if own_identity.len() != 3
            || atom(&own_identity[0])? != "1"
            || atom(&own_identity[1])? != "0"
            || [5, 6, 8]
                .iter()
                .any(|slot| stored_head[*slot].as_atom() != Some("0"))
            || atom(&stored_head[7])? != NIL_UUID
        {
            bail!("ExternalDataSource invalid header identity/tail");
        }
        uuid(&decoded_head.uuid)?;
        if decoded_head.name.is_empty() {
            bail!("ExternalDataSource empty name");
        }
        let [name, synonym, comment] = header_elements(&decoded_head)?;
        let properties = el("Properties").child(name).child(synonym).child(comment);
        let head = Header::from_properties(&decoded_head.uuid, &properties);
        let mut languages = BTreeSet::new();
        if head
            .synonym
            .iter()
            .any(|(language, _)| language.is_empty() || !languages.insert(language))
        {
            bail!("ExternalDataSource invalid synonym languages");
        }
        let mut generated: [(String, String); 3] = Default::default();
        let mut seen = BTreeSet::from([head.uuid.clone()]);
        for (index, category) in schema::GENERATED_CATEGORIES.iter().enumerate() {
            let type_id = uuid(atom(&body[category.type_slot])?)?;
            let value_id = uuid(atom(&body[category.value_slot])?)?;
            if !seen.insert(type_id.clone()) || !seen.insert(value_id.clone()) {
                bail!("ExternalDataSource duplicate generated identity");
            }
            generated[index] = (type_id, value_id);
        }
        let mode = schema::data_lock_name(atom(&body[9])?)
            .ok_or_else(|| anyhow!("ExternalDataSource unknown lock mode"))?;
        let lock_mode = schema::data_lock_code(mode).expect("schema inverse");
        let mut cubes = Vec::new();
        let mut tables = Vec::new();
        let mut functions = Vec::new();
        let mut seen_collections = BTreeSet::new();
        for collection in &outer[3..] {
            let fields = list(collection)?;
            if fields.len() < 2 {
                bail!("ExternalDataSource short child collection");
            }
            if !seen_collections.insert(atom(&fields[0])?) {
                bail!("ExternalDataSource duplicate child collection");
            }
            let count = atom(&fields[1])?
                .parse::<usize>()
                .map_err(|_| anyhow!("ExternalDataSource child count"))?;
            let end = 2usize
                .checked_add(count)
                .ok_or_else(|| anyhow!("ExternalDataSource child count overflows"))?;
            if fields.len() != end {
                bail!("ExternalDataSource child count does not match members");
            }
            let members = &fields[2..];
            match atom(&fields[0])? {
                id if id == child_schema::ROOT_CUBES_COLLECTION => {
                    cubes = uuid_members(members)?;
                }
                id if id == child_schema::ROOT_TABLES_COLLECTION => {
                    tables = uuid_members(members)?;
                }
                id if id == child_schema::ROOT_FORMULAS_COLLECTION => {
                    functions = members.to_vec();
                }
                other => bail!("ExternalDataSource unknown child collection {other}"),
            }
        }
        Ok(Self {
            head,
            generated,
            lock_mode,
            cubes,
            tables,
            functions,
        })
    }

    fn element(&self, names: &NameIndex) -> Result<Element> {
        let mut internal = el("InternalInfo");
        for (category, (type_id, value_id)) in
            schema::GENERATED_CATEGORIES.iter().zip(&self.generated)
        {
            internal.children.push(
                el("xr:GeneratedType")
                    .attr("name", schema::generated_name(*category, &self.head.name))
                    .attr("category", category.category)
                    .child(leaf("xr:TypeId", type_id))
                    .child(leaf("xr:ValueId", value_id)),
            );
        }
        let header_tree = self.head.to_brace();
        let head = header(&header_tree).expect("validated header");
        let fields = header_elements(&head).expect("validated localized string");
        Ok(el(schema::KIND)
            .attr("uuid", &self.head.uuid)
            .child(internal)
            .child(el("Properties").children(fields).child(leaf(
                "DataLockControlMode",
                schema::data_lock_name(&self.lock_mode.to_string()).expect("validated mode"),
            )))
            .child(self.child_objects(names)?))
    }

    fn child_objects(&self, names: &NameIndex) -> Result<Element> {
        let mut objects = el("ChildObjects");
        for uuid in &self.tables {
            objects
                .children
                .push(leaf("Table", short_name(names, uuid)?));
        }
        for uuid in &self.cubes {
            objects
                .children
                .push(leaf("Cube", short_name(names, uuid)?));
        }
        for function in &self.functions {
            objects.children.push(function_element(function, names)?);
        }
        Ok(objects)
    }
}

fn uuid_members(members: &[Brace]) -> Result<Vec<String>> {
    members
        .iter()
        .map(|member| Ok(atom(member)?.to_string()))
        .collect()
}

fn short_name(names: &NameIndex, uuid: &str) -> Result<String> {
    let full = names
        .name(uuid)
        .ok_or_else(|| anyhow!("ExternalDataSource has no name for child {uuid}"))?;
    full.rsplit('.')
        .next()
        .map(str::to_string)
        .ok_or_else(|| anyhow!("empty child name"))
}

/// Inline `{0,{27,...},<ReturnValue>,<tail>}` function of the root.
fn function_record(node: &Brace) -> Result<&[Brace]> {
    let wrapper = list(node)?;
    if wrapper.len() != 2 || atom(item(wrapper, 1)?)? != "0" {
        bail!("ExternalDataSource invalid Function collection item");
    }
    let record = list(item(wrapper, 0)?)?;
    if record.len() != 4 || atom(item(record, 0)?)? != "0" {
        bail!("ExternalDataSource invalid Function wrapper");
    }
    Ok(record)
}

fn function_element(node: &Brace, names: &NameIndex) -> Result<Element> {
    let record = function_record(node)?;
    let body = item(record, 1)?;
    let head = attribute_header(body)?;
    let typed = list(item(list(body)?, 1)?)?;
    let [name, synonym, comment] = header_elements(&head)?;
    let tail = list(item(record, 3)?)?;
    if tail.first().and_then(Brace::as_atom) != Some("0") {
        bail!("ExternalDataSource invalid Function expression wrapper");
    }
    // `{0,<expression>,<presentation>,{0,0,0}}`: the stored expression is what
    // the platform writes as `<ExpressionInDataSource>`. A tail without the
    // expression, or with something that is not a string there, is refused
    // rather than exported as an empty expression.
    let expression = match tail.get(1) {
        Some(text) => string(text)?,
        None => bail!("ExternalDataSource Function has no expression"),
    };
    Ok(el("Function").attr("uuid", &head.uuid).child(
        el("Properties")
            .child(name)
            .child(synonym)
            .child(comment)
            .child(leaf(
                "ReturnValue",
                super::export::values::bool_text(item(record, 2)?)?,
            ))
            .child(type_element("Type", item(typed, 2)?, names)?)
            .child(leaf(
                "ExpressionInDataSource",
                super::export::xml_text(expression),
            )),
    ))
}

#[doc(hidden)]
pub fn decode(row: &Brace, names: &NameIndex) -> Result<Element> {
    Record::from_brace(row)?.element(names)
}

#[doc(hidden)]
pub fn names(row: &Brace) -> Result<ObjectNames> {
    let record = Record::from_brace(row)?;
    let full_name = format!("{}.{}", schema::KIND, record.head.name);
    let children = record
        .functions
        .iter()
        .filter_map(|node| {
            let head = attribute_header(item(function_record(node).ok()?, 1).ok()?).ok()?;
            Some((format!("{full_name}.Function.{}", head.name), head.uuid))
        })
        .collect();
    Ok(ObjectNames {
        type_definition: None,
        root_reference_name: None,
        uuid: record.head.uuid.clone(),
        full_name,
        children,
        types: schema::GENERATED_CATEGORIES
            .iter()
            .zip(&record.generated)
            .map(|(category, (type_id, value_id))| GeneratedTypeName {
                name: schema::generated_name(*category, &record.head.name),
                category: category.category.to_string(),
                type_id: type_id.clone(),
                value_id: value_id.clone(),
            })
            .collect(),
        string_types: Vec::new(),
    })
}

#[doc(hidden)]
pub fn parse(text: &str) -> Result<Brace> {
    ibcmd_compiler_families::compiler::families::native::validate_descriptor_layout(
        text.as_bytes(),
        schema::MAX_VALUE_DEPTH,
    )?;
    let row = parse_row(text.as_bytes())?;
    Record::from_brace(&row)?;
    Ok(row)
}

/// A complete, validated EDS never enters code2's SettingsStorage or
/// ScheduledJob classification. Unsupported recognized shapes return no kind.
#[doc(hidden)]
pub fn source_family(text: &str, expected_uuid: &str) -> Option<(&'static str, &'static str)> {
    // A non-empty root carries an inline function body deeper than the empty
    // family's `MAX_VALUE_DEPTH`; `from_brace` is the admission here.
    let row = parse_row(text.as_bytes()).ok()?;
    let found = names(&row).ok()?;
    (found.uuid == expected_uuid).then_some((schema::KIND, schema::COLLECTION))
}

/// The exact object name and complete canonical XML, from one parsed row.
#[doc(hidden)]
pub fn export_source(text: &str, expected_uuid: &str, version: &str) -> Result<(String, String)> {
    let row = parse(text)?;
    let record = Record::from_brace(&row)?;
    if record.head.uuid != expected_uuid {
        bail!("ExternalDataSource row identity differs");
    }
    if !record.cubes.is_empty() || !record.tables.is_empty() || !record.functions.is_empty() {
        bail!("ExternalDataSource children require the model exporter");
    }
    let result = write_document(&record.element(&NameIndex::default())?, version);
    validate_source(result.as_bytes(), version)?;
    Ok((record.head.name, result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::PathBuf, sync::Arc};

    const OWNER: &str = "a0000000-0000-4000-8000-000000000001";
    const TABLE: &str = "a0000000-0000-4000-8000-000000000002";
    const CUBE: &str = "a0000000-0000-4000-8000-000000000003";
    const FUNCTION: &str = "a0000000-0000-4000-8000-000000000004";

    fn source(version: &str) -> String {
        let mut info = String::new();
        for (index, category) in schema::GENERATED_CATEGORIES.iter().enumerate() {
            let stem = category.name_stem;
            let kind = category.category;
            let type_id = 10 + index * 2;
            let value_id = type_id + 1;
            info.push_str(&format!(r#"<xr:GeneratedType category="{kind}" name="{stem}.Measured"><xr:TypeId>a0000000-0000-4000-8000-{type_id:012x}</xr:TypeId><xr:ValueId>a0000000-0000-4000-8000-{value_id:012x}</xr:ValueId></xr:GeneratedType>"#));
        }
        format!(
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="{version}"><ExternalDataSource uuid="{OWNER}"><InternalInfo>{info}</InternalInfo><Properties><Name>Measured</Name><Synonym/><Comment/><DataLockControlMode>Automatic</DataLockControlMode></Properties><ChildObjects><Table>Rows</Table><Cube>Facts</Cube><Function uuid="{FUNCTION}"><Properties><Name>Compute</Name><Synonym/><Comment/><ReturnValue>true</ReturnValue><Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type><ExpressionInDataSource/></Properties></Function></ChildObjects></ExternalDataSource></MetaDataObject>"#
        )
    }

    fn compile_source(version: &str, xml: &str, include_table: bool) -> Result<Brace> {
        let root = PathBuf::from("generated-eds-root");
        let owner = root.join("ExternalDataSources/Measured.xml");
        let mut files = vec![(owner.clone(), Arc::new(xml.as_bytes().to_vec()))];
        for (kind, name, uuid) in [("Table", "Rows", TABLE), ("Cube", "Facts", CUBE)] {
            if kind == "Table" && !include_table {
                continue;
            }
            let path = root.join(format!("ExternalDataSources/Measured/{kind}s/{name}.xml"));
            let bytes = format!(r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="{version}"><{kind} uuid="{uuid}"><Properties><Name>{name}</Name></Properties></{kind}></MetaDataObject>"#).into_bytes();
            files.push((path, Arc::new(bytes)));
        }
        let context = DescriptorContext::with_files(&root, version, &files)?;
        let raw = super::super::compile_descriptor(
            "ExternalDataSource",
            &owner,
            xml.as_bytes(),
            &context,
        )?;
        parse_row(&raw)
    }

    #[test]
    fn nonempty_root_matches_both_native_collection_and_function_layouts() {
        // Identity substitution in the native 2214/1529 structure. The complete
        // native function default body is the shared attribute body, not a guessed payload.
        let expected = format!(
            r#"{{1,{{2,{{0,{{3,{{1,0,{OWNER}}},"Measured",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}}}},a0000000-0000-4000-8000-00000000000a,a0000000-0000-4000-8000-00000000000b,a0000000-0000-4000-8000-00000000000c,a0000000-0000-4000-8000-00000000000d,a0000000-0000-4000-8000-00000000000e,a0000000-0000-4000-8000-00000000000f,0,0}},3,{{{},1,{CUBE}}},{{{},1,{{{{0,{{27,{{2,{{3,{{1,0,{FUNCTION}}},"Compute",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}},{{"Pattern",{{"S",10,1}}}}}},0,{{0}},{{0}},0,"",0,{{"U"}},{{"U"}},0,00000000-0000-0000-0000-000000000000,2,0,{{5006,0}},{{3,0,0}},{{0,0}},0,{{0}},{{"S",""}},0,0,0}},1,{{0,"","",{{0,0,0}}}}}},0}}}},{{{},1,{TABLE}}}}}"#,
            child_schema::ROOT_CUBES_COLLECTION,
            child_schema::ROOT_FORMULAS_COLLECTION,
            child_schema::ROOT_TABLES_COLLECTION
        );
        let expected = parse_row(expected.as_bytes()).unwrap();
        for version in ["2.20", "2.21"] {
            let xml = source(version);
            assert_eq!(compile_source(version, &xml, true).unwrap(), expected);
            assert!(compile_source(version, &xml, false).is_err());
        }
    }

    #[test]
    fn function_expression_and_return_value_match_measured_native_variants() {
        for version in ["2.20", "2.21"] {
            let xml = source(version)
                .replace("<v8:AllowedLength>Variable", "<v8:AllowedLength>Fixed")
                .replace(
                    "<ExpressionInDataSource/>",
                    "<ExpressionInDataSource>CAST('seed' AS VARCHAR(10))</ExpressionInDataSource>",
                );
            let record = Record::from_brace(&compile_source(version, &xml, true).unwrap()).unwrap();
            let actual = &record.functions[0];
            let expected = format!(
                r#"{{{{0,{{27,{{2,{{3,{{1,0,{FUNCTION}}},"Compute",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}},{{"Pattern",{{"S",10,0}}}}}},0,{{0}},{{0}},0,"",0,{{"U"}},{{"U"}},0,00000000-0000-0000-0000-000000000000,2,0,{{5006,0}},{{3,0,0}},{{0,0}},0,{{0}},{{"S",""}},0,0,0}},1,{{0,"CAST('seed' AS VARCHAR(10))","CAST('seed' AS VARCHAR(10))",{{0,0,0}}}}}},0}}"#
            );
            assert_eq!(actual, &parse_row(expected.as_bytes()).unwrap());

            let xml = source(version)
                .replace("<ReturnValue>true", "<ReturnValue>false")
                .replace("<v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>", "<v8:Type>xs:boolean</v8:Type>");
            let record = Record::from_brace(&compile_source(version, &xml, true).unwrap()).unwrap();
            let expected = format!(
                r#"{{{{0,{{27,{{2,{{3,{{1,0,{FUNCTION}}},"Compute",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}},{{"Pattern",{{"B"}}}}}},0,{{0}},{{0}},0,"",0,{{"U"}},{{"U"}},0,00000000-0000-0000-0000-000000000000,2,0,{{5006,0}},{{3,0,0}},{{0,0}},0,{{0}},{{"S",""}},0,0,0}},0,{{0,"","",{{0,0,0}}}}}},0}}"#
            );
            assert_eq!(
                &record.functions[0],
                &parse_row(expected.as_bytes()).unwrap()
            );
        }
    }

    #[test]
    fn root_admission_refuses_unrepresented_children_properties_and_type_bindings() {
        let xml = source("2.20");
        for invalid in [
            xml.replace("<Table>Rows</Table>", "<Unknown>Rows</Unknown>"),
            xml.replace(
                "<Table>Rows</Table>",
                "<Table>Rows</Table><Table>rows</Table>",
            ),
            xml.replace(
                "<Table>Rows</Table>",
                "<Table xmlns='urn:foreign'>Rows</Table>",
            ),
            xml.replace("<Table>Rows</Table>", "<Table future='1'>Rows</Table>"),
            xml.replace("<ReturnValue>true", "<ReturnValue>unknown"),
            xml.replace(
                "<Name>Compute</Name>",
                "<Name>Compute</Name><Future>keep</Future>",
            ),
            xml.replace(
                "<v8:Type>xs:string",
                "<v8:Type xmlns:xs='urn:foreign'>xs:string",
            ),
            xml.replace("<v8:AllowedLength>Variable", "<v8:AllowedLength>Unknown"),
            xml.replace("<v8:Length>10", "<v8:Length>-1"),
            xml.replace("</v8:Length>", "</v8:Length><v8:Future/>"),
            xml.replace("<v8:Type>xs:string", "<v8:Type>xs:boolean"),
            xml.replace(FUNCTION, OWNER),
        ] {
            assert!(
                compile_source("2.20", &invalid, true).is_err(),
                "unexpected admission: {invalid}"
            );
        }
    }
}
