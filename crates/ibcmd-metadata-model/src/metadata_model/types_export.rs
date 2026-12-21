//! Export of type descriptions and string checks for FillValue.

use std::collections::{HashMap, HashSet};

use anyhow::Result;

use crate::metadata_model::brace::Brace;
use crate::metadata_model::export::NameIndex;
use crate::metadata_model::xml::Element;

/// The IR resolver treats unavailable type information as unknown.
pub(crate) fn pattern_excludes_string(pattern: &Brace, names: &NameIndex) -> Option<bool> {
    checked_pattern_excludes_string(pattern, names)
        .ok()
        .flatten()
}

/// Native register comparison must reject malformed patterns while leaving
/// unresolved or cyclic type sets unprojected.
pub(crate) fn checked_pattern_excludes_string(
    pattern: &Brace,
    names: &NameIndex,
) -> Result<Option<bool>> {
    let children = type_children(pattern, names)?;
    Ok(declared_type_excludes_string(&children, |name| {
        names.type_definition(name)
    }))
}

fn declared_type_excludes_string(
    children: &[Element],
    mut resolve: impl FnMut(&str) -> Option<Vec<Element>>,
) -> Option<bool> {
    fn excludes_string(
        children: &[Element],
        resolve: &mut impl FnMut(&str) -> Option<Vec<Element>>,
        visiting: &mut HashSet<String>,
        resolved: &mut HashMap<String, Option<bool>>,
    ) -> Option<bool> {
        let mut found = false;
        let mut excludes = true;
        for child in children {
            let text = child.text.trim();
            match child.name.as_str() {
                "Type" if text == "xs:string" => {
                    found = true;
                    excludes = false;
                }
                "Type" | "TypeSet"
                    if ibcmd_ir::type_pattern::is_builtin_reference_set_name(text) =>
                {
                    found = true;
                }
                "Type" | "TypeSet" if ibcmd_ir::type_pattern::is_type_set_name(text) => {
                    found = true;
                    let name = text.strip_prefix("cfg:")?;
                    let nested = if let Some(result) = resolved.get(name) {
                        *result
                    } else {
                        if !visiting.insert(name.to_string()) {
                            return None;
                        }
                        let result = resolve(name).and_then(|definition| {
                            excludes_string(&definition, resolve, visiting, resolved)
                        });
                        visiting.remove(name);
                        resolved.insert(name.to_string(), result);
                        result
                    };
                    excludes &= nested?;
                }
                "TypeSet" | "TypeId" => return None,
                "Type" if text.is_empty() => return None,
                "Type" => found = true,
                _ => {}
            }
        }
        found.then_some(excludes)
    }

    excludes_string(
        children,
        &mut resolve,
        &mut HashSet::new(),
        &mut HashMap::new(),
    )
}

/// The type elements a type description writes, in stored canonical order.
fn type_node_to_element(node: &ibcmd_ir::type_pattern::TypeNode) -> Element {
    Element {
        name: node.tag.to_owned(),
        prefix: node.prefix.to_owned(),
        text: node.text.clone(),
        children: node.children.iter().map(type_node_to_element).collect(),
        ..Element::default()
    }
}

pub(crate) fn type_children(pattern: &Brace, names: &NameIndex) -> Result<Vec<Element>> {
    let resolver = crate::metadata_model::ExportResolver(names);
    let nodes = ibcmd_ir::type_pattern::encode_designer(pattern, &resolver)?;
    Ok(nodes.iter().map(type_node_to_element).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata_model::brace::parse_row;
    use crate::metadata_model::export::{
        Build, GeneratedTypeName, ObjectNames, el, leaf, object_names,
    };
    use crate::metadata_model::types::empty_string_value;
    use crate::metadata_model::{DescriptorContext, ExportResolver, compile_descriptor};
    use ibcmd_format_schema::{
        ObjectKind, ProfileId,
        basic_feature::{F_FILL_VALUE, F_MIN_VALUE, F_TYPE},
    };
    use ibcmd_ir::{IrObject, IrValue, TypedValueIr, db_object_codec::finish_attribute_fields};
    use ibcmd_restructure::brace_list;

    fn decode_fields(pattern: &Brace, fill: Brace, names: &NameIndex) -> IrObject {
        let mut attribute = IrObject::new(ObjectKind::CatalogAttribute, "");
        attribute.set(F_TYPE, IrValue::TypePattern(pattern.clone()));
        finish_attribute_fields(
            &mut attribute,
            ProfileId::V8_3_27,
            &[(F_FILL_VALUE, fill), (F_MIN_VALUE, empty_string_value())],
            &ExportResolver(names),
        )
        .unwrap();
        attribute
    }

    fn assert_empty_fill(pattern: &Brace, names: &NameIndex, excludes_string: Option<bool>) {
        assert_eq!(
            checked_pattern_excludes_string(pattern, names).unwrap(),
            excludes_string,
            "{pattern:?}"
        );
        let attribute = decode_fields(pattern, empty_string_value(), names);
        let expected = if excludes_string == Some(true) {
            TypedValueIr::Undefined
        } else {
            TypedValueIr::String(String::new())
        };
        assert_eq!(
            attribute.get(F_FILL_VALUE),
            Some(&IrValue::TypedValue(expected)),
            "{pattern:?}"
        );
    }

    fn reference(id: &str) -> Brace {
        brace_list![
            Brace::str("Pattern"),
            brace_list![Brace::str("#"), Brace::atom(id)]
        ]
    }

    #[test]
    fn fill_value_shared_alias_graph_resolves_each_declaration_once() {
        let definitions: std::collections::HashMap<_, _> = (0..27)
            .map(|index| {
                let children = if index < 2 {
                    vec![leaf("Type", "xs:decimal")]
                } else {
                    [index - 1, index - 2]
                        .map(|child| leaf("TypeSet", format!("cfg:DefinedType.A{child}")))
                        .to_vec()
                };
                (format!("DefinedType.A{index}"), children)
            })
            .collect();
        let mut calls = 0;
        let result =
            declared_type_excludes_string(&[leaf("TypeSet", "cfg:DefinedType.A26")], |name| {
                calls += 1;
                definitions.get(name).cloned()
            });
        assert_eq!(result, Some(true));
        assert!(
            calls <= definitions.len(),
            "{calls} resolutions for {} declarations",
            definitions.len()
        );
    }

    #[test]
    fn fill_value_builtin_reference_sets_exclude_strings_unless_mixed() {
        let names = NameIndex::default();
        for name in ["cfg:CatalogRef", "cfg:AnyIBRef"] {
            let id = ibcmd_1c_vocab::builtin_type_id(name).unwrap();
            let mut pattern = reference(id);
            assert_empty_fill(&pattern, &names, Some(true));
            pattern.as_list_mut().unwrap().push(brace_list![
                Brace::str("S"),
                Brace::atom("10"),
                Brace::atom("1")
            ]);
            assert_empty_fill(&pattern, &names, Some(false));
        }
    }

    #[test]
    fn fill_value_resolves_named_leaves_and_keeps_unknown_or_cyclic_sets() {
        let mut names = NameIndex::default();
        for (id, name, category, pattern) in [
            (
                "number",
                "DefinedType.Number",
                "DefinedType",
                r##"{"Pattern",{"N",10,2,0}}"##,
            ),
            (
                "string",
                "DefinedType.String",
                "DefinedType",
                r##"{"Pattern",{"S",10,1}}"##,
            ),
            (
                "nested",
                "DefinedType.Nested",
                "DefinedType",
                r##"{"Pattern",{"#",number}}"##,
            ),
            (
                "characteristic",
                "Characteristic.Values",
                "Characteristic",
                r##"{"Pattern",{"B"},{"#",nested}}"##,
            ),
            (
                "mixed",
                "DefinedType.Mixed",
                "DefinedType",
                r##"{"Pattern",{"#",number},{"#",string}}"##,
            ),
            (
                "cycle",
                "DefinedType.Cycle",
                "DefinedType",
                r##"{"Pattern",{"#",cycle}}"##,
            ),
            (
                "unknown",
                "DefinedType.Unknown",
                "DefinedType",
                r##"{"Pattern",{"#",missing}}"##,
            ),
            (
                "empty",
                "DefinedType.Empty",
                "DefinedType",
                r##"{"Pattern"}"##,
            ),
        ] {
            // Synthetic declarations exercise graph resolution independently
            // of native record offsets; the snapshot/row test below covers
            // extraction of declarations from real descriptor layouts.
            names.add(&ObjectNames {
                types: vec![GeneratedTypeName {
                    name: name.to_string(),
                    category: category.to_string(),
                    type_id: id.to_string(),
                    value_id: String::new(),
                }],
                type_definition: Some(parse_row(pattern.as_bytes()).unwrap()),
                ..ObjectNames::default()
            });
        }
        for (id, excludes_string) in [
            ("number", Some(true)),
            ("string", Some(false)),
            ("nested", Some(true)),
            ("characteristic", Some(true)),
            ("mixed", Some(false)),
            ("cycle", None),
            ("unknown", None),
            ("empty", None),
            ("missing", None),
        ] {
            assert_empty_fill(&reference(id), &names, excludes_string);
        }
        let unknown_set = "a9d5370f-d017-4419-b8db-85a1321dc0a6";
        names.insert_type(unknown_set, "DefinedType.NoDefinition");
        assert_empty_fill(&reference(unknown_set), &names, None);
    }

    #[test]
    fn type_definitions_come_from_the_xml_snapshot_and_from_native_layout_rows() {
        use std::{path::PathBuf, sync::Arc};
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage");
        // These paths deliberately do not exist: an in-memory descriptor
        // snapshot is authoritative and must not be reopened from disk.
        let root = PathBuf::from("in-memory-fill-value-snapshot");
        let fixtures = [
            ("DefinedType", "DefinedTypes/CovResourceType.xml", fixtures.join("8.3.27.2214/corpus-defined-type-resource/native/DefinedTypes/CovResourceType.xml")),
            ("ChartOfCharacteristicTypes", "ChartsOfCharacteristicTypes/CovTemplate.xml", fixtures.join("8.3.27.2342/chartsofcharacteristictypes/native/ChartsOfCharacteristicTypes/CovTemplate.xml")),
        ];
        // Synthetic whitespace and a nested alias exercise the XML spelling
        // accepted by type_pattern_items while retaining native row layouts.
        let mut descriptors = fixtures
            .iter()
            .map(|(kind, relative, native)| {
                let xml = std::fs::read_to_string(native).unwrap();
                let replacement = if *kind == "DefinedType" {
                    "<v8:Type> xs:string </v8:Type>"
                } else {
                    "<v8:TypeSet> cfg:DefinedType.CovNumeric </v8:TypeSet>"
                };
                (
                    *kind,
                    *relative,
                    Arc::new(
                        xml.replacen("<v8:Type>xs:string</v8:Type>", replacement, 1)
                            .into_bytes(),
                    ),
                )
            })
            .collect::<Vec<_>>();
        let numeric = r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20"><DefinedType uuid="6bc7759a-d282-46e6-a1e6-4eb146988f25"><InternalInfo><xr:GeneratedType name="DefinedType.CovNumeric" category="DefinedType"><xr:TypeId>e8d28550-c509-4df0-b340-95bed3e0c564</xr:TypeId><xr:ValueId>63545e6e-24b1-473f-a6f9-4825af4560a5</xr:ValueId></xr:GeneratedType></InternalInfo><Properties><Name>CovNumeric</Name><Synonym/><Comment/><Type><v8:Type> xs:decimal </v8:Type></Type></Properties></DefinedType></MetaDataObject>"#;
        descriptors.push((
            "DefinedType",
            "DefinedTypes/CovNumeric.xml",
            Arc::new(numeric.as_bytes().to_vec()),
        ));
        let any_ref = numeric
            .replace("CovNumeric", "CovAnyRef")
            .replace(
                "6bc7759a-d282-46e6-a1e6-4eb146988f25",
                "6bc7759a-d282-46e6-a1e6-4eb146988f26",
            )
            .replace(
                "e8d28550-c509-4df0-b340-95bed3e0c564",
                "e8d28550-c509-4df0-b340-95bed3e0c565",
            )
            .replace(
                "63545e6e-24b1-473f-a6f9-4825af4560a5",
                "63545e6e-24b1-473f-a6f9-4825af4560a6",
            )
            .replace(
                "<v8:Type> xs:decimal </v8:Type>",
                "<v8:TypeSet> cfg:AnyRef </v8:TypeSet>",
            );
        descriptors.push((
            "DefinedType",
            "DefinedTypes/CovAnyRef.xml",
            Arc::new(any_ref.into_bytes()),
        ));
        let files = descriptors
            .iter()
            .map(|(_, relative, bytes)| (root.join(relative), bytes.clone()))
            .collect::<Vec<_>>();
        let source = DescriptorContext::with_files(&root, "2.20", &files).unwrap();
        assert_eq!(source.index.type_definitions.len(), 4);
        let from_xml = NameIndex::from_config_index(&source.index);
        let mut from_rows = NameIndex::default();
        for ((kind, _, _), (path, bytes)) in descriptors.iter().zip(&files) {
            let row = compile_descriptor(kind, path, bytes, &source).unwrap();
            from_rows.add(&object_names(kind, &parse_row(&row).unwrap()).unwrap());
        }
        // Also cover the parallel name-index builder's merge operation.
        let mut merged = NameIndex::default();
        merged.absorb(from_rows);
        for (name, nil) in [
            ("DefinedType.CovResourceType", false),
            ("Characteristic.CovTemplate", true),
            ("DefinedType.CovNumeric", true),
            ("DefinedType.CovAnyRef", true),
        ] {
            let expected = from_xml.type_definition(name).unwrap();
            assert!(!expected.is_empty());
            let from_row = merged.type_definition(name).unwrap();
            assert_eq!(
                crate::metadata_model::types::type_pattern(
                    Some(&el("Type").children(from_row)),
                    &source
                )
                .unwrap(),
                crate::metadata_model::types::type_pattern(
                    Some(&el("Type").children(expected)),
                    &source
                )
                .unwrap(),
                "{name}"
            );
            let pattern = reference(&source.index.generated_types[name].type_id);
            for index in [&from_xml, &merged] {
                assert_empty_fill(&pattern, index, Some(nil));
            }
        }
    }

    #[test]
    fn fill_value_preserves_nonempty_and_nonstring_values() {
        let names = NameIndex::default();
        let pattern = parse_row(br##"{"Pattern",{"N",10,2,0}}"##).unwrap();
        for (value, expected) in [
            (
                r##"{"S","explicit"}"##,
                TypedValueIr::String("explicit".into()),
            ),
            (r##"{"N",0}"##, TypedValueIr::Decimal("0".into())),
            (r##"{"B",0}"##, TypedValueIr::Bool(false)),
            (r##"{"U"}"##, TypedValueIr::Undefined),
        ] {
            let value = parse_row(value.as_bytes()).unwrap();
            let attribute = decode_fields(&pattern, value, &names);
            assert_eq!(
                attribute.get(F_FILL_VALUE),
                Some(&IrValue::TypedValue(expected))
            );
            assert_eq!(
                attribute.get(F_MIN_VALUE),
                Some(&IrValue::TypedValue(TypedValueIr::String(String::new())))
            );
        }
    }
}
