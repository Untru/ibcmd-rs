use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Result, anyhow};
use ibcmd_form_body::form_body::{
    FormParseContext, extract_form_body_xml_from_body_timed, extract_form_item_assets_from_text,
};
use ibcmd_form_body::parse_form_body_plain;
use ibcmd_form_body::{MetadataCommonAttributeContent, MetadataFieldDeclarationIndex};
use ibcmd_form_native::{ConfigurationField, ConfigurationObject};
use ibcmd_form_writer::compile_native_form_body_through;
use ibcmd_format_schema::form_commands::{
    TABLE_ADD_SELECTED_FIELD_GROUP_UUID, TABLE_ADD_SELECTED_FIELD_UUID,
    TABLE_GROUP_SELECTED_FIELDS_UUID, TABLE_UNGROUP_SELECTED_FIELDS_UUID,
    form_root_table_excluded_command_name,
};
use ibcmd_metadata_source::{HelpReference, InterfaceResolutionMemo, MetadataSource, SourceBytes};

const FORM_HEADER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:app="http://v8.1c.ru/8.2/managed-application/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:dcscor="http://v8.1c.ru/8.1/data/composition-system/core" xmlns:dcssch="http://v8.1c.ru/8.1/data-composition-system/schema" xmlns:dcsset="http://v8.1c.ru/8.1/data-composition-system/settings" xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" xmlns:lf="http://v8.1c.ru/8.2/managed-application/logform" xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="2.20">"#;

fn table_additions(table: &str, base_id: u32) -> String {
    format!(
        r#"			<SearchStringAddition name="{table}SearchString" id="{i0}">
				<AdditionSource>
					<Item>{table}</Item>
					<Type>SearchStringRepresentation</Type>
				</AdditionSource>
				<ContextMenu name="{table}SearchStringContextMenu" id="{i1}"/>
				<ExtendedTooltip name="{table}SearchStringExtendedTooltip" id="{i2}"/>
			</SearchStringAddition>
			<ViewStatusAddition name="{table}ViewStatus" id="{i3}">
				<AdditionSource>
					<Item>{table}</Item>
					<Type>ViewStatusRepresentation</Type>
				</AdditionSource>
				<ContextMenu name="{table}ViewStatusContextMenu" id="{i4}"/>
				<ExtendedTooltip name="{table}ViewStatusExtendedTooltip" id="{i5}"/>
			</ViewStatusAddition>
			<SearchControlAddition name="{table}SearchControl" id="{i6}">
				<AdditionSource>
					<Item>{table}</Item>
					<Type>SearchControl</Type>
				</AdditionSource>
				<ContextMenu name="{table}SearchControlContextMenu" id="{i7}"/>
				<ExtendedTooltip name="{table}SearchControlExtendedTooltip" id="{i8}"/>
			</SearchControlAddition>"#,
        i0 = base_id,
        i1 = base_id + 1,
        i2 = base_id + 2,
        i3 = base_id + 3,
        i4 = base_id + 4,
        i5 = base_id + 5,
        i6 = base_id + 6,
        i7 = base_id + 7,
        i8 = base_id + 8,
    )
}

#[derive(Debug, Default)]
struct StubMetadataSource {
    root: PathBuf,
    objects: BTreeMap<String, Arc<ConfigurationObject>>,
    type_ids: BTreeMap<String, String>,
    ref_uuids: BTreeMap<String, String>,
    empty_styles: BTreeMap<String, String>,
    files: BTreeMap<PathBuf, Vec<u8>>,
    reads: Mutex<BTreeMap<PathBuf, usize>>,
    memo: Mutex<InterfaceResolutionMemo>,
}

impl MetadataSource for StubMetadataSource {
    fn source_root(&self) -> &Path {
        &self.root
    }

    fn read_source(&self, path: &Path) -> std::io::Result<SourceBytes> {
        if let Some(bytes) = self.files.get(path) {
            let mut reads = self.reads.lock().unwrap();
            *reads.entry(path.to_owned()).or_default() += 1;
            return Ok(SourceBytes::Owned(bytes.clone()));
        }
        Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("stub source has no file {}", path.display()),
        ))
    }

    fn configuration_uuid(&self) -> Option<String> {
        Some("10000000-0000-4000-8000-000000000001".to_string())
    }

    fn configuration_object(&self, key: &str) -> Option<Arc<ConfigurationObject>> {
        self.objects.get(key).cloned()
    }

    fn resolve_metadata_type_id(&self, reference: &str) -> Result<String> {
        self.type_ids
            .get(reference)
            .cloned()
            .ok_or_else(|| anyhow!("unknown stub type id {reference}"))
    }

    fn resolve_metadata_reference_uuid(&self, reference: &str) -> Result<String> {
        self.ref_uuids
            .get(reference)
            .cloned()
            .ok_or_else(|| anyhow!("unknown stub metadata ref {reference}"))
    }

    fn resolve_style_item_uuid(&self, reference: &str) -> Result<String> {
        Err(anyhow!("unknown style item {reference}"))
    }

    fn resolve_common_picture_uuid(&self, reference: &str) -> Result<String> {
        Err(anyhow!("unknown common picture {reference}"))
    }

    fn resolve_command_group_uuid(&self, reference: &str) -> Result<String> {
        Err(anyhow!("unknown command group {reference}"))
    }

    fn resolve_command_reference_uuid(&self, reference: &str) -> Result<String> {
        Err(anyhow!("unknown command ref {reference}"))
    }

    fn resolve_form_uuid(&self, reference: &str) -> Result<String> {
        Err(anyhow!("unknown form {reference}"))
    }

    fn resolve_metadata_child_uuid(
        &self,
        owner_reference: &str,
        child_kind: &str,
        child_name: &str,
    ) -> Result<String> {
        Err(anyhow!(
            "unknown child {owner_reference}.{child_kind}.{child_name}"
        ))
    }

    fn resolve_predefined_item_id(&self, owner_reference: &str, item_name: &str) -> Result<String> {
        Err(anyhow!("unknown predefined {owner_reference}.{item_name}"))
    }

    fn information_register_master_dimensions(&self, _register: &str) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn resolve_simple_metadata_uuid(
        &self,
        reference: &str,
        expected_kind: &str,
        _folder: &str,
        _prefix: &str,
    ) -> Result<String> {
        if expected_kind == "Role" {
            return self.ref_uuids.get(reference).cloned().ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::NotFound, "missing role").into()
            });
        }
        Err(anyhow!("unknown simple ref {reference}"))
    }

    fn dcs_generated_type_id(&self, name: &str) -> Option<String> {
        self.type_ids.get(&format!("cfg:{name}")).cloned()
    }

    fn dcs_style_items(&self) -> &BTreeMap<String, String> {
        &self.empty_styles
    }

    fn moxel_object_refs(&self) -> Result<BTreeMap<String, String>> {
        Ok(BTreeMap::new())
    }

    fn help_reference(&self, _reference: &str) -> Result<HelpReference> {
        Ok(HelpReference::Absent)
    }

    fn interface_memo(&self) -> &Mutex<InterfaceResolutionMemo> {
        &self.memo
    }
}

fn export_form(
    compiled: &str,
    type_index: &BTreeMap<String, String>,
    object_refs: &BTreeMap<String, String>,
    declarations: Option<&MetadataFieldDeclarationIndex>,
) -> Result<String> {
    let parsed = parse_form_body_plain(compiled)?;
    let empty_collisions = BTreeSet::new();
    let empty_dcs = Default::default();
    let empty_field_types = Default::default();
    let empty_ir_refs = Default::default();
    let empty_ir_masters = Default::default();
    let mut ctx = FormParseContext::new(
        type_index,
        &empty_collisions,
        &empty_dcs,
        object_refs,
        &empty_field_types,
        &empty_ir_refs,
        &empty_ir_masters,
        None,
        None,
    );
    if let Some(declarations) = declarations {
        ctx = ctx.with_metadata_field_declarations(declarations);
    }
    extract_form_body_xml_from_body_timed(&parsed, &ctx, None)
        .ok_or_else(|| anyhow!("expected compiled form body to export cleanly"))
}

#[test]
fn title_patch_keeps_quiet_object_storage_absent() -> Result<()> {
    use ibcmd_form_writer::{pack_native_form_body_blob_for_patch, parse_form_body_blob};

    for (class, properties) in [
        (
            "DocumentObject",
            "<AutoTime>CurrentOrLast</AutoTime><UsePostingMode>Auto</UsePostingMode><RepostOnWrite>true</RepostOnWrite>",
        ),
        ("ExchangePlanObject", ""),
    ] {
        let ty = format!("cfg:{class}.Probe");
        let mut source = StubMetadataSource::default();
        source
            .type_ids
            .insert(ty.clone(), "20000000-0000-4000-8000-000000000002".into());
        let xml = format!(
            r#"{FORM_HEADER}<Title><v8:item><v8:lang>en</v8:lang><v8:content>Before</v8:content></v8:item></Title>
            {properties}<AutoCommandBar name="Bar" id="-1"/>
            <Attributes><Attribute name="Object" id="1"><Type><v8:Type>{ty}</v8:Type></Type>
            <MainAttribute>true</MainAttribute></Attribute></Attributes></Form>"#
        );
        let pack = |form: &str, base| {
            pack_native_form_body_blob_for_patch(form.as_bytes(), None, Some(&source), None, base)
        };
        let fresh = pack(&xml, None)?;
        let changed = pack(&xml.replace("Before", "After"), Some(&fresh.blob))?;
        let layout = parse_form_body_blob(&fresh.blob)?.layout;
        assert!(layout.contains("Before"));
        assert_eq!(
            parse_form_body_blob(&changed.blob)?.layout,
            layout.replace("Before", "After")
        );
    }
    Ok(())
}

#[test]
fn fresh_object_forms_write_storage_defaults_and_patches_keep_both_spellings() -> Result<()> {
    use ibcmd_form_writer::{pack_native_form_body_blob_for_patch, parse_form_body_blob};

    let type_id = "20000000-0000-4000-8000-000000000002";
    for (class, properties, old_count, new_count) in [
        (
            "CatalogObject",
            "<UseForFoldersAndItems>Items</UseForFoldersAndItems>",
            1,
            4,
        ),
        ("TaskObject", "", 1, 3),
    ] {
        let ty = format!("cfg:{class}.Probe");
        let mut source = StubMetadataSource::default();
        source.type_ids.insert(ty.clone(), type_id.into());
        let types = BTreeMap::from([(type_id.to_string(), ty.clone())]);
        let xml = format!(
            r#"{FORM_HEADER}{properties}<Events><Event name="OnOpen">OpenForm</Event></Events>
            <AutoCommandBar name="Bar" id="-1"/>
            <Attributes><Attribute name="Object" id="1"><Type><v8:Type>{ty}</v8:Type></Type>
            <MainAttribute>true</MainAttribute></Attribute></Attributes></Form>"#
        );
        let body = compile_native_form_body_through(xml.as_bytes(), None, Some(&source), None)?;
        let defaults = r#",24,{"B",0},25,{"U"},26,{"B",1}"#;
        assert!(body.contains(defaults));
        let old = if class == "CatalogObject" {
            body.replacen(defaults, "", 1)
        } else {
            body.replacen(defaults, r#",24,{"B",0}"#, 1)
        };
        let start = if class == "CatalogObject" { "0" } else { "24" };
        let old = old.replacen(
            &format!(",{new_count},{start},{{"),
            &format!(",{old_count},{start},{{"),
            1,
        );
        let export = |s: &str| export_form(s, &types, &BTreeMap::new(), None);
        assert_eq!(export(&body)?, export(&old)?);
        for prior in [&old, &body] {
            let base = ibcmd_module_blob::deflate_raw(prior.as_bytes())?;
            let packed = pack_native_form_body_blob_for_patch(
                xml.as_bytes(),
                None,
                Some(&source),
                None,
                Some(&base),
            )?;
            let parsed = parse_form_body_blob(&packed.blob)?;
            assert_eq!(
                ibcmd_form_writer::compact_1c_value(&parsed.layout),
                parse_form_body_plain(prior)?.layout
            );
        }
    }
    Ok(())
}

fn composer_table_form(path: &str, properties: &str) -> String {
    format!(
        r#"{FORM_HEADER}<AutoCommandBar name="Bar" id="-1"/>
            <ChildItems><Table name="Grid" id="1"><DataPath>Data.Settings.{path}</DataPath>{properties}
            <ContextMenu name="Menu" id="2"/><AutoCommandBar name="Actions" id="3"/>
            <ExtendedTooltip name="Tip" id="4"/>{}
            <Events><Event name="OnActivateRow">Click</Event></Events></Table></ChildItems>
            <Attributes><Attribute name="Data" id="1"><Type><v8:Type>dcsset:SettingsComposer</v8:Type>
            </Type></Attribute></Attributes></Form>"#,
        table_additions("Grid", 5)
    )
}

fn fields_restriction_pair() -> String {
    let (_, kind, doc) = ibcmd_form_schema::FormTableUseRestrictions::Fields.empty_document();
    let token = ibcmd_1c_text::platform_base64_token(format!("\u{feff}{doc}").as_bytes());
    format!(r##"0,{{"#",{kind},{token}}}"##)
}

fn patch_table_form(body: &str, xml: &str) -> Result<String> {
    let base = ibcmd_module_blob::deflate_raw(body.as_bytes())?;
    let result = ibcmd_form_writer::pack_native_form_body_blob_for_patch(
        xml.as_bytes(),
        None,
        None,
        None,
        Some(&base),
    )?;
    let layout = ibcmd_form_writer::parse_form_body_blob(&result.blob)?.layout;
    Ok(ibcmd_form_writer::compact_1c_value(&layout))
}

#[test]
fn table_role_visibility_allows_an_unrelated_edit_with_or_without_restrictions() -> Result<()> {
    let role = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let rights = format!(
        r#"<UserVisible><xr:Common>true</xr:Common><xr:Value name="{role}">false</xr:Value></UserVisible>"#
    );
    let xml = composer_table_form("Filter.FilterAvailableFields", &rights);
    let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
    let edit = xml.replace("<ChildItems>", "<ReadOnly>true</ReadOnly><ChildItems>");
    let single = format!(",1,{},", fields_restriction_pair());
    assert!(body.contains(&single));
    let plain = body.replace(&single, r#",1,19,{"S",""},"#);
    let (_, kind, _) = ibcmd_form_schema::FormTableUseRestrictions::Fields.empty_document();
    assert!(!plain.contains(kind));
    for prior in [&plain, &body] {
        let layout = patch_table_form(prior, &edit)?;
        assert!(layout.contains(role));
        assert_eq!(layout.contains(kind), prior.contains(kind));
    }
    Ok(())
}

#[test]
fn stored_visibility_checks_resolved_roles_after_a_missing_role() -> Result<()> {
    let first = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
    let second = "cccccccc-cccc-4ccc-accc-cccccccccccc";
    let rights = format!(
        r#"<UserVisible><xr:Common>true</xr:Common><xr:Value name="{first}">false</xr:Value><xr:Value name="{second}">true</xr:Value></UserVisible>"#
    );
    let xml = composer_table_form("Filter.FilterAvailableFields", &rights);
    let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
    let base = ibcmd_module_blob::deflate_raw(body.as_bytes())?;
    let named = rights
        .replace(first, "Role.Missing")
        .replace(second, "Role.Known");
    let edit = format!(
        r#"{FORM_HEADER}<ChildItems><Table name="Grid" id="1">{named}</Table></ChildItems></Form>"#
    );
    let overlay = |uuid: &str| {
        let mut source = StubMetadataSource::default();
        source.ref_uuids.insert("Role.Known".into(), uuid.into());
        ibcmd_form_writer::pack_form_body_blob_from_form_xml_through(
            &base,
            edit.as_bytes(),
            None,
            Some(&source),
            None,
        )
    };
    let layout = ibcmd_form_writer::parse_form_body_blob(&overlay(second)?.blob)?.layout;
    assert!(layout.contains(first) && layout.contains(second));
    let error = overlay(first).unwrap_err();
    assert!(format!("{error:#}").contains("Table UserVisible"));
    Ok(())
}

#[test]
fn empty_table_restriction_follows_the_id_until_removal() -> Result<()> {
    let xml = composer_table_form("Filter.FilterAvailableFields", "");
    let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
    let (_, kind, _) = ibcmd_form_schema::FormTableUseRestrictions::Fields.empty_document();
    assert!(body.contains(kind));
    let mut deleted = xml.clone();
    deleted.replace_range(
        xml.find("<ChildItems>").unwrap()..xml.find("<Attributes>").unwrap(),
        "",
    );
    assert!(!patch_table_form(&body, &deleted)?.contains(kind));

    let renamed = patch_table_form(&body, &xml.replace("Grid", "Renamed"))?;
    assert!(renamed.contains(r#""Renamed""#));
    assert!(renamed.contains(kind));
    let changed = xml.replace(r#"name="Grid" id="1""#, r#"name="Grid" id="21""#);
    let layout = patch_table_form(&body, &changed)?;
    assert!(layout.contains(r#""Grid""#));
    assert!(!layout.contains(kind));
    Ok(())
}

#[test]
fn empty_table_restriction_uses_the_new_binding_or_keeps_its_kind() -> Result<()> {
    use ibcmd_form_schema::FormTableUseRestrictions::{Fields, Parameters};

    let xml = composer_table_form("Filter.FilterAvailableFields", "");
    let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
    let fields = Fields.empty_document().1;
    let parameters = Parameters.empty_document().1;
    assert!(body.contains(fields));
    let rebound = patch_table_form(&body, &composer_table_form("DataParameters", ""))?;
    assert!(rebound.contains(&format!(r##",1,1,{{"#",{parameters},"##)));
    assert!(!rebound.contains(fields));

    let direct = xml
        .replace("Data.Settings.Filter.FilterAvailableFields", "Data")
        .replace("dcsset:SettingsComposer", "v8:ValueTable");
    let layout = patch_table_form(&body, &direct)?;
    assert!(layout.contains(&format!(r##",1,0,{{"#",{fields},"##)));
    assert!(!layout.contains(parameters));

    // The same unlisted binding can already be present in storage.
    let plain = compile_native_form_body_through(direct.as_bytes(), None, None, None)?;
    let prior = plain.replace(
        r#",1,19,{"S",""},"#,
        &format!(",1,{},", fields_restriction_pair()),
    );
    assert!(prior.contains(fields));
    let edit = direct.replace("<ChildItems>", "<ReadOnly>true</ReadOnly><ChildItems>");
    assert!(patch_table_form(&prior, &edit)?.contains(fields));
    Ok(())
}

#[test]
fn stored_picture_stays_between_the_restriction_and_the_url_flag() -> Result<()> {
    let xml = composer_table_form("Filter.FilterAvailableFields", "");
    let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
    let pair = fields_restriction_pair();
    let mixed = body.replace(
        &format!(",1,{pair},"),
        &format!(r#",2,{pair},19,{{"S",""}},"#),
    );
    assert_ne!(mixed, body);
    let edit = xml
        .replace("Data.Settings.Filter.FilterAvailableFields", "Data")
        .replace("dcsset:SettingsComposer", "xs:string")
        .replace(
            "</DataPath>",
            "</DataPath><AllowGettingCurrentRowURL>false</AllowGettingCurrentRowURL>",
        );
    let expected = format!(r#",3,{pair},19,{{"S",""}},20,{{"B",0}},"#);
    assert!(
        patch_table_form(&mixed, &edit)?.contains(&ibcmd_form_writer::compact_1c_value(&expected))
    );
    Ok(())
}

#[test]
fn first_apply_checks_composer_restriction_type_and_contents() -> Result<()> {
    use ibcmd_form_body::FormBodyContainer;
    use ibcmd_form_schema::FormTableUseRestrictions::{Fields, Parameters};

    for (path, restriction, other) in [
        ("Filter.FilterAvailableFields", Fields, Parameters),
        ("DataParameters", Parameters, Fields),
    ] {
        let xml = composer_table_form(path, "");
        let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
        let (key, kind, document) = restriction.empty_document();
        let token =
            |doc: &str| ibcmd_1c_text::platform_base64_token(format!("\u{feff}{doc}").as_bytes());
        let payload = token(&document);
        assert!(body.contains(&format!(r##",{key},{{"#",{kind},{payload}}}"##)));
        let types = BTreeMap::new();
        FormBodyContainer::validate_retained(&body, &types)?;
        let stored = ibcmd_module_blob::deflate_raw(body.as_bytes())?;
        let edit = xml.replace(
            "<AutoCommandBar name=\"Bar\"",
            "<ReadOnly>true</ReadOnly><AutoCommandBar name=\"Bar\"",
        );
        let patched = ibcmd_form_writer::pack_native_form_body_blob_for_patch(
            edit.as_bytes(),
            None,
            None,
            None,
            Some(&stored),
        )?;
        let layout = ibcmd_form_writer::parse_form_body_blob(&patched.blob)?.layout;
        assert!(layout.contains(kind));
        assert!(
            ibcmd_form_writer::compact_1c_value(&layout)
                .contains(&ibcmd_form_writer::compact_1c_value(&payload))
        );
        let single = format!(r##",1,{key},{{"#",{kind},{payload}}},"##);
        let picture = r#"19,{"S",""}"#;
        let mixed = format!(r##",2,{key},{{"#",{kind},{payload}}},{picture},"##);
        assert!(body.contains(&single));
        let patch = |prior: &str| -> Result<String> {
            let base = ibcmd_module_blob::deflate_raw(prior.as_bytes())?;
            let result = ibcmd_form_writer::pack_native_form_body_blob_for_patch(
                edit.as_bytes(),
                None,
                None,
                None,
                Some(&base),
            )?;
            Ok(ibcmd_form_writer::parse_form_body_blob(&result.blob)?.layout)
        };
        let combined = body.replace(&single, &mixed);
        let compact = ibcmd_form_writer::compact_1c_value;
        assert!(compact(&patch(&combined)?).contains(&compact(&mixed)));
        let plain = body.replace(&single, &format!(",1,{picture},"));
        let stored_pair = format!(",{key},\r\n{{\"#\",{kind},\r\n{payload}\r\n}},");
        assert!(layout.contains(&stored_pair));
        let expected = layout.replace(&stored_pair, ",19,\r\n{\"S\",\"\"},");
        assert_eq!(patch(&plain)?, expected);
        let root = match restriction {
            Fields => "AvailableFieldUseRestrictions",
            Parameters => "AvailableParameterUseRestrictions",
        };
        let nonempty = document.replace("/>", &format!("><item/></{root}>"));
        for invalid in [
            combined.replace(&payload, &token(&nonempty)),
            combined.replace(&mixed, &mixed.replacen(",2,", ",3,", 1)),
            combined.replace(&mixed, &mixed.replacen(",2,", ",0,", 1)),
            combined.replace(&mixed, &format!(",2,{key},{{0}},{picture},")),
        ] {
            let error = patch(&invalid).unwrap_err();
            assert!(error.is::<ibcmd_form_writer::StoredFormRootAdmissionError>());
        }
        // The bag cannot be read, but its only restriction is empty: nothing
        // is lost when the table gets a regular bag. A filled one is refused.
        let broken = combined.replace(&mixed, &mixed.replace(picture, "19"));
        assert_ne!(broken, combined);
        patch(&broken)?;
        let error = patch(&broken.replace(&payload, &token(&nonempty))).unwrap_err();
        assert!(error.is::<ibcmd_form_writer::StoredFormRootAdmissionError>());
        for invalid in [
            body.replace(kind, other.empty_document().1),
            body.replace(&payload, &token(&nonempty)),
        ] {
            let error = FormBodyContainer::parse_complete(&invalid, &types).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("unrecognized native table properties")
            );
        }
    }
    Ok(())
}

#[test]
fn first_apply_accepts_the_writer_document_and_report_enums() -> Result<()> {
    use ibcmd_form_body::FormBodyContainer;
    for properties in [
        "<AutoTime>First</AutoTime><UsePostingMode>Ask</UsePostingMode><RepostOnWrite>false</RepostOnWrite>",
        "<ReportFormType>Main</ReportFormType><AutoShowState>Show</AutoShowState><ReportResultViewMode>Auto</ReportResultViewMode><ViewModeApplicationOnSetReportResult>Apply</ViewModeApplicationOnSetReportResult>",
    ] {
        let form =
            format!(r#"{FORM_HEADER}{properties}<AutoCommandBar name="Bar" id="-1"/></Form>"#);
        let body = compile_native_form_body_through(form.as_bytes(), None, None, None)?;
        FormBodyContainer::parse_complete(&body, &BTreeMap::new())?;
    }
    Ok(())
}

#[test]
fn missing_table_bar_uses_an_anonymous_group_and_the_configuration_script() -> Result<()> {
    let form = format!(
        r#"{FORM_HEADER}<AutoCommandBar name="Bar" id="-1"/>
        <ChildItems><GanttChartField name="Graph" id="21"><DataPath>Rows</DataPath>
        <ContextMenu name="FieldMenu" id="22"/><ExtendedTooltip name="FieldTip" id="23"/>
        <Table name="Grid" id="1"><DataPath>Rows</DataPath>
        <ContextMenu name="Menu" id="2"/><ExtendedTooltip name="Tip" id="3"/>
        {}</Table></GanttChartField></ChildItems>
        <Attributes><Attribute name="Rows" id="1"><Type>
        <v8:Type xmlns:d5p1="http://v8.1c.ru/8.2/data/chart">d5p1:GanttChart</v8:Type>
        </Type></Attribute></Attributes></Form>"#,
        table_additions("Grid", 5)
    );
    for (script, name, marker) in [
        ("Russian", "GridКоманднаяПанель", ""),
        ("English", "GridCommandBar", ""),
        (
            "Russian",
            "GridКоманднаяПанель",
            "<ConfigurationExtensionPurpose>Customization</ConfigurationExtensionPurpose>",
        ),
    ] {
        let mut source = StubMetadataSource::default();
        source.files.insert(
            "Configuration.xml".into(),
            format!(
                "<MetaDataObject><Configuration><Properties>{marker}<ScriptVariant>{script}</ScriptVariant>\
                 </Properties></Configuration></MetaDataObject>"
            )
            .into_bytes(),
        );
        let compile =
            |xml: &str| compile_native_form_body_through(xml.as_bytes(), None, Some(&source), None);
        assert!(compile(&form).is_err());
        for dialect in ["2.21", "2.22"] {
            let xml = form.replace("2.20", dialect);
            assert!(compile_native_form_body_through(xml.as_bytes(), None, None, None).is_err());
            let parsed = parse_form_body_plain(&compile(&xml)?)?;
            let (_, facts) = ibcmd_form_body::layout_8_5_1::down_convert_form_body_8_5_1(&parsed)?;
            let table = &facts.items["1"];
            assert_eq!(table.tail[11].as_leaf(), Some("1"));
            assert_eq!(table.tail[12].as_leaf(), Some("2"));
            let layout = ibcmd_form_body::layout_8_5_1::parse_node(&parsed.layout)?.to_text();
            assert!(layout.contains(&format!(r#"{{22,{{0}},0,0,0,9,"{name}","#)));
            assert!(layout.contains(",{1,0,1,0},0,1,0,0,0,3,3,0}"));
        }
    }
    Ok(())
}

#[test]
fn fresh_report_variants_follow_the_configuration_script() -> Result<()> {
    let xml = format!(
        r#"{FORM_HEADER}<ReportFormType>Settings</ReportFormType>
        <Events><Event name="OnOpen">Start</Event></Events>
        <AutoCommandBar name="Bar" id="-1"/>
        <Attributes><Attribute name="Output" id="1"><Type><v8:Type>cfg:ReportObject.Probe</v8:Type></Type>
        <MainAttribute>true</MainAttribute></Attribute></Attributes></Form>"#
    );
    let compile = |form: &str, script: &str, extra: &str| {
        let mut source = StubMetadataSource::default();
        source.type_ids.insert(
            "cfg:ReportObject.Probe".into(),
            "20000000-0000-4000-8000-000000000003".into(),
        );
        source.files.insert(
            "Configuration.xml".into(),
            format!(
                "<MetaDataObject><Configuration><Properties>{extra}\
                 <ScriptVariant>{script}</ScriptVariant></Properties></Configuration></MetaDataObject>"
            )
            .into_bytes(),
        );
        let items = Path::new("Reports/Probe/Forms/View/Ext/Form/Items");
        compile_native_form_body_through(form.as_bytes(), None, Some(&source), Some(items))
    };
    let english = compile(&xml, "English", "")?;
    assert!(english.contains(r#",12,{"S","Report.Probe"},13,{"S","Default"}"#));
    assert!(english.contains(r#"{"Основной",0,{"S","Default"}"#));
    assert!(english.contains(r#",18,{"S","Основной"}"#));
    for version in ["2.21", "2.22"] {
        let active = xml.replace("2.20", version).replace(">Settings<", ">Main<");
        let quiet = active.replace(r#"<Events><Event name="OnOpen">Start</Event></Events>"#, "");
        let body = compile(&active, "English", "")?;
        assert!(body.contains("Report.Probe"));
        assert!(!body.contains("Отчет.Probe"));
        assert!(!compile(&quiet, "English", "")?.contains("urn:form:md:"));
    }
    let russian = compile(&xml, "Russian", "")?;
    assert!(russian.contains(r#",12,{"S","Отчет.Probe"},13,{"S","Основной"}"#));
    for body in [
        compile(&xml, "Unknown", "")?,
        compile(
            &xml,
            "Russian",
            "<ObjectBelonging>Adopted</ObjectBelonging>",
        )?,
        compile(
            &xml,
            "English",
            "<ConfigurationExtensionPurpose>AddOn</ConfigurationExtensionPurpose>",
        )?,
    ] {
        assert!(!body.contains("urn:form:md:"));
        assert!(!body.contains("Основной"));
    }
    Ok(())
}

#[test]
fn report_defaults_keep_explicit_attribute_references() -> Result<()> {
    let ty = "cfg:ReportObject.Probe";
    let type_id = "20000000-0000-4000-8000-000000000003";
    let mut source = StubMetadataSource::default();
    source.type_ids.insert(ty.into(), type_id.into());
    let xml = format!(
        r#"{FORM_HEADER}<ReportFormType>Main</ReportFormType><ReportResult>13</ReportResult>
        <AutoShowState>Auto</AutoShowState><ReportResultViewMode>Auto</ReportResultViewMode>
        <ViewModeApplicationOnSetReportResult>Auto</ViewModeApplicationOnSetReportResult>
        <Events><Event name="OnOpen">OpenForm</Event></Events>
        <AutoCommandBar name="Bar" id="-1"/>
        <Attributes><Attribute name="Report" id="1"><Type><v8:Type>{ty}</v8:Type></Type>
        <MainAttribute>true</MainAttribute></Attribute></Attributes></Form>"#
    );
    let body = compile_native_form_body_through(xml.as_bytes(), None, Some(&source), None)?;
    let uuid = ibcmd_format_schema::form_commands::FORM_REPORT_ATTRIBUTE_REF_UUID;
    let empty = format!(r##"{{"#",{uuid},{{0,""}}}}"##);
    assert!(body.contains(&format!(",6,{empty},7,")));
    assert!(body.contains(&format!(",20,{empty},21,")));
    assert!(body.contains(r#",23,{"N",0},27,"#));
    let types = BTreeMap::from([(type_id.to_owned(), ty.to_owned())]);
    let exported = export_form(&body, &types, &BTreeMap::new(), None)?;
    assert!(exported.contains("<ReportResult>13</ReportResult>"));
    for absent in ["DetailsData", "VariantAppearance", "CustomSettingsFolder"] {
        assert!(!exported.contains(&format!("<{absent}")));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Issue #1307: embedded ChoiceButtonPicture.bmp round-trip & missing-asset refusal
// ---------------------------------------------------------------------------

#[test]
fn embedded_choice_button_picture_exports_xml_and_round_trips() -> Result<()> {
    let items_root =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/v010-forms-parity/Items");
    let expected_bmp = fs::read(items_root.join("InputWithPic/ChoiceButtonPicture.bmp"))?;

    let form_xml = format!(
        r#"{FORM_HEADER}
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems>
		<InputField name="InputWithPic" id="40">
			<DataPath>StrField</DataPath>
			<ChoiceButtonPicture>
				<xr:Abs>ChoiceButtonPicture.bmp</xr:Abs>
				<xr:LoadTransparent>true</xr:LoadTransparent>
			</ChoiceButtonPicture>
			<ContextMenu name="InputWithPicContextMenu" id="41"/>
			<ExtendedTooltip name="InputWithPicExtendedTooltip" id="42"/>
		</InputField>
	</ChildItems>
	<Attributes>
		<Attribute name="StrField" id="1">
			<Type>
				<v8:Type>xs:string</v8:Type>
				<v8:StringQualifiers>
					<v8:Length>10</v8:Length>
					<v8:AllowedLength>Variable</v8:AllowedLength>
				</v8:StringQualifiers>
			</Type>
		</Attribute>
	</Attributes>
</Form>"#
    );

    let compiled =
        compile_native_form_body_through(form_xml.as_bytes(), None, None, Some(&items_root))?;
    let exported_xml = export_form(&compiled, &BTreeMap::new(), &BTreeMap::new(), None)?;
    assert!(
        exported_xml.contains("<ChoiceButtonPicture>"),
        "expected <ChoiceButtonPicture> in exported XML:\n{exported_xml}"
    );
    assert!(
        exported_xml.contains("<xr:Abs>ChoiceButtonPicture.bmp</xr:Abs>"),
        "expected <xr:Abs>ChoiceButtonPicture.bmp</xr:Abs> in exported XML:\n{exported_xml}"
    );
    assert!(
        exported_xml.contains("<xr:LoadTransparent>true</xr:LoadTransparent>"),
        "expected <xr:LoadTransparent>true</xr:LoadTransparent> in exported XML:\n{exported_xml}"
    );

    let assets = extract_form_item_assets_from_text(&compiled);
    assert_eq!(assets.len(), 1);
    assert_eq!(assets[0].item_name, "InputWithPic");
    assert_eq!(assets[0].file_name, "ChoiceButtonPicture.bmp");
    assert_eq!(assets[0].content, expected_bmp);

    // Round-trip: compile from a fresh directory containing ONLY exported XML + extracted BMP.
    let rt_dir = std::env::temp_dir().join(format!(
        "ibcmd-rs-v010-choicebtn-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let rt_items = rt_dir.join("Items");
    let bmp_out = rt_items
        .join(&assets[0].item_name)
        .join(&assets[0].file_name);
    fs::create_dir_all(bmp_out.parent().expect("bmp parent"))?;
    fs::write(&bmp_out, &assets[0].content)?;

    let recompiled =
        compile_native_form_body_through(exported_xml.as_bytes(), None, None, Some(&rt_items))?;
    let _ = fs::remove_dir_all(&rt_dir);

    let reexported = export_form(&recompiled, &BTreeMap::new(), &BTreeMap::new(), None)?;
    assert_eq!(reexported, exported_xml);
    let rt_assets = extract_form_item_assets_from_text(&recompiled);
    assert_eq!(rt_assets.len(), 1);
    assert_eq!(rt_assets[0].content, expected_bmp);
    Ok(())
}

#[test]
fn choice_button_picture_missing_asset_file_is_refused() {
    let form_xml = format!(
        r#"{FORM_HEADER}
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems>
		<InputField name="InputWithPic" id="40">
			<DataPath>StrField</DataPath>
			<ChoiceButtonPicture>
				<xr:Abs>ChoiceButtonPicture.bmp</xr:Abs>
				<xr:LoadTransparent>true</xr:LoadTransparent>
			</ChoiceButtonPicture>
			<ContextMenu name="InputWithPicContextMenu" id="41"/>
			<ExtendedTooltip name="InputWithPicExtendedTooltip" id="42"/>
		</InputField>
	</ChildItems>
	<Attributes>
		<Attribute name="StrField" id="1">
			<Type><v8:Type>xs:string</v8:Type></Type>
		</Attribute>
	</Attributes>
</Form>"#
    );
    let empty_dir = std::env::temp_dir().join(format!(
        "ibcmd-rs-v010-missing-bmp-{}",
        uuid::Uuid::new_v4().simple()
    ));
    fs::create_dir_all(&empty_dir).expect("create empty dir");
    let err = compile_native_form_body_through(form_xml.as_bytes(), None, None, Some(&empty_dir))
        .expect_err("missing ChoiceButtonPicture.bmp must fail instead of silently dropping");
    let _ = fs::remove_dir_all(&empty_dir);
    assert!(
        err.to_string().contains("ChoiceButtonPicture"),
        "unexpected error: {err}"
    );
}

// ---------------------------------------------------------------------------
// Issue #1324: SettingsComposer.Settings.Selection 4 table standard commands
// ---------------------------------------------------------------------------

#[test]
fn settings_composer_selection_four_standard_commands_round_trip() -> Result<()> {
    let form_xml = format!(
        r#"{FORM_HEADER}
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems>
		<CommandBar name="MainCmdBar" id="20">
			<ExtendedTooltip name="MainCmdBarExtendedTooltip" id="21"/>
			<ChildItems>
				<Button name="BtnAddSelectedField" id="22">
					<Type>CommandBarButton</Type>
					<CommandName>Form.Item.SelectionPlain.StandardCommand.AddSelectedField</CommandName>
					<ExtendedTooltip name="BtnAddSelectedFieldExtendedTooltip" id="23"/>
				</Button>
				<Button name="BtnAddSelectedFieldGroup" id="24">
					<Type>CommandBarButton</Type>
					<CommandName>Form.Item.SelectionPlain.StandardCommand.AddSelectedFieldGroup</CommandName>
					<ExtendedTooltip name="BtnAddSelectedFieldGroupExtendedTooltip" id="25"/>
				</Button>
				<Button name="BtnGroupSelectedFields" id="26">
					<Type>CommandBarButton</Type>
					<CommandName>Form.Item.SelectionPlain.StandardCommand.GroupSelectedFields</CommandName>
					<ExtendedTooltip name="BtnGroupSelectedFieldsExtendedTooltip" id="27"/>
				</Button>
				<Button name="BtnUngroupSelectedFields" id="28">
					<Type>CommandBarButton</Type>
					<CommandName>Form.Item.SelectionPlain.StandardCommand.UngroupSelectedFields</CommandName>
					<ExtendedTooltip name="BtnUngroupSelectedFieldsExtendedTooltip" id="29"/>
				</Button>
			</ChildItems>
		</CommandBar>
		<Table name="SelectionPlain" id="1">
			<Representation>Tree</Representation>
			<Autofill>true</Autofill>
			<DataPath>Composer.Settings.Selection</DataPath>
			<ContextMenu name="SelectionPlainContextMenu" id="2"/>
			<AutoCommandBar name="SelectionPlainCommandBar" id="3"/>
			<ExtendedTooltip name="SelectionPlainExtendedTooltip" id="4"/>
{plain_additions}
		</Table>
		<Table name="SelectionExcluded" id="50">
			<Representation>Tree</Representation>
			<Autofill>true</Autofill>
			<DataPath>Composer.Settings.Selection</DataPath>
			<CommandSet>
				<ExcludedCommand>AddAutoSelectedField</ExcludedCommand>
				<ExcludedCommand>AddSelectedField</ExcludedCommand>
				<ExcludedCommand>AddSelectedFieldGroup</ExcludedCommand>
				<ExcludedCommand>GroupSelectedFields</ExcludedCommand>
				<ExcludedCommand>UngroupSelectedFields</ExcludedCommand>
			</CommandSet>
			<ContextMenu name="SelectionExcludedContextMenu" id="51"/>
			<AutoCommandBar name="SelectionExcludedCommandBar" id="52"/>
			<ExtendedTooltip name="SelectionExcludedExtendedTooltip" id="53"/>
{excluded_additions}
		</Table>
	</ChildItems>
	<Attributes>
		<Attribute name="Composer" id="1">
			<Type><v8:Type>dcsset:SettingsComposer</v8:Type></Type>
		</Attribute>
	</Attributes>
</Form>"#,
        plain_additions = table_additions("SelectionPlain", 5),
        excluded_additions = table_additions("SelectionExcluded", 54),
    );

    let compiled = compile_native_form_body_through(form_xml.as_bytes(), None, None, None)?;
    let parsed = parse_form_body_plain(&compiled)?;
    for uuid in [
        TABLE_ADD_SELECTED_FIELD_UUID,
        TABLE_ADD_SELECTED_FIELD_GROUP_UUID,
        TABLE_GROUP_SELECTED_FIELDS_UUID,
        TABLE_UNGROUP_SELECTED_FIELDS_UUID,
    ] {
        assert!(
            parsed.layout.contains(uuid),
            "expected measured UUID {uuid} in compiled layout"
        );
    }

    let exported = export_form(&compiled, &BTreeMap::new(), &BTreeMap::new(), None)?;
    for expected in [
        "<CommandName>Form.Item.SelectionPlain.StandardCommand.AddSelectedField</CommandName>",
        "<CommandName>Form.Item.SelectionPlain.StandardCommand.AddSelectedFieldGroup</CommandName>",
        "<CommandName>Form.Item.SelectionPlain.StandardCommand.GroupSelectedFields</CommandName>",
        "<CommandName>Form.Item.SelectionPlain.StandardCommand.UngroupSelectedFields</CommandName>",
        "<ExcludedCommand>AddAutoSelectedField</ExcludedCommand>",
        "<ExcludedCommand>AddSelectedField</ExcludedCommand>",
        "<ExcludedCommand>AddSelectedFieldGroup</ExcludedCommand>",
        "<ExcludedCommand>GroupSelectedFields</ExcludedCommand>",
        "<ExcludedCommand>UngroupSelectedFields</ExcludedCommand>",
    ] {
        assert!(
            exported.contains(expected),
            "expected {expected} in exported XML:\n{exported}"
        );
    }
    Ok(())
}

#[test]
fn settings_composer_selection_command_rejected_on_unrelated_table() {
    let form_xml = format!(
        r#"{FORM_HEADER}
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems>
		<Button name="BadBtn" id="10">
			<Type>UsualButton</Type>
			<CommandName>Form.Item.PlainTable.StandardCommand.AddSelectedField</CommandName>
			<ExtendedTooltip name="BadBtnTip" id="11"/>
		</Button>
		<Table name="PlainTable" id="1">
			<DataPath>Rows</DataPath>
			<ContextMenu name="PlainTableContextMenu" id="2"/>
			<AutoCommandBar name="PlainTableCommandBar" id="3"/>
			<ExtendedTooltip name="PlainTableExtendedTooltip" id="4"/>
		</Table>
	</ChildItems>
	<Attributes>
		<Attribute name="Rows" id="1">
			<Type><v8:Type>v8:ValueTable</v8:Type></Type>
		</Attribute>
	</Attributes>
</Form>"#
    );

    let err = compile_native_form_body_through(form_xml.as_bytes(), None, None, None)
        .expect_err("AddSelectedField must be rejected on an ordinary ValueTable");
    assert!(
        err.to_string().contains("AddSelectedField"),
        "unexpected error: {err}"
    );
}

// ---------------------------------------------------------------------------
// Issue #1330(a): CommandBar <ReadOnly>true</ReadOnly>
// ---------------------------------------------------------------------------

#[test]
fn command_bar_read_only_round_trips_in_native_order_and_omits_default() -> Result<()> {
    let form_xml = format!(
        r#"{FORM_HEADER}
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems>
		<CommandBar name="ReadOnlyBar" id="20">
			<Visible>false</Visible>
			<Enabled>false</Enabled>
			<ReadOnly>true</ReadOnly>
			<EnableContentChange>true</EnableContentChange>
			<Title>
				<v8:item>
					<v8:lang>en</v8:lang>
					<v8:content>BarTitle</v8:content>
				</v8:item>
			</Title>
			<HorizontalLocation>Right</HorizontalLocation>
			<ExtendedTooltip name="ReadOnlyBarExtendedTooltip" id="21"/>
		</CommandBar>
		<CommandBar name="DefaultBar" id="30">
			<ExtendedTooltip name="DefaultBarExtendedTooltip" id="31"/>
		</CommandBar>
	</ChildItems>
	<Attributes/>
</Form>"#
    );

    let compiled = compile_native_form_body_through(form_xml.as_bytes(), None, None, None)?;
    let exported = export_form(&compiled, &BTreeMap::new(), &BTreeMap::new(), None)?;

    assert_eq!(
        exported.matches("<ReadOnly>true</ReadOnly>").count(),
        1,
        "ReadOnly must be emitted exactly once (for ReadOnlyBar only):\n{exported}"
    );
    let enabled_pos = exported.find("<Enabled>false</Enabled>").expect("Enabled");
    let read_only_pos = exported
        .find("<ReadOnly>true</ReadOnly>")
        .expect("ReadOnly");
    let content_pos = exported
        .find("<EnableContentChange>true</EnableContentChange>")
        .expect("EnableContentChange");
    assert!(
        enabled_pos < read_only_pos && read_only_pos < content_pos,
        "ReadOnly must sit between Enabled and EnableContentChange:\n{exported}"
    );

    // Second round-trip stays byte-identical.
    let recompiled = compile_native_form_body_through(exported.as_bytes(), None, None, None)?;
    let reexported = export_form(&recompiled, &BTreeMap::new(), &BTreeMap::new(), None)?;
    assert_eq!(reexported, exported);
    Ok(())
}

// ---------------------------------------------------------------------------
// Issue #1330(b): AdditionalColumns <UseAlways>
// ---------------------------------------------------------------------------

#[test]
fn additional_column_use_always_round_trips() -> Result<()> {
    let dp_type_id = "20000000-0000-4000-8000-000000000002";
    let ts_uuid = "20000000-0000-4000-8000-000000000010";
    let col_a_uuid = "20000000-0000-4000-8000-000000000015";

    let mut source = StubMetadataSource::default();
    source.type_ids.insert(
        "cfg:DataProcessorObject.ProbeDP".to_string(),
        dp_type_id.to_string(),
    );
    source.ref_uuids.insert(
        "DataProcessor.ProbeDP".to_string(),
        "20000000-0000-4000-8000-000000000001".to_string(),
    );
    source.objects.insert(
        "DataProcessor.ProbeDP".to_string(),
        Arc::new(ConfigurationObject {
            uuid: "20000000-0000-4000-8000-000000000001".to_string(),
            class: "DataProcessor".to_string(),
            fields: BTreeMap::from([(
                "Items".to_string(),
                vec![ConfigurationField {
                    uuid: ts_uuid.to_string(),
                    tag: "TabularSection".to_string(),
                    types: Vec::new(),
                }],
            )]),
            sections: BTreeMap::from([(
                "Items".to_string(),
                BTreeMap::from([(
                    "ColA".to_string(),
                    vec![ConfigurationField {
                        uuid: col_a_uuid.to_string(),
                        tag: "Attribute".to_string(),
                        types: vec!["xs:string".to_string()],
                    }],
                )]),
            )]),
            ..ConfigurationObject::default()
        }),
    );

    let type_index = BTreeMap::from([(
        dp_type_id.to_string(),
        "cfg:DataProcessorObject.ProbeDP".to_string(),
    )]);
    let object_refs = BTreeMap::from([
        (
            "20000000-0000-4000-8000-000000000001".to_string(),
            "DataProcessor.ProbeDP".to_string(),
        ),
        (
            ts_uuid.to_string(),
            "DataProcessor.ProbeDP.TabularSection.Items".to_string(),
        ),
        (
            col_a_uuid.to_string(),
            "DataProcessor.ProbeDP.TabularSection.Items.Attribute.ColA".to_string(),
        ),
    ]);

    let form_xml = format!(
        r#"{FORM_HEADER}
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems/>
	<Attributes>
		<Attribute name="Object" id="1">
			<Type><v8:Type>cfg:DataProcessorObject.ProbeDP</v8:Type></Type>
			<MainAttribute>true</MainAttribute>
			<UseAlways>
				<Field>Object.Items.ExtraCol</Field>
			</UseAlways>
			<Columns>
				<AdditionalColumns table="Object.Items">
					<Column name="ExtraCol" id="35">
						<Title>
							<v8:item>
								<v8:lang>en</v8:lang>
								<v8:content>Extra</v8:content>
							</v8:item>
						</Title>
						<Type>
							<v8:Type>xs:string</v8:Type>
							<v8:StringQualifiers>
								<v8:Length>10</v8:Length>
								<v8:AllowedLength>Variable</v8:AllowedLength>
							</v8:StringQualifiers>
						</Type>
					</Column>
				</AdditionalColumns>
			</Columns>
		</Attribute>
		<Attribute name="PlainAttr" id="2">
			<Type><v8:Type>xs:string</v8:Type></Type>
		</Attribute>
	</Attributes>
</Form>"#
    );

    let compiled =
        compile_native_form_body_through(form_xml.as_bytes(), None, Some(&source), None)?;
    assert!(
        compiled.contains("{35,5bdad865-f2c5-434b-8041-ba4aad3b6687}"),
        "expected additional-column UseAlways binding token in compiled body"
    );

    let exported = export_form(&compiled, &type_index, &object_refs, None)?;
    assert!(
        exported.contains(
            "<UseAlways>\r\n\t\t\t\t<Field>Object.Items.ExtraCol</Field>\r\n\t\t\t</UseAlways>"
        ),
        "expected <UseAlways><Field>Object.Items.ExtraCol</Field></UseAlways> in exported XML:\n{exported}"
    );
    assert_eq!(
        exported.matches("<UseAlways>").count(),
        1,
        "attribute without UseAlways must not emit one:\n{exported}"
    );

    // Round-trip re-compilation preserves it identically.
    let recompiled =
        compile_native_form_body_through(exported.as_bytes(), None, Some(&source), None)?;
    let reexported = export_form(&recompiled, &type_index, &object_refs, None)?;
    assert_eq!(reexported, exported);
    Ok(())
}

// ---------------------------------------------------------------------------
// Issue #1330(c): SearchControlAddition <Width>
// ---------------------------------------------------------------------------

#[test]
fn search_control_addition_width_round_trips_and_omits_zero_default() -> Result<()> {
    let form_xml = format!(
        r#"{FORM_HEADER}
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems>
		<Table name="ItemsTable" id="1">
			<DataPath>Rows</DataPath>
			<ContextMenu name="ItemsTableContextMenu" id="2"/>
			<AutoCommandBar name="ItemsTableCommandBar" id="3"/>
			<ExtendedTooltip name="ItemsTableExtendedTooltip" id="4"/>
			<SearchStringAddition name="ItemsTableSearchString" id="5">
				<AdditionSource>
					<Item>ItemsTable</Item>
					<Type>SearchStringRepresentation</Type>
				</AdditionSource>
				<ContextMenu name="ItemsTableSearchStringContextMenu" id="6"/>
				<ExtendedTooltip name="ItemsTableSearchStringExtendedTooltip" id="7"/>
			</SearchStringAddition>
			<ViewStatusAddition name="ItemsTableViewStatus" id="8">
				<AdditionSource>
					<Item>ItemsTable</Item>
					<Type>ViewStatusRepresentation</Type>
				</AdditionSource>
				<ContextMenu name="ItemsTableViewStatusContextMenu" id="9"/>
				<ExtendedTooltip name="ItemsTableViewStatusExtendedTooltip" id="10"/>
			</ViewStatusAddition>
			<SearchControlAddition name="ItemsTableSearchControl" id="11">
				<ToolTipRepresentation>Button</ToolTipRepresentation>
				<AdditionSource>
					<Item>ItemsTable</Item>
					<Type>SearchControl</Type>
				</AdditionSource>
				<Width>8</Width>
				<AutoMaxWidth>false</AutoMaxWidth>
				<ContextMenu name="ItemsTableSearchControlContextMenu" id="12"/>
				<ExtendedTooltip name="ItemsTableSearchControlExtendedTooltip" id="13"/>
			</SearchControlAddition>
		</Table>
		<Table name="DefaultTable" id="20">
			<DataPath>Rows</DataPath>
			<ContextMenu name="DefaultTableContextMenu" id="21"/>
			<AutoCommandBar name="DefaultTableCommandBar" id="22"/>
			<ExtendedTooltip name="DefaultTableExtendedTooltip" id="23"/>
{default_additions}
		</Table>
	</ChildItems>
	<Attributes>
		<Attribute name="Rows" id="1">
			<Type><v8:Type>v8:ValueTable</v8:Type></Type>
		</Attribute>
	</Attributes>
</Form>"#,
        default_additions = table_additions("DefaultTable", 24),
    );

    let compiled = compile_native_form_body_through(form_xml.as_bytes(), None, None, None)?;
    assert!(
        compiled.contains("{1,8,{3,4,{0}},{3,4,{0}},{3,4,{0}},{7,3,0,1,100},{0,1,0},0,0,0,2}"),
        "expected SearchControlAddition payload slot 1 = 8 and slot 7 = 0"
    );

    let exported = export_form(&compiled, &BTreeMap::new(), &BTreeMap::new(), None)?;
    assert_eq!(
        exported.matches("<Width>8</Width>").count(),
        1,
        "Width must be emitted only for ItemsTableSearchControl:\n{exported}"
    );
    let width_pos = exported.find("<Width>8</Width>").expect("Width");
    let auto_max_pos = exported
        .find("<AutoMaxWidth>false</AutoMaxWidth>")
        .expect("AutoMaxWidth");
    assert!(
        width_pos < auto_max_pos,
        "<Width> must precede <AutoMaxWidth> on SearchControlAddition:\n{exported}"
    );

    let recompiled = compile_native_form_body_through(exported.as_bytes(), None, None, None)?;
    let reexported = export_form(&recompiled, &BTreeMap::new(), &BTreeMap::new(), None)?;
    assert_eq!(reexported, exported);
    Ok(())
}

// ---------------------------------------------------------------------------
// Issue #1330(d): InformationRegister list form root CommandSet FindByCurrentValue
// ---------------------------------------------------------------------------

#[test]
fn main_table_less_dynamic_list_root_command_set_preserves_find_by_current_value() -> Result<()> {
    // Also verify the table-scoped FindByCurrentValue UUID is recognized at root.
    assert_eq!(
        form_root_table_excluded_command_name("714d44cc-63da-4431-b33a-428e398d2a08"),
        Some("FindByCurrentValue")
    );

    let form_xml = format!(
        r#"{FORM_HEADER}
	<CommandSet>
		<ExcludedCommand>CancelSearch</ExcludedCommand>
		<ExcludedCommand>Find</ExcludedCommand>
		<ExcludedCommand>FindByCurrentValue</ExcludedCommand>
		<ExcludedCommand>ListSettings</ExcludedCommand>
		<ExcludedCommand>LoadDynamicListSettings</ExcludedCommand>
		<ExcludedCommand>OutputList</ExcludedCommand>
		<ExcludedCommand>Refresh</ExcludedCommand>
		<ExcludedCommand>SaveDynamicListSettings</ExcludedCommand>
	</CommandSet>
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems>
		<Table name="List" id="1">
			<Representation>List</Representation>
			<DefaultItem>true</DefaultItem>
			<DataPath>List</DataPath>
			<ContextMenu name="ListContextMenu" id="2"/>
			<AutoCommandBar name="ListCommandBar" id="3"/>
			<ExtendedTooltip name="ListExtendedTooltip" id="4"/>
{additions}
		</Table>
	</ChildItems>
	<Attributes>
		<Attribute name="List" id="1">
			<Type><v8:Type>cfg:DynamicList</v8:Type></Type>
			<MainAttribute>true</MainAttribute>
			<Settings xsi:type="DynamicList">
				<ManualQuery>true</ManualQuery>
				<DynamicDataRead>true</DynamicDataRead>
				<QueryText>SELECT ProbeReg.Dim1 AS Dim1 FROM InformationRegister.ProbeReg AS ProbeReg</QueryText>
				<ListSettings/>
			</Settings>
		</Attribute>
	</Attributes>
</Form>"#,
        additions = table_additions("List", 5),
    );

    let compiled = compile_native_form_body_through(form_xml.as_bytes(), None, None, None)?;
    assert!(
        compiled.contains("b520ca45-d8db-4982-b128-bb42a6afd911"),
        "expected root FindByCurrentValue UUID in compiled layout"
    );

    let exported = export_form(&compiled, &BTreeMap::new(), &BTreeMap::new(), None)?;
    assert!(
        exported.contains("<ExcludedCommand>FindByCurrentValue</ExcludedCommand>"),
        "FindByCurrentValue must not be dropped from main-table-less DynamicList root CommandSet:\n{exported}"
    );
    // Negative check: hierarchy view commands remain withheld when a dynamic list
    // declares no MainTable (injecting HierarchicalList UUID directly in the binary).
    let with_hierarchy = compiled.replace("{8,", "{9,05d5e1de-c534-4209-9d0a-1a92a2576b4b,");
    let exported_with_hierarchy =
        export_form(&with_hierarchy, &BTreeMap::new(), &BTreeMap::new(), None)?;
    assert!(
        !exported_with_hierarchy.contains("<ExcludedCommand>HierarchicalList</ExcludedCommand>"),
        "HierarchicalList must still be withheld on a main-table-less DynamicList:\n{exported_with_hierarchy}"
    );
    assert!(
        exported_with_hierarchy.contains("<ExcludedCommand>FindByCurrentValue</ExcludedCommand>"),
        "FindByCurrentValue must stay present alongside withheld hierarchy commands"
    );
    Ok(())
}

#[test]
fn localized_manual_projection_requires_russian_script() -> Result<()> {
    let xml = format!(
        r#"{FORM_HEADER}<AutoCommandBar name="Bar" id="-1"/>
        <Attributes><Attribute name="Rows" id="1">
            <Type><v8:Type>cfg:DynamicList</v8:Type></Type>
            <UseAlways><Field>Rows.Номер</Field></UseAlways>
            <Settings xsi:type="DynamicList">
                <ManualQuery>true</ManualQuery><DynamicDataRead>true</DynamicDataRead>
                <MainTable>Document.Probe</MainTable>
                <QueryText>ВЫБРАТЬ T.Ссылка, T.ПометкаУдаления, T.Номер, T.Дата, T.Проведен ИЗ Документ.Probe КАК T</QueryText>
                <ListSettings/>
            </Settings>
        </Attribute></Attributes></Form>"#
    );
    for (script, id) in [("Russian", 2), ("English", 1)] {
        let mut source = StubMetadataSource::default();
        source.ref_uuids.insert(
            "Document.Probe".into(),
            "40000000-0000-4000-8000-000000000001".into(),
        );
        source.files.insert(
            "Configuration.xml".into(),
            format!(
                "<MetaDataObject><Configuration><Properties><ScriptVariant>{script}</ScriptVariant>\
                </Properties></Configuration></MetaDataObject>"
            )
            .into_bytes(),
        );
        source.files.insert(
            "Documents/Probe.xml".into(),
            b"<MetaDataObject><Document><Properties><Name>Probe</Name></Properties></Document></MetaDataObject>".to_vec(),
        );
        let body = compile_native_form_body_through(xml.as_bytes(), None, Some(&source), None)?;
        assert!(body.contains(&format!(r#""FieldsMapItemId0",{{"N",{id}}}"#)));
        assert!(body.contains(&format!(r#""ReqMapFieldId0",{{"N",{id}}}"#)));
    }
    Ok(())
}

#[test]
fn automatic_lists_share_a_refused_common_attribute_index() -> Result<()> {
    let mut source = StubMetadataSource::default();
    source.ref_uuids.insert(
        "Document.Probe".into(),
        "40000000-0000-4000-8000-000000000001".into(),
    );
    let config = Path::new("Configuration.xml");
    let common = Path::new("CommonAttributes/Region.xml");
    source.files.insert(
        config.into(),
        b"<MetaDataObject><Configuration><Properties><ScriptVariant>Russian</ScriptVariant>\
        </Properties><ChildObjects><CommonAttribute>Region</CommonAttribute></ChildObjects>\
        </Configuration></MetaDataObject>"
            .to_vec(),
    );
    source.files.insert(
        common.into(),
        b"<MetaDataObject><CommonAttribute><Properties><Name>Region</Name><AutoUse>Use</AutoUse>\
        <DataSeparation>DontUse</DataSeparation><SeparatedDataUse>Independently</SeparatedDataUse>\
        </Properties></CommonAttribute></MetaDataObject>"
            .to_vec(),
    );
    source.files.insert(
        "Documents/Probe.xml".into(),
        b"<MetaDataObject><Document><Properties><Name>Probe</Name><NumberLength>9</NumberLength>\
        </Properties><ChildObjects/></Document></MetaDataObject>"
            .to_vec(),
    );
    let xml = format!(
        r#"{FORM_HEADER}<AutoCommandBar name="Bar" id="-1"/>
        <Attributes><Attribute name="Rows" id="1">
            <Type><v8:Type>cfg:DynamicList</v8:Type></Type>
            <Settings xsi:type="DynamicList">
                <ManualQuery>false</ManualQuery><DynamicDataRead>true</DynamicDataRead>
                <MainTable>Document.Probe</MainTable><ListSettings/>
            </Settings>
        </Attribute></Attributes></Form>"#
    );
    let compile = || compile_native_form_body_through(xml.as_bytes(), None, Some(&source), None);
    assert_eq!(compile()?, compile()?);
    let reads = source.reads.lock().unwrap();
    assert_eq!(reads[config], 1);
    assert_eq!(reads[common], 1);
    Ok(())
}

#[test]
fn automatic_register_list_marks_only_missing_fields_with_an_indexed_base() -> Result<()> {
    use ibcmd_form_body::FormObjectRefIndex;
    use ibcmd_form_body::form_body::{FormExtensionExport, form_body_module_text_bytes};

    let id = "40000000-0000-4000-8000-000000000001";
    let register = "InformationRegister.Log";
    let mut source = StubMetadataSource::default();
    source.ref_uuids.insert(register.into(), id.into());
    let refs = BTreeMap::from([
        (id.to_owned(), register.to_owned()),
        (
            "40000000-0000-4000-8000-000000000002".into(),
            format!("{register}.Dimension.ActiveKey"),
        ),
    ]);
    let xml = format!(
        r#"{FORM_HEADER}
    <AutoCommandBar name="FormCommandBar" id="-1"/>
    <ChildItems>
        <Table name="List" id="1">
            <DataPath>List</DataPath>
            <ContextMenu name="ListContextMenu" id="2"/>
            <AutoCommandBar name="ListCommandBar" id="3"/>
            <ExtendedTooltip name="ListExtendedTooltip" id="4"/>
{additions}
            <ChildItems>
                <LabelField name="Key" id="14">
                    <DataPath>List.ActiveKey</DataPath>
                    <ContextMenu name="KeyContextMenu" id="15"/>
                    <ExtendedTooltip name="KeyExtendedTooltip" id="16"/>
                </LabelField>
                <LabelField name="Missing" id="17">
                    <DataPath>~List.OldKey</DataPath>
                    <ContextMenu name="MissingContextMenu" id="18"/>
                    <ExtendedTooltip name="MissingExtendedTooltip" id="19"/>
                </LabelField>
                <LabelField name="Date" id="20">
                    <DataPath>List.Period</DataPath>
                    <ContextMenu name="DateContextMenu" id="21"/>
                    <ExtendedTooltip name="DateExtendedTooltip" id="22"/>
                </LabelField>
            </ChildItems>
        </Table>
    </ChildItems>
    <Attributes>
        <Attribute name="List" id="1">
            <Type><v8:Type>cfg:DynamicList</v8:Type></Type>
            <MainAttribute>true</MainAttribute>
            <Settings xsi:type="DynamicList">
                <ManualQuery>false</ManualQuery>
                <DynamicDataRead>true</DynamicDataRead>
                <MainTable>{register}</MainTable>
                <ListSettings/>
            </Settings>
        </Attribute>
    </Attributes>
</Form>"#,
        additions = table_additions("List", 5),
    );
    let module = b"\xEF\xBB\xBF// Form module\r\n";
    let compiled =
        compile_native_form_body_through(xml.as_bytes(), Some(module), Some(&source), None)?;
    let parsed = parse_form_body_plain(&compiled)?;
    assert_eq!(
        form_body_module_text_bytes(&parsed).as_deref(),
        Some(&module[..])
    );
    for (table, path, periodical, period_path) in [
        (register, "~List.OldKey", Some(true), "List.Period"),
        (register, "~List.OldKey", None, "List.Period"),
        // For an unresolved standard field the platform spells both aliases.
        (
            register,
            "~List.OldKey",
            Some(false),
            "~List.Period~List.Период",
        ),
        (
            "InformationRegister.Other",
            "List.OldKey",
            None,
            "List.Period",
        ),
    ] {
        let index = FormObjectRefIndex::new(&refs).with_inherited_tables([table.to_owned()].into());
        let mut declarations = MetadataFieldDeclarationIndex::default();
        declarations.tables.insert(
            register.into(),
            ibcmd_form_body::MetadataTableStandardAttributes {
                periodical,
                ..Default::default()
            },
        );
        let exported = extract_form_body_xml_from_body_timed(
            &parsed,
            &FormParseContext::new(
                &Default::default(),
                &Default::default(),
                &Default::default(),
                &refs,
                &Default::default(),
                &Default::default(),
                &Default::default(),
                None,
                Some(FormExtensionExport {
                    extended_compatibility_mode: None,
                }),
            )
            .with_object_ref_index(&index)
            .with_metadata_field_declarations(&declarations),
            None,
        )
        .ok_or_else(|| anyhow!("expected dynamic list to export cleanly"))?;
        assert!(
            exported.contains("<DataPath>List.ActiveKey</DataPath>"),
            "{exported}"
        );
        assert!(
            exported.contains(&format!("<DataPath>{path}</DataPath>")),
            "{exported}"
        );
        assert!(
            exported.contains(&format!("<DataPath>{period_path}</DataPath>")),
            "{exported}"
        );
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Issue #1331: ManualQuery=true DynamicList ~ DataPath must not emit shadowing entry
// ---------------------------------------------------------------------------

#[test]
fn manual_query_dynamic_list_marked_path_does_not_emit_shadowing_claim_only_entry() -> Result<()> {
    let cat_uuid = "40000000-0000-4000-8000-000000000001";
    let field1_uuid = "40000000-0000-4000-8000-000000000010";
    let field2_uuid = "40000000-0000-4000-8000-000000000011";

    let mut source = StubMetadataSource::default();
    source
        .ref_uuids
        .insert("Catalog.ProbeCat".to_string(), cat_uuid.to_string());

    let object_refs = BTreeMap::from([
        (cat_uuid.to_string(), "Catalog.ProbeCat".to_string()),
        (
            field1_uuid.to_string(),
            "Catalog.ProbeCat.Attribute.Field1".to_string(),
        ),
        (
            field2_uuid.to_string(),
            "Catalog.ProbeCat.Attribute.Field2".to_string(),
        ),
    ]);

    let form_xml = format!(
        r#"{FORM_HEADER}
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems>
		<Table name="List" id="1">
			<Representation>List</Representation>
			<DefaultItem>true</DefaultItem>
			<DataPath>List</DataPath>
			<ContextMenu name="ListContextMenu" id="2"/>
			<AutoCommandBar name="ListCommandBar" id="3"/>
			<ExtendedTooltip name="ListExtendedTooltip" id="4"/>
{additions}
			<ChildItems>
				<InputField name="F1" id="14">
					<DataPath>List.Field1</DataPath>
					<ContextMenu name="F1ContextMenu" id="15"/>
					<ExtendedTooltip name="F1ExtendedTooltip" id="16"/>
				</InputField>
				<InputField name="F2" id="17">
					<DataPath>~List.Field2</DataPath>
					<ContextMenu name="F2ContextMenu" id="18"/>
					<ExtendedTooltip name="F2ExtendedTooltip" id="19"/>
				</InputField>
				<InputField name="FMissing" id="20">
					<DataPath>~List.NoSuchField</DataPath>
					<ContextMenu name="FMissingContextMenu" id="21"/>
					<ExtendedTooltip name="FMissingExtendedTooltip" id="22"/>
				</InputField>
			</ChildItems>
		</Table>
	</ChildItems>
	<Attributes>
		<Attribute name="List" id="1">
			<Type><v8:Type>cfg:DynamicList</v8:Type></Type>
			<MainAttribute>true</MainAttribute>
			<Settings xsi:type="DynamicList">
				<ManualQuery>true</ManualQuery>
				<DynamicDataRead>true</DynamicDataRead>
				<QueryText>SELECT
	ProbeCat.Ref AS Ref,
	ProbeCat.Field1 AS Field1,
	ProbeCat.Field2 AS Field2
FROM
	Catalog.ProbeCat AS ProbeCat</QueryText>
				<MainTable>Catalog.ProbeCat</MainTable>
				<ListSettings/>
			</Settings>
		</Attribute>
	</Attributes>
</Form>"#,
        additions = table_additions("List", 5),
    );

    let compiled =
        compile_native_form_body_through(form_xml.as_bytes(), None, Some(&source), None)?;

    // Must emit exactly ONE FieldsMapItemName for Field2 and ONE for NoSuchField
    // (no shadowing claim-only duplicate entry!).
    assert_eq!(
        compiled.matches(r#"{"S","Field2"}"#).count(),
        2, // once in FieldsMapItemName, once in FiledsMapItemName
        "Field2 must have a single map entry (no claim-only shadow):\n{compiled}"
    );
    assert_eq!(
        compiled.matches(r#"{"S","NoSuchField"}"#).count(),
        2,
        "NoSuchField must have a single map entry:\n{compiled}"
    );

    let exported = export_form(&compiled, &BTreeMap::new(), &object_refs, None)?;
    assert!(
        exported.contains("<DataPath>List.Field1</DataPath>"),
        "expected plain List.Field1:\n{exported}"
    );
    assert!(
        exported.contains("<DataPath>List.Field2</DataPath>"),
        "valid manual-query field must resolve as List.Field2 without ~:\n{exported}"
    );
    assert!(
        exported.contains("<DataPath>~List.NoSuchField</DataPath>"),
        "genuinely missing manual-query field must keep ~List.NoSuchField:\n{exported}"
    );
    Ok(())
}

#[test]
fn manual_query_star_select_resolves_case_insensitive_alias_and_common_attribute() -> Result<()> {
    let cat_uuid = "40000000-0000-4000-8000-000000000001";
    let field1_uuid = "40000000-0000-4000-8000-000000000010";
    let common_uuid = "40000000-0000-4000-8000-000000000099";

    let mut source = StubMetadataSource::default();
    source
        .ref_uuids
        .insert("Catalog.ProbeCat".to_string(), cat_uuid.to_string());

    let object_refs = BTreeMap::from([
        (cat_uuid.to_string(), "Catalog.ProbeCat".to_string()),
        (
            field1_uuid.to_string(),
            "Catalog.ProbeCat.Attribute.Field1".to_string(),
        ),
        (
            common_uuid.to_string(),
            "CommonAttribute.SharedTag".to_string(),
        ),
    ]);
    let mut declarations = MetadataFieldDeclarationIndex::default();
    declarations.common_attributes.insert(
        "SharedTag".to_string(),
        MetadataCommonAttributeContent {
            auto_use: true,
            content: BTreeMap::new(),
        },
    );

    let form_xml = format!(
        r#"{FORM_HEADER}
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems>
		<Table name="List" id="1">
			<Representation>List</Representation>
			<DefaultItem>true</DefaultItem>
			<DataPath>List</DataPath>
			<ContextMenu name="ListContextMenu" id="2"/>
			<AutoCommandBar name="ListCommandBar" id="3"/>
			<ExtendedTooltip name="ListExtendedTooltip" id="4"/>
{additions}
			<ChildItems>
				<InputField name="F1" id="14">
					<DataPath>List.Field1</DataPath>
					<ContextMenu name="F1ContextMenu" id="15"/>
					<ExtendedTooltip name="F1ExtendedTooltip" id="16"/>
				</InputField>
				<InputField name="FTag" id="17">
					<DataPath>List.SharedTag</DataPath>
					<ContextMenu name="FTagContextMenu" id="18"/>
					<ExtendedTooltip name="FTagExtendedTooltip" id="19"/>
				</InputField>
			</ChildItems>
		</Table>
	</ChildItems>
	<Attributes>
		<Attribute name="List" id="1">
			<Type><v8:Type>cfg:DynamicList</v8:Type></Type>
			<MainAttribute>true</MainAttribute>
			<Settings xsi:type="DynamicList">
				<ManualQuery>true</ManualQuery>
				<DynamicDataRead>true</DynamicDataRead>
				<QueryText>SELECT
	probecat.*
FROM
	Catalog.ProbeCat AS ProbeCat</QueryText>
				<MainTable>Catalog.ProbeCat</MainTable>
				<ListSettings/>
			</Settings>
		</Attribute>
	</Attributes>
</Form>"#,
        additions = table_additions("List", 5),
    );

    let compiled =
        compile_native_form_body_through(form_xml.as_bytes(), None, Some(&source), None)?;
    let exported = export_form(
        &compiled,
        &BTreeMap::new(),
        &object_refs,
        Some(&declarations),
    )?;
    assert!(
        exported.contains("<DataPath>List.Field1</DataPath>"),
        "star-selected attribute with case-different alias must not get ~:\n{exported}"
    );
    assert!(
        exported.contains("<DataPath>List.SharedTag</DataPath>"),
        "star-selected common attribute must not get ~:\n{exported}"
    );
    Ok(())
}

#[test]
fn manual_query_dynamic_list_preserves_explicitly_shadowed_duplicate_path() -> Result<()> {
    let cat_uuid = "40000000-0000-4000-8000-000000000001";
    let mut source = StubMetadataSource::default();
    source
        .ref_uuids
        .insert("Catalog.ProbeCat".to_string(), cat_uuid.to_string());
    let object_refs = BTreeMap::from([(cat_uuid.to_string(), "Catalog.ProbeCat".to_string())]);

    let form_xml = format!(
        r#"{FORM_HEADER}
	<AutoCommandBar name="FormCommandBar" id="-1"/>
	<ChildItems>
		<Table name="List" id="1">
			<Representation>List</Representation>
			<DefaultItem>true</DefaultItem>
			<DataPath>List</DataPath>
			<ContextMenu name="ListContextMenu" id="2"/>
			<AutoCommandBar name="ListCommandBar" id="3"/>
			<ExtendedTooltip name="ListExtendedTooltip" id="4"/>
{additions}
			<ChildItems>
				<InputField name="F1" id="14">
					<DataPath>List.Field1</DataPath>
					<ContextMenu name="F1ContextMenu" id="15"/>
					<ExtendedTooltip name="F1ExtendedTooltip" id="16"/>
				</InputField>
				<InputField name="F1Shadow" id="17">
					<DataPath>~List.Field1</DataPath>
					<ContextMenu name="F1ShadowContextMenu" id="18"/>
					<ExtendedTooltip name="F1ShadowExtendedTooltip" id="19"/>
				</InputField>
			</ChildItems>
		</Table>
	</ChildItems>
	<Attributes>
		<Attribute name="List" id="1">
			<Type><v8:Type>cfg:DynamicList</v8:Type></Type>
			<MainAttribute>true</MainAttribute>
			<Settings xsi:type="DynamicList">
				<ManualQuery>true</ManualQuery>
				<DynamicDataRead>true</DynamicDataRead>
				<QueryText>SELECT ProbeCat.Field1 AS Field1 FROM Catalog.ProbeCat AS ProbeCat</QueryText>
				<MainTable>Catalog.ProbeCat</MainTable>
				<ListSettings/>
			</Settings>
		</Attribute>
	</Attributes>
</Form>"#,
        additions = table_additions("List", 5),
    );

    let compiled =
        compile_native_form_body_through(form_xml.as_bytes(), None, Some(&source), None)?;
    let exported = export_form(&compiled, &BTreeMap::new(), &object_refs, None)?;
    assert!(
        exported.contains("<DataPath>List.Field1</DataPath>"),
        "plain Field1 must stay plain:\n{exported}"
    );
    assert!(
        exported.contains("<DataPath>~List.Field1</DataPath>"),
        "explicitly duplicated ~List.Field1 beside List.Field1 must stay shadowed:\n{exported}"
    );
    Ok(())
}

// The source-only template is a compatibility contract, independent of
// the defaults a platform import might generate for omitted services.
mod compact_forms {
    use anyhow::Result;
    use ibcmd_form_writer::{
        pack_form_body_blob_from_form_xml_base_free_through, parse_form_body_blob,
    };

    const BAR: &str = r#"<AutoCommandBar name="Bar" id="-1"/>"#;
    const MODULE: &str = "Procedure BootstrapProbe()\nEndProcedure\n";

    fn xml(version: &str, content: &str) -> String {
        if content.is_empty() {
            return format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{version}"/>"#
            );
        }
        let header = super::FORM_HEADER.replace("2.20", version);
        format!("{header}{content}</Form>")
    }

    fn pack(version: &str, content: &str) -> Result<Vec<u8>> {
        let xml = xml(version, content);
        Ok(pack_form_body_blob_from_form_xml_base_free_through(
            xml.as_bytes(),
            Some(MODULE.as_bytes()),
            None,
        )?
        .blob)
    }

    #[test]
    fn empty_form_matches_the_original_four_section_body() -> Result<()> {
        let plain = concat!(
            "\u{feff}{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,",
            "1,{0},0,0,1,1,0,0,0,0,{0},{0},0,0,",
            "\"\",\"\",0,1,\"\",2,0,0,0,0,0,3,3,0,0,2,100,1,1,0,0,0,{50,0},1},",
            "\"Procedure BootstrapProbe()\nEndProcedure\n\",{0},{0,0},{0,0},{0}}"
        );
        let expected = ibcmd_module_blob::deflate_raw(plain.as_bytes())?;
        for version in ["2.20", "2.21", "2.22"] {
            assert_eq!(pack(version, "")?, expected, "{version}");
        }
        Ok(())
    }

    #[test]
    fn missing_services_keep_the_source_template_bytes() -> Result<()> {
        let menu = r#"<ContextMenu name="Menu" id="2"/>"#;
        let bar = r#"<AutoCommandBar name="Commands" id="3"/>"#;
        let mut cases = vec![
            "<ReadOnly>true</ReadOnly>".to_owned(),
            r#"<Events><Event name="OnOpen">BootstrapProbe</Event></Events>"#.to_owned(),
            format!(
                r#"{BAR}<ChildItems><Button name="Probe" id="1"><DefaultButton>true</DefaultButton></Button></ChildItems>"#
            ),
            format!(
                r#"{BAR}<ChildItems><InputField name="Probe" id="1"><Width>20</Width></InputField></ChildItems>"#
            ),
            format!(
                r#"{BAR}<Attributes><Attribute name="Rows" id="1"><Type><v8:Type>cfg:DynamicList</v8:Type></Type></Attribute></Attributes>"#
            ),
        ];
        for (id, services) in [
            ("1", String::new()),
            ("1", menu.to_owned()),
            ("0", format!("{menu}{bar}")),
            ("1", format!("{menu}{bar}")),
        ] {
            cases.push(format!(
                r#"{BAR}<ChildItems><Table name="Rows" id="{id}">{services}</Table></ChildItems>"#
            ));
        }
        for tag in [
            "InputField",
            "LabelField",
            "CheckBoxField",
            "TextDocumentField",
            "Button",
            "PictureDecoration",
            "Table",
        ] {
            cases.push(format!(
                r#"{BAR}<ChildItems><{tag} name="Probe" id="1"/></ChildItems>"#
            ));
        }
        for content in cases {
            let expected = pack("2.20", &content)?;
            let parsed = parse_form_body_blob(&expected)?;
            assert!(parsed.layout.starts_with("{50,"));
            assert_eq!(parsed.trailing_fields, 4);
            assert_eq!(parsed.module_text, MODULE);
            for version in ["2.21", "2.22"] {
                let blockers = ibcmd_form_writer::form_body_base_free_blockers_with_resolver(
                    xml(version, &content).as_bytes(),
                    true,
                    0,
                    false,
                )?;
                assert!(blockers.is_empty(), "{version} {content} {blockers:?}");
                assert_eq!(pack(version, &content)?, expected, "{version} {content}");
            }
        }
        Ok(())
    }

    #[test]
    fn explicit_menus_with_no_tooltip_need_a_slot_in_222() -> Result<()> {
        for tag in ["InputField", "PictureDecoration"] {
            let content = format!(
                r#"{BAR}<ChildItems><{tag} name="Probe" id="1"><ContextMenu name="Menu" id="2"/></{tag}></ChildItems>"#
            );
            assert_eq!(pack("2.21", &content)?, pack("2.20", &content)?);
            assert!(pack("2.22", &content).is_err(), "{tag}");
        }
        Ok(())
    }

    #[test]
    fn complete_bar_keeps_the_requested_writer() -> Result<()> {
        assert_eq!(pack("2.21", BAR)?, pack("2.20", BAR)?);
        let modern = parse_form_body_blob(&pack("2.22", BAR)?)?;
        assert!(ibcmd_form_body::layout_8_5_1::is_form_body_8_5_1(&modern));
        Ok(())
    }

    #[test]
    fn compact_group_uses_the_measured_220_default() -> Result<()> {
        for extra in ["", "<Behavior>Usual</Behavior>"] {
            let section = |group: &str| {
                format!(
                    r#"<ChildItems><UsualGroup name="Section" id="1">{group}{extra}</UsualGroup></ChildItems>"#
                )
            };
            let omitted = pack("2.20", &section(""))?;
            assert_eq!(
                omitted,
                pack("2.20", &section("<Group>HorizontalIfPossible</Group>"))?
            );
            assert_ne!(omitted, pack("2.20", &section("<Group>Vertical</Group>"))?);
        }
        Ok(())
    }

    #[test]
    fn compact_group_cannot_default_to_vertical_on_85() -> Result<()> {
        for content in [
            r#"<ChildItems><UsualGroup name="Section" id="1"/></ChildItems>"#,
            r#"<ChildItems><UsualGroup name="Section" id="1"><Behavior>Usual</Behavior></UsualGroup></ChildItems>"#,
            r#"<AutoCommandBar name="Bar" id="-1"/><ChildItems><UsualGroup name="Section" id="1"><ChildItems><InputField name="Entry" id="2"/></ChildItems></UsualGroup></ChildItems>"#,
        ] {
            for version in ["2.21", "2.22"] {
                let error = pack(version, content).unwrap_err();
                let reason = format!("{error:#}");
                let blockers = ibcmd_form_writer::form_body_base_free_blockers_with_resolver(
                    xml(version, content).as_bytes(),
                    true,
                    0,
                    true,
                )?;
                for detail in [
                    "UsualGroup",
                    "AutoCommandBar",
                    "ContextMenu",
                    "ExtendedTooltip",
                ] {
                    assert!(reason.contains(detail), "{reason}");
                    assert!(blockers.iter().any(|b| b.contains(detail)), "{blockers:?}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn missing_services_do_not_discard_explicit_222_properties() {
        for content in [
            "<FutureSetting/>",
            "<Group>AutoScreenTypeSensitive</Group>",
            "<ShowCommandBar>false</ShowCommandBar>",
            r#"<ChildItems><Table name="Rows" id="1"><VerticalLinesBWA>true</VerticalLinesBWA></Table></ChildItems>"#,
            r#"<AutoCommandBar name="Bar"/>"#,
            r#"<Events><Event name="OnOpen" callType="After">Open</Event></Events>"#,
        ] {
            assert!(pack("2.22", content).is_err(), "{content}");
        }
    }
}

// Stored members measured on 8.5.1.1621 and 8.5.4.2145, including imports
// with Version8_3_27. Check the physical values independently of readback.
mod layout_85 {
    use super::*;
    use ibcmd_form_body::layout_8_5_1::{Node, down_convert_form_body_8_5_1, parse_raw_node};
    use ibcmd_form_writer::form::xml_2_21_writer::apply_form_facts_8_5_1;
    use ibcmd_form_writer::{
        pack_form_body_blob_from_form_xml_through, pack_native_form_body_blob_for_patch,
        parse_form_body_blob, with_container_settings,
    };

    fn form(version: &str, root: &str, items: &str) -> String {
        let header = FORM_HEADER.replace("2.20", version);
        format!(
            r#"{header}{root}<AutoCommandBar name="Bar" id="-1"/>
            <ChildItems>{items}</ChildItems><Attributes/></Form>"#
        )
    }

    fn record<'a>(node: &'a Node, name: &str) -> Option<&'a [Node]> {
        let Node::List(fields) = node else {
            return None;
        };
        if fields.iter().any(|field| field.as_leaf() == Some(name)) {
            return Some(fields);
        }
        fields.iter().find_map(|child| record(child, name))
    }

    fn members(node: &Node) -> &[Node] {
        let Node::List(fields) = node else {
            panic!("expected a tuple")
        };
        fields
    }

    fn codes<const N: usize>(fields: &[Node], slots: [usize; N]) -> [&str; N] {
        slots.map(|slot| fields[slot].as_leaf().unwrap())
    }

    fn readback(body: &str) -> Result<(String, String)> {
        let (legacy, facts) = down_convert_form_body_8_5_1(&parse_form_body_plain(body)?)?;
        let names = BTreeMap::new();
        let xml = extract_form_body_xml_from_body_timed(
            &legacy,
            &FormParseContext::new(
                &names,
                &Default::default(),
                &Default::default(),
                &names,
                &Default::default(),
                &Default::default(),
                &Default::default(),
                None,
                None,
            ),
            None,
        )
        .ok_or_else(|| anyhow!("cannot export the 2.20 projection"))?;
        let (modern, _) = apply_form_facts_8_5_1(xml.clone(), &facts, &names, None, false)?;
        Ok((xml, modern))
    }

    #[test]
    fn group_members_and_both_xml_readings() -> Result<()> {
        for version in ["2.21", "2.22"] {
            for (properties, expected) in [
                ("", ["1", "2", "0", "1", "2", "4", "4"]),
                (
                    "<Group>HorizontalIfPossible</Group><ControlRepresentation>Button</ControlRepresentation><Representation>WeakSeparation</Representation>",
                    ["1", "2", "1", "2", "2", "2", "2"],
                ),
                (
                    "<Group>AutoScreenTypeSensitive</Group>",
                    ["1", "2", "0", "1", "2", "4", "5"],
                ),
            ] {
                let item = format!(
                    r#"<UsualGroup name='Section' id='1'>{properties}
                    <ExtendedTooltip name="SectionTip" id="2"/></UsualGroup>"#
                );
                let source = form(version, "", &item);
                let body = with_container_settings(Vec::new, true, || {
                    compile_native_form_body_through(source.as_bytes(), None, None, None)
                })?;
                let layout = parse_raw_node(&parse_form_body_plain(&body)?.layout)?;
                let group = record(&layout, r#""Section""#).unwrap();
                let bag = members(&group[20]);
                assert_eq!((bag[0].as_leaf(), bag.len()), (Some("38"), 42));
                assert_eq!(codes(bag, [1, 3, 11, 22, 27, 35, 36]), expected);
                let (old, modern) = readback(&body)?;
                assert!(!old.contains("<Group>") && !old.contains("<Representation>"));
                assert_eq!(
                    old.contains("<ControlRepresentation>Picture</ControlRepresentation>"),
                    expected[2] == "1"
                );
                for tag in ["Group", "ControlRepresentation", "Representation"] {
                    let open = format!("<{tag}>");
                    let value = |text: &str| {
                        text.split_once(&open)
                            .map(|(_, rest)| rest.split('<').next().unwrap().to_owned())
                    };
                    assert_eq!(value(&modern), value(properties), "{version} {tag}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn overlay_preserves_unmentioned_form_data_or_refuses_the_edit() -> Result<()> {
        for version in ["2.21", "2.22"] {
            let source = form(version, "<Group>AutoScreenTypeSensitive</Group>", "");
            let stored = pack_native_form_body_blob_for_patch(
                source.as_bytes(),
                Some(b"// stored module"),
                None,
                None,
                None,
            )?;
            let header = FORM_HEADER.replace("2.20", version);
            let xml = format!("{header}<ReadOnly>true</ReadOnly></Form>");
            let overlay = |module: Option<&[u8]>| {
                pack_form_body_blob_from_form_xml_through(
                    &stored.blob,
                    xml.as_bytes(),
                    module,
                    None,
                    None,
                )
            };
            if version == "2.22" {
                for module in [None, Some(b"// new".as_slice())] {
                    let error = overlay(module).unwrap_err();
                    assert!(error.to_string().contains("2.22 Form overlay"), "{error:#}");
                }
                continue;
            }
            let mut expected = parse_form_body_blob(&stored.blob)?;
            let fields = ibcmd_form_body::record_text::scan_braced_fields(&expected.layout, 0)?;
            assert_eq!(&expected.layout[fields[16].clone()], "0");
            expected.layout.replace_range(fields[16].clone(), "1");
            assert_eq!(parse_form_body_blob(&overlay(None)?.blob)?, expected);
            expected.module_text = "// new".to_owned();
            assert_eq!(
                parse_form_body_blob(&overlay(Some(b"// new"))?.blob)?,
                expected
            );
        }
        Ok(())
    }

    #[test]
    fn full_import_can_upgrade_a_legacy_group_but_overlay_cannot() -> Result<()> {
        let base = form("2.20", "", "");
        let pack = |xml: &str, previous: Option<&[u8]>| {
            pack_native_form_body_blob_for_patch(xml.as_bytes(), None, None, None, previous)
        };
        let old = pack(&base, None)?;
        let group = "<Group>AutoScreenTypeSensitive</Group>";
        for version in ["2.21", "2.22"] {
            let items = format!(
                r#"<Pages name="Tabs" id="1"><ExtendedTooltip name="TabsTip" id="2"/>
                <ChildItems><Page name="Sheet" id="3">{group}
                <ExtendedTooltip name="SheetTip" id="4"/></Page></ChildItems></Pages>"#
            );
            let source = form(
                version,
                &format!("<WindowOpeningMode>LockOwner</WindowOpeningMode>{group}"),
                &items,
            );
            let packed = pack(&source, Some(&old.blob))?;
            assert!(
                pack_form_body_blob_from_form_xml_through(
                    &old.blob,
                    source.as_bytes(),
                    None,
                    None,
                    None,
                )
                .is_err()
            );
            let body = parse_form_body_blob(&packed.blob)?;
            let layout = parse_raw_node(&body.layout)?;
            let root = members(&layout);
            let n = root.len();
            assert_eq!(
                codes(root, [0, 11, n - 22, n - 15, n - 8, n - 5]),
                ["59", "1", "1", "0", "1", "5"]
            );
            let page = record(&layout, r#""Sheet""#).unwrap();
            assert_eq!(
                codes(members(&page[20]), [2, 16, 17, 20]),
                ["1", "1", "0", "5"]
            );
            let plain = String::from_utf8(ibcmd_module_blob::inflate_raw(&packed.blob)?)?;
            let (legacy, modern) = readback(&plain)?;
            assert_eq!(modern.matches(group).count(), 2);
            assert!(modern.contains("<WindowOpeningMode>LockOwner</WindowOpeningMode>"));
            assert!(!legacy.contains(group));
            assert!(legacy.contains("<WindowOpeningMode>LockOwnerWindow</WindowOpeningMode>"));
        }
        Ok(())
    }

    #[test]
    fn overlay_keeps_the_native_85_table_when_editing_the_form() -> Result<()> {
        let properties = concat!(
            "<Representation>List</Representation><SkipOnInput>true</SkipOnInput>",
            "<CommandBarLocation>Top</CommandBarLocation><ChangeRowOrder>false</ChangeRowOrder>",
            "<RowSelectionMode>Cell</RowSelectionMode>",
            "<EnableStartDrag>true</EnableStartDrag><EnableDrag>true</EnableDrag>",
            "<DefaultItem>true</DefaultItem><ShowRoot>false</ShowRoot>",
            "<AllowRootChoice>false</AllowRootChoice><RestoreCurrentRow>true</RestoreCurrentRow>",
            "<FileDragMode>AsFile</FileDragMode><InitialTreeView>ExpandTopLevel</InitialTreeView>",
            "<InitialListView>End</InitialListView><CurrentRowUse>Choice</CurrentRowUse>",
            "<MultipleChoice>true</MultipleChoice><HorizontalScrollBar>UseAlways</HorizontalScrollBar>",
            "<SearchOnInput>DontUse</SearchOnInput>"
        );
        let item = format!(
            r#"<Table name="Rows" id="1">{properties}<DataPath>Entries</DataPath>
            <AutoRefreshPeriod>60</AutoRefreshPeriod>
            <ContextMenu name="Menu" id="2"/><AutoCommandBar name="Tools" id="3"/>
            <ExtendedTooltip name="Tip" id="4"/>{}</Table>"#,
            table_additions("Rows", 5)
        );
        let source = form("2.21", "", &item).replace(
            "<Attributes/>",
            r#"<Attributes><Attribute name="Entries" id="1"><Type><v8:Type>v8:ValueTable</v8:Type></Type></Attribute></Attributes>"#,
        );
        let stored =
            pack_native_form_body_blob_for_patch(source.as_bytes(), None, None, None, None)?;
        let mut expected = parse_form_body_blob(&stored.blob)?;
        let layout = parse_raw_node(&expected.layout)?;
        let table = record(&layout, r#""Rows""#).unwrap();
        assert_eq!(table[0].as_leaf(), Some("73"));
        // The 2.21 writer sets the legacy alternation flag when BWA is absent.
        assert_eq!(codes(table, [16, 36]), ["1", "1"]);
        let pairs = table[54].as_leaf().unwrap().parse::<usize>()?;
        assert!(
            table[55..55 + pairs * 2]
                .chunks_exact(2)
                .any(|pair| pair[0].as_leaf() == Some("11") && pair[1].to_text() == r#"{"B",0}"#)
        );

        let overlay = |xml: &str| {
            pack_form_body_blob_from_form_xml_through(
                &stored.blob,
                xml.as_bytes(),
                None,
                None,
                None,
            )
        };
        let unchanged = format!(
            r#"{}<ChildItems><Table name="Rows" id="1">{properties}</Table></ChildItems></Form>"#,
            FORM_HEADER.replace("2.20", "2.21")
        );
        assert_eq!(
            ibcmd_module_blob::inflate_raw(&overlay(&unchanged)?.blob)?,
            ibcmd_module_blob::inflate_raw(&stored.blob)?
        );
        let edit = unchanged.replace("<ChildItems>", "<ReadOnly>true</ReadOnly><ChildItems>");
        let fields = ibcmd_form_body::record_text::scan_braced_fields(&expected.layout, 0)?;
        assert_eq!(&expected.layout[fields[16].clone()], "0");
        expected.layout.replace_range(fields[16].clone(), "1");
        assert_eq!(parse_form_body_blob(&overlay(&edit)?.blob)?, expected);
        for (name, old, new) in [
            ("Representation", "List", "Tree"),
            ("CommandBarLocation", "Top", "Bottom"),
            ("ChangeRowOrder", "false", "true"),
            ("SkipOnInput", "true", "false"),
            ("RowSelectionMode", "Cell", "Row"),
            ("EnableStartDrag", "true", "false"),
            ("EnableDrag", "true", "false"),
            ("DefaultItem", "true", "false"),
            ("RestoreCurrentRow", "true", "false"),
            ("FileDragMode", "AsFile", "AsFileRef"),
            ("InitialTreeView", "ExpandTopLevel", "ExpandAllLevels"),
            ("InitialListView", "End", "Beginning"),
            ("CurrentRowUse", "Choice", "SelectionPresentation"),
            ("MultipleChoice", "true", "false"),
            ("HorizontalScrollBar", "UseAlways", "DontUse"),
            ("SearchOnInput", "DontUse", "Use"),
            ("ShowRoot", "false", "true"),
            ("AllowRootChoice", "false", "true"),
        ] {
            let changed = edit.replace(&format!("<{name}>{old}"), &format!("<{name}>{new}"));
            let error = overlay(&changed).unwrap_err();
            assert!(format!("{error:#}").contains(name), "{error:#}");
        }
        // The legacy head stores zero for both cases. XML 2.21 distinguishes
        // an omitted mode from Cell in the appended part of the record.
        let omitted = source.replace("<RowSelectionMode>Cell</RowSelectionMode>", "");
        let other =
            pack_native_form_body_blob_for_patch(omitted.as_bytes(), None, None, None, None)?;
        let legacy = edit.replace("2.21", "2.20").replace(
            "</Table>",
            "<UseAlternationRowColor>true</UseAlternationRowColor></Table>",
        );
        assert_eq!(parse_form_body_blob(&overlay(&legacy)?.blob)?, expected);
        let error = overlay(&legacy.replace("RowColor>true", "RowColor>false")).unwrap_err();
        assert!(
            format!("{error:#}").contains("UseAlternationRowColor"),
            "{error:#}"
        );
        pack_form_body_blob_from_form_xml_through(
            &other.blob,
            legacy.as_bytes(),
            None,
            None,
            None,
        )?;
        let error = pack_form_body_blob_from_form_xml_through(
            &other.blob,
            edit.as_bytes(),
            None,
            None,
            None,
        )
        .unwrap_err();
        assert!(
            format!("{error:#}").contains("RowSelectionMode"),
            "{error:#}"
        );
        Ok(())
    }

    #[test]
    fn table_flags_store_independent_legacy_and_tail_members() -> Result<()> {
        let tags = [
            "HorizontalLinesBWA",
            "VerticalLinesBWA",
            "UseAlternationRowColorBWA",
        ];
        for version in ["2.21", "2.22"] {
            for (values, old, tail) in [
                ([Some("true"); 3], ["1"; 3], ["1"; 3]),
                ([Some("false"); 3], ["0"; 3], ["0"; 3]),
                ([None; 3], ["1", "0", "1"], ["2"; 3]),
                (
                    [Some("true"), None, Some("false")],
                    ["1", "0", "0"],
                    ["1", "2", "0"],
                ),
            ] {
                let properties = tags
                    .into_iter()
                    .zip(values)
                    .map(|(tag, value)| {
                        value.map_or_else(String::new, |v| format!("<{tag}>{v}</{tag}>"))
                    })
                    .collect::<Vec<_>>();
                let item = format!(
                    r#"<Table name="Rows" id="1">{}<DataPath>Entries</DataPath>
                    <ContextMenu name="Menu" id="2"/><AutoCommandBar name="Tools" id="3"/>
                    <ExtendedTooltip name="Tip" id="4"/>{}</Table>"#,
                    properties.concat(),
                    table_additions("Rows", 5)
                );
                let source = form(version, "", &item).replace(
                    "<Attributes/>",
                    r#"<Attributes><Attribute name="Entries" id="1"><Type><v8:Type>v8:ValueTable</v8:Type></Type></Attribute></Attributes>"#,
                );
                let body = compile_native_form_body_through(source.as_bytes(), None, None, None)?;
                let layout = parse_raw_node(&parse_form_body_plain(&body)?.layout)?;
                let table = record(&layout, r#""Rows""#).unwrap();
                let n = table.len();
                assert_eq!(table[0].as_leaf(), Some("73"));
                assert_eq!(codes(table, [32, 33, 36]), old);
                assert_eq!(codes(table, [n - 28, n - 27, n - 18]), tail);
                let (legacy, modern) = readback(&body)?;
                assert_eq!(
                    legacy.contains("<HorizontalLines>false</HorizontalLines>"),
                    old[0] == "0"
                );
                assert_eq!(
                    legacy.contains("<VerticalLines>false</VerticalLines>"),
                    old[1] == "0"
                );
                assert_eq!(
                    legacy.contains("<UseAlternationRowColor>true</UseAlternationRowColor>"),
                    old[2] == "1"
                );
                for (tag, property) in tags.into_iter().zip(properties) {
                    assert!(!legacy.contains(tag));
                    if property.is_empty() {
                        assert!(!modern.contains(tag), "{modern}");
                    } else {
                        assert!(modern.contains(&property), "{modern}");
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn stored_text_colours_use_form_namespaces() -> Result<()> {
        for version in ["2.21", "2.22"] {
            for colour in ["web:Red", "style:ToolTipBackColor", "#112233"] {
                let text = format!("<TextColor>{colour}</TextColor>");
                let items = format!(
                    r#"<PictureDecoration name="Logo" id="1">
                    {text}
                    <ContextMenu name="LogoMenu" id="2"/>
                    <ExtendedTooltip name="LogoTip" id="3">{text}</ExtendedTooltip>
                    </PictureDecoration>
                    <LabelField name="Caption" id="4">
                    {text}
                    <ContextMenu name="CaptionMenu" id="5"/>
                    <ExtendedTooltip name="CaptionTip" id="6"/>
                    </LabelField>"#
                );
                let xml = form(version, "", &items);
                let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
                let (legacy, modern) = readback(&body)?;
                // E16. The 2.21 reader uses the black suffix of a revision 8
                // decoration for both colours. Its tooltip keeps its own colour.
                let black = version == "2.22";
                assert_eq!(
                    modern.matches("<TextColor>#000000</TextColor>").count(),
                    usize::from(black)
                );
                assert_eq!(
                    modern.contains("<PictureColor>#000000</PictureColor>"),
                    black
                );
                for (exported, count) in [(legacy, 3), (modern, if black { 2 } else { 3 })] {
                    assert_eq!(exported.matches(text.as_str()).count(), count, "{exported}");
                    assert!(!exported.contains("d3p1:Red"), "{exported}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn tooltip_border_round_trips_in_the_label_payload() -> Result<()> {
        let item = r#"<LabelDecoration name="Caption" id="1">
            <ContextMenu name="Menu" id="2"/>
            <ExtendedTooltip name="Tip" id="3">
                <Border width="1">
                    <v8ui:style xsi:type="v8ui:ControlBorderType">Double</v8ui:style>
                </Border>
            </ExtendedTooltip>
            </LabelDecoration>"#;
        let xml = form("2.22", "", item);
        let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
        let layout = parse_raw_node(&parse_form_body_plain(&body)?.layout)?;
        let tip = record(&layout, r#""Tip""#).unwrap();
        let options = members(&tip[18]);
        assert_eq!(options[0].as_leaf(), Some("5"));
        assert_eq!(codes(members(&options[8]), [3, 4]), ["200", "1"]);
        let (legacy, modern) = readback(&body)?;
        for exported in [legacy, modern] {
            let (_, tip) = exported
                .split_once(r#"<ExtendedTooltip name="Tip""#)
                .unwrap();
            let (tip, _) = tip.split_once("</ExtendedTooltip>").unwrap();
            assert!(tip.contains(r#"<Border width="1">"#), "{tip}");
            assert!(tip.contains(">Double</v8ui:style>"), "{tip}");
        }
        let invalid = xml.replace(">Double<", ">Unknown<");
        assert!(compile_native_form_body_through(invalid.as_bytes(), None, None, None).is_err());
        Ok(())
    }

    #[test]
    fn picture_records_keep_the_measured_colour_for_each_revision() -> Result<()> {
        for (text, expected) in [
            ("", "{4,4,{0},4}"),
            ("<TextColor>#112233</TextColor>", "{4,0,{3351057},0}"),
            (
                "<TextColor>style:ToolTipBackColor</TextColor>",
                "{4,3,{-23},3}",
            ),
        ] {
            let compile = |version: &str, text: &str, picture: &str| -> Result<Node> {
                let items = format!(
                    r#"<PictureDecoration name="Logo" id="1">
                    {text}{picture}
                    <ContextMenu name="LogoMenu" id="2"/>
                    <ExtendedTooltip name="LogoTip" id="3"/>
                    </PictureDecoration>
                    <PictureField name="Preview" id="4">
                    {text}{picture}
                    <ContextMenu name="PreviewMenu" id="5"/>
                    <ExtendedTooltip name="PreviewTip" id="6"/>
                    </PictureField>"#
                );
                let xml = form(version, "", &items);
                let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
                parse_raw_node(&parse_form_body_plain(&body)?.layout)
            };
            let reference = compile("2.21", text, "")?;
            // E16 and the 2.22 body census (3,764 decorations and 1,226
            // fields). Only the field mirrors TextColor in the new suffix.
            let modern = compile("2.22", text, "")?;
            for (name, slot, old, new, colour) in [
                (r#""Logo""#, 18, "6", "8", 14),
                (r#""Preview""#, 39, "12", "14", 25),
            ] {
                let before = record(&reference, name).unwrap();
                let after = record(&modern, name).unwrap();
                let old_bag = members(&before[slot]);
                let new_bag = members(&after[slot]);
                assert_eq!(old_bag[0].as_leaf(), Some(old));
                assert_eq!(new_bag[0].as_leaf(), Some(new));
                assert_eq!(old_bag[colour].to_text(), expected, "{name} {text}");
                assert_eq!(&before[..slot], &after[..slot]);
                assert_eq!(&before[slot + 1..], &after[slot + 1..]);
                assert_eq!(&old_bag[1..colour], &new_bag[1..colour]);
                assert_eq!((old_bag.len(), new_bag.len()), (colour + 1, colour + 1));
                if new == "8" {
                    assert_eq!(before[14], old_bag[colour]);
                    assert_eq!(new_bag[colour].to_text(), "{4,0,{0},0}");
                } else {
                    assert_eq!(old_bag[10], old_bag[colour]);
                    assert_eq!(new_bag[10], new_bag[colour]);
                }
            }
            assert_eq!(
                compile("2.22", text, "<PictureColor>#445566</PictureColor>")?,
                modern
            );
            if !text.is_empty() {
                let alias = text.replace("TextColor", "PictureColor");
                for original in ["", "<TextColor>#445566</TextColor>"] {
                    assert_eq!(compile("2.21", original, &alias)?, reference);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn stored_field_properties_need_no_insertion_anchor() -> Result<()> {
        for (tag, property, slot, value) in [
            (
                "InputField",
                "<AutofillHint>PhoneNumber</AutofillHint>",
                63,
                "17",
            ),
            (
                "CalendarField",
                "<CalendarNavigation>false</CalendarNavigation>",
                7,
                "0",
            ),
            ("ProgressBarField", "<MinWidth>5</MinWidth>", 13, "5"),
            ("PictureField", "<MinWidth>5</MinWidth>", 19, "5"),
        ] {
            let item = format!(
                r#"<{tag} name="Probe" id="1"><Enabled>false</Enabled>{property}
                <ContextMenu name="Menu" id="2"/>
                <ExtendedTooltip name="Tip" id="3"/></{tag}>"#
            );
            let xml = form("2.22", "", &item);
            let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
            let layout = parse_raw_node(&parse_form_body_plain(&body)?.layout)?;
            let field = record(&layout, r#""Probe""#).unwrap();
            assert_eq!(field[13].as_leaf(), Some("0"), "{tag} Enabled");
            assert_eq!(members(&field[39])[slot].as_leaf(), Some(value), "{tag}");
        }
        Ok(())
    }

    #[test]
    fn unsupported_222_properties_cannot_reach_the_legacy_patcher() -> Result<()> {
        let old = pack_native_form_body_blob_for_patch(
            form("2.20", "", "").as_bytes(),
            None,
            None,
            None,
            None,
        )?;
        // The 8.5.4 sweep stores Compact as 2 in the final root member
        // and PictureField.MinWidth in [39][19]. Overlay still rejects 2.22.
        let scale = "<ScaleVariant>Compact</ScaleVariant>";
        let xml = form("2.22", scale, "");
        let body = compile_native_form_body_through(xml.as_bytes(), None, None, None)?;
        let layout = parse_raw_node(&parse_form_body_plain(&body)?.layout)?;
        assert_eq!(members(&layout).last().and_then(Node::as_leaf), Some("2"));
        for (root, item) in [
            (scale, ""),
            (
                "",
                r#"<PictureField name="Image" id="1"><MinWidth>5</MinWidth></PictureField>"#,
            ),
        ] {
            let xml = form("2.22", root, item);
            assert!(
                pack_form_body_blob_from_form_xml_through(
                    &old.blob,
                    xml.as_bytes(),
                    None,
                    None,
                    None
                )
                .is_err()
            );
        }
        for (root, item, name) in [
            ("<FutureSetting/>", "", "FutureSetting"),
            (
                "",
                r#"<Table name="Rows" id="1"><FutureBWA>true</FutureBWA></Table>"#,
                "FutureBWA",
            ),
            (
                "",
                r#"<Table name="Rows" id="1"><HorizontalLinesBWA>maybe</HorizontalLinesBWA></Table>"#,
                "maybe",
            ),
            (
                "",
                r#"<Table name="Rows" id="1"><HorizontalLinesBWA extra="x">true</HorizontalLinesBWA></Table>"#,
                "HorizontalLinesBWA",
            ),
            (
                "",
                r#"<UsualGroup name="Section" id="1"><Group>UnknownGroup</Group></UsualGroup>"#,
                "UnknownGroup",
            ),
            (
                "",
                r#"<PictureDecoration name="Image" id="1"><FutureColor/></PictureDecoration>"#,
                "FutureColor",
            ),
            (
                "<WindowOpeningMode>UnknownMode</WindowOpeningMode>",
                "",
                "UnknownMode",
            ),
        ] {
            let xml = form("2.22", root, item);
            let error =
                compile_native_form_body_through(xml.as_bytes(), None, None, None).unwrap_err();
            assert!(format!("{error:#}").contains(name), "{error:#}");
            assert!(
                pack_form_body_blob_from_form_xml_through(
                    &old.blob,
                    xml.as_bytes(),
                    None,
                    None,
                    None
                )
                .is_err()
            );
        }
        Ok(())
    }
}
