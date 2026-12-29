//! Clean-room round-trip & schema regression tests for the 12 service/typed
//! `MdObject` classes migrated in #1348:
//! - `Constant` (rev 16 + historical rev 14)
//! - `DefinedType`
//! - `SessionParameter`
//! - `CommonAttribute` (including data-separation & `Content` items)
//! - `FunctionalOption`
//! - `FunctionalOptionsParameter`
//! - `EventSubscription` (including bilingual event names)
//! - `ScheduledJob` (including multiline CRLF/CR preservation)
//! - `DocumentNumerator`
//! - `Sequence` (rev 6 + historical rev 5 + `Dimensions`)
//! - `FilterCriterion` (`Type`, `Content`, owned `Form` & `Command`)
//! - `SettingsStorage` (owned `Form` & `Template`, load/save form slots)

use ibcmd_ir::OwnedChildRefIr;

use ibcmd_format_schema::md_object::{F_COMMENT, F_NAME, F_SYNONYM, MdClass, class_schema};
use ibcmd_format_schema::{
    BaseObjectSchema, ObjectKind, ProfileId, ResolvedSchema, basic_feature, common_attribute,
    common_command, constant, defined_type, document_numerator, event_subscription,
    filter_criterion, functional_option, functional_options_parameter, scheduled_job, sequence,
    session_parameter, settings_storage,
};
use ibcmd_ir::brace_codec::{
    decode_common_attribute_row, decode_common_attribute_separator_identity, decode_constant_row,
    decode_constant_row_allowing_rev14, decode_defined_type_row, decode_document_numerator_row,
    decode_event_subscription_row, decode_filter_criterion_row, decode_functional_option_row,
    decode_functional_options_parameter_row, decode_scheduled_job_row, decode_sequence_row,
    decode_session_parameter_row, decode_settings_storage_row, encode_common_attribute_row,
    encode_constant_row, encode_constant_row_with_slot11, encode_defined_type_row,
    encode_document_numerator_row, encode_event_subscription_row, encode_filter_criterion_row,
    encode_functional_option_row, encode_functional_options_parameter_row,
    encode_scheduled_job_row, encode_sequence_row, encode_session_parameter_row,
    encode_settings_storage_row,
};
use ibcmd_ir::edt_codec::{decode_edt_mdo_with_resolver, encode_edt_mdo_with_resolver};
use ibcmd_ir::ir::{
    ChoiceParameterIr, ChoiceParameterLinkIr, CommonAttributeContentItemIr, LinkByTypeIr,
    TypedValueIr,
};
use ibcmd_ir::ir::{GeneratedTypeIr, IrObject, IrValue, MapResolver};
use ibcmd_ir::xml_codec::{decode_metadata_xml_with_resolver, encode_metadata_xml_with_resolver};
use ibcmd_restructure::brace::{Brace, parse_row};

const U_CONST: &str = "11111111-1111-4111-8111-000000000001";
const U_CONST_MGR_T: &str = "11111111-1111-4111-8111-000000000002";
const U_CONST_MGR_V: &str = "11111111-1111-4111-8111-000000000003";
const U_CONST_VM_T: &str = "11111111-1111-4111-8111-000000000004";
const U_CONST_VM_V: &str = "11111111-1111-4111-8111-000000000005";
const U_CONST_VK_T: &str = "11111111-1111-4111-8111-000000000006";
const U_CONST_VK_V: &str = "11111111-1111-4111-8111-000000000007";
const U_DEFTYPE: &str = "11111111-1111-4111-8111-000000000010";
const U_DEFTYPE_T: &str = "11111111-1111-4111-8111-000000000011";
const U_DEFTYPE_V: &str = "11111111-1111-4111-8111-000000000012";
const U_SESS_VAL: &str = "11111111-1111-4111-8111-000000000020";
const U_SESS_USE: &str = "11111111-1111-4111-8111-000000000021";
const U_CA: &str = "11111111-1111-4111-8111-000000000030";
const U_FO: &str = "11111111-1111-4111-8111-000000000040";
const U_FOP: &str = "11111111-1111-4111-8111-000000000050";
const U_ES: &str = "11111111-1111-4111-8111-000000000060";
const U_SJ: &str = "11111111-1111-4111-8111-000000000070";
const U_DN: &str = "11111111-1111-4111-8111-000000000080";
const U_SEQ: &str = "11111111-1111-4111-8111-000000000090";
const U_SEQ_DIM: &str = "11111111-1111-4111-8111-000000000091";
const U_SEQ_MGR_T: &str = "11111111-1111-4111-8111-000000000092";
const U_SEQ_MGR_V: &str = "11111111-1111-4111-8111-000000000093";
const U_SEQ_REC_T: &str = "11111111-1111-4111-8111-000000000094";
const U_SEQ_REC_V: &str = "11111111-1111-4111-8111-000000000095";
const U_SEQ_RSET_T: &str = "11111111-1111-4111-8111-000000000096";
const U_SEQ_RSET_V: &str = "11111111-1111-4111-8111-000000000097";
const U_FC: &str = "11111111-1111-4111-8111-0000000000a0";
const U_FC_MGR_T: &str = "11111111-1111-4111-8111-0000000000a1";
const U_FC_MGR_V: &str = "11111111-1111-4111-8111-0000000000a2";
const U_FC_LIST_T: &str = "11111111-1111-4111-8111-0000000000a3";
const U_FC_LIST_V: &str = "11111111-1111-4111-8111-0000000000a4";
const U_FC_FORM_DEF: &str = "11111111-1111-4111-8111-0000000000a5";
const U_FC_FORM_AUX: &str = "11111111-1111-4111-8111-0000000000a6";
const U_FC_CMD: &str = "11111111-1111-4111-8111-0000000000a7";
const U_SS: &str = "11111111-1111-4111-8111-0000000000b0";
const U_SS_MGR_T: &str = "11111111-1111-4111-8111-0000000000b1";
const U_SS_MGR_V: &str = "11111111-1111-4111-8111-0000000000b2";
const U_SS_FORM_SAVE: &str = "11111111-1111-4111-8111-0000000000b3";
const U_SS_FORM_LOAD: &str = "11111111-1111-4111-8111-0000000000b4";
const U_SS_TMPL: &str = "11111111-1111-4111-8111-0000000000b5";

const U_CAT: &str = "22222222-2222-4222-8222-000000000001";
const U_CAT_ATTR: &str = "22222222-2222-4222-8222-000000000002";
const U_CAT_REF_T: &str = "22222222-2222-4222-8222-000000000003";
const U_CAT_OBJ_T: &str = "22222222-2222-4222-8222-000000000004";
const U_DOC: &str = "22222222-2222-4222-8222-000000000010";
const U_DOC_ATTR: &str = "22222222-2222-4222-8222-000000000011";
const U_REG: &str = "22222222-2222-4222-8222-000000000020";
const U_MOD: &str = "22222222-2222-4222-8222-000000000030";
const U_COMMON_FORM: &str = "22222222-2222-4222-8222-000000000040";
const U_CMD_GROUP: &str = "22222222-2222-4222-8222-000000000050";

fn owned(kind: ObjectKind, name: &str) -> OwnedChildRefIr {
    OwnedChildRefIr {
        kind,
        xml_tag: kind.xml_name().to_owned(),
        short_name: name.to_owned(),
        uuid: String::new(),
    }
}

fn parse(text: &str) -> Brace {
    parse_row(text.as_bytes()).expect("valid brace literal")
}

fn synthetic_resolver() -> MapResolver {
    let mut r = MapResolver::default();
    r.insert("Constant.TenantFlag", U_CONST);
    r.insert("DefinedType.SyntheticValue", U_DEFTYPE);
    r.insert("SessionParameter.TenantKey", U_SESS_VAL);
    r.insert("SessionParameter.TenantActive", U_SESS_USE);
    r.insert("CommonAttribute.TenantSeparator", U_CA);
    r.insert("FunctionalOption.UseSyntheticFeature", U_FO);
    r.insert("FunctionalOptionsParameter.SyntheticScope", U_FOP);
    r.insert("EventSubscription.OnItemChange", U_ES);
    r.insert("ScheduledJob.SyntheticSync", U_SJ);
    r.insert("DocumentNumerator.SyntheticSeries", U_DN);
    r.insert("Sequence.SyntheticLedger", U_SEQ);
    r.insert("FilterCriterion.BySyntheticOwner", U_FC);
    r.insert(
        "FilterCriterion.BySyntheticOwner.Form.DefaultList",
        U_FC_FORM_DEF,
    );
    r.insert(
        "FilterCriterion.BySyntheticOwner.Form.AuxList",
        U_FC_FORM_AUX,
    );
    r.insert(
        "FilterCriterion.BySyntheticOwner.Command.RunFilter",
        U_FC_CMD,
    );
    r.insert("SettingsStorage.SyntheticStorage", U_SS);
    r.insert(
        "SettingsStorage.SyntheticStorage.Form.SaveForm",
        U_SS_FORM_SAVE,
    );
    r.insert(
        "SettingsStorage.SyntheticStorage.Form.LoadForm",
        U_SS_FORM_LOAD,
    );
    r.insert(
        "SettingsStorage.SyntheticStorage.Template.Layout",
        U_SS_TMPL,
    );
    r.insert("Catalog.SyntheticItems", U_CAT);
    r.insert("Catalog.SyntheticItems.Attribute.OwnerRef", U_CAT_ATTR);
    r.insert("Document.SyntheticOrder", U_DOC);
    r.insert("Document.SyntheticOrder.Attribute.OwnerRef", U_DOC_ATTR);
    r.insert("AccumulationRegister.SyntheticBalances", U_REG);
    r.insert("CommonModule.SyntheticHandlers", U_MOD);
    r.insert("CommonForm.SyntheticChoice", U_COMMON_FORM);
    r.insert("CommandGroup.NavigationPanelOrdinary", U_CMD_GROUP);
    r.insert_type("CatalogRef.SyntheticItems", U_CAT_REF_T);
    r.insert_type("CatalogObject.SyntheticItems", U_CAT_OBJ_T);
    r.insert_type("DefinedType.SyntheticValue", U_DEFTYPE_T);
    r
}

fn assert_full_round_trip(
    object: &IrObject,
    resolver: &MapResolver,
    encode_row: fn(&IrObject, ProfileId, &dyn ibcmd_ir::ir::RefResolver) -> anyhow::Result<Brace>,
    decode_row: fn(&Brace, ProfileId, &dyn ibcmd_ir::ir::RefResolver) -> anyhow::Result<IrObject>,
) {
    let kind = object.kind;
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        // 1. IR -> Brace -> IR -> Brace (byte-identical)
        let brace_a = encode_row(object, profile, resolver).expect("encode brace A");
        if matches!(
            kind,
            ObjectKind::ScheduledJob | ObjectKind::EventSubscription
        ) {
            let empty = MapResolver::default();
            let stored = decode_row(&brace_a, profile, &empty).expect("decode before indexing");
            assert_eq!(encode_row(&stored, profile, &empty).unwrap(), brace_a);
        }
        let from_brace = decode_row(&brace_a, profile, resolver).expect("decode brace A");
        let brace_b = encode_row(&from_brace, profile, resolver).expect("encode brace B");
        assert_eq!(
            brace_a, brace_b,
            "{kind:?} ({profile:?}) brace round-trip drift"
        );

        // 2. IR -> Designer XML -> IR -> Brace & XML (exact round-trip)
        let xml_a = encode_metadata_xml_with_resolver(&from_brace, profile, resolver)
            .expect("encode XML A");
        assert!(
            xml_a.contains(if profile == ProfileId::V8_5_1 {
                "version=\"2.21\""
            } else {
                "version=\"2.20\""
            }),
            "{kind:?} missing expected XML version"
        );
        let from_xml =
            decode_metadata_xml_with_resolver(xml_a.as_bytes(), kind, profile, true, resolver)
                .expect("decode XML A");
        let xml_b =
            encode_metadata_xml_with_resolver(&from_xml, profile, resolver).expect("encode XML B");
        assert_eq!(
            xml_a, xml_b,
            "{kind:?} ({profile:?}) Designer XML round-trip drift"
        );
        let brace_from_xml =
            encode_row(&from_xml, profile, resolver).expect("encode brace from XML");
        assert_eq!(
            brace_a, brace_from_xml,
            "{kind:?} ({profile:?}) Brace <-> XML drift"
        );

        // 3. IR -> EDT .mdo -> IR -> EDT .mdo & Brace (exact round-trip)
        let mdo_a =
            encode_edt_mdo_with_resolver(&from_brace, profile, resolver).expect("encode MDO A");
        let from_mdo = decode_edt_mdo_with_resolver(mdo_a.as_bytes(), kind, profile, resolver)
            .expect("decode MDO A");
        let mdo_b =
            encode_edt_mdo_with_resolver(&from_mdo, profile, resolver).expect("encode MDO B");
        assert_eq!(
            mdo_a, mdo_b,
            "{kind:?} ({profile:?}) EDT .mdo round-trip drift"
        );
        let brace_from_mdo =
            encode_row(&from_mdo, profile, resolver).expect("encode brace from MDO");
        assert_eq!(
            brace_a, brace_from_mdo,
            "{kind:?} ({profile:?}) Brace <-> EDT .mdo drift"
        );
    }
}

#[test]
fn all_12_service_typed_classes_use_single_field_source_and_xcore_property_ids() {
    let classes: &[(ObjectKind, MdClass, &BaseObjectSchema, &str)] = &[
        (
            ObjectKind::Constant,
            MdClass::Constant,
            &constant::BASE,
            "3e8c558e-64b4-405d-8ad3-7faf63b866ba", // Constant.defaultForm
        ),
        (
            ObjectKind::DefinedType,
            MdClass::DefinedType,
            &defined_type::BASE,
            "b1053250-abe6-11d4-9434-004095e12fc7", // DefinedType.type
        ),
        (
            ObjectKind::SessionParameter,
            MdClass::SessionParameter,
            &session_parameter::BASE,
            "b1053250-abe6-11d4-9434-004095e12fc7", // SessionParameter.type
        ),
        (
            ObjectKind::CommonAttribute,
            MdClass::CommonAttribute,
            &common_attribute::BASE,
            "964e62d0-81d1-45c8-a45c-41c7923e0ef5", // CommonAttribute.content
        ),
        (
            ObjectKind::FunctionalOption,
            MdClass::FunctionalOption,
            &functional_option::BASE,
            "98eafc16-765b-49e5-95c7-1f2a20625a01", // FunctionalOption.location
        ),
        (
            ObjectKind::FunctionalOptionsParameter,
            MdClass::FunctionalOptionsParameter,
            &functional_options_parameter::BASE,
            "326fef5e-7e6d-4604-98ae-da47cc22d546", // FunctionalOptionsParameter.use
        ),
        (
            ObjectKind::EventSubscription,
            MdClass::EventSubscription,
            &event_subscription::BASE,
            "41721fe8-6dcb-4585-9ec2-5577d430cf6b", // EventSubscription.source
        ),
        (
            ObjectKind::ScheduledJob,
            MdClass::ScheduledJob,
            &scheduled_job::BASE,
            "84fe0d1a-994d-45ba-9285-cf45eb673132", // ScheduledJob.methodName
        ),
        (
            ObjectKind::DocumentNumerator,
            MdClass::DocumentNumerator,
            &document_numerator::BASE,
            "60643a07-120a-4a63-9dba-67369c0f0145", // DocumentNumerator.numberType
        ),
        (
            ObjectKind::Sequence,
            MdClass::Sequence,
            &sequence::BASE,
            "02f5a809-5b35-456d-a0cd-2e51c5673962", // Sequence.moveBoundaryOnPosting
        ),
        (
            ObjectKind::SequenceDimension,
            MdClass::SequenceDimension,
            &sequence::DIMENSION_BASE,
            "b1053250-abe6-11d4-9434-004095e12fc7", // BasicFeature.type (inherited)
        ),
        (
            ObjectKind::FilterCriterion,
            MdClass::FilterCriterion,
            &filter_criterion::BASE,
            "b1053250-abe6-11d4-9434-004095e12fc7", // FilterCriterion.type
        ),
        (
            ObjectKind::SettingsStorage,
            MdClass::SettingsStorage,
            &settings_storage::BASE,
            "f5094eee-42ee-4e29-8536-a6f06f20b66a", // SettingsStorage.defaultSaveForm
        ),
        (
            ObjectKind::FilterCriterionCommand,
            MdClass::FilterCriterionCommand,
            &common_command::FILTER_CRITERION_COMMAND_BASE,
            "482411f7-457f-4889-a7c9-9adbfb1c7bd4", // BasicCommand.group (inherited)
        ),
    ];

    for &(kind, md_class, base, sample_prop_id) in classes {
        assert!(
            base.fields.is_empty(),
            "{kind:?} BASE.fields must be empty (single source of truth via ClassSchema)"
        );
        let cls = class_schema(md_class).expect("ClassSchema registered");
        assert!(
            !cls.parents.is_empty(),
            "{md_class:?} must inherit MdObject (directly or via parent class)"
        );
        let resolved = ResolvedSchema::resolve(kind, ProfileId::V8_3_27);
        assert!(
            resolved.field(F_NAME).is_some()
                && resolved.field(F_SYNONYM).is_some()
                && resolved.field(F_COMMENT).is_some(),
            "{kind:?} must inherit MdObject header fields"
        );
        assert!(
            resolved.field_by_property_id(sample_prop_id).is_some(),
            "{kind:?} failed to resolve @MdProperty UUID {sample_prop_id}"
        );
        // Inherited MdObject.name property UUID must resolve on every migrated class too.
        assert!(
            resolved
                .field_by_property_id("cf4abea2-37b2-11d4-940f-008048da11f9")
                .is_some(),
            "{kind:?} failed to resolve inherited MdObject.name @MdProperty UUID"
        );
    }
}

#[test]
fn constant_rev16_round_trips_and_rev14_upgrades_or_fails_closed() {
    let resolver = synthetic_resolver();
    let mut obj = IrObject::new(ObjectKind::Constant, U_CONST);
    obj.generated_types = vec![
        GeneratedTypeIr {
            category: "Manager".to_owned(),
            type_id: U_CONST_MGR_T.to_owned(),
            value_id: U_CONST_MGR_V.to_owned(),
        },
        GeneratedTypeIr {
            category: "ValueManager".to_owned(),
            type_id: U_CONST_VM_T.to_owned(),
            value_id: U_CONST_VM_V.to_owned(),
        },
        GeneratedTypeIr {
            category: "ValueKey".to_owned(),
            type_id: U_CONST_VK_T.to_owned(),
            value_id: U_CONST_VK_V.to_owned(),
        },
    ];
    obj.set(F_NAME, IrValue::Str("TenantFlag".to_owned()));
    obj.set(
        F_SYNONYM,
        IrValue::Localized(vec![("en".to_owned(), "Tenant Flag".to_owned())]),
    );
    obj.set(F_COMMENT, IrValue::Str("Synthetic constant".to_owned()));
    obj.set(
        basic_feature::F_TYPE,
        IrValue::TypePattern(parse(r#"{"Pattern",{"S",25,1}}"#)),
    );
    obj.set(constant::F_USE_STANDARD_COMMANDS, IrValue::Bool(true));
    obj.set(
        constant::F_DEFAULT_FORM,
        IrValue::Ref("CommonForm.SyntheticChoice".to_owned()),
    );
    obj.set(
        constant::F_EXTENDED_PRESENTATION,
        IrValue::Localized(vec![("en".to_owned(), "Extended Flag".to_owned())]),
    );
    obj.set(
        constant::F_EXPLANATION,
        IrValue::Localized(vec![("en".to_owned(), "Line 1\nLine 2".to_owned())]),
    );
    obj.set(basic_feature::F_PASSWORD_MODE, IrValue::Bool(false));
    obj.set(basic_feature::F_FORMAT, IrValue::Localized(Vec::new()));
    obj.set(basic_feature::F_EDIT_FORMAT, IrValue::Localized(Vec::new()));
    obj.set(basic_feature::F_TOOL_TIP, IrValue::Localized(Vec::new()));
    obj.set(basic_feature::F_MARK_NEGATIVES, IrValue::Bool(false));
    obj.set(basic_feature::F_MASK, IrValue::Str(String::new()));
    obj.set(basic_feature::F_MULTI_LINE, IrValue::Bool(false));
    obj.set(basic_feature::F_EXTENDED_EDIT, IrValue::Bool(false));
    obj.set(
        basic_feature::F_MIN_VALUE,
        IrValue::TypedValue(TypedValueIr::Undefined),
    );
    obj.set(
        basic_feature::F_MAX_VALUE,
        IrValue::TypedValue(TypedValueIr::Undefined),
    );
    obj.set(
        basic_feature::F_FILL_CHECKING,
        IrValue::Enum(Some("ShowError".to_owned())),
    );
    obj.set(
        basic_feature::F_CHOICE_FOLDERS_AND_ITEMS,
        IrValue::Enum(Some("Items".to_owned())),
    );
    obj.set(
        basic_feature::F_CHOICE_PARAMETER_LINKS,
        IrValue::ChoiceParameterLinks(vec![ChoiceParameterLinkIr {
            name: "Filter.Owner".to_owned(),
            data_path: "Catalog.SyntheticItems.Attribute.OwnerRef".to_owned(),
            value_change: "DontChange".to_owned(),
        }]),
    );
    obj.set(
        basic_feature::F_CHOICE_PARAMETERS,
        IrValue::ChoiceParameters(vec![ChoiceParameterIr {
            name: "Filter.Active".to_owned(),
            value: TypedValueIr::Bool(true),
        }]),
    );
    obj.set(
        basic_feature::F_QUICK_CHOICE,
        IrValue::Enum(Some("Auto".to_owned())),
    );
    obj.set(
        basic_feature::F_CHOICE_FORM,
        IrValue::Ref("CommonForm.SyntheticChoice".to_owned()),
    );
    obj.set(
        basic_feature::F_LINK_BY_TYPE,
        IrValue::LinkByType(Some(LinkByTypeIr {
            data_path: "Catalog.SyntheticItems.Attribute.OwnerRef".to_owned(),
            link_item: "1".to_owned(),
        })),
    );
    obj.set(
        ibcmd_format_schema::basic_db_object::F_CHOICE_HISTORY_ON_INPUT,
        IrValue::Enum(Some("Auto".to_owned())),
    );
    obj.set(
        constant::F_DATA_LOCK_CONTROL_MODE,
        IrValue::Enum(Some("Managed".to_owned())),
    );
    obj.set(
        ibcmd_format_schema::basic_db_object::F_DATA_HISTORY,
        IrValue::Enum(Some("Use".to_owned())),
    );
    obj.set(
        constant::F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE,
        IrValue::Bool(true),
    );
    obj.set(
        constant::F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING,
        IrValue::Bool(true),
    );

    assert_full_round_trip(&obj, &resolver, encode_constant_row, decode_constant_row);

    // Slot 11 preservation helper:
    let with_slot11 =
        encode_constant_row_with_slot11(&obj, ProfileId::V8_3_27, &resolver, Some(Brace::num(1)))
            .unwrap();
    let payload = with_slot11.as_list().unwrap()[1].as_list().unwrap();
    assert_eq!(payload[11], Brace::num(1));

    // Historical rev 14 (12-slot record omitting ConstantValueKey & DataHistory):
    let rev16 = encode_constant_row(&obj, ProfileId::V8_3_27, &resolver).unwrap();
    let rev16_payload = rev16.as_list().unwrap()[1].as_list().unwrap();
    let mut rev14_payload = vec![Brace::num(14)];
    rev14_payload.extend(rev16_payload[1..12].iter().cloned());
    let rev14_row = Brace::List(vec![
        Brace::num(1),
        Brace::List(rev14_payload),
        Brace::num(0),
    ]);

    // Full export decoder MUST fail closed with explicit diagnostic on rev 14:
    let err = decode_constant_row(&rev14_row, ProfileId::V8_3_27, &resolver).unwrap_err();
    assert!(
        err.to_string()
            .contains("Constant record version 14 (12 fields) omits ConstantValueKey"),
        "unexpected rev-14 error: {err}"
    );

    // Name-index / declarative revision decoder upgrades rev 14 to canonical IR:
    let upgraded =
        decode_constant_row_allowing_rev14(&rev14_row, ProfileId::V8_3_27, &resolver).unwrap();
    assert_eq!(upgraded.uuid, U_CONST);
    assert_eq!(upgraded.name(), "TenantFlag");
    assert!(upgraded.generated_type("ValueKey").is_none());
    assert_eq!(
        upgraded.get(ibcmd_format_schema::basic_db_object::F_DATA_HISTORY),
        Some(&IrValue::Enum(Some("DontUse".to_owned())))
    );

    // Historical rev 15 keeps DataHistory and ValueKey but drops the two
    // trailing data-history flags.
    let mut rev15_payload = vec![Brace::num(15)];
    rev15_payload.extend(rev16_payload[1..15].iter().cloned());
    let rev15_row = Brace::List(vec![
        Brace::num(1),
        Brace::List(rev15_payload),
        Brace::num(0),
    ]);
    let decoded_rev15 =
        decode_constant_row_allowing_rev14(&rev15_row, ProfileId::V8_3_27, &resolver).unwrap();
    assert_eq!(decoded_rev15.name(), "TenantFlag");
    assert!(decoded_rev15.generated_type("ValueKey").is_some());
    assert_eq!(
        decoded_rev15.get(constant::F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE),
        Some(&IrValue::Bool(false))
    );
    assert_eq!(
        decoded_rev15.get(constant::F_EXECUTE_AFTER_WRITE_DATA_HISTORY_VERSION_PROCESSING),
        Some(&IrValue::Bool(false))
    );
}

#[test]
fn defined_type_round_trips_brace_xml_and_edt() {
    let resolver = synthetic_resolver();
    let mut obj = IrObject::new(ObjectKind::DefinedType, U_DEFTYPE);
    obj.generated_types = vec![GeneratedTypeIr {
        category: "DefinedType".to_owned(),
        type_id: U_DEFTYPE_T.to_owned(),
        value_id: U_DEFTYPE_V.to_owned(),
    }];
    obj.set(F_NAME, IrValue::Str("SyntheticValue".to_owned()));
    obj.set(
        F_SYNONYM,
        IrValue::Localized(vec![("en".to_owned(), "Synthetic Value".to_owned())]),
    );
    obj.set(F_COMMENT, IrValue::Str(String::new()));
    obj.set(
        defined_type::F_TYPE,
        IrValue::TypePattern(parse(&format!(
            r##"{{"Pattern",{{"#",{U_CAT_REF_T}}},{{"S",40,1}},{{"N",12,2,1}}}}"##
        ))),
    );
    assert_full_round_trip(
        &obj,
        &resolver,
        encode_defined_type_row,
        decode_defined_type_row,
    );
}

#[test]
fn session_parameter_round_trips_brace_xml_and_edt() {
    let resolver = synthetic_resolver();
    let mut obj = IrObject::new(ObjectKind::SessionParameter, U_SESS_VAL);
    obj.set(F_NAME, IrValue::Str("TenantKey".to_owned()));
    obj.set(
        F_SYNONYM,
        IrValue::Localized(vec![("en".to_owned(), "Tenant Key".to_owned())]),
    );
    obj.set(F_COMMENT, IrValue::Str("Data separator key".to_owned()));
    obj.set(
        session_parameter::F_TYPE,
        IrValue::TypePattern(parse(r#"{"Pattern",{"N",10,0,0}}"#)),
    );
    assert_full_round_trip(
        &obj,
        &resolver,
        encode_session_parameter_row,
        decode_session_parameter_row,
    );
}

fn synthetic_common_attribute() -> IrObject {
    let mut obj = IrObject::new(ObjectKind::CommonAttribute, U_CA);
    obj.set(F_NAME, IrValue::Str("TenantSeparator".to_owned()));
    obj.set(
        F_SYNONYM,
        IrValue::Localized(vec![("en".to_owned(), "Tenant".to_owned())]),
    );
    obj.set(F_COMMENT, IrValue::Str("Multi-tenant separator".to_owned()));
    obj.set(
        basic_feature::F_TYPE,
        IrValue::TypePattern(parse(r#"{"Pattern",{"N",10,0,0}}"#)),
    );
    obj.set(basic_feature::F_PASSWORD_MODE, IrValue::Bool(false));
    obj.set(basic_feature::F_FORMAT, IrValue::Localized(Vec::new()));
    obj.set(basic_feature::F_EDIT_FORMAT, IrValue::Localized(Vec::new()));
    obj.set(basic_feature::F_TOOL_TIP, IrValue::Localized(Vec::new()));
    obj.set(basic_feature::F_MARK_NEGATIVES, IrValue::Bool(false));
    obj.set(basic_feature::F_MASK, IrValue::Str(String::new()));
    obj.set(basic_feature::F_MULTI_LINE, IrValue::Bool(false));
    obj.set(basic_feature::F_EXTENDED_EDIT, IrValue::Bool(false));
    obj.set(
        basic_feature::F_MIN_VALUE,
        IrValue::TypedValue(TypedValueIr::Undefined),
    );
    obj.set(
        basic_feature::F_MAX_VALUE,
        IrValue::TypedValue(TypedValueIr::Undefined),
    );
    obj.set(
        basic_feature::F_FILL_FROM_FILLING_VALUE,
        IrValue::Bool(true),
    );
    obj.set(
        basic_feature::F_FILL_VALUE,
        IrValue::TypedValue(TypedValueIr::Decimal("0".to_owned())),
    );
    obj.set(
        basic_feature::F_FILL_CHECKING,
        IrValue::Enum(Some("DontCheck".to_owned())),
    );
    obj.set(
        basic_feature::F_CHOICE_FOLDERS_AND_ITEMS,
        IrValue::Enum(Some("Items".to_owned())),
    );
    obj.set(
        basic_feature::F_CHOICE_PARAMETER_LINKS,
        IrValue::ChoiceParameterLinks(Vec::new()),
    );
    obj.set(
        basic_feature::F_CHOICE_PARAMETERS,
        IrValue::ChoiceParameters(Vec::new()),
    );
    obj.set(
        basic_feature::F_QUICK_CHOICE,
        IrValue::Enum(Some("Auto".to_owned())),
    );
    obj.set(
        basic_feature::F_CREATE_ON_INPUT,
        IrValue::Enum(Some("Auto".to_owned())),
    );
    obj.set(basic_feature::F_CHOICE_FORM, IrValue::Ref(String::new()));
    obj.set(basic_feature::F_LINK_BY_TYPE, IrValue::LinkByType(None));
    obj.set(
        ibcmd_format_schema::basic_db_object::F_CHOICE_HISTORY_ON_INPUT,
        IrValue::Enum(Some("Auto".to_owned())),
    );
    obj.set(
        common_attribute::F_CONTENT,
        IrValue::CommonAttributeContent(vec![
            CommonAttributeContentItemIr {
                metadata: "Catalog.SyntheticItems".to_owned(),
                use_mode: "Use".to_owned(),
                conditional_separation: "Constant.TenantFlag".to_owned(),
            },
            CommonAttributeContentItemIr {
                metadata: "Document.SyntheticOrder".to_owned(),
                use_mode: "DontUse".to_owned(),
                conditional_separation: String::new(),
            },
            CommonAttributeContentItemIr {
                metadata: "AccumulationRegister.SyntheticBalances".to_owned(),
                use_mode: "Auto".to_owned(),
                conditional_separation: String::new(),
            },
        ]),
    );
    obj.set(
        common_attribute::F_AUTO_USE,
        IrValue::Enum(Some("DontUse".to_owned())),
    );
    obj.set(
        common_attribute::F_DATA_SEPARATION,
        IrValue::Enum(Some("Separate".to_owned())),
    );
    obj.set(
        common_attribute::F_SEPARATED_DATA_USE,
        IrValue::Enum(Some("IndependentlyAndSimultaneously".to_owned())),
    );
    obj.set(
        common_attribute::F_DATA_SEPARATION_VALUE,
        IrValue::Ref("SessionParameter.TenantKey".to_owned()),
    );
    obj.set(
        common_attribute::F_DATA_SEPARATION_USE,
        IrValue::Ref("SessionParameter.TenantActive".to_owned()),
    );
    obj.set(
        common_attribute::F_CONDITIONAL_SEPARATION,
        IrValue::Ref("Constant.TenantFlag".to_owned()),
    );
    obj.set(
        common_attribute::F_USERS_SEPARATION,
        IrValue::Enum(Some("Separate".to_owned())),
    );
    obj.set(
        common_attribute::F_AUTHENTICATION_SEPARATION,
        IrValue::Enum(Some("Separate".to_owned())),
    );
    obj.set(
        common_attribute::F_CONFIGURATION_EXTENSIONS_SEPARATION,
        IrValue::Enum(Some("Separate".to_owned())),
    );
    obj.set(
        common_attribute::F_INDEXING,
        IrValue::Enum(Some("Index".to_owned())),
    );
    obj.set(
        common_attribute::F_FULL_TEXT_SEARCH,
        IrValue::Enum(Some("Use".to_owned())),
    );
    obj.set(
        ibcmd_format_schema::basic_db_object::F_DATA_HISTORY,
        IrValue::Enum(Some("Use".to_owned())),
    );

    obj
}

#[test]
fn common_attribute_data_separation_and_content_round_trip() {
    let resolver = synthetic_resolver();
    let obj = synthetic_common_attribute();
    assert_full_round_trip(
        &obj,
        &resolver,
        encode_common_attribute_row,
        decode_common_attribute_row,
    );

    let xml = encode_metadata_xml_with_resolver(&obj, ProfileId::V8_3_27, &resolver).unwrap();
    assert_eq!(
        xml.lines()
            .map(str::trim)
            .filter(|line| line.starts_with("<xr:ConditionalSeparation"))
            .collect::<Vec<_>>(),
        [
            "<xr:ConditionalSeparation>Constant.TenantFlag</xr:ConditionalSeparation>",
            "<xr:ConditionalSeparation/>",
            "<xr:ConditionalSeparation/>",
        ]
    );

    // Separator identity reader tolerates unclassified Indexing (73) while verifying DataSeparation.
    let mut row = encode_common_attribute_row(&obj, ProfileId::V8_3_27, &resolver).unwrap();
    row.as_list_mut().unwrap()[1].as_list_mut().unwrap()[3] = Brace::num(73);
    let (id, name, separates) = decode_common_attribute_separator_identity(&row).unwrap();
    assert_eq!(id, U_CA);
    assert_eq!(name, "TenantSeparator");
    assert!(separates);

    // Historical rev 3 (13 slots) and rev 4 (14 slots) project the omitted
    // fields to their revision-specific defaults.
    let fresh = encode_common_attribute_row(&obj, ProfileId::V8_3_27, &resolver).unwrap();
    let full_payload = fresh.as_list().unwrap()[1].as_list().unwrap().to_vec();
    for (tag, arity) in [("3", 13), ("4", 14)] {
        let mut old_root = fresh.as_list().unwrap().to_vec();
        let mut payload = vec![Brace::atom(tag)];
        payload.extend(full_payload[1..arity].iter().cloned());
        old_root[1] = Brace::List(payload);
        let decoded =
            decode_common_attribute_row(&Brace::List(old_root), ProfileId::V8_3_27, &resolver)
                .unwrap();
        assert_eq!(decoded.name(), "TenantSeparator");
        assert_eq!(
            decoded.get(common_attribute::F_CONFIGURATION_EXTENSIONS_SEPARATION),
            Some(&IrValue::Enum(Some("Separate".to_owned())))
        );
        assert_eq!(
            decoded.get(ibcmd_format_schema::basic_db_object::F_DATA_HISTORY),
            Some(&IrValue::Enum(Some("Use".to_owned())))
        );
    }

    // Content header versions 1 and 2 use the same validated item layout as 3.
    for version in [1, 2] {
        let mut root = fresh.as_list().unwrap().to_vec();
        let mut payload = root[1].as_list().unwrap().to_vec();
        let mut content = payload[2].as_list().unwrap().to_vec();
        content[0] = Brace::num(version);
        payload[2] = Brace::List(content);
        root[1] = Brace::List(payload);
        let decoded =
            decode_common_attribute_row(&Brace::List(root), ProfileId::V8_3_27, &resolver).unwrap();
        assert_eq!(
            decoded.get(common_attribute::F_CONTENT),
            obj.get(common_attribute::F_CONTENT),
            "content version {version}"
        );
    }
    let mut bad_content = fresh.as_list().unwrap().to_vec();
    let mut payload = bad_content[1].as_list().unwrap().to_vec();
    let mut content = payload[2].as_list().unwrap().to_vec();
    content[0] = Brace::num(4);
    payload[2] = Brace::List(content);
    bad_content[1] = Brace::List(payload);
    assert!(
        decode_common_attribute_row(&Brace::List(bad_content), ProfileId::V8_3_27, &resolver)
            .is_err()
    );
}

#[test]
fn functional_option_and_parameter_round_trip() {
    let resolver = synthetic_resolver();

    let mut fo = IrObject::new(ObjectKind::FunctionalOption, U_FO);
    fo.set(F_NAME, IrValue::Str("UseSyntheticFeature".to_owned()));
    fo.set(F_SYNONYM, IrValue::Localized(Vec::new()));
    fo.set(F_COMMENT, IrValue::Str(String::new()));
    fo.set(
        functional_option::F_LOCATION,
        IrValue::Ref("Constant.TenantFlag".to_owned()),
    );
    fo.set(
        functional_option::F_PRIVILEGED_GET_MODE,
        IrValue::Bool(true),
    );
    fo.set(
        functional_option::F_CONTENT,
        IrValue::RefList(vec![
            "Catalog.SyntheticItems".to_owned(),
            "Catalog.SyntheticItems.Attribute.OwnerRef".to_owned(),
            "CommonForm.SyntheticChoice".to_owned(),
        ]),
    );
    // Content is a list of typed functional-option items, each wrapping an MDObjectRef.
    let row = encode_functional_option_row(&fo, ProfileId::V8_3_27, &resolver).unwrap();
    let content = &row.as_list().unwrap()[1].as_list().unwrap()[3];
    let entries = [U_CAT,U_CAT_ATTR,U_COMMON_FORM].map(|id| format!(r##"{{"#",3ea29ea5-66f6-4e3b-8595-d8940db766a2,{{0,{{"#",157fa490-4ce9-11d4-9415-008048da11f9,{{1,{id}}}}}}}}}"##));
    assert_eq!(content, &parse(&format!("{{0,3,{}}}", entries.join(","))));
    assert_full_round_trip(
        &fo,
        &resolver,
        encode_functional_option_row,
        decode_functional_option_row,
    );

    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let mut row = encode_functional_option_row(&fo, profile, &resolver).unwrap();
        let stored =
            decode_functional_option_row(&row, profile, &ibcmd_ir::list_storage::StoredIds)
                .unwrap();
        assert_eq!(
            encode_functional_option_row(&stored, profile, &MapResolver::default()).unwrap(),
            row
        );
        let mut renamed = synthetic_resolver();
        renamed.insert("Catalog.Products", U_CAT);
        renamed.insert("Catalog.Products.Attribute.Client", U_CAT_ATTR);
        renamed.insert("CommonForm.Select", U_COMMON_FORM);
        for text in [
            encode_metadata_xml_with_resolver(&stored, profile, &renamed).unwrap(),
            encode_edt_mdo_with_resolver(&stored, profile, &renamed).unwrap(),
        ] {
            let first = text.find(">Catalog.Products<").unwrap();
            let second = text.find(">Catalog.Products.Attribute.Client<").unwrap();
            assert!(first < second && second < text.find(">CommonForm.Select<").unwrap());
        }
        // The outer packet is valid. The MDObjectRef inside must still be {1,uuid}.
        let content = &mut row.as_list_mut().unwrap()[1].as_list_mut().unwrap()[3];
        let entry = &mut content.as_list_mut().unwrap()[2];
        let packet = &mut entry.as_list_mut().unwrap()[2];
        let reference = &mut packet.as_list_mut().unwrap()[1];
        reference.as_list_mut().unwrap()[2] = parse(&format!("{{0,{U_CAT}}}"));
        assert!(
            decode_functional_option_row(&row, profile, &ibcmd_ir::list_storage::StoredIds)
                .is_err()
        );
    }

    // Non-empty FunctionalOptionsParameter
    let mut fop = IrObject::new(ObjectKind::FunctionalOptionsParameter, U_FOP);
    fop.set(F_NAME, IrValue::Str("SyntheticScope".to_owned()));
    fop.set(F_SYNONYM, IrValue::Localized(Vec::new()));
    fop.set(F_COMMENT, IrValue::Str(String::new()));
    fop.set(
        functional_options_parameter::F_USE,
        IrValue::RefList(vec!["Catalog.SyntheticItems".to_owned()]),
    );
    assert_full_round_trip(
        &fop,
        &resolver,
        encode_functional_options_parameter_row,
        decode_functional_options_parameter_row,
    );

    // Empty FunctionalOptionsParameter uses compact `{0}` wire encoding.
    fop.set(
        functional_options_parameter::F_USE,
        IrValue::RefList(Vec::new()),
    );
    let empty_row =
        encode_functional_options_parameter_row(&fop, ProfileId::V8_3_27, &resolver).unwrap();
    assert_eq!(
        empty_row.as_list().unwrap()[1].as_list().unwrap()[2],
        parse("{0}")
    );
    assert_full_round_trip(
        &fop,
        &resolver,
        encode_functional_options_parameter_row,
        decode_functional_options_parameter_row,
    );
}

#[test]
fn event_subscription_bilingual_events_round_trip() {
    let resolver = synthetic_resolver();
    for (xml_event, expected_native) in [
        ("BeforeWrite", "BeforeWrite_ПередЗаписью"),
        ("OnWrite", "OnWrite_ПриЗаписи"),
        ("Posting", "Posting_ОбработкаПроведения"),
        ("UndoPosting", "UndoPosting_ОбработкаУдаленияПроведения"),
        ("OnExecute", "OnExecute_ПриВыполнении"),
        ("", ""),
    ] {
        let mut obj = IrObject::new(ObjectKind::EventSubscription, U_ES);
        obj.set(F_NAME, IrValue::Str("OnItemChange".to_owned()));
        obj.set(F_SYNONYM, IrValue::Localized(Vec::new()));
        obj.set(F_COMMENT, IrValue::Str(String::new()));
        obj.set(
            event_subscription::F_SOURCE,
            IrValue::TypePattern(parse(&format!(r##"{{"Pattern",{{"#",{U_CAT_OBJ_T}}}}}"##))),
        );
        obj.set(
            event_subscription::F_EVENT,
            IrValue::Str(xml_event.to_owned()),
        );
        obj.set(
            event_subscription::F_HANDLER,
            IrValue::Str("CommonModule.SyntheticHandlers.OnObjectWrite".to_owned()),
        );

        let brace =
            encode_event_subscription_row(&obj, ProfileId::V8_3_27, &resolver).expect("encode");
        let payload = brace.as_list().unwrap()[1].as_list().unwrap();
        assert_eq!(
            payload[3].as_str(),
            Some(expected_native),
            "bilingual wire event spelling mismatch for `{xml_event}`"
        );
        assert_full_round_trip(
            &obj,
            &resolver,
            encode_event_subscription_row,
            decode_event_subscription_row,
        );
    }
}

#[test]
fn scheduled_job_multiline_text_round_trips() {
    let resolver = synthetic_resolver();
    let mut obj = IrObject::new(ObjectKind::ScheduledJob, U_SJ);
    obj.set(F_NAME, IrValue::Str("SyntheticSync".to_owned()));
    obj.set(
        F_SYNONYM,
        IrValue::Localized(vec![("en".to_owned(), "Synthetic Sync".to_owned())]),
    );
    obj.set(F_COMMENT, IrValue::Str(String::new()));
    obj.set(
        scheduled_job::F_METHOD_NAME,
        IrValue::Str("CommonModule.SyntheticHandlers.RunSync".to_owned()),
    );
    obj.set(
        scheduled_job::F_DESCRIPTION,
        IrValue::Str("Line one\nLine two\r\nExplicit CR".to_owned()),
    );
    obj.set(scheduled_job::F_KEY, IrValue::Str("sync-key-01".to_owned()));
    obj.set(scheduled_job::F_USE, IrValue::Bool(true));
    obj.set(scheduled_job::F_PREDEFINED, IrValue::Bool(true));
    obj.set(scheduled_job::F_RESTART_COUNT_ON_FAILURE, IrValue::Int(3));
    obj.set(
        scheduled_job::F_RESTART_INTERVAL_ON_FAILURE,
        IrValue::Int(120),
    );
    assert_full_round_trip(
        &obj,
        &resolver,
        encode_scheduled_job_row,
        decode_scheduled_job_row,
    );
}

#[test]
fn document_numerator_round_trips_brace_xml_and_edt() {
    let resolver = synthetic_resolver();
    let mut obj = IrObject::new(ObjectKind::DocumentNumerator, U_DN);
    obj.set(F_NAME, IrValue::Str("SyntheticSeries".to_owned()));
    obj.set(
        F_SYNONYM,
        IrValue::Localized(vec![("en".to_owned(), "Synthetic Series".to_owned())]),
    );
    obj.set(F_COMMENT, IrValue::Str(String::new()));
    obj.set(
        document_numerator::F_NUMBER_TYPE,
        IrValue::Enum(Some("String".to_owned())),
    );
    obj.set(document_numerator::F_NUMBER_LENGTH, IrValue::Int(11));
    obj.set(
        document_numerator::F_NUMBER_ALLOWED_LENGTH,
        IrValue::Enum(Some("Fixed".to_owned())),
    );
    obj.set(
        document_numerator::F_NUMBER_PERIODICITY,
        IrValue::Enum(Some("Year".to_owned())),
    );
    obj.set(document_numerator::F_CHECK_UNIQUE, IrValue::Bool(true));
    assert_full_round_trip(
        &obj,
        &resolver,
        encode_document_numerator_row,
        decode_document_numerator_row,
    );
}

#[test]
fn sequence_rev6_dimensions_round_trip_and_rev5_decodes() {
    let resolver = synthetic_resolver();
    let mut obj = IrObject::new(ObjectKind::Sequence, U_SEQ);
    obj.generated_types = vec![
        GeneratedTypeIr {
            category: "Record".to_owned(),
            type_id: U_SEQ_REC_T.to_owned(),
            value_id: U_SEQ_REC_V.to_owned(),
        },
        GeneratedTypeIr {
            category: "RecordSet".to_owned(),
            type_id: U_SEQ_RSET_T.to_owned(),
            value_id: U_SEQ_RSET_V.to_owned(),
        },
        GeneratedTypeIr {
            category: "Manager".to_owned(),
            type_id: U_SEQ_MGR_T.to_owned(),
            value_id: U_SEQ_MGR_V.to_owned(),
        },
    ];
    obj.set(F_NAME, IrValue::Str("SyntheticLedger".to_owned()));
    obj.set(F_SYNONYM, IrValue::Localized(Vec::new()));
    obj.set(F_COMMENT, IrValue::Str(String::new()));
    obj.set(
        sequence::F_MOVE_BOUNDARY_ON_POSTING,
        IrValue::Enum(Some("Move".to_owned())),
    );
    obj.set(
        sequence::F_DATA_LOCK_CONTROL_MODE,
        IrValue::Enum(Some("Managed".to_owned())),
    );
    obj.set(
        sequence::F_DOCUMENTS,
        IrValue::RefList(vec!["Document.SyntheticOrder".to_owned()]),
    );
    obj.set(
        sequence::F_REGISTER_RECORDS,
        IrValue::RefList(vec!["AccumulationRegister.SyntheticBalances".to_owned()]),
    );

    let mut dim = IrObject::new(ObjectKind::SequenceDimension, U_SEQ_DIM);
    dim.set(F_NAME, IrValue::Str("Owner".to_owned()));
    dim.set(
        F_SYNONYM,
        IrValue::Localized(vec![("en".to_owned(), "Owner".to_owned())]),
    );
    dim.set(F_COMMENT, IrValue::Str(String::new()));
    dim.set(
        sequence::F_DIM_TYPE,
        IrValue::TypePattern(parse(&format!(r##"{{"Pattern",{{"#",{U_CAT_REF_T}}}}}"##))),
    );
    dim.set(
        sequence::F_DIM_DOCUMENT_MAP,
        IrValue::RefList(vec![
            "Document.SyntheticOrder.Attribute.OwnerRef".to_owned(),
        ]),
    );
    obj.children.push(dim);

    assert_full_round_trip(&obj, &resolver, encode_sequence_row, decode_sequence_row);

    // Historical rev 5 keeps the full rev 6 slot layout (including
    // DataLockControlMode) and differs only in the tuple revision tag and
    // the nested V1 metadata header:
    let rev6 = encode_sequence_row(&obj, ProfileId::V8_3_27, &resolver).unwrap();
    let mut rev5_root = rev6.as_list().unwrap().to_vec();
    let rev6_payload = rev5_root[1].as_list().unwrap();
    let mut rev5_payload = rev6_payload.to_vec();
    rev5_payload[0] = Brace::num(5);
    rev5_payload[7] = parse_row(
        format!(r#"{{0,{{1,{{0,0,{U_SEQ}}},"SyntheticLedger",{{0}},"",0,0}}}}"#).as_bytes(),
    )
    .unwrap();
    rev5_root[1] = Brace::List(rev5_payload);
    let rev5_row = Brace::List(rev5_root);

    let decoded_rev5 = decode_sequence_row(&rev5_row, ProfileId::V8_3_27, &resolver).unwrap();
    assert_eq!(
        decoded_rev5.get(sequence::F_MOVE_BOUNDARY_ON_POSTING),
        Some(&IrValue::Enum(Some("Move".to_owned())))
    );
    assert_eq!(
        decoded_rev5.get(sequence::F_DATA_LOCK_CONTROL_MODE),
        Some(&IrValue::Enum(Some("Managed".to_owned())))
    );
    assert_eq!(decoded_rev5.children.len(), 1);
    assert_eq!(decoded_rev5.children[0].name(), "Owner");
    for id in [sequence::F_DIM_TYPE, sequence::F_DIM_DOCUMENT_MAP] {
        assert_eq!(decoded_rev5.children[0].get(id), obj.children[0].get(id));
    }
}

#[test]
fn filter_criterion_with_owned_form_and_command_round_trips_and_refuses_unresolved_type_id() {
    let resolver = synthetic_resolver();
    let mut obj = IrObject::new(ObjectKind::FilterCriterion, U_FC);
    obj.generated_types = vec![
        GeneratedTypeIr {
            category: "Manager".to_owned(),
            type_id: U_FC_MGR_T.to_owned(),
            value_id: U_FC_MGR_V.to_owned(),
        },
        GeneratedTypeIr {
            category: "List".to_owned(),
            type_id: U_FC_LIST_T.to_owned(),
            value_id: U_FC_LIST_V.to_owned(),
        },
    ];
    obj.set(F_NAME, IrValue::Str("BySyntheticOwner".to_owned()));
    obj.set(F_SYNONYM, IrValue::Localized(Vec::new()));
    obj.set(F_COMMENT, IrValue::Str(String::new()));
    obj.set(
        filter_criterion::F_TYPE,
        IrValue::TypePattern(parse(&format!(r##"{{"Pattern",{{"#",{U_CAT_REF_T}}}}}"##))),
    );
    obj.set(
        filter_criterion::F_CONTENT,
        IrValue::RefList(vec![
            "Catalog.SyntheticItems.Attribute.OwnerRef".to_owned(),
            "Document.SyntheticOrder.Attribute.OwnerRef".to_owned(),
        ]),
    );
    obj.set(
        filter_criterion::F_USE_STANDARD_COMMANDS,
        IrValue::Bool(false),
    );
    obj.set(
        filter_criterion::F_DEFAULT_FORM,
        IrValue::Ref("FilterCriterion.BySyntheticOwner.Form.DefaultList".to_owned()),
    );
    obj.set(
        filter_criterion::F_AUXILIARY_FORM,
        IrValue::Ref("FilterCriterion.BySyntheticOwner.Form.AuxList".to_owned()),
    );
    obj.set(
        filter_criterion::F_LIST_PRESENTATION,
        IrValue::Localized(vec![("en".to_owned(), "Line one\nLine two".to_owned())]),
    );
    obj.set(
        filter_criterion::F_EXTENDED_LIST_PRESENTATION,
        IrValue::Localized(Vec::new()),
    );
    obj.set(
        filter_criterion::F_EXPLANATION,
        IrValue::Localized(vec![(
            "en".to_owned(),
            "Line alpha\r\nLine beta".to_owned(),
        )]),
    );
    obj.owned_refs = vec![
        owned(ObjectKind::Form, "DefaultList"),
        owned(ObjectKind::Form, "AuxList"),
    ];
    let mut cmd = IrObject::new(ObjectKind::FilterCriterionCommand, U_FC_CMD);
    cmd.set(F_NAME, IrValue::Str("RunFilter".to_owned()));
    cmd.set(
        F_SYNONYM,
        IrValue::Localized(vec![("en".to_owned(), "Run Filter".to_owned())]),
    );
    cmd.set(F_COMMENT, IrValue::Str(String::new()));
    cmd.set(
        common_command::F_GROUP,
        IrValue::Ref("CommandGroup.NavigationPanelOrdinary".to_owned()),
    );
    cmd.set(
        common_command::F_REPRESENTATION,
        IrValue::Enum(Some("Auto".to_owned())),
    );
    cmd.set(common_command::F_TOOLTIP, IrValue::Localized(Vec::new()));
    cmd.set(
        common_command::F_PICTURE,
        IrValue::Picture(ibcmd_ir::ir::PictureIr::Empty),
    );
    cmd.set(common_command::F_SHORTCUT, IrValue::Str(String::new()));
    cmd.set(
        common_command::F_COMMAND_PARAMETER_TYPE,
        IrValue::TypePattern(parse(r#"{"Pattern"}"#)),
    );
    cmd.set(
        common_command::F_PARAMETER_USE_MODE,
        IrValue::Enum(Some("Single".to_owned())),
    );
    cmd.set(common_command::F_MODIFIES_DATA, IrValue::Bool(false));
    cmd.set(
        common_command::F_ON_MAIN_SERVER_UNAVAILABLE_BEHAVIOR,
        IrValue::Enum(Some("Auto".to_owned())),
    );
    obj.children.push(cmd);

    assert_full_round_trip(
        &obj,
        &resolver,
        encode_filter_criterion_row,
        decode_filter_criterion_row,
    );
    let mut extra = encode_filter_criterion_row(&obj, ProfileId::V8_3_27, &resolver).unwrap();
    let root = extra.as_list_mut().unwrap();
    root[2] = Brace::num(3);
    root.push(parse("{10000000-0000-4000-8000-000000000009,0}"));
    assert!(decode_filter_criterion_row(&extra, ProfileId::V8_3_27, &resolver).is_err());

    // Unresolved TypeId in FilterCriterion.Type must fail closed on Designer XML export:
    let mut bad = obj.clone();
    bad.set(
        filter_criterion::F_TYPE,
        IrValue::TypePattern(parse(
            r##"{"Pattern",{"#",99999999-9999-4999-8999-999999999999}}"##,
        )),
    );
    let err = encode_metadata_xml_with_resolver(&bad, ProfileId::V8_3_27, &resolver).unwrap_err();
    assert!(
        err.to_string().contains("unresolved type id"),
        "expected fail-closed unresolved type id error, got: {err}"
    );
}

#[test]
fn settings_storage_owned_forms_and_templates_round_trip() {
    let resolver = synthetic_resolver();
    let mut obj = IrObject::new(ObjectKind::SettingsStorage, U_SS);
    obj.generated_types = vec![GeneratedTypeIr {
        category: "Manager".to_owned(),
        type_id: U_SS_MGR_T.to_owned(),
        value_id: U_SS_MGR_V.to_owned(),
    }];
    obj.set(F_NAME, IrValue::Str("SyntheticStorage".to_owned()));
    obj.set(
        F_SYNONYM,
        IrValue::Localized(vec![("en".to_owned(), "Synthetic Storage".to_owned())]),
    );
    obj.set(F_COMMENT, IrValue::Str(String::new()));
    obj.set(
        settings_storage::F_DEFAULT_SAVE_FORM,
        IrValue::Ref("SettingsStorage.SyntheticStorage.Form.SaveForm".to_owned()),
    );
    obj.set(
        settings_storage::F_DEFAULT_LOAD_FORM,
        IrValue::Ref("SettingsStorage.SyntheticStorage.Form.LoadForm".to_owned()),
    );
    obj.owned_refs = vec![
        owned(ObjectKind::Form, "SaveForm"),
        owned(ObjectKind::Form, "LoadForm"),
        owned(ObjectKind::Template, "Layout"),
    ];
    // Verify wire slot order: load form (slot 4) precedes save form (slot 5).
    let brace = encode_settings_storage_row(&obj, ProfileId::V8_3_27, &resolver).unwrap();
    let payload = brace.as_list().unwrap()[1].as_list().unwrap();
    assert_eq!(payload[4], Brace::uuid(U_SS_FORM_LOAD));
    assert_eq!(payload[5], Brace::uuid(U_SS_FORM_SAVE));

    assert_full_round_trip(
        &obj,
        &resolver,
        encode_settings_storage_row,
        decode_settings_storage_row,
    );
    let mut extra = encode_settings_storage_row(&obj, ProfileId::V8_3_27, &resolver).unwrap();
    let root = extra.as_list_mut().unwrap();
    root[2] = Brace::num(3);
    root.push(parse("{10000000-0000-4000-8000-000000000009,0}"));
    assert!(decode_settings_storage_row(&extra, ProfileId::V8_3_27, &resolver).is_err());
}

#[test]
fn common_attribute_content_requires_one_pair_per_declared_item() {
    let resolver = synthetic_resolver();
    let malformed = parse(&format!("{{3,0,{U_CAT},{{2,1,{U_SESS_VAL}}}}}"));
    assert!(
        ibcmd_ir::typed_value::decode_common_attribute_content_brace(
            &malformed, &resolver, "Content"
        )
        .is_err()
    );
}

#[test]
fn compact_use_preserves_order_and_rejects_invalid_references() {
    use ibcmd_ir::typed_value::metadata_ref_uuid;

    let first = "Catalog.SyntheticItems";
    let second = "Catalog.SyntheticLocations";
    let second_id = "11111111-4444-4000-8000-000000000099";
    let partial = synthetic_resolver();
    let mut index = synthetic_resolver();
    index.insert(second, second_id);
    let mut scope = IrObject::new(ObjectKind::FunctionalOptionsParameter, U_FOP);
    scope.set(F_NAME, IrValue::Str("SyntheticScope".into()));
    scope.set(F_SYNONYM, IrValue::Localized(Vec::new()));
    scope.set(F_COMMENT, IrValue::Str(String::new()));
    let field = functional_options_parameter::F_USE;

    for (names, ids) in [
        ([first, second], [U_CAT, second_id]),
        ([second, first], [second_id, U_CAT]),
    ] {
        scope.set(field, IrValue::RefList(names.map(String::from).to_vec()));
        assert_full_round_trip(
            &scope,
            &index,
            encode_functional_options_parameter_row,
            decode_functional_options_parameter_row,
        );
        let expected = Brace::List(vec![
            Brace::num(0),
            Brace::num(2),
            metadata_ref_uuid(ids[0]),
            metadata_ref_uuid(ids[1]),
        ]);
        for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
            let row = encode_functional_options_parameter_row(&scope, profile, &index).unwrap();
            assert_eq!(row.as_list().unwrap()[1].as_list().unwrap()[2], expected);
            let stored = decode_functional_options_parameter_row(
                &row,
                profile,
                &ibcmd_ir::list_storage::StoredIds,
            )
            .unwrap();
            assert_eq!(
                encode_functional_options_parameter_row(&stored, profile, &MapResolver::default())
                    .unwrap(),
                row
            );
            assert!(encode_metadata_xml_with_resolver(&stored, profile, &partial).is_err());
            assert!(encode_edt_mdo_with_resolver(&stored, profile, &partial).is_err());
            assert_eq!(
                encode_metadata_xml_with_resolver(&stored, profile, &index).unwrap(),
                encode_metadata_xml_with_resolver(&scope, profile, &index).unwrap()
            );
            assert_eq!(
                encode_edt_mdo_with_resolver(&stored, profile, &index).unwrap(),
                encode_edt_mdo_with_resolver(&scope, profile, &index).unwrap()
            );
            let missing = decode_functional_options_parameter_row(&row, profile, &partial)
                .expect_err("missing second catalog");
            assert!(format!("{missing:#}").contains(second_id));

            let mut broken = row.clone();
            let packet = &mut broken.as_list_mut().unwrap()[1].as_list_mut().unwrap()[2];
            let entry = &mut packet.as_list_mut().unwrap()[3];
            entry.as_list_mut().unwrap()[2] = Brace::List(vec![Brace::num(0), Brace::uuid(ids[1])]);
            let malformed = decode_functional_options_parameter_row(&broken, profile, &index)
                .expect_err("target wrapper must be {1, uuid}");
            assert!(format!("{malformed:#}").contains("invalid design-time reference target"));

            let mut cleared =
                decode_functional_options_parameter_row(&row, profile, &index).unwrap();
            assert_eq!(cleared.get(field), scope.get(field));
            cleared.set(field, IrValue::RefList(Vec::new()));
            let empty = encode_functional_options_parameter_row(&cleared, profile, &index).unwrap();
            assert_eq!(
                empty.as_list().unwrap()[1].as_list().unwrap()[2],
                parse("{0}")
            );
            for packet in ["{0}", "{0,0}"] {
                let mut input = empty.clone();
                input.as_list_mut().unwrap()[1].as_list_mut().unwrap()[2] = parse(packet);
                let stored = decode_functional_options_parameter_row(
                    &input,
                    profile,
                    &ibcmd_ir::list_storage::StoredIds,
                )
                .unwrap();
                assert_eq!(
                    encode_functional_options_parameter_row(
                        &stored,
                        profile,
                        &MapResolver::default()
                    )
                    .unwrap(),
                    input
                );
            }
        }
    }
}

#[test]
fn common_attribute_rename_preserves_content_order_and_wrapped_ids() -> anyhow::Result<()> {
    use ibcmd_schema::common_attribute as layout;

    let original = synthetic_resolver();
    let mut renamed = synthetic_resolver();
    let changes = [
        ("Document.SyntheticOrder", "Document.Invoice", U_DOC),
        ("Catalog.SyntheticItems", "Catalog.Products", U_CAT),
        ("Constant.TenantFlag", "Constant.Enabled", U_CONST),
        (
            "SessionParameter.TenantKey",
            "SessionParameter.Key",
            U_SESS_VAL,
        ),
        (
            "SessionParameter.TenantActive",
            "SessionParameter.Active",
            U_SESS_USE,
        ),
    ];
    for (_, new, id) in changes {
        renamed.insert(new, id);
    }
    let object = synthetic_common_attribute();
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let mut row = encode_common_attribute_row(&object, profile, &original)?;
        let payload = row
            .at(&[layout::ROW_PAYLOAD_SLOT])
            .unwrap()
            .as_list()
            .unwrap();
        for (slot, id) in [
            (layout::VALUE_PARAMETER_SLOT, U_SESS_VAL),
            (layout::USE_PARAMETER_SLOT, U_SESS_USE),
            (layout::CONDITIONAL_REFERENCE_SLOT, U_CONST),
        ] {
            assert_eq!(payload[slot], parse(&format!("{{1,{id}}}")));
        }
        let before =
            decode_common_attribute_row(&row, profile, &ibcmd_ir::list_storage::StoredIds)?;
        assert_eq!(
            encode_common_attribute_row(&before, profile, &MapResolver::default())?,
            row
        );
        let mut wrong = synthetic_resolver();
        wrong.insert("Catalog.NotSessionParameter", U_SESS_VAL);
        assert!(
            encode_metadata_xml_with_resolver(&before, profile, &wrong)
                .unwrap_err()
                .to_string()
                .contains("SessionParameter")
        );
        assert!(encode_edt_mdo_with_resolver(&before, profile, &wrong).is_err());
        let xml = encode_metadata_xml_with_resolver(&before, profile, &renamed)?;
        let edt = encode_edt_mdo_with_resolver(&before, profile, &renamed)?;
        for (mut expected, actual) in [
            (
                encode_metadata_xml_with_resolver(&before, profile, &original)?,
                &xml,
            ),
            (
                encode_edt_mdo_with_resolver(&before, profile, &original)?,
                &edt,
            ),
        ] {
            for (old, new, _) in changes {
                assert!(expected.contains(old), "missing {old}");
                expected = expected.replace(old, new);
            }
            assert_eq!(&expected, actual);
            assert!(
                actual.find("Catalog.Products").unwrap() < actual.find("Document.Invoice").unwrap()
            );
        }
        let kind = ObjectKind::CommonAttribute;
        let from_xml =
            decode_metadata_xml_with_resolver(xml.as_bytes(), kind, profile, true, &renamed)?;
        let from_edt = decode_edt_mdo_with_resolver(edt.as_bytes(), kind, profile, &renamed)?;
        for restored in [from_xml, from_edt] {
            assert_eq!(
                encode_common_attribute_row(&restored, profile, &renamed)?,
                row
            );
        }

        // Change only the wrapper version, keeping a known UUID and the original size.
        let payload = row.as_list_mut().unwrap()[layout::ROW_PAYLOAD_SLOT]
            .as_list_mut()
            .unwrap();
        payload[layout::VALUE_PARAMETER_SLOT] = parse(&format!("{{0,{U_SESS_VAL}}}"));
        let error = decode_common_attribute_row(&row, profile, &renamed).unwrap_err();
        assert_eq!(
            error.root_cause().to_string(),
            "CommonAttribute.DataSeparationValue: wrapped design-time ref must be {1, <uuid>}"
        );
    }
    Ok(())
}

const STATE_TYPE_ID: &str = "33333333-3333-4333-8333-000000000001";
const OPEN_VALUE_ID: &str = "33333333-3333-4333-8333-000000000002";
const OPEN_VALUE_NAME: &str = "Enum.State.EnumValue.Open";

fn constant_with_state_filter(reference: &str) -> (IrObject, MapResolver) {
    let mut index = synthetic_resolver();
    index.insert_type("EnumRef.State", STATE_TYPE_ID);
    index.insert(OPEN_VALUE_NAME, OPEN_VALUE_ID);
    let mut object = IrObject::new(ObjectKind::Constant, U_CONST);
    object.generated_types = [
        ("Manager", U_CONST_MGR_T, U_CONST_MGR_V),
        ("ValueManager", U_CONST_VM_T, U_CONST_VM_V),
        ("ValueKey", U_CONST_VK_T, U_CONST_VK_V),
    ]
    .map(|(category, type_id, value_id)| GeneratedTypeIr {
        category: category.into(),
        type_id: type_id.into(),
        value_id: value_id.into(),
    })
    .into();
    object.set(F_NAME, IrValue::Str("TenantFlag".into()));
    object.set(
        basic_feature::F_TYPE,
        IrValue::TypePattern(parse(&format!(r##"{{"Pattern",{{"#",{U_CAT_REF_T}}}}}"##))),
    );
    object.set(
        basic_feature::F_CHOICE_PARAMETERS,
        IrValue::ChoiceParameters(vec![ChoiceParameterIr {
            name: "Filter.State".into(),
            value: TypedValueIr::DesignTimeRef(reference.into()),
        }]),
    );
    (object, index)
}

#[test]
fn constant_choice_parameter_round_trips_enum_and_empty_references() -> anyhow::Result<()> {
    use ibcmd_ir::typed_value::DESIGN_TIME_REF_TYPE;
    use ibcmd_restructure::brace::{NIL_UUID, serialize_row};

    for (name, ty, value) in [
        (OPEN_VALUE_NAME, STATE_TYPE_ID, OPEN_VALUE_ID),
        ("Enum.State.EmptyRef", STATE_TYPE_ID, NIL_UUID),
        ("", NIL_UUID, NIL_UUID),
    ] {
        let (object, index) = constant_with_state_filter(name);
        let empty = MapResolver::default();
        for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
            let row = encode_constant_row(&object, profile, &index)?;
            let stored = String::from_utf8(serialize_row(&row))?.replace("\r\n", "");
            let expected = format!(
                r##"{{0,1,"Filter.State",{{"#",{DESIGN_TIME_REF_TYPE},{{0,{ty},{value}}}}}}}"##
            );
            assert!(stored.contains(&expected), "missing {expected} in {stored}");
            let unbound = decode_constant_row(&row, profile, &empty)?;
            assert_eq!(encode_constant_row(&unbound, profile, &empty)?, row);

            let bound = decode_constant_row(&row, profile, &index)?;
            let xml = encode_metadata_xml_with_resolver(&bound, profile, &index)?;
            let edt = encode_edt_mdo_with_resolver(&bound, profile, &index)?;
            let kind = ObjectKind::Constant;
            for restored in [
                decode_metadata_xml_with_resolver(xml.as_bytes(), kind, profile, true, &index)?,
                decode_edt_mdo_with_resolver(edt.as_bytes(), kind, profile, &index)?,
            ] {
                assert_eq!(encode_constant_row(&restored, profile, &empty)?, row);
            }
            assert!(edt.contains(r#"<value xsi:type="core:ReferenceValue">"#));
            if name.is_empty() {
                assert!(xml.contains(r#"<app:value xsi:type="xr:DesignTimeRef"/>"#));
            } else {
                assert!(xml.contains(&format!(
                    r#"<app:value xsi:type="xr:DesignTimeRef">{name}</app:value>"#
                )));
                assert!(edt.contains(&format!("<value>{name}</value>")));
            }
        }
        assert_full_round_trip(&object, &index, encode_constant_row, decode_constant_row);
    }
    Ok(())
}

#[test]
fn constant_choice_parameter_keeps_metadata_identity_until_projection() -> anyhow::Result<()> {
    let (mut object, mut index) = constant_with_state_filter(OPEN_VALUE_NAME);
    let field = basic_feature::F_CHOICE_PARAMETERS;
    object.set(
        field,
        IrValue::ChoiceParameters(vec![ChoiceParameterIr {
            name: "Filter.Owner".into(),
            value: TypedValueIr::MdObjectRef("Catalog.SyntheticItems".into()),
        }]),
    );
    let profile = ProfileId::V8_5_1;
    let row = encode_constant_row(&object, profile, &index)?;
    let decoded = decode_constant_row(&row, profile, &index)?;
    let xml = encode_metadata_xml_with_resolver(&decoded, profile, &index)?;
    let edt = encode_edt_mdo_with_resolver(&decoded, profile, &index)?;
    let kind = ObjectKind::Constant;
    let from_xml = decode_metadata_xml_with_resolver(xml.as_bytes(), kind, profile, true, &index)?;
    let from_edt = decode_edt_mdo_with_resolver(edt.as_bytes(), kind, profile, &index)?;
    assert_eq!(from_xml.get(field), decoded.get(field));
    assert_eq!(from_edt.get(field), decoded.get(field));
    index.insert("Catalog.Products", U_CAT);
    assert!(
        encode_metadata_xml_with_resolver(&decoded, profile, &index)?
            .contains(">Catalog.Products<")
    );
    assert!(
        encode_edt_mdo_with_resolver(&decoded, profile, &index)?.contains(">Catalog.Products<")
    );
    assert_eq!(
        encode_constant_row(&decoded, profile, &MapResolver::default())?,
        row
    );
    Ok(())
}

#[test]
fn constant_choice_parameter_rejects_foreign_enum_value() -> anyhow::Result<()> {
    let (object, mut index) = constant_with_state_filter(OPEN_VALUE_NAME);
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let row = encode_constant_row(&object, profile, &index)?;
        let decoded = decode_constant_row(&row, profile, &MapResolver::default())?;
        let pair = format!("{STATE_TYPE_ID}.{OPEN_VALUE_ID}");
        let xml = encode_metadata_xml_with_resolver(&decoded, profile, &index)?
            .replace(OPEN_VALUE_NAME, &pair);
        let edt = encode_edt_mdo_with_resolver(&decoded, profile, &index)?
            .replace(OPEN_VALUE_NAME, &pair);
        let wrong_kind = xml.replace(&pair, &format!("{U_CAT_REF_T}.{OPEN_VALUE_ID}"));
        let error = decode_metadata_xml_with_resolver(
            wrong_kind.as_bytes(),
            ObjectKind::Constant,
            profile,
            true,
            &index,
        )
        .unwrap_err();
        assert!(format!("{error:#}").contains("does not belong to Catalog.SyntheticItems"));
        index.insert_type("EnumRef.Other", "33333333-3333-4333-8333-000000000003");
        index.insert("Enum.Other.EnumValue.Open", OPEN_VALUE_ID);
        let kind = ObjectKind::Constant;
        for error in [
            decode_metadata_xml_with_resolver(xml.as_bytes(), kind, profile, true, &index)
                .unwrap_err(),
            decode_edt_mdo_with_resolver(edt.as_bytes(), kind, profile, &index).unwrap_err(),
            encode_metadata_xml_with_resolver(&decoded, profile, &index).unwrap_err(),
            encode_edt_mdo_with_resolver(&decoded, profile, &index).unwrap_err(),
        ] {
            assert!(format!("{error:#}").contains("does not belong to Enum.State"));
        }
        assert_eq!(encode_constant_row(&decoded, profile, &index)?, row);
        index.insert(OPEN_VALUE_NAME, OPEN_VALUE_ID);
    }
    Ok(())
}

#[test]
fn constant_choice_parameter_missing_value_is_undefined_not_empty_string() -> anyhow::Result<()> {
    use ibcmd_restructure::brace::serialize_row;

    let (mut object, index) = constant_with_state_filter(OPEN_VALUE_NAME);
    let field = basic_feature::F_CHOICE_PARAMETERS;
    for (value, wire, xml_tag, edt_tag) in [
        (
            TypedValueIr::Undefined,
            r#"{0,1,"Filter.State",{"U"}}"#,
            r#"<app:value xsi:nil="true"/>"#,
            r#"<value xsi:type="core:UndefinedValue"/>"#,
        ),
        (
            TypedValueIr::String(String::new()),
            r#"{0,1,"Filter.State",{"S",""}}"#,
            r#"<app:value xsi:type="xs:string"/>"#,
            r#"<value xsi:type="core:StringValue"/>"#,
        ),
    ] {
        object.set(
            field,
            IrValue::ChoiceParameters(vec![ChoiceParameterIr {
                name: "Filter.State".into(),
                value: value.clone(),
            }]),
        );
        for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
            let row = encode_constant_row(&object, profile, &index)?;
            let stored = String::from_utf8(serialize_row(&row))?.replace("\r\n", "");
            assert!(stored.contains(wire), "expected {wire}");
            let empty = MapResolver::default();
            let decoded = decode_constant_row(&row, profile, &empty)?;
            assert_eq!(decoded.get(field), object.get(field));
            assert_eq!(encode_constant_row(&decoded, profile, &empty)?, row);
            let xml = encode_metadata_xml_with_resolver(&decoded, profile, &index)?;
            let edt = encode_edt_mdo_with_resolver(&decoded, profile, &index)?;
            assert_eq!(xml.matches(xml_tag).count(), 1);
            assert_eq!(edt.matches(edt_tag).count(), 1);
            if value == TypedValueIr::Undefined {
                // Retain the named parameter and remove only its value node.
                let kind = ObjectKind::Constant;
                let without_xml = xml.replace(xml_tag, "");
                let without_edt = edt.replace(edt_tag, "");
                let from_xml = decode_metadata_xml_with_resolver(
                    without_xml.as_bytes(),
                    kind,
                    profile,
                    true,
                    &index,
                )?;
                let from_edt =
                    decode_edt_mdo_with_resolver(without_edt.as_bytes(), kind, profile, &index)?;
                for restored in [from_xml, from_edt] {
                    assert_eq!(restored.get(field), object.get(field));
                    assert_eq!(encode_constant_row(&restored, profile, &index)?, row);
                }
            }
        }
        assert_full_round_trip(&object, &index, encode_constant_row, decode_constant_row);
    }
    Ok(())
}

#[test]
fn constant_choice_parameter_rejects_unknown_type_until_registered() -> anyhow::Result<()> {
    let pair = format!("{STATE_TYPE_ID}.{OPEN_VALUE_ID}");
    let (object, _) = constant_with_state_filter(&pair);
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let mut index = synthetic_resolver();
        index.insert(OPEN_VALUE_NAME, OPEN_VALUE_ID);
        let row = encode_constant_row(&object, profile, &index)?;
        let decoded = decode_constant_row(&row, profile, &index)?;
        for error in [
            encode_metadata_xml_with_resolver(&decoded, profile, &index).unwrap_err(),
            encode_edt_mdo_with_resolver(&decoded, profile, &index).unwrap_err(),
        ] {
            assert!(format!("{error:#}").contains("unknown design-time type"));
        }
        index.insert_type("EnumRef.State", STATE_TYPE_ID);
        assert!(
            encode_metadata_xml_with_resolver(&decoded, profile, &index)?.contains(OPEN_VALUE_NAME)
        );
        assert!(encode_edt_mdo_with_resolver(&decoded, profile, &index)?.contains(OPEN_VALUE_NAME));
        assert_eq!(encode_constant_row(&decoded, profile, &index)?, row);
    }
    Ok(())
}

#[test]
fn defined_type_projects_late_member_from_the_same_compound_pattern() -> anyhow::Result<()> {
    let kind = ObjectKind::DefinedType;
    let mut object = IrObject::new(kind, U_DEFTYPE);
    object.generated_types.push(GeneratedTypeIr {
        category: "DefinedType".into(),
        type_id: U_DEFTYPE_T.into(),
        value_id: U_DEFTYPE_V.into(),
    });
    object.set(F_NAME, IrValue::Str("SyntheticValue".into()));
    object.set(
        defined_type::F_TYPE,
        IrValue::TypePattern(parse(&format!(
            r##"{{"Pattern",{{"#",{U_CAT_REF_T}}},{{"S",40,1}},{{"N",12,2,1}}}}"##
        ))),
    );

    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        let mut index = MapResolver::default();
        let row = encode_defined_type_row(&object, profile, &index)?;
        let decoded = decode_defined_type_row(&row, profile, &index)?;
        assert_eq!(encode_defined_type_row(&decoded, profile, &index)?, row);

        // Characterize the current standalone codecs, outside publication validation.
        for named in [false, true] {
            if named {
                index.insert_type("CatalogRef.SyntheticItems", U_CAT_REF_T);
            }
            let xml = encode_metadata_xml_with_resolver(&decoded, profile, &index)?;
            let edt = encode_edt_mdo_with_resolver(&decoded, profile, &index)?;
            let xml_id = format!("<v8:TypeId>{U_CAT_REF_T}</v8:TypeId>");
            let edt_id = format!("<types>{U_CAT_REF_T}</types>");
            assert_eq!(xml.contains(&xml_id), !named);
            assert_eq!(edt.contains(&edt_id), !named);
            assert_eq!(
                xml.contains("<v8:Type>cfg:CatalogRef.SyntheticItems</v8:Type>"),
                named
            );
            assert_eq!(
                edt.contains("<types>CatalogRef.SyntheticItems</types>"),
                named
            );
            let from_xml =
                decode_metadata_xml_with_resolver(xml.as_bytes(), kind, profile, true, &index)?;
            let from_edt = decode_edt_mdo_with_resolver(edt.as_bytes(), kind, profile, &index)?;
            for restored in [from_xml, from_edt] {
                assert_eq!(encode_defined_type_row(&restored, profile, &index)?, row);
            }
        }
    }
    Ok(())
}
