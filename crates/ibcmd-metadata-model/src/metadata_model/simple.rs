//! Simple metadata helpers.
//!
//! The 10 service/typed classes formerly compiled here (`Constant`,
//! `DefinedType`, `SessionParameter`, `CommonAttribute`, `FunctionalOption`,
//! `FunctionalOptionsParameter`, `EventSubscription`, `ScheduledJob`,
//! `SettingsStorage`, `FilterCriterion`) are now compiled through the unified
//! `ibcmd-ir` codec registry (`ir_codec.rs`).

#[path = "simple_export.rs"]
#[doc(hidden)]
pub mod export;

use anyhow::{Result, anyhow};
use ibcmd_format_schema::settings_storage as ss_schema;
use ibcmd_schema::descriptor_values::{DATA_HISTORY, DATA_LOCK_CONTROL_MODE};
use ibcmd_schema::metadata_child_storage_facts::FILTER_CRITERION_FORM_COLLECTION;

use super::brace::{Brace, NIL_UUID};
use super::xml::Element;
use super::{DescriptorContext, ObjectXml, not_yet};
#[cfg(test)]
use ibcmd_restructure::brace_list;
use ibcmd_schema::metadata_kind as kind_name;

pub fn compile(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Brace> {
    if let Some(codec) = super::ir_codec::for_kind(object.kind) {
        return super::ir_codec::compile_row_from_object(codec, object, context);
    }
    Err(not_yet(object))
}

/// The (TypeId, ValueId) of the object's own generated type of a category
/// (`Manager`, `ValueManager`, `ValueKey`, `List`, `DefinedType`, ...).
pub fn generated_ids(element: &Element, category: &str) -> Result<(Brace, Brace)> {
    let generated = element
        .child("InternalInfo")
        .and_then(|info| {
            info.children_named("GeneratedType")
                .find(|generated| generated.attr("category") == Some(category))
        })
        .ok_or_else(|| anyhow!("no generated type of category {category}"))?;
    Ok((
        Brace::uuid(generated.child_text("TypeId").unwrap_or(NIL_UUID).trim()),
        Brace::uuid(generated.child_text("ValueId").unwrap_or(NIL_UUID).trim()),
    ))
}

fn enumerated(value: Option<&str>, name: &str, table: &[(&str, i64)]) -> Result<Brace> {
    let value = value.unwrap_or_default().trim();
    table
        .iter()
        .find(|(candidate, _)| *candidate == value)
        .map(|(_, code)| Brace::num(*code))
        .ok_or_else(|| anyhow!("unknown {name} {value:?}"))
}

/// `Automatic` 0, `Managed` 1, `AutomaticAndManaged` 2.
pub fn data_lock_control_mode(value: Option<&str>) -> Result<Brace> {
    enumerated(
        Some(value.unwrap_or("Automatic")),
        "DataLockControlMode",
        DATA_LOCK_CONTROL_MODE,
    )
}

/// `DontUse` 0, `Use` 1.
pub fn data_history(value: Option<&str>) -> Result<Brace> {
    enumerated(
        Some(value.unwrap_or("DontUse")),
        "DataHistory",
        DATA_HISTORY,
    )
}

/// `DontIndex` 0, `Index` 1, `IndexWithAdditionalOrder` 2.
pub fn indexing(value: Option<&str>) -> Result<Brace> {
    enumerated(
        Some(value.unwrap_or("DontIndex")),
        "Indexing",
        &[
            ("DontIndex", 0),
            ("Index", 1),
            ("IndexWithAdditionalOrder", 2),
        ],
    )
}

/// Canonical collection classes used by the simple-object encoders.
pub(crate) fn owned_body_classes(kind: &str) -> Option<Vec<(&'static str, &'static str)>> {
    match kind {
        ss_schema::KIND => Some(vec![
            (ss_schema::FORMS_COLLECTION_ID, kind_name::FORM_KIND),
            (ss_schema::TEMPLATES_COLLECTION_ID, kind_name::TEMPLATE_KIND),
        ]),
        kind_name::FILTER_CRITERION_KIND => Some(vec![(
            FILTER_CRITERION_FORM_COLLECTION,
            kind_name::FORM_KIND,
        )]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::brace::serialize;
    use super::super::index::ObjectEntry;
    use super::super::types::tests::{context, element};
    use super::*;

    const MODULE: &str = "dc2b7a9e-132b-4a30-b7a8-ec72bf3d2e63";
    const JOB: &str = "c7ffd8ab-15e9-4cf1-a7fd-d05534dff000";

    fn compile_one(kind: &str, xml: &str) -> String {
        let mut context = context();
        context.index.objects.insert(
            "CommonModule.Курсы".to_string(),
            ObjectEntry {
                kind: "CommonModule".to_string(),
                name: "Курсы".to_string(),
                uuid: MODULE.to_string(),
                full_name: "CommonModule.Курсы".to_string(),
                path: PathBuf::new(),
            },
        );
        let element = element(xml);
        let object = ObjectXml {
            element: &element,
            kind,
            uuid: element.attr("uuid").unwrap_or_default().to_string(),
            name: element
                .path(&["Properties", "Name"])
                .map(|name| name.text.clone())
                .unwrap_or_default(),
            path: std::path::Path::new("."),
        };
        serialize(&compile(&object, &context).unwrap()).replace("\r\n", "")
    }

    const BASE_CONSTANT: &str = "cc5cbab1-d40b-5448-b379-20e3f477de96";

    fn adopted_constant_xml() -> String {
        let base_id = BASE_CONSTANT;
        let mut xml = format!(r#"<Constant uuid="{JOB}"><InternalInfo>"#);
        for category in ["Manager", "ValueManager", "ValueKey"] {
            xml.push_str(&format!(r#"<GeneratedType category="{category}"><TypeId>{MODULE}</TypeId><ValueId>{MODULE}</ValueId></GeneratedType>"#));
        }
        xml.push_str(&format!(r#"</InternalInfo><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Adopted</Name><Comment/><ExtendedConfigurationObject>{base_id}</ExtendedConfigurationObject><DefaultForm/></Properties></Constant>"#));
        xml
    }

    #[test]
    fn an_adopted_constant_keeps_the_actual_main_type_without_controlling_type() {
        let base_id = BASE_CONSTANT;
        let xml = adopted_constant_xml();
        let constant = element(&xml);
        let object = ObjectXml {
            element: &constant,
            kind: "Constant",
            uuid: JOB.into(),
            name: "Adopted".into(),
            path: std::path::Path::new(""),
        };
        let mut context = context();
        let error = compile(&object, &context).unwrap_err().to_string();
        assert!(error.contains("no evidenced inherited Type"), "{error}");
        // Native combined-real-world stores this exact string pattern for
        // the borrowed constant whose extension XML only controls DefaultForm.
        let pattern = brace_list![
            Brace::str("Pattern"),
            brace_list![Brace::str("S"), Brace::num(10), Brace::num(1)]
        ];
        context
            .index
            .external_constant_patterns
            .insert(base_id.into(), pattern.clone());
        let compiled = compile(&object, &context).unwrap();
        let serialized = serialize(&compiled).replace("\r\n", "");
        assert!(serialized.contains(r#"{"Pattern",{"S",10,1}}"#));
        assert!(!serialized.contains(r#"{"Pattern"}"#));
        // A user-controlled Type remains authoritative, not the inherited one.
        let explicit = element(&xml.replace(
            "<DefaultForm/>",
            "<Type><Type>xs:boolean</Type></Type><DefaultForm/>",
        ));
        let own_type = ObjectXml {
            element: &explicit,
            ..object
        };
        let serialized = serialize(&compile(&own_type, &context).unwrap()).replace("\r\n", "");
        assert!(serialized.contains(r#"{"Pattern",{"B"}}"#));
    }

    #[test]
    fn adopted_constant_choice_parameter_checks_base_owner_after_decode() -> Result<()> {
        use super::super::types::tests::{ENUM_TYPE, ENUM_VALUE, VALUTA_TYPE};
        use super::super::{
            ContextResolver, ExportResolver, decode_metadata_element_with_profile,
            export::NameIndex,
        };
        use ibcmd_format_schema::{ObjectKind, ProfileId, md_object::F_EXTENDED_OBJECT};
        use ibcmd_ir::IrValue;
        use ibcmd_ir::brace_codec::{decode_constant_row, encode_constant_row};
        use ibcmd_ir::xml_codec::encode_metadata_xml_with_resolver;

        let xml = adopted_constant_xml().replace(
            "<DefaultForm/>",
            r#"<DefaultForm/><ChoiceParameters xmlns:app="http://v8.1c.ru/8.2/managed-application/core"
                xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable">
                <app:item name="Filter.Вид"><app:value xsi:type="xr:DesignTimeRef">Enum.Виды.EnumValue.Первый</app:value></app:item>
            </ChoiceParameters>"#,
        );
        for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
            let mut cx = context();
            cx.version = profile.xml_version().to_owned();
            cx.index.external_constant_patterns.insert(
                BASE_CONSTANT.into(),
                brace_list![
                    Brace::str("Pattern"),
                    brace_list![Brace::str("#"), Brace::atom(VALUTA_TYPE)]
                ],
            );
            let source = decode_metadata_element_with_profile(
                &element(&xml),
                ObjectKind::Constant,
                profile,
                &cx,
            )?;
            let row = encode_constant_row(&source, profile, &ContextResolver(&cx))?;
            let object = decode_constant_row(&row, profile, &ContextResolver(&cx))?;
            assert!(object.is_adopted());
            assert_eq!(object.uuid, JOB);
            assert_eq!(
                object.get(F_EXTENDED_OBJECT).and_then(IrValue::as_str),
                Some(BASE_CONSTANT)
            );
            let original = object.clone();
            let project = |index: &NameIndex| {
                let result =
                    encode_metadata_xml_with_resolver(&object, profile, &ExportResolver(index));
                assert_eq!(object, original);
                result
            };
            let mut index = NameIndex::default();
            index.insert_type(VALUTA_TYPE, "CatalogRef.Валюты");
            assert_eq!(
                project(&index).unwrap_err().root_cause().to_string(),
                format!("unknown design-time type {ENUM_TYPE} for value {ENUM_VALUE}")
            );

            // The base still owns the enum type, but no longer lists this value.
            let mut unavailable = index.clone();
            unavailable.insert_base_design_time_owner(ENUM_TYPE, "Enum.Виды");
            unavailable.insert_base_enum_owner(ENUM_TYPE, "Enum.Виды");
            assert_eq!(
                project(&unavailable).unwrap_err().root_cause().to_string(),
                format!(
                    "design-time value {ENUM_VALUE} does not belong to Enum.Виды (type {ENUM_TYPE})"
                )
            );
            unavailable.set_raw_unresolved_refs(true);
            assert!(
                project(&unavailable)?.contains(&format!(">{ENUM_TYPE}.{ENUM_VALUE}</app:value>"))
            );

            // A known enum value cannot belong to a catalog, even in a permissive export.
            index.set_raw_unresolved_refs(true);
            index.insert_base_known_id(ENUM_VALUE);
            index.insert_base_enum_value(ENUM_VALUE, "Enum.Виды", "Enum.Виды.EnumValue.Первый");
            let mut wrong_kind = index.clone();
            wrong_kind.insert_base_design_time_owner(ENUM_TYPE, "Catalog.Виды");
            assert_eq!(
                project(&wrong_kind).unwrap_err().root_cause().to_string(),
                format!("base configuration value {ENUM_VALUE} does not belong to Catalog.Виды")
            );

            index.insert_base_design_time_owner(ENUM_TYPE, "Enum.Виды");
            index.insert_base_enum_owner(ENUM_TYPE, "Enum.Виды");
            assert!(project(&index)?.contains(">Enum.Виды.EnumValue.Первый</app:value>"));
            assert_eq!(
                encode_constant_row(&object, profile, &ContextResolver(&cx))?,
                row
            );
        }
        Ok(())
    }

    #[test]
    fn adopted_constant_binds_the_omitted_type_only_when_written() {
        use super::super::{ContextResolver, decode_metadata_element_with_profile};
        use ibcmd_format_schema::{
            ObjectKind, ProfileId,
            basic_feature::F_TYPE,
            md_object::{F_ACTION_ON_CONFIGURATION_OBJECT_MISSING, F_EXTENDED_OBJECT},
        };
        use ibcmd_ir::IrValue;
        use ibcmd_ir::brace_codec::{decode_constant_row, encode_constant_row};

        let boolean = brace_list![Brace::str("Pattern"), brace_list![Brace::str("B")]];
        for &profile in ProfileId::ALL {
            let mut xml = adopted_constant_xml();
            if profile == ProfileId::V8_5_4 {
                xml = xml.replace("<DefaultForm/>", "<ActionOnConfigurationObjectMissing>Warning</ActionOnConfigurationObjectMissing><DefaultForm/>");
            }
            let base = |length| {
                let mut cx = context();
                cx.version = profile.xml_version().to_owned();
                let pattern = brace_list![
                    Brace::str("Pattern"),
                    brace_list![Brace::str("S"), Brace::num(length), Brace::num(1)]
                ];
                cx.index
                    .external_constant_patterns
                    .insert(BASE_CONSTANT.to_owned(), pattern.clone());
                (cx, pattern)
            };
            let first = base(10);
            let second = base(20);
            for explicit in [false, true] {
                let source = if explicit {
                    xml.replace(
                        "<DefaultForm/>",
                        "<Type><Type>xs:boolean</Type></Type><DefaultForm/>",
                    )
                } else {
                    xml.clone()
                };
                let object = decode_metadata_element_with_profile(
                    &element(&source),
                    ObjectKind::Constant,
                    profile,
                    &first.0,
                )
                .unwrap();
                assert_eq!(object.uuid, JOB);
                assert_eq!(
                    object.get(F_EXTENDED_OBJECT).and_then(IrValue::as_str),
                    Some(BASE_CONSTANT)
                );
                assert_eq!(
                    object.get(F_TYPE).and_then(IrValue::as_type_pattern),
                    explicit.then_some(&boolean)
                );
                let original = object.clone();
                for (cx, inherited) in [&first, &second] {
                    let resolver = ContextResolver(cx);
                    let stored = encode_constant_row(&object, profile, &resolver).unwrap();
                    let decoded = decode_constant_row(&stored, profile, &resolver).unwrap();
                    assert!(decoded.is_adopted());
                    assert_eq!(decoded.uuid, JOB);
                    assert_eq!(
                        decoded.get(F_EXTENDED_OBJECT).and_then(IrValue::as_str),
                        Some(BASE_CONSTANT)
                    );
                    let expected = if explicit { &boolean } else { inherited };
                    assert_eq!(
                        decoded.get(F_TYPE).and_then(IrValue::as_type_pattern),
                        Some(expected)
                    );
                    if profile == ProfileId::V8_5_4 {
                        assert_eq!(
                            decoded
                                .get(F_ACTION_ON_CONFIGURATION_OBJECT_MISSING)
                                .and_then(IrValue::as_str),
                            Some("Warning")
                        );
                    }
                    assert_eq!(object, original);
                }
            }
        }
    }

    #[test]
    fn a_scheduled_job_writes_key_before_description() {
        // BSP `ScheduledJobs/ЗагрузкаКурсовВалют` with a key and a description.
        let actual = compile_one(
            "ScheduledJob",
            &format!(
                r##"<ScheduledJob uuid="{JOB}"><Properties><Name>Загрузка</Name><Synonym/><Comment/><MethodName>CommonModule.Курсы.ПриЗагрузке</MethodName><Description>Описание</Description><Key>1</Key><Use>false</Use><Predefined>true</Predefined><RestartCountOnFailure>10</RestartCountOnFailure><RestartIntervalOnFailure>600</RestartIntervalOnFailure></Properties></ScheduledJob>"##
            ),
        );
        assert_eq!(
            actual,
            format!(
                r##"{{1,{{2,{{3,{{1,0,{JOB}}},"Загрузка",{{0}},"",0,0,{NIL_UUID},0}},"1","Описание",0,1,{MODULE},"ПриЗагрузке",10,600}},0}}"##
            )
        );
    }

    #[test]
    fn descriptor_event_names_extend_the_boot_vocabulary() {
        use ibcmd_schema::event_subscription::descriptor_native_event_name;
        assert_eq!(
            descriptor_native_event_name("OnExecute").unwrap(),
            "OnExecute_ПриВыполнении"
        );
        assert!(descriptor_native_event_name("Unknown").is_none());
    }

    #[test]
    fn an_event_subscription_stores_the_bilingual_event_name() {
        let actual = compile_one(
            "EventSubscription",
            &format!(
                r##"<EventSubscription uuid="{JOB}"><Properties><Name>Подписка</Name><Synonym/><Comment/><Source><v8:Type>cfg:CatalogRef.Валюты</v8:Type></Source><Event>BeforeWrite</Event><Handler>CommonModule.Курсы.ПередЗаписью</Handler></Properties></EventSubscription>"##
            ),
        );
        let valuta = super::super::types::tests::VALUTA_TYPE;
        assert_eq!(
            actual,
            format!(
                r##"{{1,{{1,{{3,{{1,0,{JOB}}},"Подписка",{{0}},"",0,0,{NIL_UUID},0}},{{"Pattern",{{"#",{valuta}}}}},"BeforeWrite_ПередЗаписью",{MODULE},"ПередЗаписью"}},0}}"##
            )
        );
    }
}
