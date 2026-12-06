use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapInput, BootstrapOptions, BootstrapProfile, plan,
};
use ibcmd_restructure_engine::restructure::names::{deflate, inflate};
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[path = "bootstrap/account_charts.rs"]
mod account_charts;
#[path = "bootstrap/accounting_registers.rs"]
mod accounting_registers;
#[path = "bootstrap/accumulation_registers.rs"]
mod accumulation_registers;
#[path = "bootstrap/business_task.rs"]
mod business_task;
#[path = "bootstrap/cache_phases.rs"]
mod cache_phases;
#[path = "bootstrap/calculation_families.rs"]
mod calculation_families;
#[path = "bootstrap/characteristic_charts.rs"]
mod characteristic_charts;
#[path = "bootstrap/command_groups.rs"]
mod command_groups;
#[path = "bootstrap/common_attributes.rs"]
mod common_attributes;
#[path = "bootstrap/common_commands.rs"]
mod common_commands;
#[path = "bootstrap/common_forms.rs"]
mod common_forms;
#[path = "bootstrap/common_resources.rs"]
mod common_resources;
#[path = "bootstrap/constants.rs"]
mod constants;
#[path = "bootstrap/defined_xdto.rs"]
mod defined_xdto;
#[path = "bootstrap/display_strings.rs"]
mod display_strings;
#[path = "bootstrap/document_journals.rs"]
mod document_journals;
#[path = "bootstrap/enumerations.rs"]
mod enumerations;
#[path = "bootstrap/exchange_plans.rs"]
mod exchange_plans;
#[path = "bootstrap/existing_eds.rs"]
mod existing_eds;
#[path = "bootstrap/filter_criteria.rs"]
mod filter_criteria;
#[path = "bootstrap/generated_types.rs"]
mod generated_types;
#[path = "bootstrap/information_registers.rs"]
mod information_registers;
#[path = "bootstrap/name_allocation.rs"]
mod name_allocation;
#[path = "bootstrap/nonpersistent.rs"]
mod nonpersistent;
#[path = "bootstrap/physical_help_dependencies.rs"]
mod physical_help_dependencies;
#[path = "bootstrap/publication_gaps.rs"]
mod publication_gaps;
#[path = "bootstrap/registry_identity.rs"]
mod registry_identity;
#[path = "bootstrap/registry_only.rs"]
mod registry_only;
#[path = "bootstrap/scheduled_jobs.rs"]
mod scheduled_jobs;
#[path = "bootstrap/sequences.rs"]
mod sequences;
#[path = "bootstrap/subsystems.rs"]
mod subsystems;
#[path = "bootstrap/websocket_clients.rs"]
mod websocket_clients;

fn input() -> BootstrapInput {
    profile_input(BootstrapProfile::Platform85)
}

fn profile_input(profile: BootstrapProfile) -> BootstrapInput {
    property_input(profile, false)
}

fn localized_variant(xml: String) -> String {
    let start = xml.find("<Synonym").unwrap();
    let end = if xml[start..].starts_with("<Synonym/>") {
        start + "<Synonym/>".len()
    } else {
        start + xml[start..].find("</Synonym>").unwrap() + "</Synonym>".len()
    };
    let mut changed = xml;
    changed.replace_range(start..end, concat!(
        "<Synonym><v8:item><v8:lang>en</v8:lang><v8:content>EN &amp; \"quotes\"</v8:content></v8:item>",
        "<v8:item><v8:lang>ru</v8:lang><v8:content>RU &amp; \"quotes\"</v8:content></v8:item></Synonym>"
    ));
    changed
}

fn property_input(profile: BootstrapProfile, nondefault: bool) -> BootstrapInput {
    object_input(profile, nondefault, None)
}

fn object_input(
    profile: BootstrapProfile,
    nondefault: bool,
    catalogs: Option<usize>,
) -> BootstrapInput {
    single_source_input(profile, nondefault, catalogs, true)
}

fn single_source_input(
    profile: BootstrapProfile,
    nondefault: bool,
    catalogs: Option<usize>,
    document: bool,
) -> BootstrapInput {
    member_source_input(
        profile,
        nondefault,
        catalogs,
        document,
        MemberSource::default(),
    )
}

fn member_source_input(
    profile: BootstrapProfile,
    nondefault: bool,
    catalogs: Option<usize>,
    document: bool,
    members: MemberSource,
) -> BootstrapInput {
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/file-infobase");
    let (source, version) = match profile {
        BootstrapProfile::Platform83 => (fixtures.join("empty-xml-8.3.27"), "2.20"),
        BootstrapProfile::Platform85 => (fixtures.join("tiny-source"), "2.21"),
    };
    let mut configuration = std::fs::read(source.join("Configuration.xml")).unwrap();
    if profile == BootstrapProfile::Platform83 {
        configuration = String::from_utf8(configuration)
            .unwrap()
            .replace(
                "</ChildObjects>",
                "<CommonModule>ФайловаяБазаПроверка</CommonModule></ChildObjects>",
            )
            .into_bytes();
    }
    if nondefault {
        configuration = localized_variant(
            String::from_utf8(configuration)
                .unwrap()
                .replace(
                    "<IncludeHelpInContents>false",
                    "<IncludeHelpInContents>true",
                )
                .replace("<ScriptVariant>English", "<ScriptVariant>Russian"),
        )
        .into_bytes();
    }
    if let Some(count) = catalogs {
        let mut extra = String::new();
        if count > 0 {
            extra.push_str("<Catalog>CovTemplate</Catalog>");
        }
        if count > 1 {
            extra.push_str("<Catalog>CovUseStandardCommands_false</Catalog>");
        }
        if members.common_form {
            extra.push_str("<CommonForm>CovTemplate</CommonForm>");
        }
        if document {
            extra.push_str("<Document>CovTemplate</Document>");
        }
        configuration = String::from_utf8(configuration)
            .unwrap()
            .replace("</ChildObjects>", &(extra + "</ChildObjects>"))
            .into_bytes();
    }
    let mut files = vec![(
        source.join("Configuration.xml"),
        Arc::new(configuration.clone()),
    )];
    for language in std::fs::read_dir(source.join("Languages")).unwrap() {
        let path = language.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "xml") {
            let mut xml = std::fs::read(&path).unwrap();
            if nondefault {
                xml = localized_variant(String::from_utf8(xml).unwrap()).into_bytes();
            }
            files.push((path, Arc::new(xml)));
        }
    }
    let module_path = source.join("CommonModules/ФайловаяБазаПроверка.xml");
    let mut module = std::fs::read_to_string(
        fixtures.join("tiny-source/CommonModules/ФайловаяБазаПроверка.xml"),
    )
    .unwrap()
    .replace("version=\"2.21\"", &format!("version=\"{version}\""));
    if nondefault {
        module = localized_variant(module)
            .replace("<Global>false", "<Global>true")
            .replace(
                "<ClientManagedApplication>false",
                "<ClientManagedApplication>true",
            )
            .replace("<Privileged>false", "<Privileged>true")
            .replace(
                "<ReturnValuesReuse>DontUse",
                "<ReturnValuesReuse>DuringSession",
            );
    }
    if members.extra_modules != 0 {
        let original_id = "6d1c2a0e-1cd0-4f00-9a00-000000000001";
        let mut children = String::new();
        for ordinal in 0..members.extra_modules {
            let name = format!("GeneratedHelpThreshold{ordinal}");
            let id = Uuid::from_u128(0x8170000 + ordinal as u128).to_string();
            let xml = module
                .replace(original_id, &id)
                .replace("ФайловаяБазаПроверка", &name);
            files.push((
                source.join(format!("CommonModules/{name}.xml")),
                Arc::new(xml.into_bytes()),
            ));
            children.push_str(&format!("<CommonModule>{name}</CommonModule>"));
        }
        configuration = String::from_utf8(configuration)
            .unwrap()
            .replace("</ChildObjects>", &(children + "</ChildObjects>"))
            .into_bytes();
        files[0].1 = Arc::new(configuration.clone());
    }
    files.push((module_path, Arc::new(module.into_bytes())));
    if members.common_form {
        let file = if profile == BootstrapProfile::Platform83 {
            "8.3.27.2342/commonforms"
        } else {
            "8.5.1.1529/combined"
        };
        let xml = std::fs::read_to_string(fixtures.join(format!(
            "../1c-fixtures/coverage/{file}/native/CommonForms/CovTemplate.xml"
        )))
        .unwrap()
        .replace(
            "<FormType>Ordinary</FormType>",
            "<FormType>Managed</FormType>",
        );
        files.push((
            source.join("CommonForms/CovTemplate.xml"),
            Arc::new(xml.into_bytes()),
        ));
    }
    if let Some(count) = catalogs {
        let coverage = fixtures.join("../1c-fixtures/coverage");
        let native = match profile {
            BootstrapProfile::Platform83 => coverage.join("8.3.27.2342"),
            BootstrapProfile::Platform85 => coverage.join("8.5.1.1529/combined"),
        };
        for (object_index, (kind, folder, name)) in [
            ("Catalogs", "catalogs", "CovTemplate"),
            ("Documents", "documents", "CovTemplate"),
            ("Catalogs", "catalogs", "CovUseStandardCommands_false"),
        ]
        .into_iter()
        .enumerate()
        {
            if (kind == "Catalogs" && count == 0)
                || (kind == "Documents" && !document)
                || (count < 2 && name != "CovTemplate")
            {
                continue;
            }
            let native = if profile == BootstrapProfile::Platform83 {
                native.join(folder)
            } else {
                native.clone()
            };
            let mut xml = std::fs::read(native.join(format!("native/{kind}/{name}.xml"))).unwrap();
            let catalog_fields = if kind == "Catalogs" {
                &members.catalog_fields[object_index / 2][..]
            } else {
                &[]
            };
            if members.own_attributes || members.owned_forms || !catalog_fields.is_empty() {
                let id = Uuid::from_u128(1001 + object_index as u128 * 1000);
                let mut attr = if members.own_attributes {
                    attribute_xml(&id.to_string(), "OwnText", kind == "Catalogs")
                } else {
                    String::new()
                };
                for id in catalog_fields {
                    attr.push_str(&attribute_xml(
                        &Uuid::from_u128(*id).to_string(),
                        &format!("Own{id}"),
                        true,
                    ));
                }
                if members.full_types {
                    attr.push_str(&builtin_attributes(
                        100000 * (object_index as u128 + 1),
                        kind == "Catalogs",
                    ));
                }
                if let Some(length) = members.line_length {
                    attr.push_str(&section_xml(
                        kind,
                        name,
                        10000 * (object_index as u128 + 1),
                        length,
                        members.full_types,
                    ));
                }
                if members.owned_forms {
                    let form_id = Uuid::from_u128(900000 + object_index as u128);
                    let form_name = "OwnedManaged";
                    attr.push_str(&format!("<Form>{form_name}</Form>"));
                    let template = fixtures.join("../native-evidence/8.3.27.2214/form-usual-group-options/seed-plain/Catalogs/CorpusList/Forms/ListForm.xml");
                    let form_xml = std::fs::read_to_string(template)
                        .unwrap()
                        .replace("c099c30b-8a08-45b0-be7d-9594366e78a5", &form_id.to_string())
                        .replace("ListForm", form_name)
                        .replace("version=\"2.20\"", &format!("version=\"{version}\""));
                    let form_xml = if members.owned_form_help {
                        form_xml.replace(
                            "<IncludeHelpInContents>false",
                            "<IncludeHelpInContents>true",
                        )
                    } else {
                        form_xml
                    };
                    files.push((
                        source.join(format!("{kind}/{name}/Forms/{form_name}.xml")),
                        Arc::new(form_xml.into_bytes()),
                    ));
                    xml = String::from_utf8(xml)
                        .unwrap()
                        .replace(
                            "<DefaultListForm/>",
                            &format!(
                                "<DefaultListForm>{}.{name}.Form.{form_name}</DefaultListForm>",
                                if kind == "Catalogs" {
                                    "Catalog"
                                } else {
                                    "Document"
                                }
                            ),
                        )
                        .into_bytes();
                }
                if matches!(
                    members.filter_criteria,
                    Some(filter_criteria::Mode::ContentUnlimited)
                ) {
                    attr = attr.replace("<v8:Length>12</v8:Length>", "<v8:Length>0</v8:Length>");
                }
                let text = String::from_utf8(xml).unwrap();
                xml = if text.contains("<ChildObjects/>") {
                    text.replace(
                        "<ChildObjects/>",
                        &format!("<ChildObjects>{attr}</ChildObjects>"),
                    )
                } else {
                    text.replace("</ChildObjects>", &format!("{attr}</ChildObjects>"))
                }
                .into_bytes();
            }
            files.push((source.join(format!("{kind}/{name}.xml")), Arc::new(xml)));
        }
    }
    if let Some(resources) = members.common_resources {
        resources.extend_source(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = members.common_attributes {
        common_attributes::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if members.enumerations {
        if members.coverage_enumerations {
            enumerations::extend_coverage(profile, &source, &mut configuration, &mut files);
        } else {
            enumerations::extend_source(profile, &source, &mut configuration, &mut files);
        }
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(all) = members.exchange_plans {
        exchange_plans::extend_source(
            profile,
            &source,
            &mut configuration,
            &mut files,
            all,
            &members,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mixed) = members.registry_cohort {
        registry_only::extend_source(profile, &source, &mut configuration, &mut files, mixed);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(predefined) = members.wsc_const_reservation {
        registry_only::extend_wsc_reservation_source(
            profile,
            &source,
            &mut configuration,
            &mut files,
            predefined,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mixed) = members.generated_type_cohort {
        generated_types::extend_source(profile, &source, &mut configuration, &mut files, mixed);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(family) = members.generated_type_standalone {
        generated_types::extend_standalone(
            profile,
            &source,
            &mut configuration,
            &mut files,
            family,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(properties) = members.command_group_cohort {
        command_groups::extend_source(profile, &source, &mut configuration, &mut files, properties);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(properties) = members.common_command_cohort {
        common_commands::extend_source(
            profile,
            &source,
            &mut configuration,
            &mut files,
            properties,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = members.filter_criteria {
        filter_criteria::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if members.subsystems {
        subsystems::extend_source(
            profile,
            &source,
            &mut configuration,
            &mut files,
            members.subsystem_composition,
            members.subsystem_multiline,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if members.other_owned {
        registry_only::extend_other_owned_source(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if members.styles {
        registry_only::extend_styles(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if members.roles {
        registry_only::extend_roles(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = members.scheduled_jobs {
        scheduled_jobs::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = members.constant_options {
        constants::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if members.bots {
        registry_only::extend_bots(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if members.common_form_descriptors {
        common_forms::extend_source(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = members.nonpersistent {
        nonpersistent::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = members.document_journals {
        document_journals::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = members.sequences {
        sequences::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = members.information_registers {
        information_registers::extend_source(
            profile,
            &source,
            &mut configuration,
            &mut files,
            mode,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = members.accumulation_registers {
        accumulation_registers::extend_source(
            profile,
            &source,
            &mut configuration,
            &mut files,
            mode,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = members.calculation_families {
        calculation_families::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = members.characteristic_charts {
        characteristic_charts::extend_source(
            profile,
            &source,
            &mut configuration,
            &mut files,
            mode,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = members.account_charts {
        account_charts::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = members.accounting_registers {
        accounting_registers::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = members.business_task {
        business_task::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(crlf) = members.multiline_display {
        display_strings::extend_source(&source, &mut files, crlf);
    }
    if members.defined_xdto {
        defined_xdto::extend_source(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if members.physical_help_dependencies {
        physical_help_dependencies::extend_source(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if members.websocket_clients {
        websocket_clients::extend_source(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = members.publication_gaps {
        publication_gaps::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if members.wide_templates != 0 {
        attach_wide_owned_templates(&source, version, &mut files);
    }
    let context = DescriptorContext::with_files(&source, version, &files).unwrap();
    let facts = root::configuration_facts(&configuration).unwrap();
    let mut staged_rows = BTreeMap::new();
    staged_rows.insert("root".into(), deflate(&root::root_row(&facts)).unwrap());
    for entry in context.index.objects.values() {
        let xml = files
            .iter()
            .find(|(path, _)| path == &entry.path)
            .unwrap()
            .1
            .clone();
        let plain = compile_descriptor(&entry.kind, &entry.path, &xml, &context).unwrap();
        staged_rows.insert(entry.uuid.clone(), deflate(&plain).unwrap());
        if entry.kind == "Template" && entry.name == "WideOwnedProbe" && members.wide_templates >= 2
        {
            staged_rows.insert(
                format!("{}.0", entry.uuid),
                deflate(if members.wide_templates == 2 {
                    b"\xef\xbb\xbfOwned template probe\r\n".as_slice()
                } else {
                    b"\xef\xbb\xbfReplacement template probe\r\n".as_slice()
                })
                .unwrap(),
            );
        }
        if entry.kind == "BusinessProcess" {
            let owner = business_task::public(profile)
                .join("BusinessProcesses")
                .join(format!("{}.xml", entry.name));
            if let Some(body) =
                ibcmd_metadata_model::metadata_model::bodies_flowchart::flowchart_row(
                    &owner, &context,
                )
                .unwrap()
            {
                staged_rows.insert(
                    format!("{}.7", entry.uuid),
                    deflate(&ibcmd_restructure::brace::serialize_row(&body)).unwrap(),
                );
            }
        }
        if entry.kind == "CommonModule" {
            let text = if entry.name == "CovHandlers" {
                "\u{feff}Процедура CovSubscription(Источник, Отказ) Экспорт\r\nКонецПроцедуры\r\nПроцедура CovJob() Экспорт\r\nКонецПроцедуры\r\n"
                    .as_bytes()
                    .to_vec()
            } else {
                std::fs::read(
                    fixtures.join("tiny-source/CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl"),
                )
                .unwrap()
            };
            let module = ibcmd_module_blob::pack_module_blob_bytes_base_free(&text, None).unwrap();
            staged_rows.insert(format!("{}.0", entry.uuid), module.blob);
        } else if entry.kind == "CommonCommand"
            && members.command_module
            && entry.name == "CovTemplate"
        {
            let module = ibcmd_module_blob::pack_module_blob_bytes_base_free(
                "\u{feff}Процедура ОбработкаКоманды(ПараметрКоманды, ПараметрыВыполненияКоманды)\r\nКонецПроцедуры\r\n".as_bytes(),
                None,
            ).unwrap();
            staged_rows.insert(format!("{}.2", entry.uuid), module.blob);
        } else if (entry.kind == "CommonForm" && !members.common_form_descriptors)
            || entry.kind == "Form"
        {
            let body =
                format!(r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{version}"/>"#);
            let packed = ibcmd_form_writer::pack_form_body_blob_from_form_xml_base_free_through(
                body.as_bytes(),
                (entry.kind == "Form")
                    .then_some(b"Procedure BootstrapProbe()\nEndProcedure\n".as_slice()),
                None,
            )
            .unwrap();
            staged_rows.insert(format!("{}.0", entry.uuid), packed.blob);
        }
    }
    staged_rows.insert(
        "version".into(),
        deflate(&root::version_row(&facts).unwrap()).unwrap(),
    );
    let names = staged_rows.keys().cloned().collect::<Vec<_>>();
    staged_rows.insert(
        "versions".into(),
        deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
    );
    BootstrapInput {
        active_rows: BTreeMap::new(),
        staged_rows,
        params: BTreeMap::from([("DBNames".into(), deflate(b"{52,{0}}").unwrap())]),
        files: BTreeMap::new(),
        schema: b"\xef\xbb\xbf{0,\r\n{0}\r\n}".to_vec(),
    }
}

#[test]
fn localized_nondefault_module_and_root_flags_match_both_native_references() {
    for (profile, expected) in [
        (
            BootstrapProfile::Platform83,
            "443fb74d20e12048602b4de99c732f27beaaf8ec424306c4dee7976ec686208f",
        ),
        (
            BootstrapProfile::Platform85,
            "7beb9cfb4aa64801ffa17931596de01db6041526ff336da370fd118ed3942672",
        ),
    ] {
        let mut options = options();
        options.profile = profile;
        let before = plan(&profile_input(profile), &options).unwrap();
        let changed = plan(&property_input(profile, true), &options).unwrap();
        for row in &changed.params {
            if row.name == "1a621f0f-5568-4183-bd9f-f6ef670e7090.si" {
                let text = inflate(&row.bytes).unwrap();
                assert_eq!(format!("{:x}", Sha256::digest(&text)), expected);
                let parsed = ibcmd_restructure_engine::si::parse(&text).unwrap();
                let source = std::str::from_utf8(&text).unwrap();
                assert_eq!(source.matches("EN & \"\"quotes\"\"").count(), 3);
                assert_eq!(parsed.records.len(), 3);
            } else if row.name != "siVersions" {
                let old = before
                    .params
                    .iter()
                    .find(|old| old.name == row.name)
                    .unwrap();
                assert_eq!(inflate(&row.bytes).unwrap(), inflate(&old.bytes).unwrap());
            }
        }
    }
}

#[test]
fn the_27_registry_matches_its_independent_native_first_apply() {
    let mut options = options();
    options.profile = BootstrapProfile::Platform83;
    let result = plan(&profile_input(BootstrapProfile::Platform83), &options).unwrap();
    let registry = result
        .params
        .iter()
        .find(|row| row.name == "1a621f0f-5568-4183-bd9f-f6ef670e7090.si")
        .unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(inflate(&registry.bytes).unwrap())),
        "0e291eab0c040538b9d1074c81ddc3e2b8559da57ecd98bb72c3ff1d923e9c9c"
    );
    options.profile = BootstrapProfile::Platform83;
    assert!(plan(&input(), &options).is_err());
}

fn options() -> BootstrapOptions {
    BootstrapOptions {
        profile: BootstrapProfile::Platform85,
        mobile_generation: Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap(),
        cache_generations: BTreeMap::new(),
    }
}

#[test]
fn first_apply_builds_the_sixteen_service_rows_not_just_config_promotion() {
    let result = plan(&input(), &options()).unwrap();
    assert_eq!(result.params.len(), 17);
    assert_eq!(result.files.len(), 1);
    assert_eq!(result.created_tables.len(), 0);
    assert_eq!(result.files[0].name, "MobileVersions.dat");
    assert_eq!(
        result.files[0].bytes,
        b"\xef\xbb\xbf{1,11111111-1111-4111-8111-111111111111}"
    );
    let registry = result
        .params
        .iter()
        .find(|row| row.name == "1a621f0f-5568-4183-bd9f-f6ef670e7090.si")
        .unwrap();
    let plain = inflate(&registry.bytes).unwrap();
    let main = ibcmd_restructure_engine::si::parse(&plain).unwrap();
    assert_eq!(
        main.classes,
        [
            "cf4abeab-37b2-11d4-940f-008048da11f9",
            "9cd510ce-abfc-11d4-9434-004095e12fc7",
            "0fe48980-252d-11d6-a3c7-0050bae0a776"
        ]
    );
    assert_eq!(main.records.len(), 3);
    assert_eq!(main.records[0].name, "Configuration");
    assert_eq!(main.records[1].name, "English");
    assert_eq!(main.records[2].name, "ФайловаяБазаПроверка");
    assert_eq!(
        format!("{:x}", Sha256::digest(&plain)),
        "003fc09093c8b93c89e04623bbfbb2df107114d349a86d8be39fa7084add148b"
    );
}

#[test]
fn seed_cache_bodies_match_the_independent_27_and_85_measurements() {
    let result = plan(&input(), &options()).unwrap();
    for (name, expected) in [
        (
            "0b698dcd-501d-42d9-892d-5a9157bc996a.si",
            "4cd8bbc6f5e968624d15c37f21dd76ee0178957e3622c76ae017ed8a2ff1f94b",
        ),
        (
            "2203278d-ef4f-4f68-98f1-feb257d53ecc.si",
            "d88494315e2937c4b3604235ddc47f263ae763ab2429501da9f8cbd0efb4e3b6",
        ),
        (
            "215d232c-9c9e-4f7c-8a87-142cd3797264.si",
            "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
        ),
        (
            "42ed49cc-765d-4314-bc2d-af425af7bf13.si",
            "09bde39394fb740132e9b4d93298b3e7d9695ae69c906577473d1b7e20ef2e65",
        ),
        (
            "59274b8d-4447-4bf4-9d29-bfa099a1de37.si",
            "f374722114f1b795936758ed74803bcc8918b8444ea37c4cfd21bb191e5c9c92",
        ),
        (
            "a07b62f0-1f01-484a-93d9-d42764cedac0.si",
            "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
        ),
        (
            "c40aafd6-c889-4229-807a-851d0bc5bc97.si",
            "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
        ),
        (
            "c77bc206-5935-48ea-b32e-508a572d94f4.si",
            "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
        ),
        (
            "cf8b5e0f-5e46-4cf4-bc6f-204eae2c4e8a.si",
            "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
        ),
        (
            "e05c0074-0404-4b7a-835e-9cacd405960e.si",
            "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
        ),
        (
            "c4629235-4823-4320-b8b5-1d08f4c6d612.si",
            "053a732ae3fd6c437fd7ead78b5315d4098e84790a9280a4afb500137a47bc14",
        ),
        (
            "ea13a2c9-0c2f-40fa-b855-710387e3271d.si",
            "525e4ca526e2bac5b668b5ac97c7fe6e19f5289e51a94e455f81e3caca333b31",
        ),
        (
            "fe8acd6a-22c9-4b5a-aeae-232a1c8324cb.si",
            "53868d60053416cd1d325fe324998e0a8212f85a7aacc54d41e0b6f3baa6a755",
        ),
        (
            "facbfffe-feb2-4d30-8930-a557b185e5c4.si",
            "17b783add738e5c487b8521bbae9581b40177ce9661ab9aa39bba402c0c39595",
        ),
        (
            "fd1b2a86-b7df-4f32-84e2-befd4f3a2331.si",
            "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
        ),
    ] {
        let row = result.params.iter().find(|row| row.name == name).unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(inflate(&row.bytes).unwrap())),
            expected,
            "{name}"
        );
    }
}

#[test]
fn an_existing_or_incomplete_configuration_is_not_bootstrapped() {
    let original = input();
    let mut existing = original.clone();
    existing.active_rows.insert("damaged".into(), vec![]);
    assert!(plan(&existing, &options()).is_err());
    for name in [
        "root",
        "version",
        "versions",
        "afb733a6-eae8-418b-b73c-fb9eb581e093",
    ] {
        let mut broken = original.clone();
        broken.staged_rows.remove(name);
        assert!(plan(&broken, &options()).is_err(), "accepted absent {name}");
    }
    let mut used = original;
    used.params.insert("siVersions".into(), vec![]);
    assert!(plan(&used, &options()).is_err());
}

#[test]
fn declared_module_assets_are_preserved_but_unknown_rows_are_refused() {
    let mut original = input();
    let asset = "6d1c2a0e-1cd0-4f00-9a00-000000000001.0";
    let module =
        ibcmd_module_blob::pack_module_blob_bytes_base_free(b"\xef\xbb\xbf// Module\r\n", None)
            .unwrap();
    original.staged_rows.insert(asset.into(), module.blob);
    let result = plan(&original, &options()).unwrap();
    assert_eq!(result.asset_rows, [asset]);
    let protected_shape =
        ibcmd_module_blob::pack_module_blob_bytes_base_free(&[0xff, 0x00, 0x91], None).unwrap();
    original
        .staged_rows
        .insert(asset.into(), protected_shape.blob);
    assert_eq!(plan(&original, &options()).unwrap().asset_rows, [asset]);
    original.staged_rows.insert(
        asset.into(),
        deflate(b"\xef\xbb\xbf// Plain module\r\n").unwrap(),
    );
    assert_eq!(plan(&original, &options()).unwrap().asset_rows, [asset]);
    for name in [
        "unclassified",
        "33333333-3333-4333-8333-333333333333",
        "33333333-3333-4333-8333-333333333333.0",
        "6d1c2a0e-1cd0-4f00-9a00-000000000001.99",
    ] {
        let mut bad = original.clone();
        bad.staged_rows.insert(name.into(), vec![]);
        assert!(plan(&bad, &options()).is_err(), "accepted {name}");
    }
}

#[test]
fn explicit_cache_generations_make_the_entire_plan_reproducible() {
    let input = input();
    let initial = plan(&input, &options()).unwrap();
    let mut options = options();
    for row in initial
        .params
        .iter()
        .filter(|row| row.name.ends_with(".si"))
    {
        options
            .cache_generations
            .insert(row.name.clone(), Uuid::new_v4());
    }
    let one = plan(&input, &options).unwrap();
    let two = plan(&input, &options).unwrap();
    assert_eq!(one.params, two.params);
    assert_eq!(one.files, two.files);
    assert_eq!(one.preserved_platform_state.len(), 4);
    options
        .cache_generations
        .insert("missing.si".into(), Uuid::new_v4());
    assert!(plan(&input, &options).is_err());
}

#[test]
fn malformed_module_framing_stops_bootstrap() {
    let mut input = input();
    input
        .staged_rows
        .insert("6d1c2a0e-1cd0-4f00-9a00-000000000001.0".into(), vec![42]);
    assert!(plan(&input, &options()).is_err());
}

#[test]
fn initial_catalogs_and_documents_match_native_on_both_profiles() {
    for (profile, count, expected_registry, expected_types) in [
        (
            BootstrapProfile::Platform83,
            1,
            "6513220c21e85916aae143820c869589d4c3990b4992cbb212c471158f97889b",
            "1e5e2df819e30a6d3fbf29f877decab2b59cc1b6ef17b3138882ee7bded4d18c",
        ),
        (
            BootstrapProfile::Platform83,
            2,
            "7f4b27c9e5b499c301f3ccdc722c5df765fd6ca5c7c735b6f86a23a3b8433b29",
            "3c35bb89d0f0e151a262e0f99712cc254963b08a66e630a10300e4157c1733aa",
        ),
        (
            BootstrapProfile::Platform85,
            1,
            "d0c3e065d12e7c95c9e5744024663af7289d5997714e0b3618c16bcfa4358904",
            "aefa45a4426444b5b29da93b40ea29408b10573aa0752a707c8cade34e5b2d5b",
        ),
        (
            BootstrapProfile::Platform85,
            2,
            "4cc80825a2dfc1e2914e637acfd403e73c647bc6ffeee7585406f387ffff2f11",
            "327b76e8c4c35ed41c0d5195f9058ccaa13beafa1dc22ecde786e3865d72fb6e",
        ),
    ] {
        let mut options = options();
        options.profile = profile;
        let result = plan(&object_input(profile, false, Some(count)), &options).unwrap();
        assert_eq!(result.created_tables.len(), count + 1);
        assert_eq!(result.names.max, 54 + count as u64 * 2);
        assert_eq!(
            result
                .names
                .number_of("00000000-0000-0000-0000-000000000000", "Consts"),
            Some(result.names.max)
        );
        let expected_schema = if count == 1 {
            vec![
                "d77aa8bdb9a449e171ac3691a78d2d3cbfb5d456eb730c4d88a2a71863b55e4b",
                "c246825a260a2b10c53884ce79cf89ff7521d373982dfa1909d41da9aca869a7",
            ]
        } else {
            vec![
                "d77aa8bdb9a449e171ac3691a78d2d3cbfb5d456eb730c4d88a2a71863b55e4b",
                "6ae90e56218b059576f51420185fa3935baf00af9f56dc8fa137d359b98a7d0b",
                "e1b00ed4dc93ec7e292630b87d4ef43a9a15000ec3dbb635f295db3f1912bb95",
            ]
        };
        let actual_schema = result
            .schema
            .tables()
            .iter()
            .map(|entry| {
                format!(
                    "{:x}",
                    Sha256::digest(ibcmd_metadata_model::metadata_model::brace::serialize_row(
                        entry
                    ))
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            actual_schema, expected_schema,
            "{profile:?}/{count} schema entries"
        );
        let all_expected: &[(&str, &str)] = match (profile, count) {
            (BootstrapProfile::Platform83, 1) => &[
                (
                    "0b698dcd-501d-42d9-892d-5a9157bc996a.si",
                    "4cd8bbc6f5e968624d15c37f21dd76ee0178957e3622c76ae017ed8a2ff1f94b",
                ),
                (
                    "1a621f0f-5568-4183-bd9f-f6ef670e7090.si",
                    "6513220c21e85916aae143820c869589d4c3990b4992cbb212c471158f97889b",
                ),
                (
                    "215d232c-9c9e-4f7c-8a87-142cd3797264.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "2203278d-ef4f-4f68-98f1-feb257d53ecc.si",
                    "1e5e2df819e30a6d3fbf29f877decab2b59cc1b6ef17b3138882ee7bded4d18c",
                ),
                (
                    "42ed49cc-765d-4314-bc2d-af425af7bf13.si",
                    "97e94b893d5702fe542e449b34cf8b2bae6745f7ecac651d35fd55651a212ecc",
                ),
                (
                    "59274b8d-4447-4bf4-9d29-bfa099a1de37.si",
                    "f374722114f1b795936758ed74803bcc8918b8444ea37c4cfd21bb191e5c9c92",
                ),
                (
                    "a07b62f0-1f01-484a-93d9-d42764cedac0.si",
                    "9ca89fe58f376de515d521d6cecc4f5dcb593d8a2c2ccb2e29011b709c048612",
                ),
                (
                    "c40aafd6-c889-4229-807a-851d0bc5bc97.si",
                    "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
                ),
                (
                    "c4629235-4823-4320-b8b5-1d08f4c6d612.si",
                    "864990e2d07585a8637442d9b5024dfbf34993749d47fdbd7727592a88aca660",
                ),
                (
                    "c77bc206-5935-48ea-b32e-508a572d94f4.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "cf8b5e0f-5e46-4cf4-bc6f-204eae2c4e8a.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "e05c0074-0404-4b7a-835e-9cacd405960e.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "ea13a2c9-0c2f-40fa-b855-710387e3271d.si",
                    "c09766aebc3cc399db7a7e26cc2993c9876073c0107545d4ed84dc8d469c99f6",
                ),
                (
                    "facbfffe-feb2-4d30-8930-a557b185e5c4.si",
                    "17b783add738e5c487b8521bbae9581b40177ce9661ab9aa39bba402c0c39595",
                ),
                (
                    "fd1b2a86-b7df-4f32-84e2-befd4f3a2331.si",
                    "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
                ),
                (
                    "fe8acd6a-22c9-4b5a-aeae-232a1c8324cb.si",
                    "9a21cf78b1dc8f3874563ecfb4d75878f4fe81cf450dd433b57a7efa5152e9d9",
                ),
            ],
            (BootstrapProfile::Platform83, 2) => &[
                (
                    "0b698dcd-501d-42d9-892d-5a9157bc996a.si",
                    "4cd8bbc6f5e968624d15c37f21dd76ee0178957e3622c76ae017ed8a2ff1f94b",
                ),
                (
                    "1a621f0f-5568-4183-bd9f-f6ef670e7090.si",
                    "7f4b27c9e5b499c301f3ccdc722c5df765fd6ca5c7c735b6f86a23a3b8433b29",
                ),
                (
                    "215d232c-9c9e-4f7c-8a87-142cd3797264.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "2203278d-ef4f-4f68-98f1-feb257d53ecc.si",
                    "3c35bb89d0f0e151a262e0f99712cc254963b08a66e630a10300e4157c1733aa",
                ),
                (
                    "42ed49cc-765d-4314-bc2d-af425af7bf13.si",
                    "d949a5f23a2fd073b3b5d3e7789b5d5b9f213447b9f37b8e12ec5b5e34c927c5",
                ),
                (
                    "59274b8d-4447-4bf4-9d29-bfa099a1de37.si",
                    "f374722114f1b795936758ed74803bcc8918b8444ea37c4cfd21bb191e5c9c92",
                ),
                (
                    "a07b62f0-1f01-484a-93d9-d42764cedac0.si",
                    "448a90ed4363ad603132abbd8fbd93507ff18b502a1c52b4dc2a9335f46bd9da",
                ),
                (
                    "c40aafd6-c889-4229-807a-851d0bc5bc97.si",
                    "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
                ),
                (
                    "c4629235-4823-4320-b8b5-1d08f4c6d612.si",
                    "8f58c3400cbc1ca20520101c9d72d2aec031960024a71c65eec09d456b863f36",
                ),
                (
                    "c77bc206-5935-48ea-b32e-508a572d94f4.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "cf8b5e0f-5e46-4cf4-bc6f-204eae2c4e8a.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "e05c0074-0404-4b7a-835e-9cacd405960e.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "ea13a2c9-0c2f-40fa-b855-710387e3271d.si",
                    "71e76bc0f9af1332c20da4f71d3d5c7cb36008fbd8d5c0d604362e815b422e9d",
                ),
                (
                    "facbfffe-feb2-4d30-8930-a557b185e5c4.si",
                    "17b783add738e5c487b8521bbae9581b40177ce9661ab9aa39bba402c0c39595",
                ),
                (
                    "fd1b2a86-b7df-4f32-84e2-befd4f3a2331.si",
                    "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
                ),
                (
                    "fe8acd6a-22c9-4b5a-aeae-232a1c8324cb.si",
                    "f5883bd4bee1852bfcd1b6ad10aadad7cae7e247e077e49593fdf2fc25c7d685",
                ),
            ],
            (BootstrapProfile::Platform85, 1) => &[
                (
                    "0b698dcd-501d-42d9-892d-5a9157bc996a.si",
                    "4cd8bbc6f5e968624d15c37f21dd76ee0178957e3622c76ae017ed8a2ff1f94b",
                ),
                (
                    "1a621f0f-5568-4183-bd9f-f6ef670e7090.si",
                    "d0c3e065d12e7c95c9e5744024663af7289d5997714e0b3618c16bcfa4358904",
                ),
                (
                    "215d232c-9c9e-4f7c-8a87-142cd3797264.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "2203278d-ef4f-4f68-98f1-feb257d53ecc.si",
                    "aefa45a4426444b5b29da93b40ea29408b10573aa0752a707c8cade34e5b2d5b",
                ),
                (
                    "42ed49cc-765d-4314-bc2d-af425af7bf13.si",
                    "2fe4095bfc8c941be083a21b8822dd2321bb8160fc8114659bd0a271d5afc59f",
                ),
                (
                    "59274b8d-4447-4bf4-9d29-bfa099a1de37.si",
                    "f374722114f1b795936758ed74803bcc8918b8444ea37c4cfd21bb191e5c9c92",
                ),
                (
                    "a07b62f0-1f01-484a-93d9-d42764cedac0.si",
                    "a6f73e312234a5a1828805b49542902c97f4a504e08f7a1f27f0403746731d78",
                ),
                (
                    "c40aafd6-c889-4229-807a-851d0bc5bc97.si",
                    "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
                ),
                (
                    "c4629235-4823-4320-b8b5-1d08f4c6d612.si",
                    "e79981475d61b079a55fcdd452836bc8e2c428167306c521e2af5283f7eb3246",
                ),
                (
                    "c77bc206-5935-48ea-b32e-508a572d94f4.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "cf8b5e0f-5e46-4cf4-bc6f-204eae2c4e8a.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "e05c0074-0404-4b7a-835e-9cacd405960e.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "ea13a2c9-0c2f-40fa-b855-710387e3271d.si",
                    "c09766aebc3cc399db7a7e26cc2993c9876073c0107545d4ed84dc8d469c99f6",
                ),
                (
                    "facbfffe-feb2-4d30-8930-a557b185e5c4.si",
                    "17b783add738e5c487b8521bbae9581b40177ce9661ab9aa39bba402c0c39595",
                ),
                (
                    "fd1b2a86-b7df-4f32-84e2-befd4f3a2331.si",
                    "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
                ),
                (
                    "fe8acd6a-22c9-4b5a-aeae-232a1c8324cb.si",
                    "9aabef7be04f84d11b5b08afee14af4a420e3be2d9eff02684e72a0b198cbb42",
                ),
            ],
            (BootstrapProfile::Platform85, 2) => &[
                (
                    "0b698dcd-501d-42d9-892d-5a9157bc996a.si",
                    "4cd8bbc6f5e968624d15c37f21dd76ee0178957e3622c76ae017ed8a2ff1f94b",
                ),
                (
                    "1a621f0f-5568-4183-bd9f-f6ef670e7090.si",
                    "4cc80825a2dfc1e2914e637acfd403e73c647bc6ffeee7585406f387ffff2f11",
                ),
                (
                    "215d232c-9c9e-4f7c-8a87-142cd3797264.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "2203278d-ef4f-4f68-98f1-feb257d53ecc.si",
                    "327b76e8c4c35ed41c0d5195f9058ccaa13beafa1dc22ecde786e3865d72fb6e",
                ),
                (
                    "42ed49cc-765d-4314-bc2d-af425af7bf13.si",
                    "446f8efd183e2f4da276fb59675353f375721f8540b034cd33fa82fd5e711703",
                ),
                (
                    "59274b8d-4447-4bf4-9d29-bfa099a1de37.si",
                    "f374722114f1b795936758ed74803bcc8918b8444ea37c4cfd21bb191e5c9c92",
                ),
                (
                    "a07b62f0-1f01-484a-93d9-d42764cedac0.si",
                    "df64d6fc65fff16a7d7a5c0ac88c0d0c89c3a8287cd3a392b42e823f79ad3440",
                ),
                (
                    "c40aafd6-c889-4229-807a-851d0bc5bc97.si",
                    "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
                ),
                (
                    "c4629235-4823-4320-b8b5-1d08f4c6d612.si",
                    "45ba6024828b734bc95b41c6fd38d1a95a83f6af3be4edb56c73870d1017273c",
                ),
                (
                    "c77bc206-5935-48ea-b32e-508a572d94f4.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "cf8b5e0f-5e46-4cf4-bc6f-204eae2c4e8a.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "e05c0074-0404-4b7a-835e-9cacd405960e.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "ea13a2c9-0c2f-40fa-b855-710387e3271d.si",
                    "71e76bc0f9af1332c20da4f71d3d5c7cb36008fbd8d5c0d604362e815b422e9d",
                ),
                (
                    "facbfffe-feb2-4d30-8930-a557b185e5c4.si",
                    "17b783add738e5c487b8521bbae9581b40177ce9661ab9aa39bba402c0c39595",
                ),
                (
                    "fd1b2a86-b7df-4f32-84e2-befd4f3a2331.si",
                    "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
                ),
                (
                    "fe8acd6a-22c9-4b5a-aeae-232a1c8324cb.si",
                    "64f6988d8fa39051f7f8b23a1d97303308b6b0c584fa4d4a744deec64854fa84",
                ),
            ],
            _ => unreachable!(),
        };
        assert_eq!(all_expected.len(), 16);
        for (name, expected) in all_expected {
            let row = result.params.iter().find(|row| row.name == *name).unwrap();
            assert_eq!(
                format!("{:x}", Sha256::digest(inflate(&row.bytes).unwrap())),
                *expected,
                "{profile:?}/{count}/{name}"
            );
        }
        for (name, expected) in [
            ("1a621f0f-5568-4183-bd9f-f6ef670e7090.si", expected_registry),
            ("2203278d-ef4f-4f68-98f1-feb257d53ecc.si", expected_types),
        ] {
            let row = result.params.iter().find(|row| row.name == name).unwrap();
            assert_eq!(
                format!("{:x}", Sha256::digest(inflate(&row.bytes).unwrap())),
                expected,
                "{profile:?}/{count}/{name}"
            );
        }
    }
}

#[test]
fn either_initial_physical_family_matches_native_without_a_neighbour() {
    for (profile, catalogs, document, expected) in [
        (
            BootstrapProfile::Platform83,
            1,
            false,
            "5d6b55a6f8810f81594327c11dd172a1799a252aa13a0545a76ee728c807b051",
        ),
        (
            BootstrapProfile::Platform83,
            0,
            true,
            "fa2f312f0cd6db69f3eca45007049cbdbf9e731028b0120630824b6dda727b3b",
        ),
        (
            BootstrapProfile::Platform85,
            1,
            false,
            "3d9f285d53a58c9e2120c0bb6ada37b4c6fd818dd5208b8289670f7eaf3fae56",
        ),
        (
            BootstrapProfile::Platform85,
            0,
            true,
            "fb357e0aa1da089cd5faca3a166bc5fe68bb9227a9dd09232098147d7e5674f5",
        ),
    ] {
        let mut options = options();
        options.profile = profile;
        let result = plan(
            &single_source_input(profile, false, Some(catalogs), document),
            &options,
        )
        .unwrap();
        assert_eq!(result.created_tables.len(), 1);
        assert_eq!(result.names.max, if document { 54 } else { 55 });
        let rows = result
            .params
            .iter()
            .filter(|row| row.name.ends_with(".si"))
            .map(|row| (&row.name, inflate(&row.bytes).unwrap()))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(rows.len(), 16);
        let mut hash = Sha256::new();
        for (name, data) in rows {
            hash.update((name.len() as u64).to_le_bytes());
            hash.update(name.as_bytes());
            hash.update((data.len() as u64).to_le_bytes());
            hash.update(data);
        }
        assert_eq!(
            format!("{:x}", hash.finalize()),
            expected,
            "{profile:?}/{catalogs}/{document}"
        );
    }
}

#[test]
fn initial_allocation_refuses_an_exhausted_counter_before_output() {
    let mut input = object_input(BootstrapProfile::Platform85, false, Some(1));
    input.params.insert(
        "DBNames".into(),
        deflate(b"{18446744073709551615,{0}}").unwrap(),
    );
    assert!(
        plan(&input, &options())
            .unwrap_err()
            .to_string()
            .contains("counter exhausted")
    );
}

#[test]
fn malformed_configuration_service_rows_are_not_published() {
    for row in ["version", "versions"] {
        for bytes in [vec![42], deflate(b"*").unwrap()] {
            let mut input = input();
            input.staged_rows.insert(row.into(), bytes);
            assert!(
                plan(&input, &options()).is_err(),
                "accepted malformed {row}"
            );
        }
    }
}

fn regenerate_versions(input: &mut BootstrapInput) {
    let names = input.staged_rows.keys().cloned().collect::<Vec<_>>();
    input.staged_rows.insert(
        "versions".into(),
        deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
    );
}

#[test]
fn configuration_service_inventory_is_complete_and_optional_bodies_stay_optional() {
    let mut missing_version = input();
    let names = missing_version
        .staged_rows
        .keys()
        .filter(|name| !name.ends_with(".0"))
        .cloned()
        .collect::<Vec<_>>();
    missing_version.staged_rows.insert(
        "versions".into(),
        deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
    );
    assert!(plan(&missing_version, &options()).is_err());
    missing_version
        .staged_rows
        .retain(|name, _| !name.ends_with(".0"));
    regenerate_versions(&mut missing_version);
    assert!(plan(&missing_version, &options()).is_ok());
    let mut unbound = input();
    let mut names = unbound.staged_rows.keys().cloned().collect::<Vec<_>>();
    names.push("not-stored".into());
    unbound.staged_rows.insert(
        "versions".into(),
        deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
    );
    assert!(plan(&unbound, &options()).is_err());
}

#[test]
fn every_stored_metadata_and_service_stream_must_end_exactly() {
    let original = input();
    for (name, bytes) in &original.staged_rows {
        for truncate in [false, true] {
            let mut input = original.clone();
            let mut malformed = bytes.clone();
            if truncate {
                malformed.pop();
            } else {
                malformed.push(42);
            }
            input.staged_rows.insert(name.clone(), malformed);
            assert!(
                plan(&input, &options()).is_err(),
                "accepted {name}, truncated={truncate}"
            );
        }
    }
}

#[test]
fn version_profile_must_match_the_configuration_descriptor() {
    for body in [
        "{{216,0,{80327,0}}}",
        "{{999,0,{80501,0}}}",
        "{{217,0,{80501,1,{00000000-0000-0000-0000-000000000000}}}}",
    ] {
        let mut input = input();
        input
            .staged_rows
            .insert("version".into(), deflate(body.as_bytes()).unwrap());
        assert!(plan(&input, &options()).is_err(), "accepted {body}");
    }
}

#[test]
fn dbnames_compressed_stream_must_end_exactly() {
    let mut input = input();
    input.params.get_mut("DBNames").unwrap().push(42);
    assert!(plan(&input, &options()).is_err());
}

#[test]
fn native_linux_85_legacy_version_is_admitted_without_rewriting_it() {
    let mut input = input();
    let legacy = deflate(b"{{216,0,{80501,0}}}").unwrap();
    input.staged_rows.insert("version".into(), legacy.clone());
    assert!(plan(&input, &options()).is_ok());
    assert_eq!(input.staged_rows["version"], legacy);
    let mut old_profile = options();
    old_profile.profile = BootstrapProfile::Platform83;
    assert!(plan(&input, &old_profile).is_err());
}

#[test]
fn native_initial_versions_may_omit_embedded_service_names() {
    use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row, serialize_row};
    let mut input = input();
    let mut tree = parse_row(&inflate(&input.staged_rows["versions"]).unwrap()).unwrap();
    let Brace::List(ref mut fields) = tree else {
        unreachable!()
    };
    let mut kept = fields[..4].to_vec();
    for pair in fields[4..].chunks_exact(2) {
        if !["root", "version", "versions"].contains(&pair[0].as_str().unwrap()) {
            kept.extend_from_slice(pair);
        }
    }
    kept[1] = Brace::num((kept.len() / 2 - 1) as i64);
    input.staged_rows.insert(
        "versions".into(),
        deflate(&serialize_row(&Brace::List(kept))).unwrap(),
    );
    assert!(plan(&input, &options()).is_ok());
}

#[test]
fn catalog_and_document_declared_script_assets_preserve_their_payloads() {
    use ibcmd_compiler_families::compiler::families::assets::{
        SourceAssetRegistry, SourceAssetRole,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut input = object_input(profile, false, Some(1));
        let mut options = options();
        options.profile = profile;
        let before = plan(&input, &options).unwrap();
        let body = input
            .staged_rows
            .iter()
            .find(|(name, _)| name.ends_with(".0"))
            .unwrap()
            .1
            .clone();
        let mut added = Vec::new();
        for kind in ["Catalog", "Document"] {
            let uuids = descriptor_names(&input, kind);
            assert_eq!(uuids.len(), 1);
            for route in SourceAssetRegistry.routes_for_family(kind).filter(|route| {
                matches!(
                    route.role(),
                    SourceAssetRole::ObjectModule | SourceAssetRole::ManagerModule
                )
            }) {
                let name = format!("{}{}", uuids[0], route.suffix());
                input.staged_rows.insert(name.clone(), body.clone());
                added.push(name);
            }
        }
        assert_eq!(added.len(), 4);
        regenerate_versions(&mut input);
        let after = plan(&input, &options).unwrap();
        for name in added {
            assert!(after.asset_rows.contains(&name));
            assert_eq!(input.staged_rows[&name], body);
        }
        assert_eq!(after.schema, before.schema);
        assert_eq!(after.names, before.names);
        for row in after.params.iter().filter(|row| row.name.ends_with(".si")) {
            assert_eq!(
                inflate(&row.bytes).unwrap(),
                inflate(
                    &before
                        .params
                        .iter()
                        .find(|other| other.name == row.name)
                        .unwrap()
                        .bytes
                )
                .unwrap()
            );
        }
    }
}

fn descriptor_names(input: &BootstrapInput, kind: &str) -> Vec<String> {
    let root =
        ibcmd_restructure_engine::restructure::plan::configuration_uuid(&input.staged_rows["root"])
            .unwrap();
    let tree = ibcmd_metadata_model::metadata_model::brace::parse_row(
        &inflate(&input.staged_rows[&root]).unwrap(),
    )
    .unwrap();
    ibcmd_metadata_model::metadata_model::root::export::configuration_service_facts(&tree)
        .unwrap()
        .children
        .into_iter()
        .find(|(candidate, _)| candidate == kind)
        .unwrap()
        .1
}

#[test]
fn initial_descriptor_identity_must_match_its_stored_row() {
    let mut input = object_input(BootstrapProfile::Platform85, false, Some(2));
    let keys = descriptor_names(&input, "Catalog");
    let first = inflate(&input.staged_rows[&keys[0]]).unwrap();
    let second = inflate(&input.staged_rows[&keys[1]]).unwrap();
    input.staged_rows.insert(
        keys[0].clone(),
        deflate(
            String::from_utf8(first)
                .unwrap()
                .replace(&keys[0], &keys[1])
                .as_bytes(),
        )
        .unwrap(),
    );
    input.staged_rows.insert(
        keys[1].clone(),
        deflate(
            String::from_utf8(second)
                .unwrap()
                .replace(&keys[1], &keys[0])
                .as_bytes(),
        )
        .unwrap(),
    );
    assert!(
        plan(&input, &options()).is_err(),
        "published descriptors with swapped identities"
    );
}

#[test]
fn initial_descriptor_unknown_tag_must_not_skip_physical_generation() {
    use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row, serialize_row};
    let mut input = object_input(BootstrapProfile::Platform85, false, Some(1));
    let name = descriptor_names(&input, "Catalog").pop().unwrap();
    let mut tree = parse_row(&inflate(&input.staged_rows[&name]).unwrap()).unwrap();
    let Brace::List(outer) = &mut tree else {
        unreachable!()
    };
    let Brace::List(owner) = &mut outer[1] else {
        unreachable!()
    };
    owner[0] = Brace::num(999);
    input
        .staged_rows
        .insert(name, deflate(&serialize_row(&tree)).unwrap());
    assert!(
        plan(&input, &options()).is_err(),
        "published physical metadata with an unknown record tag"
    );
}

#[test]
fn initial_root_envelope_is_checked_in_full() {
    use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row, serialize_row};
    let mut input = input();
    let mut tree = parse_row(&inflate(&input.staged_rows["root"]).unwrap()).unwrap();
    let Brace::List(outer) = &mut tree else {
        unreachable!()
    };
    outer[0] = Brace::num(999);
    input
        .staged_rows
        .insert("root".into(), deflate(&serialize_row(&tree)).unwrap());
    assert!(
        plan(&input, &options()).is_err(),
        "published an unknown root envelope"
    );
}

fn configuration_module_group(profile: BootstrapProfile) -> String {
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/file-infobase");
    let source = match profile {
        BootstrapProfile::Platform83 => fixtures.join("empty-xml-8.3.27/Configuration.xml"),
        BootstrapProfile::Platform85 => fixtures.join("tiny-source/Configuration.xml"),
    };
    let bytes = std::fs::read(source).unwrap();
    let xml = ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(&bytes).unwrap();
    xml.object()
        .unwrap()
        .child("InternalInfo")
        .unwrap()
        .children_named("ContainedObject")
        .next()
        .unwrap()
        .child_text("ObjectId")
        .unwrap()
        .trim()
        .to_owned()
}

#[test]
fn configuration_assets_use_the_declared_module_group() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut input = profile_input(profile);
        let group = configuration_module_group(profile);
        let before = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..Default::default()
            },
        )
        .unwrap();
        let payload =
            ibcmd_module_blob::pack_module_blob_bytes_base_free(b"// configuration script", None)
                .unwrap()
                .blob;
        let name = format!("{group}.6");
        input.staged_rows.insert(name.clone(), payload.clone());
        regenerate_versions(&mut input);
        let result = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(result.asset_rows.contains(&name));
        assert_eq!(input.staged_rows[&name], payload);
        for row in &result.params {
            if row.name.ends_with(".si") {
                let original = before
                    .params
                    .iter()
                    .find(|original| original.name == row.name)
                    .unwrap();
                assert_eq!(
                    inflate(&row.bytes).unwrap(),
                    inflate(&original.bytes).unwrap(),
                    "{}",
                    row.name
                );
            }
        }
    }
}

#[test]
fn root_interface_assets_are_checked_and_preserved_on_both_profiles() {
    use ibcmd_compiler_families::compiler::{
        bodies::{
            command_interface::{CommandInterfaceModel, command_interface_plaintext},
            interface_assets::{
                ClientApplicationInterfaceModel, HomePageWorkAreaModel,
                client_application_interface_plaintext, home_page_work_area_plaintext,
            },
        },
        families::assets::{SourceAssetRegistry, SourceAssetRole},
    };
    let source = [
        (
            SourceAssetRole::HomePageWorkArea,
            home_page_work_area_plaintext(&HomePageWorkAreaModel {
                template: "0",
                left_column: Vec::new(),
                right_column: Vec::new(),
                ma_command_interface_displays: "2",
            })
            .unwrap(),
        ),
        (
            SourceAssetRole::ClientApplicationInterface,
            client_application_interface_plaintext(&ClientApplicationInterfaceModel {
                top: Vec::new(),
                left: Vec::new(),
                bottom: Vec::new(),
                panel_defs: Vec::new(),
            })
            .unwrap(),
        ),
        (
            SourceAssetRole::CommandInterface,
            command_interface_plaintext(&CommandInterfaceModel::default()).unwrap(),
        ),
        (
            SourceAssetRole::MainSectionCommandInterface,
            command_interface_plaintext(&CommandInterfaceModel::default()).unwrap(),
        ),
    ];
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for (role, plain) in &source {
            let mut input = profile_input(profile);
            let group = configuration_module_group(profile);
            let route = SourceAssetRegistry.route("Configuration", *role).unwrap();
            let name = format!("{group}{}", route.suffix());
            let stored = deflate(plain).unwrap();
            input.staged_rows.insert(name.clone(), stored.clone());
            regenerate_versions(&mut input);
            let result = plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..Default::default()
                },
            )
            .unwrap();
            assert!(result.asset_rows.contains(&name));
            assert_eq!(input.staged_rows[&name], stored);
            for plain in [b"{999}".to_vec(), [plain.as_slice(), b"{0}"].concat()] {
                input
                    .staged_rows
                    .insert(name.clone(), deflate(&plain).unwrap());
                assert!(
                    plan(
                        &input,
                        &BootstrapOptions {
                            profile,
                            ..Default::default()
                        }
                    )
                    .is_err()
                );
            }
        }
    }
}

#[test]
fn configuration_assets_refuse_unrelated_or_descriptor_owners() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = profile_input(profile);
        let configuration = ibcmd_restructure::configuration_service::parse_root_plain(
            &inflate(&original.staged_rows["root"]).unwrap(),
        )
        .unwrap()
        .configuration_uuid;
        let mut owners = vec![configuration, Uuid::new_v4().to_string()];
        owners.extend(descriptor_names(&original, "CommonModule"));
        for owner in owners {
            assert_ne!(owner, configuration_module_group(profile));
            let mut input = original.clone();
            input.staged_rows.insert(
                format!("{owner}.6"),
                ibcmd_module_blob::pack_module_blob_bytes_base_free(b"// script", None)
                    .unwrap()
                    .blob,
            );
            regenerate_versions(&mut input);
            assert!(
                plan(
                    &input,
                    &BootstrapOptions {
                        profile,
                        ..Default::default()
                    }
                )
                .is_err()
            );
        }
    }
}

#[test]
fn configuration_module_group_cannot_be_malformed_nil_or_a_child_descriptor() {
    use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row, serialize_row};
    fn replace(node: &mut Brace, from: &str, to: &str) {
        match node {
            Brace::Atom(value) if value == from => {
                *value = to.to_owned();
            }
            Brace::List(items) => {
                for item in items {
                    replace(item, from, to);
                }
            }
            _ => {}
        }
    }
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = profile_input(profile);
        let configuration = ibcmd_restructure::configuration_service::parse_root_plain(
            &inflate(&original.staged_rows["root"]).unwrap(),
        )
        .unwrap()
        .configuration_uuid;
        let group = configuration_module_group(profile);
        let child = descriptor_names(&original, "CommonModule")[0].clone();
        for invalid in ["invalid-group".to_owned(), Uuid::nil().to_string(), child] {
            let mut input = original.clone();
            let mut row = parse_row(&inflate(&input.staged_rows[&configuration]).unwrap()).unwrap();
            replace(&mut row, &group, &invalid);
            input.staged_rows.insert(
                configuration.clone(),
                deflate(&serialize_row(&row)).unwrap(),
            );
            regenerate_versions(&mut input);
            assert!(
                plan(
                    &input,
                    &BootstrapOptions {
                        profile,
                        ..Default::default()
                    }
                )
                .is_err()
            );
        }
    }
}

fn attribute_xml(uuid: &str, name: &str, catalog: bool) -> String {
    format!(
        r#"<Attribute uuid="{uuid}"><Properties><Name>{name}</Name><Synonym/><Comment/>
    <Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>12</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type>
    <PasswordMode>false</PasswordMode><Format/><EditFormat/><ToolTip/><MarkNegatives>false</MarkNegatives><Mask/><MultiLine>false</MultiLine><ExtendedEdit>false</ExtendedEdit>
    <MinValue xsi:nil="true"/><MaxValue xsi:nil="true"/><FillFromFillingValue>false</FillFromFillingValue><FillValue xsi:type="xs:string"/><FillChecking>DontCheck</FillChecking>
    <ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems><ChoiceParameterLinks/><ChoiceParameters/><QuickChoice>Auto</QuickChoice><CreateOnInput>Auto</CreateOnInput><ChoiceForm/><LinkByType/><ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>
    {usage}<Indexing>DontIndex</Indexing><FullTextSearch>Use</FullTextSearch><DataHistory>Use</DataHistory></Properties></Attribute>"#,
        usage = if catalog { "<Use>ForItem</Use>" } else { "" }
    )
}

#[test]
fn initial_catalog_and_document_attributes_have_first_use_registry_bindings() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                own_attributes: true,
                ..Default::default()
            },
        );
        let mut options = options();
        options.profile = profile;
        let result = plan(&input, &options).expect("first object attributes must be fully planned");
        assert_eq!(result.created_tables.len(), 2);
        for id in [Uuid::from_u128(1001), Uuid::from_u128(2001)] {
            assert!(result.names.number_of(&id.to_string(), "Fld").is_some());
        }
    }
}

fn section_xml(kind: &str, owner: &str, base: u128, length: u32, full_types: bool) -> String {
    let uuid = Uuid::from_u128(base);
    let type_id = Uuid::from_u128(base + 1);
    let type_value = Uuid::from_u128(base + 2);
    let row_id = Uuid::from_u128(base + 3);
    let row_value = Uuid::from_u128(base + 4);
    let prefix = if kind == "Catalogs" {
        "Catalog"
    } else {
        "Document"
    };
    let mut attr = attribute_xml(&Uuid::from_u128(base + 5).to_string(), "LineText", false)
        .replace("<FillFromFillingValue>false</FillFromFillingValue>", "")
        .replace(r#"<FillValue xsi:type="xs:string"/>"#, "");
    if full_types {
        attr.push_str(
            &builtin_attributes(base + 20, false)
                .replace("<FillFromFillingValue>false</FillFromFillingValue>", "")
                .replace(r#"<FillValue xsi:type="xs:string"/>"#, ""),
        );
    }
    format!(
        r#"<TabularSection uuid="{uuid}"><InternalInfo>
    <xr:GeneratedType name="{prefix}TabularSection.{owner}.Rows" category="TabularSection"><xr:TypeId>{type_id}</xr:TypeId><xr:ValueId>{type_value}</xr:ValueId></xr:GeneratedType>
    <xr:GeneratedType name="{prefix}TabularSectionRow.{owner}.Rows" category="TabularSectionRow"><xr:TypeId>{row_id}</xr:TypeId><xr:ValueId>{row_value}</xr:ValueId></xr:GeneratedType>
    </InternalInfo><Properties><Name>Rows</Name><Synonym/><Comment/><ToolTip/><FillChecking>DontCheck</FillChecking><StandardAttributes/>{usage}<LineNumberLength>{length}</LineNumberLength></Properties><ChildObjects>{attr}</ChildObjects></TabularSection>"#,
        usage = if kind == "Catalogs" {
            "<Use>ForItem</Use>"
        } else {
            ""
        }
    )
}
#[test]
fn initial_section_line_number_length_controls_schema_and_xdto() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for length in 5..=9 {
            let input = member_source_input(
                profile,
                false,
                Some(1),
                true,
                MemberSource {
                    own_attributes: true,
                    line_length: Some(length),
                    ..Default::default()
                },
            );
            let mut opts = options();
            opts.profile = profile;
            let result = plan(&input, &opts).unwrap();
            let mut sections = 0;
            for position in 0..result.schema.len() {
                for section in result.schema.view(position).unwrap().subtables().unwrap() {
                    sections += 1;
                    let fields = section.fields().unwrap();
                    let line = fields
                        .iter()
                        .find(|field| field.name.starts_with("LineNo"))
                        .unwrap();
                    assert_eq!(
                        line.types[0].a,
                        u64::from(length),
                        "stored LineNumberLength must set field precision"
                    );
                }
            }
            assert_eq!(sections, 2);
            let xdto = result
                .params
                .iter()
                .find(|row| row.name == ibcmd_restructure::service_cache::rows::XDTO)
                .unwrap();
            let text =
                ibcmd_restructure_engine::restructure::caches::xdto_types::XdtoModel::from_stored(
                    &xdto.bytes,
                )
                .unwrap()
                .xml;
            assert_eq!(
                text.matches(&format!("upperBound=\"{}\"", 10u64.pow(length) - 1))
                    .count(),
                2
            );
        }
    }
}

#[derive(Default)]
struct MemberSource {
    wide_templates: u8,
    extra_modules: usize,
    enumerations: bool,
    coverage_enumerations: bool,
    own_attributes: bool,
    catalog_fields: [Vec<u128>; 2],
    line_length: Option<u32>,
    common_form: bool,
    full_types: bool,
    owned_forms: bool,
    owned_form_help: bool,
    common_resources: Option<common_resources::Case>,
    common_attributes: Option<common_attributes::Mode>,
    registry_cohort: Option<bool>,
    wsc_const_reservation: Option<bool>,
    generated_type_cohort: Option<bool>,
    generated_type_standalone: Option<&'static str>,
    command_group_cohort: Option<bool>,
    common_command_cohort: Option<bool>,
    command_module: bool,
    filter_criteria: Option<filter_criteria::Mode>,
    subsystems: bool,
    subsystem_composition: bool,
    subsystem_multiline: Option<bool>,
    other_owned: bool,
    styles: bool,
    roles: bool,
    exchange_plans: Option<bool>,
    exchange_owned_fields: bool,
    exchange_edge_fields: bool,
    exchange_invalid_section_index: bool,
    scheduled_jobs: Option<scheduled_jobs::Mode>,
    constant_options: Option<constants::Mode>,
    bots: bool,
    common_form_descriptors: bool,
    sequences: Option<sequences::Mode>,
    document_journals: Option<document_journals::Mode>,
    nonpersistent: Option<nonpersistent::Mode>,
    information_registers: Option<information_registers::Mode>,
    accumulation_registers: Option<accumulation_registers::Mode>,
    calculation_families: Option<calculation_families::Mode>,
    characteristic_charts: Option<characteristic_charts::Mode>,
    account_charts: Option<account_charts::Mode>,
    business_task: Option<business_task::Mode>,
    multiline_display: Option<bool>,
    accounting_registers: Option<accounting_registers::Mode>,
    publication_gaps: Option<publication_gaps::Mode>,
    defined_xdto: bool,
    physical_help_dependencies: bool,
    websocket_clients: bool,
}

fn attach_wide_owned_templates(
    source: &std::path::Path,
    version: &str,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let folders = [
        "Enums",
        "ExchangePlans",
        "ChartsOfCharacteristicTypes",
        "ChartsOfAccounts",
        "ChartsOfCalculationTypes",
        "BusinessProcesses",
        "Tasks",
    ];
    let mut templates = Vec::new();
    for (path, bytes) in files.iter_mut() {
        let relative = path.strip_prefix(source).unwrap();
        let Some(folder) = relative.parent().and_then(|p| p.to_str()) else {
            continue;
        };
        if !folders.contains(&folder) {
            continue;
        }
        let owner = path.file_stem().unwrap().to_str().unwrap();
        let id =
            Uuid::from_u128(0x8177_0000_0000_4000_8000_0000_0000_0000 + templates.len() as u128);
        let mut xml = String::from_utf8(bytes.as_ref().clone()).unwrap();
        let member = "<Template>WideOwnedProbe</Template>";
        if let Some(at) = xml.rfind("</ChildObjects>") {
            xml.insert_str(at, member);
        } else {
            let at = xml
                .rfind("<ChildObjects/>")
                .expect("owner has a child collection");
            xml.replace_range(
                at..at + "<ChildObjects/>".len(),
                &format!("<ChildObjects>{member}</ChildObjects>"),
            );
        }
        *bytes = Arc::new(xml.into_bytes());
        let descriptor = format!(
            "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" version=\"{version}\"><Template uuid=\"{id}\"><Properties><Name>WideOwnedProbe</Name><Synonym/><Comment/><TemplateType>TextDocument</TemplateType></Properties></Template></MetaDataObject>"
        );
        templates.push((
            source
                .join(folder)
                .join(owner)
                .join("Templates/WideOwnedProbe.xml"),
            Arc::new(descriptor.into_bytes()),
        ));
    }
    assert!(!templates.is_empty());
    files.extend(templates);
}

#[test]
fn wide_owned_template_lifecycle_on_all_reference_owner_families() {
    use ibcmd_restructure::service_cache::rows::{HELP_PROPS, REGISTRY};
    use ibcmd_restructure_engine::restructure::bootstrap::{
        BootstrapPlan, ExistingOwnedTemplatesInput, plan_with_clock,
        project_existing_owned_templates,
    };
    use std::collections::BTreeSet;
    let mut failures = Vec::new();
    let cache = |p: &BootstrapPlan, name: &str| {
        p.params
            .iter()
            .find(|r| r.name == name)
            .unwrap()
            .bytes
            .clone()
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for family in [
            "Enum",
            "ExchangePlan",
            "ChartOfCharacteristicTypes",
            "ChartOfAccounts",
            "ChartOfCalculationTypes",
            "BusinessProcess/Task",
            "BusinessProcess/Task routes",
        ] {
            let stage = |wide_templates| {
                let mut members = MemberSource {
                    wide_templates,
                    ..Default::default()
                };
                let (catalog, document) = match family {
                    "Enum" => {
                        members.enumerations = true;
                        (None, false)
                    }
                    "ExchangePlan" => {
                        members.exchange_plans = Some(false);
                        members.exchange_owned_fields = true;
                        (Some(1), true)
                    }
                    "ChartOfCharacteristicTypes" => {
                        members.characteristic_charts = Some(characteristic_charts::Mode::Plain);
                        (None, false)
                    }
                    "ChartOfAccounts" => {
                        members.account_charts = Some(account_charts::Mode::Plain);
                        (None, false)
                    }
                    "ChartOfCalculationTypes" => {
                        members.calculation_families = Some(calculation_families::Mode::PlainChart);
                        (None, false)
                    }
                    "BusinessProcess/Task" | "BusinessProcess/Task routes" => {
                        members.business_task = Some(if family == "BusinessProcess/Task" {
                            business_task::Mode::Plain
                        } else {
                            business_task::Mode::Routes
                        });
                        members.own_attributes = true;
                        members.common_attributes = Some(common_attributes::Mode::Automatic);
                        (Some(1), true)
                    }
                    _ => unreachable!(),
                };
                member_source_input(profile, false, catalog, document, members)
            };
            let opts = BootstrapOptions {
                profile,
                ..options()
            };
            let stages = [stage(0), stage(1), stage(2), stage(3)];
            let clock = Some(
                ibcmd_restructure::initial::InitialDateTime::new([2026, 12, 4, 12, 0, 0]).unwrap(),
            );
            let before = plan_with_clock(&stages[0], &opts, clock)
                .unwrap_or_else(|err| panic!("{profile:?}/{family} baseline: {err:#}"));
            let plans = [&stages[1], &stages[2], &stages[3]]
                .map(|stage| plan_with_clock(stage, &opts, clock));
            let membership = project_existing_owned_templates(&ExistingOwnedTemplatesInput {
                before: &stages[0].staged_rows,
                effective: &stages[2].staged_rows,
                registry: &cache(&before, REGISTRY),
                help_props: &cache(&before, HELP_PROPS),
                profile,
            });
            if let Err(error) = &membership {
                failures.push(format!("{profile:?}/{family} existing: {error:#}"));
            }
            let [Ok(descriptors), Ok(bodies), Ok(replaced)] = plans else {
                for (i, p) in plans.iter().enumerate() {
                    if let Err(error) = p {
                        failures.push(format!(
                            "{profile:?}/{family} first state {}: {error:#}",
                            i + 1
                        ));
                    }
                }
                continue;
            };
            let plans = [before, descriptors, bodies, replaced];
            for i in [1, 2, 3] {
                assert_eq!(plans[i].schema, plans[0].schema, "{profile:?}/{family}");
                assert_eq!(plans[i].created_tables, plans[0].created_tables);
                assert_eq!(plans[i].initial_rows, plans[0].initial_rows);
                assert_eq!(
                    plans[i].existing_initial_rows,
                    plans[0].existing_initial_rows
                );
                for row in &plans[0].params {
                    if row.name == REGISTRY
                        || row.name != ibcmd_restructure::service_cache::DB_NAMES
                            && !row.name.ends_with(".si")
                    {
                        continue;
                    }
                    assert_eq!(
                        inflate(&cache(&plans[i], &row.name)).unwrap(),
                        inflate(&row.bytes).unwrap(),
                        "{profile:?}/{family}/{}",
                        row.name
                    );
                }
            }
            for (from, to) in [
                (0, 1),
                (1, 0),
                (0, 2),
                (2, 0),
                (1, 2),
                (2, 1),
                (2, 3),
                (3, 2),
            ] {
                let old = &stages[from].staged_rows;
                let new = &stages[to].staged_rows;
                let result = project_existing_owned_templates(&ExistingOwnedTemplatesInput {
                    before: old,
                    effective: new,
                    registry: &cache(&plans[from], REGISTRY),
                    help_props: &cache(&plans[from], HELP_PROPS),
                    profile,
                })
                .unwrap_or_else(|err| panic!("{profile:?}/{family}/{from}->{to}: {err:#}"));
                assert_eq!(
                    inflate(&result.registry.bytes).unwrap(),
                    inflate(&cache(&plans[to], REGISTRY)).unwrap(),
                    "{profile:?}/{family}/{from}->{to}"
                );
                assert_eq!(
                    inflate(&result.help_props.bytes).unwrap(),
                    inflate(&cache(&plans[to], HELP_PROPS)).unwrap()
                );
                assert_eq!(
                    result.added_rows,
                    new.keys()
                        .filter(|id| !old.contains_key(*id))
                        .cloned()
                        .collect::<BTreeSet<_>>()
                );
                assert_eq!(
                    result.removed_rows,
                    old.keys()
                        .filter(|id| !new.contains_key(*id))
                        .cloned()
                        .collect::<BTreeSet<_>>()
                );
                if (from, to) == (2, 3) || (from, to) == (3, 2) {
                    assert_eq!(
                        result.changed_bodies,
                        new.keys()
                            .filter(|name| name.starts_with("81770000-") && name.ends_with(".0"))
                            .cloned()
                            .collect::<BTreeSet<_>>()
                    );
                } else {
                    assert!(result.changed_bodies.is_empty());
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn initial_owned_managed_forms_are_bound_to_their_physical_owners() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                own_attributes: true,
                line_length: Some(9),
                owned_forms: true,
                ..Default::default()
            },
        );
        let mut opts = options();
        opts.profile = profile;
        let result = plan(&input, &opts)
            .expect("declared owned managed forms need complete first service state");
        assert_eq!(result.created_tables.len(), 4);
        let properties =
            ibcmd_restructure_engine::restructure::caches::help_props::HelpProps::parse(
                &inflate(
                    &result
                        .params
                        .iter()
                        .find(|row| row.name == ibcmd_restructure::service_cache::rows::HELP_PROPS)
                        .unwrap()
                        .bytes,
                )
                .unwrap(),
            )
            .unwrap();
        let registry = ibcmd_restructure_engine::si::parse(
            &inflate(
                &result
                    .params
                    .iter()
                    .find(|row| row.name == ibcmd_restructure::service_cache::rows::REGISTRY)
                    .unwrap()
                    .bytes,
            )
            .unwrap(),
        )
        .unwrap();
        let owner_order = [
            descriptor_names(&input, "Catalog").remove(0),
            descriptor_names(&input, "Document").remove(0),
            Uuid::from_u128(900000).to_string(),
            Uuid::from_u128(900001).to_string(),
            ibcmd_restructure::brace::NIL_UUID.to_owned(),
        ];
        let expected = ibcmd_restructure_engine::restructure::caches::order::iteration_order(
            owner_order.iter().map(String::as_str),
        )
        .unwrap();
        assert_eq!(
            properties
                .entries
                .iter()
                .map(|entry| entry.key.as_str())
                .collect::<Vec<_>>(),
            expected,
            "owned role keys follow the complete physical-owner pass, independently from registry preorder"
        );
        for id in [900000, 900001] {
            let uuid = Uuid::from_u128(id).to_string();
            let name = format!("{uuid}.0");
            assert!(result.asset_rows.contains(&name));
            assert_eq!(
                properties
                    .entries
                    .iter()
                    .find(|entry| entry.key == uuid)
                    .unwrap()
                    .props,
                vec![
                    (
                        ibcmd_restructure::service_cache::OWNED_FORM_REFERENCED_PROPERTY.to_owned(),
                        ibcmd_metadata_model::metadata_model::brace::Brace::List(vec![
                            ibcmd_metadata_model::metadata_model::brace::Brace::str("B"),
                            ibcmd_metadata_model::metadata_model::brace::Brace::num(1)
                        ])
                    ),
                    (
                        ibcmd_restructure::service_cache::OWNED_FORM_ROLE_PROPERTY.to_owned(),
                        ibcmd_metadata_model::metadata_model::brace::Brace::List(vec![
                            ibcmd_metadata_model::metadata_model::brace::Brace::str("N"),
                            ibcmd_metadata_model::metadata_model::brace::Brace::num(4)
                        ])
                    ),
                ]
            );
            let record = registry
                .records
                .iter()
                .find(|record| record.uuid == uuid)
                .unwrap();
            let parent = registry
                .records
                .iter()
                .find(|parent| parent.uuid == record.parent)
                .unwrap();
            let kind = if id == 900000 { "Catalog" } else { "Document" };
            let collection = ibcmd_restructure::descriptor::owned_forms(
                kind,
                &ibcmd_metadata_model::metadata_model::brace::parse_row(
                    &inflate(&input.staged_rows[&parent.uuid]).unwrap(),
                )
                .unwrap(),
            )
            .unwrap();
            assert_eq!(registry.classes[record.kind], collection.class);
        }
    }
}

fn set_owned_form_roles(input: &mut BootstrapInput, kind: &str, roles: &[&str]) {
    use ibcmd_metadata_model::metadata_model::brace::{Brace, parse_row, serialize_row};
    use ibcmd_restructure_engine::restructure::caches::slots::{RecordMap, owner_record};
    let key = descriptor_names(input, kind).into_iter().next().unwrap();
    let mut tree = parse_row(&inflate(&input.staged_rows[&key]).unwrap()).unwrap();
    let (_, tag) = owner_record(&tree).unwrap();
    let map = RecordMap::new(kind, tag).unwrap();
    let Brace::List(fields) = &mut tree else {
        unreachable!()
    };
    let Brace::List(record) = &mut fields[1] else {
        unreachable!()
    };
    for (property, _) in ibcmd_restructure::service_cache::OWNED_FORM_REFERENCES {
        if let Some(slot) = map.names.get(property) {
            record[*slot] = Brace::atom(ibcmd_restructure::brace::NIL_UUID);
        }
    }
    let form = Uuid::from_u128(if kind == "Catalog" { 900000 } else { 900001 }).to_string();
    for property in roles {
        if let Some(slot) = map.names.get(property) {
            record[*slot] = Brace::atom(&form);
        }
    }
    input
        .staged_rows
        .insert(key, deflate(&serialize_row(&tree)).unwrap());
}

#[test]
fn owned_form_roles_follow_native_wire_values_and_collision_priority() {
    use ibcmd_restructure::service_cache::{OWNED_FORM_ROLE_PROPERTY, rows};
    use ibcmd_restructure_engine::restructure::caches::help_props::HelpProps;
    // Independent native27 isolated assignments and all ten role collisions.
    let cases: &[(&[&str], i64, Option<i64>)] = &[
        (&["DefaultObjectForm"], 0, Some(0)),
        (&["AuxiliaryObjectForm"], 0, Some(0)),
        (&["DefaultListForm"], 4, Some(4)),
        (&["AuxiliaryListForm"], 4, Some(4)),
        (&["DefaultChoiceForm"], 5, Some(5)),
        (&["AuxiliaryChoiceForm"], 5, Some(5)),
        (&["DefaultFolderForm"], 1, None),
        (&["AuxiliaryFolderForm"], 1, None),
        (&["DefaultFolderChoiceForm"], 6, None),
        (&["AuxiliaryFolderChoiceForm"], 6, None),
        (&["DefaultFolderForm", "AuxiliaryObjectForm"], 0, Some(0)),
        (&["DefaultListForm", "AuxiliaryObjectForm"], 0, Some(0)),
        (&["DefaultChoiceForm", "AuxiliaryObjectForm"], 0, Some(0)),
        (
            &["DefaultFolderChoiceForm", "AuxiliaryObjectForm"],
            0,
            Some(0),
        ),
        (&["DefaultListForm", "AuxiliaryFolderForm"], 4, Some(4)),
        (&["DefaultChoiceForm", "AuxiliaryFolderForm"], 5, Some(5)),
        (&["DefaultFolderChoiceForm", "AuxiliaryFolderForm"], 1, None),
        (&["DefaultChoiceForm", "AuxiliaryListForm"], 4, Some(4)),
        (
            &["DefaultFolderChoiceForm", "AuxiliaryListForm"],
            4,
            Some(4),
        ),
        (
            &["DefaultFolderChoiceForm", "AuxiliaryChoiceForm"],
            5,
            Some(5),
        ),
    ];
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                owned_forms: true,
                ..Default::default()
            },
        );
        let mut unreferenced = original.clone();
        for kind in ["Catalog", "Document"] {
            set_owned_form_roles(&mut unreferenced, kind, &[]);
        }
        let result = plan(
            &unreferenced,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let absent = HelpProps::parse(
            &inflate(
                &result
                    .params
                    .iter()
                    .find(|row| row.name == rows::HELP_PROPS)
                    .unwrap()
                    .bytes,
            )
            .unwrap(),
        )
        .unwrap();
        for id in [900000, 900001] {
            assert!(
                !absent
                    .entries
                    .iter()
                    .any(|entry| entry.key == Uuid::from_u128(id).to_string())
            );
        }
        for (roles, catalog, document) in cases {
            let mut input = original.clone();
            for kind in ["Catalog", "Document"] {
                set_owned_form_roles(&mut input, kind, roles);
            }
            let result = plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap();
            let props = HelpProps::parse(
                &inflate(
                    &result
                        .params
                        .iter()
                        .find(|row| row.name == rows::HELP_PROPS)
                        .unwrap()
                        .bytes,
                )
                .unwrap(),
            )
            .unwrap();
            for (id, expected) in [(900000, Some(*catalog)), (900001, *document)] {
                let uuid = Uuid::from_u128(id).to_string();
                let actual = props
                    .entries
                    .iter()
                    .find(|entry| entry.key == uuid)
                    .map(|entry| {
                        let value = &entry
                            .props
                            .iter()
                            .find(|(key, _)| key == OWNED_FORM_ROLE_PROPERTY)
                            .unwrap()
                            .1;
                        value.as_list().unwrap()[1]
                            .as_atom()
                            .unwrap()
                            .parse::<i64>()
                            .unwrap()
                    });
                assert_eq!(actual, expected, "{profile:?} {roles:?} {id}");
            }
        }
    }
}

#[test]
fn owned_forms_refuse_missing_unbound_shared_and_corrupt_payloads() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                owned_forms: true,
                ..Default::default()
            },
        );
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let form = Uuid::from_u128(900000).to_string();
        let body = format!("{form}.0");
        for key in [&form, &body] {
            let mut missing = original.clone();
            missing.staged_rows.remove(key);
            regenerate_versions(&mut missing);
            assert!(plan(&missing, &opts).is_err(), "missing {key}");
            let mut corrupt = original.clone();
            corrupt.staged_rows.insert(key.clone(), vec![42]);
            assert!(plan(&corrupt, &opts).is_err(), "corrupt {key}");
        }
        let mut extra = original.clone();
        let unbound = Uuid::from_u128(999999).to_string();
        extra
            .staged_rows
            .insert(unbound, extra.staged_rows[&form].clone());
        regenerate_versions(&mut extra);
        assert!(plan(&extra, &opts).is_err());
        let doc = descriptor_names(&original, "Document").remove(0);
        let doc_form = Uuid::from_u128(900001).to_string();
        let mut shared = original.clone();
        shared.staged_rows.insert(
            doc.clone(),
            deflate(
                &String::from_utf8(inflate(&shared.staged_rows[&doc]).unwrap())
                    .unwrap()
                    .replace(&doc_form, &form)
                    .into_bytes(),
            )
            .unwrap(),
        );
        assert!(
            format!("{:#}", plan(&shared, &opts).unwrap_err())
                .contains("more than one metadata owner")
        );
        let mut unknown = original.clone();
        let mut text = String::from_utf8(inflate(&unknown.staged_rows[&form]).unwrap()).unwrap();
        text = text.replacen("{1,", "{999,", 1);
        unknown
            .staged_rows
            .insert(form.clone(), deflate(text.as_bytes()).unwrap());
        assert!(
            format!("{:#}", plan(&unknown, &opts).unwrap_err())
                .contains("owned form descriptor envelope")
        );
        let mut group_alias = original.clone();
        let group = configuration_module_group(profile);
        let catalog = descriptor_names(&group_alias, "Catalog").remove(0);
        group_alias.staged_rows.insert(
            catalog.clone(),
            deflate(
                &String::from_utf8(inflate(&group_alias.staged_rows[&catalog]).unwrap())
                    .unwrap()
                    .replace(&form, &group)
                    .into_bytes(),
            )
            .unwrap(),
        );
        let descriptor =
            String::from_utf8(inflate(&group_alias.staged_rows.remove(&form).unwrap()).unwrap())
                .unwrap()
                .replace(&form, &group);
        group_alias
            .staged_rows
            .insert(group.clone(), deflate(descriptor.as_bytes()).unwrap());
        let body_bytes = group_alias.staged_rows.remove(&body).unwrap();
        group_alias
            .staged_rows
            .insert(format!("{group}.0"), body_bytes);
        regenerate_versions(&mut group_alias);
        assert!(
            format!("{:#}", plan(&group_alias, &opts).unwrap_err())
                .contains("more than one metadata owner")
        );
    }
}

#[test]
fn owned_and_owner_descriptors_reject_missing_separators_and_trailing_data() {
    let mut accepted = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let original = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                owned_forms: true,
                ..Default::default()
            },
        );
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        for key in [
            descriptor_names(&original, "Catalog").remove(0),
            Uuid::from_u128(900000).to_string(),
        ] {
            let text = String::from_utf8(inflate(&original.staged_rows[&key]).unwrap()).unwrap();
            let variants = [
                ("missing-structured-comma", text.replacen("},\"", "}\"", 1)),
                ("missing-comma", text.replacen("{1,", "{1 ", 1)),
                ("empty-field", text.replacen("{1,", "{1,,", 1)),
                ("trailing-token", format!("{text} 999")),
                ("trailing-record", format!("{text} {{999}}")),
            ];
            for (label, plain) in variants {
                assert_ne!(plain, text);
                let mut bad = original.clone();
                bad.staged_rows
                    .insert(key.clone(), deflate(plain.as_bytes()).unwrap());
                if plan(&bad, &opts).is_ok() {
                    accepted.push(format!("{profile:?}:{key}:{label}"));
                }
            }
        }
    }
    assert!(
        accepted.is_empty(),
        "lexically corrupt descriptors were accepted: {accepted:?}"
    );
}

#[test]
fn owned_form_help_flag_does_not_create_an_unreferenced_role_entry() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                owned_forms: true,
                owned_form_help: true,
                ..Default::default()
            },
        );
        for kind in ["Catalog", "Document"] {
            set_owned_form_roles(&mut input, kind, &[]);
        }
        let result = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let registry = inflate(
            &result
                .params
                .iter()
                .find(|row| row.name == ibcmd_restructure::service_cache::rows::REGISTRY)
                .unwrap()
                .bytes,
        )
        .unwrap();
        let parsed = ibcmd_restructure_engine::si::parse(&registry).unwrap();
        let properties =
            ibcmd_restructure_engine::restructure::caches::help_props::HelpProps::parse(
                &inflate(
                    &result
                        .params
                        .iter()
                        .find(|row| row.name == ibcmd_restructure::service_cache::rows::HELP_PROPS)
                        .unwrap()
                        .bytes,
                )
                .unwrap(),
            )
            .unwrap();
        for id in [900000, 900001] {
            let uuid = Uuid::from_u128(id).to_string();
            let record = parsed.records.iter().find(|r| r.uuid == uuid).unwrap();
            assert!(registry[record.start..record.end].ends_with(b",1,0"));
            assert!(!properties.entries.iter().any(|entry| entry.key == uuid));
        }
    }
}

fn builtin_attributes(base: u128, catalog: bool) -> String {
    [
      ("Boolean",r#"<v8:Type>xs:boolean</v8:Type>"#),
      ("Number",r#"<v8:Type>xs:decimal</v8:Type><v8:NumberQualifiers><v8:Digits>15</v8:Digits><v8:FractionDigits>3</v8:FractionDigits><v8:AllowedSign>Any</v8:AllowedSign></v8:NumberQualifiers>"#),
      ("Date",r#"<v8:Type>xs:dateTime</v8:Type><v8:DateQualifiers><v8:DateFractions>DateTime</v8:DateFractions></v8:DateQualifiers>"#),
      ("UUID",r#"<v8:Type>v8:UUID</v8:Type>"#),
      ("Storage",r#"<v8:Type>v8:ValueStorage</v8:Type>"#),
      ("CatalogLink",r#"<v8:Type>cfg:CatalogRef.CovTemplate</v8:Type>"#),
      ("DocumentLink",r#"<v8:Type>cfg:DocumentRef.CovTemplate</v8:Type>"#),
      ("Composite",r#"<v8:Type>xs:string</v8:Type><v8:Type>xs:boolean</v8:Type><v8:StringQualifiers><v8:Length>20</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>"#),
    ].into_iter().enumerate().map(|(index,(name,pattern))|{
        let mut xml=attribute_xml(&Uuid::from_u128(base+index as u128).to_string(),name,catalog);
        let start=xml.find("<Type>").unwrap();let end=start+xml[start..].find("</Type>").unwrap()+"</Type>".len();xml.replace_range(start..end,&format!("<Type>{pattern}</Type>"));
        let fill=match name {
            "Boolean"=>r#"<FillValue xsi:type="xs:boolean">false</FillValue>"#,
            "Number"=>r#"<FillValue xsi:type="xs:decimal">0</FillValue>"#,
            "Date"=>r#"<FillValue xsi:type="xs:dateTime">0001-01-01T00:00:00</FillValue>"#,
            _=>r#"<FillValue xsi:nil="true"/>"#,
        };
        xml=xml.replace(r#"<FillValue xsi:type="xs:string"/>"#,fill);
        if name=="DocumentLink" {xml=xml.replace("<Indexing>DontIndex</Indexing>","<Indexing>Index</Indexing>");}
        xml
    }).collect::<Vec<_>>().join("")
}
#[test]
fn initial_member_builtin_and_reference_patterns_are_resolved_on_both_profiles() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                own_attributes: true,
                line_length: Some(9),
                full_types: true,
                ..Default::default()
            },
        );
        let mut opts = options();
        opts.profile = profile;
        let result = plan(&input, &opts).unwrap();
        assert_eq!(result.created_tables.len(), 4);
        let xdto = result
            .params
            .iter()
            .find(|row| row.name == ibcmd_restructure::service_cache::rows::XDTO)
            .unwrap();
        let xml =
            ibcmd_restructure_engine::restructure::caches::xdto_types::XdtoModel::from_stored(
                &xdto.bytes,
            )
            .unwrap()
            .xml;
        for marker in [
            "xs:boolean",
            "xs:decimal",
            "xs:dateTime",
            "CatalogRef.CovTemplate",
            "DocumentRef.CovTemplate",
            "ValueStorage",
            "UUID",
            r#"name="Composite" nillable="true""#,
        ] {
            assert!(xml.contains(marker), "missing {marker}");
        }
        let document = descriptor_names(&input, "Document").pop().unwrap();
        let owner = format!(
            "Document{}",
            result.names.number_of(&document, "Document").unwrap()
        );
        let section = result
            .names
            .number_of(&Uuid::from_u128(20000).to_string(), "VT")
            .unwrap();
        let field = result
            .names
            .number_of(&Uuid::from_u128(20026).to_string(), "Fld")
            .unwrap();
        let table_name = format!("_{owner}_VT{section}");
        let table = result
            .created_tables
            .iter()
            .find(|table| table.name == table_name)
            .unwrap();
        assert_eq!(
            table.indexes,
            vec![
                ibcmd_restructure_engine::restructure::schema::IndexDef {
                    name: format!("{table_name}_SK"),
                    unique: true,
                    clustered: true,
                    columns: vec![format!("_{owner}_IDRRef"), "_KeyField".to_owned()]
                },
                ibcmd_restructure_engine::restructure::schema::IndexDef {
                    name: format!("{table_name}_1"),
                    unique: false,
                    clustered: false,
                    columns: vec![format!("_Fld{field}RRef"), format!("_{owner}_IDRRef")]
                },
            ]
        );
    }
}
#[test]
fn initial_mixed_form_objects_and_members_follow_complete_root_preorder() {
    use ibcmd_metadata_model::metadata_model::{
        brace::parse_row, root::export::configuration_service_facts,
    };
    use ibcmd_restructure_engine::restructure::caches::{facts::ObjectFacts, members::Members};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                own_attributes: true,
                line_length: Some(9),
                common_form: true,
                ..Default::default()
            },
        );
        let mut opts = options();
        opts.profile = profile;
        let result = plan(&input, &opts).unwrap();
        let id = ibcmd_restructure::configuration_service::parse_root_plain(
            &inflate(&input.staged_rows["root"]).unwrap(),
        )
        .unwrap()
        .configuration_uuid;
        let root = configuration_service_facts(
            &parse_row(&inflate(&input.staged_rows[&id]).unwrap()).unwrap(),
        )
        .unwrap();
        let mut expected = vec![id];
        for (kind, objects) in root.children {
            for object in objects {
                expected.push(object.clone());
                if kind == "Catalog" || kind == "Document" {
                    let row = parse_row(&inflate(&input.staged_rows[&object]).unwrap()).unwrap();
                    let facts = ObjectFacts::parse(&kind, &row).unwrap();
                    assert_eq!(facts.uuid, object);
                    let members = Members::parse(&kind, &row).unwrap();
                    expected.extend(members.attributes.iter().map(|a| a.uuid.clone()));
                    for section in members.sections {
                        expected.push(section.uuid);
                        expected.extend(section.attributes.iter().map(|a| a.uuid.clone()));
                    }
                }
            }
        }
        let row = result
            .params
            .iter()
            .find(|row| row.name == ibcmd_restructure::service_cache::rows::REGISTRY)
            .unwrap();
        let main = ibcmd_restructure_engine::si::parse(&inflate(&row.bytes).unwrap()).unwrap();
        assert_eq!(
            main.records
                .iter()
                .map(|r| r.uuid.clone())
                .collect::<Vec<_>>(),
            expected
        );
        let mut first = vec![];
        for record in &main.records {
            if !first.contains(&record.kind) {
                first.push(record.kind);
            }
        }
        assert_eq!(first, (0..main.classes.len()).collect::<Vec<_>>());
    }
}

#[test]
fn initial_registry_class_binding_survives_an_interposed_nonphysical_root() {
    use ibcmd_metadata_model::metadata_model::brace::parse_row;
    use ibcmd_restructure_engine::restructure::caches::{
        facts::ObjectFacts, members::Members, registry,
    };
    let input = member_source_input(
        BootstrapProfile::Platform85,
        false,
        Some(1),
        true,
        MemberSource {
            own_attributes: true,
            line_length: Some(9),
            common_form: true,
            ..Default::default()
        },
    );
    let planned = plan(&input, &options()).unwrap();
    let row = planned
        .params
        .iter()
        .find(|row| row.name == ibcmd_restructure::service_cache::rows::REGISTRY)
        .unwrap();
    let main = ibcmd_restructure_engine::si::parse(&inflate(&row.bytes).unwrap()).unwrap();
    let owner = main.records[0].uuid.clone();
    let form = descriptor_names(&input, "CommonForm").pop().unwrap();
    let form_record = main
        .records
        .iter()
        .find(|record| record.uuid == form)
        .unwrap();
    let form_class = main.classes[form_record.kind].clone();
    let mut classes = vec![main.classes[0].clone()];
    let mut records = vec![];
    let mut expected = vec![];
    for kind in ["Catalog", "Document"] {
        let object = descriptor_names(&input, kind).pop().unwrap();
        let row = parse_row(&inflate(&input.staged_rows[&object]).unwrap()).unwrap();
        let facts = ObjectFacts::parse(kind, &row).unwrap();
        let members = Members::parse(kind, &row).unwrap();
        expected.push(object);
        expected.extend(members.attributes.iter().map(|a| a.uuid.clone()));
        for section in &members.sections {
            expected.push(section.uuid.clone());
            expected.extend(section.attributes.iter().map(|a| a.uuid.clone()));
        }
        records.extend(
            registry::initial_object_records(&mut classes, kind, &facts, &members, &owner).unwrap(),
        );
        if kind == "Catalog" {
            let class = registry::initial_class(&mut classes, &form_class).unwrap();
            records.push(ibcmd_restructure_engine::si::NewRecord {
                uuid: form.clone(),
                parent: owner.clone(),
                kind: class,
                name: form_record.name.clone(),
                synonyms: vec![],
                flags: (0, 1),
            });
            expected.push(form.clone());
        }
    }
    assert_eq!(
        records
            .iter()
            .map(|record| record.uuid.clone())
            .collect::<Vec<_>>(),
        expected
    );
    let mut first = vec![0];
    for record in &records {
        if !first.contains(&record.kind) {
            first.push(record.kind);
        }
    }
    assert_eq!(first, (0..classes.len()).collect::<Vec<_>>());
    assert_eq!(
        classes[records
            .iter()
            .find(|record| record.uuid == form)
            .unwrap()
            .kind],
        form_class
    );
    let before = classes.clone();
    assert!(registry::initial_class(&mut classes, "not-a-uuid").is_err());
    assert_eq!(classes, before);
    classes.push(classes[0].to_ascii_uppercase());
    assert!(registry::initial_class(&mut classes, &form_class).is_err());
}
#[test]
fn initial_nested_invalid_lengths_and_duplicated_members_fail_before_output() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut opts = options();
        opts.profile = profile;
        for length in [0, 4, 10, u32::MAX] {
            let input = member_source_input(
                profile,
                false,
                Some(1),
                true,
                MemberSource {
                    own_attributes: true,
                    line_length: Some(length),
                    ..Default::default()
                },
            );
            assert!(plan(&input, &opts).is_err());
        }
        let mut input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                own_attributes: true,
                ..Default::default()
            },
        );
        let document = descriptor_names(&input, "Document").pop().unwrap();
        let row = String::from_utf8(inflate(&input.staged_rows[&document]).unwrap())
            .unwrap()
            .replace(
                &Uuid::from_u128(2001).to_string(),
                &Uuid::from_u128(1001).to_string(),
            );
        input
            .staged_rows
            .insert(document, deflate(row.as_bytes()).unwrap());
        assert!(plan(&input, &opts).is_err());
    }
}

#[test]
fn initial_multiple_physical_objects_allocate_all_member_names_in_one_batch() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(2),
            true,
            MemberSource {
                own_attributes: true,
                line_length: Some(9),
                common_form: true,
                ..Default::default()
            },
        );
        let mut opts = options();
        opts.profile = profile;
        let result = plan(&input, &opts).unwrap();
        assert_eq!(result.created_tables.len(), 6);
        assert_eq!(result.names.max, 70);
        assert_eq!(result.names.entries.len(), 16);
        assert_eq!(
            result
                .names
                .entries
                .iter()
                .filter(|entry| entry.kind == "Fld")
                .count(),
            6
        );
        assert_eq!(
            result
                .names
                .entries
                .iter()
                .filter(|entry| entry.kind == "VT")
                .count(),
            3
        );
    }
}
#[test]
fn initial_unresolved_member_reference_is_refused_before_output() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                own_attributes: true,
                full_types: true,
                ..Default::default()
            },
        );
        let catalog = descriptor_names(&input, "Catalog").pop().unwrap();
        let row = String::from_utf8(inflate(&input.staged_rows[&catalog]).unwrap())
            .unwrap()
            .replace(
                "fc01b5df-97fe-449b-83d4-218a090e681e",
                &Uuid::from_u128(9000000).to_string(),
            );
        input
            .staged_rows
            .insert(catalog, deflate(row.as_bytes()).unwrap());
        let mut opts = options();
        opts.profile = profile;
        assert!(plan(&input, &opts).is_err());
    }
}
