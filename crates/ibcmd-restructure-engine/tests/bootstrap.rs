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

fn combined_fixture_build(profile: BootstrapProfile) -> &'static str {
    match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
        BootstrapProfile::Platform854 => unreachable!("no combined coverage fixture for 8.5.4"),
    }
}

#[path = "bootstrap/account_charts.rs"]
mod account_charts;
#[path = "bootstrap/accounting_registers.rs"]
mod accounting_registers;
#[path = "../../../tests/support/accumulation_register_source.rs"]
mod accumulation_register_source;
#[path = "bootstrap/accumulation_registers.rs"]
mod accumulation_registers;
#[path = "bootstrap/additional_indexes.rs"]
mod additional_indexes;
#[path = "bootstrap/business_task.rs"]
mod business_task;
#[path = "bootstrap/calculation_charts.rs"]
mod calculation_charts;
#[path = "bootstrap/calculation_registers.rs"]
mod calculation_registers;
#[path = "bootstrap/characteristic_charts.rs"]
mod characteristic_charts;
#[path = "bootstrap/commands.rs"]
mod commands;
#[path = "../../../tests/support/common_attribute_source.rs"]
mod common_attribute_source;
#[path = "bootstrap/common_attributes.rs"]
mod common_attributes;
#[path = "bootstrap/common_forms.rs"]
mod common_forms;
#[path = "bootstrap/constants.rs"]
mod constants;
#[path = "../../../tests/support/defined_type_source.rs"]
mod defined_type_source;
#[path = "bootstrap/defined_types.rs"]
mod defined_types;
#[path = "bootstrap/document_families.rs"]
mod document_families;
#[path = "bootstrap/empty_external_sources.rs"]
mod empty_external_sources;
#[path = "bootstrap/exchange.rs"]
mod exchange;
#[path = "bootstrap/file_eds.rs"]
mod file_eds;
#[path = "bootstrap/filter_criteria.rs"]
mod filter_criteria;
#[path = "../../../tests/support/information_register_source.rs"]
mod information_register_source;
#[path = "bootstrap/information_registers.rs"]
mod information_registers;
#[path = "../../../tests/common/initial_commands.rs"]
mod initial_commands;
#[path = "../../../tests/common/initial_constants.rs"]
mod initial_constants;
#[path = "../../../tests/common/initial_enums.rs"]
mod initial_enums;
#[path = "bootstrap/initial_help.rs"]
mod initial_help;
#[path = "../../../tests/common/initial_resources.rs"]
mod initial_resources;
#[path = "../../../tests/common/initial_subsystems.rs"]
mod initial_subsystems;
#[path = "bootstrap/journal_fields.rs"]
mod journal_fields;
#[path = "bootstrap/journal_forms.rs"]
mod journal_forms;
#[path = "bootstrap/nonpersistent.rs"]
mod nonpersistent;
#[path = "bootstrap/owned_forms.rs"]
mod owned_forms;
#[path = "../../../tests/common/owner_members.rs"]
mod owner_members;
#[path = "bootstrap/roles.rs"]
mod roles;
#[path = "bootstrap/services.rs"]
mod services;
#[path = "../../../tests/support/static_registry_source.rs"]
mod static_registry_source;
#[path = "bootstrap/subscriptions.rs"]
mod subscriptions;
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
    member_source_input(profile, nondefault, catalogs, document, None)
}

#[derive(Clone, Copy)]
struct MemberSource {
    line_length: u32,
    full_types: bool,
}

fn member_source_input(
    profile: BootstrapProfile,
    nondefault: bool,
    catalogs: Option<usize>,
    document: bool,
    members: Option<MemberSource>,
) -> BootstrapInput {
    source_with_features(profile, nondefault, catalogs, document, members, false).0
}

fn source_with_static_registry(
    profile: BootstrapProfile,
    nondefault: bool,
    catalogs: Option<usize>,
    document: bool,
    static_registry: bool,
) -> (BootstrapInput, Vec<static_registry_source::StaticOwner>) {
    source_with_features(
        profile,
        nondefault,
        catalogs,
        document,
        None,
        static_registry,
    )
}

fn source_with_features(
    profile: BootstrapProfile,
    nondefault: bool,
    catalogs: Option<usize>,
    document: bool,
    members: Option<MemberSource>,
    static_registry: bool,
) -> (BootstrapInput, Vec<static_registry_source::StaticOwner>) {
    source_with_combined_features(
        profile,
        nondefault,
        catalogs,
        document,
        members,
        static_registry,
        false,
    )
}

fn source_with_enums(
    profile: BootstrapProfile,
    nondefault: bool,
    catalogs: Option<usize>,
    document: bool,
    members: Option<MemberSource>,
    enums: bool,
) -> BootstrapInput {
    source_with_combined_features(
        profile, nondefault, catalogs, document, members, false, enums,
    )
    .0
}

fn source_with_combined_features(
    profile: BootstrapProfile,
    nondefault: bool,
    catalogs: Option<usize>,
    document: bool,
    members: Option<MemberSource>,
    static_registry: bool,
    enums: bool,
) -> (BootstrapInput, Vec<static_registry_source::StaticOwner>) {
    source_with_additions(
        profile,
        nondefault,
        catalogs,
        document,
        members,
        SourceAdditions {
            static_registry,
            enums,
            ..Default::default()
        },
    )
}

fn source_with_cohort(
    profile: BootstrapProfile,
    nondefault: bool,
    catalogs: Option<usize>,
    document: bool,
    members: Option<MemberSource>,
    static_registry: bool,
    defined: Option<defined_type_source::Case>,
) -> (BootstrapInput, Vec<static_registry_source::StaticOwner>) {
    source_with_additions(
        profile,
        nondefault,
        catalogs,
        document,
        members,
        SourceAdditions {
            static_registry,
            defined,
            ..Default::default()
        },
    )
}

#[derive(Clone, Copy, Default)]
struct SourceAdditions {
    journal_forms: Option<journal_forms::Mode>,
    journal_fields: Option<journal_fields::Mode>,
    calculation_registers: Option<calculation_registers::Mode>,
    accounting_registers: Option<accounting_registers::Mode>,
    catalog_choice: Option<(&'static str, bool)>,
    filter_criteria: Option<filter_criteria::Mode>,
    document_family: Option<document_families::Case>,
    characteristic_charts: Option<characteristic_charts::Mode>,
    calculation_charts: Option<calculation_charts::Mode>,
    account_charts: Option<account_charts::Mode>,
    websocket_clients: bool,
    services: &'static [services::Service],
    styles: bool,
    static_registry: bool,
    enums: bool,
    resources: bool,
    constants: bool,
    defined: Option<defined_type_source::Case>,
    information_registers: Option<information_register_source::Case>,
    register_command: bool,
    catalog_command: Option<&'static str>,
    document_command: Option<&'static str>,
    register_option: bool,
    accumulation_registers: Option<accumulation_register_source::Case>,
    commands: Option<commands::Case>,
    common_attributes: Option<common_attribute_source::Mode>,
    external_sources: usize,
    compatibility_override: Option<&'static str>,
    subsystems: bool,
    common_form_descriptors: bool,
    roles: bool,
    subscription: Option<(&'static str, &'static str)>,
    owned_forms: Option<bool>,
    plain_owners: bool,
    processor_section: Option<nonpersistent::ProcessorSection>,
    processor_pair: Option<&'static str>,
    managed_owner: Option<nonpersistent::ManagedOwner>,
    legacy_catalog: bool,
    explained_tables: bool,
    business_task: Option<business_task::Mode>,
    exchange: bool,
    second_language: Option<&'static str>,
}

fn source_with_additions(
    profile: BootstrapProfile,
    nondefault: bool,
    catalogs: Option<usize>,
    document: bool,
    members: Option<MemberSource>,
    additions: SourceAdditions,
) -> (BootstrapInput, Vec<static_registry_source::StaticOwner>) {
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/file-infobase");
    let (source, version) = match profile {
        BootstrapProfile::Platform83 => (fixtures.join("empty-xml-8.3.27"), "2.20"),
        BootstrapProfile::Platform85 => (fixtures.join("tiny-source"), "2.21"),
        BootstrapProfile::Platform854 => unreachable!("fixture pair covers only 8.3.27 and 8.5.1"),
    };
    let mut configuration = std::fs::read(source.join("Configuration.xml")).unwrap();
    if let Some(compatibility) = additions.compatibility_override {
        let original = match profile {
            BootstrapProfile::Platform83 => "Version8_3_27",
            BootstrapProfile::Platform85 => "Version8_5_1",
            BootstrapProfile::Platform854 => {
                unreachable!("fixture pair covers only 8.3.27 and 8.5.1")
            }
        };
        configuration = String::from_utf8(configuration)
            .unwrap()
            .replace(
                &format!("<CompatibilityMode>{original}</CompatibilityMode>"),
                &format!("<CompatibilityMode>{compatibility}</CompatibilityMode>"),
            )
            .into_bytes();
    }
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
    files.push((module_path, Arc::new(module.into_bytes())));
    if let Some(count) = catalogs {
        let coverage = fixtures.join("../1c-fixtures/coverage");
        let native = match profile {
            BootstrapProfile::Platform83 => coverage.join("8.3.27.2342"),
            BootstrapProfile::Platform85 => coverage.join("8.5.1.1529/combined"),
            BootstrapProfile::Platform854 => {
                unreachable!("fixture pair covers only 8.3.27 and 8.5.1")
            }
        };
        for (kind, folder, name) in [
            ("Catalogs", "catalogs", "CovTemplate"),
            ("Documents", "documents", "CovTemplate"),
            ("Catalogs", "catalogs", "CovUseStandardCommands_false"),
        ] {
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
            let command = match kind {
                "Catalogs" => additions.catalog_command,
                "Documents" => additions.document_command,
                _ => None,
            };
            if let Some(id) = command {
                let children = commands::physical_command(profile, id);
                xml = owner_members::append_children(&String::from_utf8(xml).unwrap(), &children)
                    .into_bytes();
            }
            if kind == "Catalogs"
                && let Some((mode, quick)) = additions.catalog_choice
            {
                xml = String::from_utf8(xml)
                    .unwrap()
                    .replace(
                        "<ChoiceMode>BothWays</ChoiceMode>",
                        &format!("<ChoiceMode>{mode}</ChoiceMode>"),
                    )
                    .replace(
                        "<QuickChoice>false</QuickChoice>",
                        &format!("<QuickChoice>{quick}</QuickChoice>"),
                    )
                    .into_bytes();
            }
            if additions.explained_tables {
                xml = String::from_utf8(xml).unwrap().replace("<Explanation/>",
                    &format!("<Explanation><v8:item><v8:lang>ru</v8:lang><v8:content>{kind}</v8:content></v8:item></Explanation>")
                ).into_bytes();
            }
            if let Some(members) = members {
                let base = match (kind, name) {
                    ("Catalogs", "CovTemplate") => 1000u128,
                    ("Documents", _) => 2000u128,
                    _ => 3000u128,
                };
                let mut children = owner_members::attribute_xml(
                    &Uuid::from_u128(base + 1).to_string(),
                    "OwnText",
                    kind == "Catalogs",
                );
                if members.full_types {
                    children.push_str(&owner_members::builtin_attributes(
                        base * 100,
                        kind == "Catalogs",
                    ));
                }
                children.push_str(&owner_members::section_xml(
                    kind,
                    name,
                    base * 10,
                    members.line_length,
                    members.full_types,
                ));
                if let Some(include_help) = additions.owned_forms {
                    let (owner, form_id) = match kind {
                        "Catalogs" => ("Catalog", 900000),
                        "Documents" => ("Document", 900001),
                        _ => unreachable!(),
                    };
                    children.push_str("<Form>OwnedManaged</Form>");
                    let template = fixtures.join("../1c-fixtures/coverage/8.3.27.2214/corpus-legacy-object-bindings46/native/Catalogs/CovOwnedBindingCatalog/Forms/DeepForm.xml");
                    let form_xml = std::fs::read_to_string(template)
                        .unwrap()
                        .replace(
                            "9ddd2767-f818-5c73-bca4-12267863e410",
                            &Uuid::from_u128(form_id).to_string(),
                        )
                        .replace("DeepForm", "OwnedManaged")
                        .replace("version=\"2.20\"", &format!("version=\"{version}\""))
                        .replace(
                            "<IncludeHelpInContents>false",
                            &format!("<IncludeHelpInContents>{include_help}"),
                        );
                    files.push((
                        source.join(format!("{kind}/{name}/Forms/OwnedManaged.xml")),
                        Arc::new(form_xml.into_bytes()),
                    ));
                    xml = String::from_utf8(xml).unwrap().replace("<DefaultListForm/>",
                        &format!("<DefaultListForm>{owner}.{name}.Form.OwnedManaged</DefaultListForm>")).into_bytes();
                }
                xml = owner_members::append_children(&String::from_utf8(xml).unwrap(), &children)
                    .into_bytes();
            }
            files.push((source.join(format!("{kind}/{name}.xml")), Arc::new(xml)));
        }
    }
    if additions.styles {
        styles::extend_styles(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    let owners = if additions.static_registry {
        let result = static_registry_source::append(
            &source,
            &fixtures.join("../1c-fixtures/coverage"),
            profile == BootstrapProfile::Platform85,
            &mut configuration,
            &mut files,
        );
        files[0].1 = Arc::new(configuration.clone());
        result
    } else {
        Vec::new()
    };
    if additions.enums {
        initial_enums::append(
            &fixtures,
            &source,
            profile == BootstrapProfile::Platform85,
            &mut configuration,
            &mut files,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if additions.plain_owners && additions.enums {
        let (_, body) = files
            .iter_mut()
            .find(|(path, _)| path.ends_with("Enums/GeneratedValues.xml"))
            .unwrap();
        let old = Uuid::from_u128(initial_enums::OWNER_IDS[1]).to_string();
        let xml = String::from_utf8((**body).clone())
            .unwrap()
            .replace(&old, "00000006-0000-0000-0000-00000000a001");
        *body = Arc::new(xml.into_bytes());
    }
    if additions.resources {
        initial_resources::append(
            &fixtures,
            &source,
            profile == BootstrapProfile::Platform85,
            &mut configuration,
            &mut files,
        );
    }
    if let Some(case) = additions.defined {
        defined_type_source::append(
            &source,
            &fixtures.join("../1c-fixtures/coverage"),
            profile == BootstrapProfile::Platform85,
            &mut configuration,
            &mut files,
            case,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if additions.constants {
        initial_constants::append(
            &fixtures,
            &source,
            profile == BootstrapProfile::Platform85,
            catalogs.is_some() && document,
            &mut configuration,
            &mut files,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(case) = additions.information_registers {
        information_register_source::append(
            &source,
            &fixtures.join("../1c-fixtures/coverage"),
            profile == BootstrapProfile::Platform85,
            &mut configuration,
            &mut files,
            case,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if additions.register_command {
        // Restore the complete public register. The existing Types control
        // deliberately omits its command to measure the field layout alone.
        let version = if profile == BootstrapProfile::Platform85 {
            "8.5.1.1529"
        } else {
            "8.3.27.2214"
        };
        let relative = "InformationRegisters/CovNetworkOptions.xml";
        let full = fixtures
            .join("../1c-fixtures/coverage")
            .join(version)
            .join("combined/native")
            .join(relative);
        let (_, bytes) = files
            .iter_mut()
            .find(|(path, _)| path.ends_with(relative))
            .unwrap();
        *bytes = Arc::new(std::fs::read(full).unwrap());
    }
    if additions.register_option {
        information_registers::append_option(
            profile,
            &source,
            &fixtures,
            &mut configuration,
            &mut files,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(case) = additions.accumulation_registers {
        accumulation_register_source::append(
            &source,
            &fixtures.join("../1c-fixtures/coverage"),
            profile == BootstrapProfile::Platform85,
            &mut configuration,
            &mut files,
            case,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(case) = additions.commands {
        commands::append_source(
            case,
            &fixtures,
            &source,
            profile == BootstrapProfile::Platform85,
            catalogs.is_some() && document,
            &mut configuration,
            &mut files,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if additions.common_form_descriptors {
        common_forms::extend_source(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = additions.common_attributes {
        common_attribute_source::append(
            &source,
            &fixtures.join("../1c-fixtures/coverage"),
            profile == BootstrapProfile::Platform85,
            &mut configuration,
            &mut files,
            mode,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if additions.external_sources != 0 {
        empty_external_sources::append_source(
            &source,
            version,
            additions.external_sources,
            &mut configuration,
            &mut files,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if additions.websocket_clients {
        websocket_clients::extend_source(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if !additions.services.is_empty() {
        services::append(
            additions.services,
            &source,
            version,
            &mut configuration,
            &mut files,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if additions.legacy_catalog {
        owned_forms::legacy_source(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(owner) = additions.managed_owner {
        owner.append(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if additions.plain_owners || additions.processor_section.is_some() {
        nonpersistent::extend_source(
            profile,
            &source,
            &mut configuration,
            &mut files,
            additions.processor_section,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(name) = additions.processor_pair {
        nonpersistent::processor_pair(
            profile,
            &source,
            &mut configuration,
            &mut files,
            name,
            additions.defined.is_some(),
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if additions.subsystems {
        initial_subsystems::append(
            &fixtures,
            &source,
            profile == BootstrapProfile::Platform85,
            catalogs.is_some() && document,
            &mut configuration,
            &mut files,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(sources) = additions.subscription {
        subscriptions::append(profile, &source, sources, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = additions.account_charts {
        account_charts::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = additions.calculation_charts {
        calculation_charts::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = additions.characteristic_charts {
        characteristic_charts::extend_source(
            profile,
            &source,
            &mut configuration,
            &mut files,
            mode,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(case) = additions.document_family {
        case.extend_source(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(code) = additions.second_language {
        let (name, original) = match profile {
            BootstrapProfile::Platform83 => ("English", "en"),
            BootstrapProfile::Platform85 => ("Русский", "ru"),
            BootstrapProfile::Platform854 => {
                unreachable!("fixture pair covers only 8.3.27 and 8.5.1")
            }
        };
        let path = PathBuf::from("Languages").join(format!("{name}.xml"));
        let xml = std::fs::read_to_string(business_task::public(profile).join(&path))
            .unwrap()
            .replace(
                &format!("<LanguageCode>{original}</LanguageCode>"),
                &format!("<LanguageCode>{code}</LanguageCode>"),
            );
        files.push((source.join(path), Arc::new(xml.into_bytes())));
        configuration = String::from_utf8(configuration)
            .unwrap()
            .replace(
                "</Language>",
                &format!("</Language><Language>{name}</Language>"),
            )
            .into_bytes();
        files[0].1 = Arc::new(configuration.clone());
    }
    if additions.exchange {
        exchange::extend_source(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = additions.business_task {
        business_task::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = additions.filter_criteria {
        filter_criteria::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = additions.accounting_registers {
        accounting_registers::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = additions.calculation_registers {
        calculation_registers::extend_source(
            profile,
            &source,
            &mut configuration,
            &mut files,
            mode,
        );
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = additions.journal_fields {
        journal_fields::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if let Some(mode) = additions.journal_forms {
        journal_forms::extend_source(profile, &source, &mut configuration, &mut files, mode);
        files[0].1 = Arc::new(configuration.clone());
    }
    if additions.roles {
        roles::extend_roles(profile, &source, &mut configuration, &mut files);
        files[0].1 = Arc::new(configuration.clone());
    }
    let facts = root::configuration_facts(&configuration).unwrap();
    let context = if matches!(
        additions.business_task,
        Some(business_task::Mode::Section { .. })
    ) {
        // The 1112 controls keep 8.3.27 compatibility on both runtimes. Compile
        // EnumValue against the in-memory configuration to use that same revision.
        DescriptorContext::with_closed_files(&source, version, &files, facts.shape)
    } else {
        DescriptorContext::with_files(&source, version, &files)
    }
    .unwrap();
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
        if additions.account_charts == Some(account_charts::Mode::Legacy)
            && entry.kind == "ChartOfAccounts"
        {
            let owner =
                ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(&xml).unwrap();
            let body = ibcmd_metadata_model::metadata_model::bodies_predefined::predefined_row(
                &entry.kind,
                owner.object().unwrap(),
                &account_charts::legacy_path(profile),
                &context,
            )
            .unwrap()
            .unwrap();
            staged_rows.insert(
                format!("{}.9", entry.uuid),
                deflate(&ibcmd_restructure::brace::serialize_row(&body)).unwrap(),
            );
        }
        if entry.kind == "CommonModule" {
            let text = std::fs::read(
                fixtures.join("tiny-source/CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl"),
            )
            .unwrap();
            let module = ibcmd_module_blob::pack_module_blob_bytes_base_free(&text, None).unwrap();
            staged_rows.insert(format!("{}.0", entry.uuid), module.blob);
        } else if entry.kind == "Form" && !additions.legacy_catalog {
            if let Some(mode) = additions.journal_forms {
                staged_rows.insert(format!("{}.0", entry.uuid), mode.body(&context));
                continue;
            }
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
    if additions.commands == Some(commands::Case::Compact) {
        let module =
            ibcmd_module_blob::pack_module_blob_bytes_base_free(initial_commands::MODULE, None)
                .unwrap();
        staged_rows.insert(
            format!("{}.2", Uuid::from_u128(initial_commands::COMMAND_BASE)),
            module.blob,
        );
        staged_rows.insert(
            format!("{}.0", Uuid::from_u128(initial_commands::PICTURE_ID)),
            deflate(
                format!(
                    "{{1,{{0,0,-1,-1}},{{{{#base64:{}}}}}}}",
                    initial_commands::PNG_BASE64
                )
                .as_bytes(),
            )
            .unwrap(),
        );
    }
    if additions.subsystems {
        staged_rows.insert(
            format!("{}.0", Uuid::from_u128(initial_subsystems::PICTURE_ID)),
            deflate(
                format!(
                    "{{1,{{0,0,-1,-1}},{{{{#base64:{}}}}}}}",
                    initial_commands::PNG_BASE64
                )
                .as_bytes(),
            )
            .unwrap(),
        );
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
    (
        BootstrapInput {
            active_rows: BTreeMap::new(),
            staged_rows,
            params: BTreeMap::from([("DBNames".into(), deflate(b"{52,{0}}").unwrap())]),
            files: BTreeMap::new(),
            schema: b"\xef\xbb\xbf{0,\r\n{0}\r\n}".to_vec(),
        },
        owners,
    )
}

#[test]
fn initial_common_resources_bind_scalar_assets_in_both_profiles() {
    use ibcmd_restructure::service_cache::rows::REGISTRY;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let members = Some(MemberSource {
            line_length: 5,
            full_types: false,
        });
        let additions = SourceAdditions {
            static_registry: true,
            enums: true,
            constants: true,
            defined: Some(defined_type_source::Case::Standalone),
            information_registers: Some(information_register_source::Case::Plain),
            ..Default::default()
        };
        let (control, _) = source_with_additions(profile, false, Some(1), true, members, additions);
        let (mut input, _) = source_with_additions(
            profile,
            false,
            Some(1),
            true,
            members,
            SourceAdditions {
                resources: true,
                ..additions
            },
        );
        let control = plan(&control, &options).unwrap();
        let constant_ids = (0..initial_constants::SCALARS.len() + initial_constants::REFS.len())
            .map(initial_constants::owner_id)
            .collect::<std::collections::BTreeSet<_>>();
        let last_constant = control
            .names
            .entries
            .iter()
            .filter(|entry| {
                entry.kind == ibcmd_restructure::service_cache::CONSTANT_VALUE_KIND
                    && constant_ids.contains(&entry.uuid)
            })
            .map(|entry| entry.number)
            .max()
            .unwrap();
        let first_register = control
            .names
            .entries
            .iter()
            .filter(|entry| entry.kind == "InfoRg")
            .map(|entry| entry.number)
            .min()
            .unwrap();
        assert!(
            last_constant < first_register,
            "measured mixed first-allocation phase drift"
        );
        let empty =
            plan(&input, &options).expect("ordinary resource descriptor publication must work");
        let packed = [
            deflate(b"{1,{0,0,-1,-1},{{#base64:AQID}}}").unwrap(),
            deflate(b"\xef\xbb\xbfresource\r\n").unwrap(),
            deflate(b"\xef\xbb\xbf{1,\r\n{#base64:AP8B}\r\n}").unwrap(),
            deflate(b"{1,{1,0,-1,-1},{{#base64:AQID}}}").unwrap(),
            deflate(b"{1,{1,0,0,0},{{#base64:AQID}}}").unwrap(),
        ];
        for ((_, _, _, id), body) in initial_resources::RESOURCES.iter().zip(packed) {
            input
                .staged_rows
                .insert(format!("{}.0", Uuid::from_u128(*id)), body);
        }
        let names = input.staged_rows.keys().cloned().collect::<Vec<_>>();
        input.staged_rows.insert(
            "versions".into(),
            deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
        );
        let published =
            plan(&input, &options).expect("ordinary scalar resource bodies must be admitted");
        assert_eq!(published.initial_rows, control.initial_rows);
        assert_eq!(published.created_tables, control.created_tables);
        assert_eq!(published.schema.to_text(), control.schema.to_text());
        assert_eq!(published.names.to_text(), control.names.to_text());
        let caches = |plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
            plan.params
                .iter()
                .filter(|row| row.name.ends_with(".si") && row.name != REGISTRY)
                .map(|row| (row.name.clone(), inflate(&row.bytes).unwrap()))
                .collect::<BTreeMap<_, _>>()
        };
        assert_eq!(caches(&published), caches(&control));
        assert_eq!(caches(&empty), caches(&control));
        let registry = published
            .params
            .iter()
            .find(|row| row.name == REGISTRY)
            .unwrap();
        let registry =
            ibcmd_restructure_engine::si::parse(&inflate(&registry.bytes).unwrap()).unwrap();
        for (_, _, name, id) in initial_resources::RESOURCES {
            let id = Uuid::from_u128(id).to_string();
            assert!(
                registry
                    .records
                    .iter()
                    .any(|row| row.uuid == id && row.name == name)
            );
            assert!(published.asset_rows.contains(&format!("{id}.0")));
        }
        // The production publication path, unlike the compatibility decoder,
        // must accept measured shallow resource shapes at any source ratio.
        let mut compressible = input.clone();
        for (index, plain) in [
            (
                0,
                format!(
                    "{{1,{{0,0,-1,-1}},{{{{#base64:{}}}}}}}",
                    "A".repeat(2_400_000)
                )
                .into_bytes(),
            ),
            (1, vec![b'Z'; 2_400_000]),
            (
                2,
                format!("{{1,{{#base64:{}}}}}", "A".repeat(2_400_000)).into_bytes(),
            ),
        ] {
            let id = Uuid::from_u128(initial_resources::RESOURCES[index].3);
            compressible
                .staged_rows
                .insert(format!("{id}.0"), deflate(&plain).unwrap());
        }
        let large =
            plan(&compressible, &options).expect("valid compressible resources must not be capped");
        assert_eq!(large.asset_rows, published.asset_rows);
        assert_eq!(large.schema.to_text(), published.schema.to_text());
        assert_eq!(large.names.to_text(), published.names.to_text());
        let picture = Uuid::from_u128(initial_resources::RESOURCES[0].3).to_string();
        let mut malformed = input.clone();
        let mut tree = ibcmd_restructure::brace::parse_row_strict(
            &inflate(&malformed.staged_rows[&picture]).unwrap(),
        )
        .unwrap();
        tree.as_list_mut()
            .unwrap()
            .push(ibcmd_restructure::brace::Brace::num(99));
        malformed.staged_rows.insert(
            picture.clone(),
            deflate(&ibcmd_restructure::brace::serialize_row(&tree)).unwrap(),
        );
        assert!(
            plan(&malformed, &options).is_err(),
            "unrepresented resource descriptor field admitted"
        );
        let mut malformed = input.clone();
        malformed.staged_rows.insert(
            format!("{picture}.0"),
            deflate(b"{1,{0,0,3,4},{{#base64:AQID}}}").unwrap(),
        );
        assert!(
            plan(&malformed, &options).is_err(),
            "inconsistent transparency admitted"
        );
        let mut malformed = input.clone();
        let blob = malformed
            .staged_rows
            .remove(&format!("{picture}.0"))
            .unwrap();
        malformed.staged_rows.insert(format!("{picture}.9"), blob);
        let names = malformed.staged_rows.keys().cloned().collect::<Vec<_>>();
        malformed.staged_rows.insert(
            "versions".into(),
            deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
        );
        assert!(
            plan(&malformed, &options).is_err(),
            "unknown resource suffix admitted"
        );
        let bad_name = format!("{}.0", Uuid::from_u128(initial_resources::RESOURCES[2].3));
        input
            .staged_rows
            .insert(bad_name, deflate(b"{1,{#base64:AP8B},0}").unwrap());
        assert!(
            plan(&input, &options).is_err(),
            "malformed binary body admitted"
        );
    }
}

#[test]
fn measured_static_registry_roots_change_only_native_registry_in_both_profiles() {
    let mut refused = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let (control, _) = source_with_static_registry(profile, false, Some(1), true, false);
        let (mixed, owners) = source_with_static_registry(profile, false, Some(1), true, true);
        let control = plan(&control, &options).unwrap();
        let output = match plan(&mixed, &options) {
            Ok(output) => output,
            Err(error) => {
                refused.push(format!("{profile:?}: {error:#}"));
                continue;
            }
        };
        assert_eq!(output.schema.to_text(), control.schema.to_text());
        assert_eq!(output.names.to_text(), control.names.to_text());
        assert_eq!(output.created_tables, control.created_tables);
        let payloads = |plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
            plan.params
                .iter()
                .filter(|row| row.name.ends_with(".si") || row.name == "DBNames")
                .map(|row| (row.name.clone(), inflate(&row.bytes).unwrap()))
                .collect::<BTreeMap<_, _>>()
        };
        let mut before = payloads(&control);
        let mut after = payloads(&output);
        let registry = ibcmd_restructure::service_cache::rows::REGISTRY;
        let before_registry = before.remove(registry).unwrap();
        let after_registry = after.remove(registry).unwrap();
        assert_eq!(before, after, "registry-only families changed other caches");
        let before = ibcmd_restructure_engine::si::parse(&before_registry).unwrap();
        let after = ibcmd_restructure_engine::si::parse(&after_registry).unwrap();
        assert_eq!(after.records.len(), before.records.len() + owners.len());
        let owner_set = before
            .records
            .iter()
            .map(|r| r.uuid.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        let projection = |registry: &ibcmd_restructure_engine::si::SiMain| {
            registry
                .records
                .iter()
                .filter(|record| owner_set.contains(record.uuid.as_str()))
                .map(|record| {
                    (
                        record.uuid.clone(),
                        record.name.clone(),
                        registry.classes[record.kind].clone(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(projection(&before), projection(&after));
        let root = ibcmd_restructure::configuration_service::parse_root_plain(
            &inflate(&mixed.staged_rows["root"]).unwrap(),
        )
        .unwrap();
        let tree = ibcmd_restructure::brace::parse_row_strict(
            &inflate(&mixed.staged_rows[&root.configuration_uuid]).unwrap(),
        )
        .unwrap();
        static_registry_source::assert_registry(&tree, &after_registry, &owners);
    }
    assert!(
        refused.is_empty(),
        "measured static registry cohort refused: {refused:?}"
    );
}

#[test]
fn static_registry_and_physical_owner_members_compose_in_one_native_preorder() {
    use ibcmd_metadata_model::metadata_model::root::export::configuration_service_facts;
    use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_root_plain};
    let registry_name = ibcmd_restructure::service_cache::rows::REGISTRY;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for enums in [false, true] {
            let options = BootstrapOptions {
                profile,
                ..options()
            };
            let members = Some(MemberSource {
                line_length: 9,
                full_types: true,
            });
            let (original, _) =
                source_with_combined_features(profile, false, Some(1), true, members, false, enums);
            let (mixed, static_owners) =
                source_with_combined_features(profile, false, Some(1), true, members, true, enums);
            let control = plan(&original, &options).unwrap();
            let output = plan(&mixed, &options).unwrap();
            assert_eq!(output.created_tables, control.created_tables);
            assert_eq!(output.initial_rows, control.initial_rows);
            assert_eq!(output.names.to_text(), control.names.to_text());
            assert_eq!(output.schema.to_text(), control.schema.to_text());
            let cache = |plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
                plan.params
                    .iter()
                    .filter(|row| row.name.ends_with(".si") && row.name != registry_name)
                    .map(|row| (row.name.clone(), inflate(&row.bytes).unwrap()))
                    .collect::<BTreeMap<_, _>>()
            };
            assert_eq!(cache(&output), cache(&control));
            let root_id =
                parse_root_plain(&inflate_complete_row(&mixed.staged_rows["root"]).unwrap())
                    .unwrap()
                    .configuration_uuid;
            let root = ibcmd_restructure::brace::parse_row_strict(
                &inflate_complete_row(&mixed.staged_rows[&root_id]).unwrap(),
            )
            .unwrap();
            let facts = configuration_service_facts(&root).unwrap();
            let registry = ibcmd_restructure_engine::si::parse(
                &inflate(
                    &output
                        .params
                        .iter()
                        .find(|row| row.name == registry_name)
                        .unwrap()
                        .bytes,
                )
                .unwrap(),
            )
            .unwrap();
            let actual = registry
                .records
                .iter()
                .filter(|row| row.parent == root_id)
                .map(|row| row.uuid.clone())
                .collect::<Vec<_>>();
            let expected = facts
                .children
                .iter()
                .flat_map(|(_, ids)| ids.iter().cloned())
                .collect::<Vec<_>>();
            assert_eq!(
                actual, expected,
                "root owner order with nested physical members"
            );
            for owner in static_owners {
                let record = registry
                    .records
                    .iter()
                    .find(|row| row.uuid == owner.uuid)
                    .unwrap();
                assert_eq!(record.parent, root_id);
                assert!(!registry.records.iter().any(|row| row.parent == owner.uuid));
            }
            // Every inline member must remain in its owner's native preorder,
            // including section attributes, rather than drifting after new static roots.
            let mut positions = BTreeMap::new();
            for (index, row) in registry.records.iter().enumerate() {
                assert!(positions.insert(row.uuid.clone(), index).is_none());
                if row.parent != ibcmd_restructure::brace::NIL_UUID {
                    assert!(
                        positions
                            .get(&row.parent)
                            .is_some_and(|parent| *parent < index)
                    );
                }
            }
        }
    }
}

#[test]
fn initial_typed_enumerations_and_generated_definitions_compose_without_seed_drift() {
    use ibcmd_restructure::service_cache::rows;
    use ibcmd_restructure_engine::restructure::caches::type_index::TypeIndex;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let build = |enums, defined| {
            source_with_additions(
                profile,
                false,
                None,
                false,
                None,
                SourceAdditions {
                    enums,
                    defined,
                    ..Default::default()
                },
            )
            .0
        };
        let control = plan(&build(true, None), &options).unwrap();
        let definitions = plan(
            &build(false, Some(defined_type_source::Case::Standalone)),
            &options,
        )
        .unwrap();
        let mixed = plan(
            &build(true, Some(defined_type_source::Case::Standalone)),
            &options,
        )
        .unwrap();
        assert_eq!(mixed.initial_rows, control.initial_rows);
        assert_eq!(mixed.created_tables, control.created_tables);
        assert_eq!(mixed.schema.to_text(), control.schema.to_text());
        assert_eq!(mixed.names.to_text(), control.names.to_text());
        let sections = |plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
            let row = plan
                .params
                .iter()
                .find(|row| row.name == rows::TYPE_INDEX)
                .unwrap();
            TypeIndex::parse(&inflate(&row.bytes).unwrap())
                .unwrap()
                .sections
        };
        let mut expected = sections(&control);
        expected.extend(sections(&definitions));
        let order = ibcmd_restructure_engine::restructure::caches::order::iteration_order(
            expected.iter().map(|section| section.class.as_str()),
        )
        .unwrap();
        let expected = order
            .into_iter()
            .map(|class| {
                expected
                    .iter()
                    .find(|section| section.class == class)
                    .unwrap()
                    .clone()
            })
            .collect::<Vec<_>>();
        assert_eq!(sections(&mixed), expected);
    }
}

#[test]
fn static_registry_refuses_unrepresented_fields_assets_names_and_references() {
    use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let (original, owners) = source_with_static_registry(profile, false, Some(1), true, true);
        plan(&original, &options).unwrap();
        let numerators = owners
            .iter()
            .filter(|owner| owner.kind == "DocumentNumerator")
            .collect::<Vec<_>>();
        let first = numerators[0];
        let mut changed = original.clone();
        let mut tree =
            parse_row_strict(&inflate(&changed.staged_rows[&first.uuid]).unwrap()).unwrap();
        let Brace::List(items) = &mut tree else {
            panic!("expected stored descriptor tuple")
        };
        items.push(Brace::num(123));
        changed
            .staged_rows
            .insert(first.uuid.clone(), deflate(&serialize_row(&tree)).unwrap());
        let immutable = changed.staged_rows.clone();
        assert!(
            plan(&changed, &options).is_err(),
            "unrepresented stored field"
        );
        assert_eq!(changed.staged_rows, immutable);
        let mut changed = original.clone();
        let module = ibcmd_module_blob::pack_module_blob_bytes_base_free(
            b"Procedure Probe()\nEndProcedure\n",
            None,
        )
        .unwrap()
        .blob;
        changed
            .staged_rows
            .insert(format!("{}.0", first.uuid), module);
        regenerate_versions(&mut changed);
        assert!(
            format!("{:#}", plan(&changed, &options).unwrap_err())
                .contains("unmeasured auxiliary asset")
        );
        for invalid_name in [numerators[1].name.to_uppercase(), "CON".into()] {
            let mut changed = original.clone();
            let text =
                String::from_utf8(inflate(&changed.staged_rows[&first.uuid]).unwrap()).unwrap();
            let changed_text = text.replace(
                &format!("\"{}\"", first.name),
                &format!("\"{invalid_name}\""),
            );
            assert_ne!(text, changed_text);
            changed.staged_rows.insert(
                first.uuid.clone(),
                deflate(changed_text.as_bytes()).unwrap(),
            );
            assert!(
                plan(&changed, &options).is_err(),
                "invalid owner path/name {invalid_name}"
            );
        }
        let parameter = owners
            .iter()
            .find(|owner| owner.kind == "FunctionalOptionsParameter")
            .unwrap();
        let document = descriptor_names(&original, "Document").remove(0);
        let mut changed = original.clone();
        let text =
            String::from_utf8(inflate(&changed.staged_rows[&parameter.uuid]).unwrap()).unwrap();
        let bad = text.replace(&document, &Uuid::from_u128(0xfed008).to_string());
        assert_ne!(
            text, bad,
            "fixture contains the measured document reference"
        );
        changed
            .staged_rows
            .insert(parameter.uuid.clone(), deflate(bad.as_bytes()).unwrap());
        assert!(
            plan(&changed, &options).is_err(),
            "unbound parameter reference"
        );
    }
}

#[test]
fn static_registry_palette_style_requires_measured_modern_stored_shape() {
    let (legacy, legacy_owners) =
        source_with_static_registry(BootstrapProfile::Platform83, false, Some(1), true, true);
    let (modern, modern_owners) =
        source_with_static_registry(BootstrapProfile::Platform85, false, Some(1), true, true);
    let palette = modern_owners
        .iter()
        .find(|owner| owner.kind == "StyleItem" && owner.name == "CovPaletteViolet")
        .unwrap();
    let old = legacy_owners
        .iter()
        .find(|owner| owner.kind == "StyleItem" && owner.name == "CovTemplate")
        .unwrap();
    let plain = String::from_utf8(inflate(&modern.staged_rows[&palette.uuid]).unwrap()).unwrap();
    fn contains_tuple(
        tree: &ibcmd_restructure::brace::Brace,
        target: &ibcmd_restructure::brace::Brace,
    ) -> bool {
        tree == target
            || tree
                .as_list()
                .is_some_and(|items| items.iter().any(|item| contains_tuple(item, target)))
    }
    let tree = ibcmd_restructure::brace::parse_row_strict(plain.as_bytes()).unwrap();
    let palette_tuple = ibcmd_restructure::brace::parse_row_strict(b"{4,4,{8},5}").unwrap();
    assert!(contains_tuple(&tree, &palette_tuple));
    let modified = plain.replace(&palette.uuid, &old.uuid).replace(
        &format!("\"{}\"", palette.name),
        &format!("\"{}\"", old.name),
    );
    let mut mismatched = legacy.clone();
    mismatched
        .staged_rows
        .insert(old.uuid.clone(), deflate(modified.as_bytes()).unwrap());
    plan(&modern, &options()).unwrap();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        plan(&legacy, &options).unwrap();
        let result = plan(&mismatched, &options);
        assert!(
            result.is_err(),
            "legacy stored shape accepted modern palette payload on {profile:?}"
        );
        assert!(format!("{:#}", result.unwrap_err()).contains("palette StyleItem requires"));
    }
}

#[test]
fn initial_enumerations_bind_rows_registry_and_main_allocation_on_both_profiles() {
    use ibcmd_restructure::initial::InitialValue;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mixed in [false, true] {
            let input = source_with_enums(
                profile,
                false,
                mixed.then_some(1),
                mixed,
                mixed.then_some(MemberSource {
                    line_length: 5,
                    full_types: false,
                }),
                true,
            );
            let before = input.staged_rows.clone();
            let result = plan(
                &input,
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap();
            assert_eq!(input.staged_rows, before);
            assert_eq!(result.initial_rows.len(), 2);
            let first = if mixed { 55 } else { 53 };
            for (index, group) in result.initial_rows.iter().enumerate() {
                assert_eq!(group.table(), format!("_Enum{}", first + index));
                group
                    .validate(
                        result
                            .created_tables
                            .iter()
                            .find(|table| table.name == group.table())
                            .unwrap(),
                    )
                    .unwrap();
                assert_eq!(
                    result.names.number_of(
                        &Uuid::from_u128(initial_enums::OWNER_IDS[index]).to_string(),
                        "Enum"
                    ),
                    Some((first + index) as u64)
                );
                if index == 0 {
                    assert!(group.rows().is_empty());
                } else {
                    let expected = [3, 1, 2]
                        .into_iter()
                        .enumerate()
                        .map(|(order, last)| {
                            let mut bytes = [0; 16];
                            bytes[6] = 0xc0;
                            bytes[7] = last;
                            vec![
                                InitialValue::Reference(bytes),
                                InitialValue::UnsignedDecimal(order as u64),
                            ]
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(group.rows(), expected);
                }
            }
            for id in initial_enums::VALUE_IDS {
                assert!(
                    result
                        .names
                        .entries
                        .iter()
                        .all(|entry| entry.uuid != Uuid::from_u128(id).to_string()),
                    "value consumed DBNames number"
                );
            }
            let registry = result
                .params
                .iter()
                .find(|row| row.name == ibcmd_restructure::service_cache::rows::REGISTRY)
                .unwrap();
            let registry =
                ibcmd_restructure_engine::si::parse(&inflate(&registry.bytes).unwrap()).unwrap();
            let at = registry
                .records
                .iter()
                .position(|row| row.name == "GeneratedValues")
                .unwrap();
            let owner = &registry.records[at];
            let values = &registry.records[at + 1..at + 4];
            assert_eq!(
                values
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<Vec<_>>(),
                ["Третий", "Первый", "Второй"]
            );
            assert!(values.iter().all(|row| row.parent == owner.uuid));
            assert_eq!(
                result
                    .params
                    .iter()
                    .filter(|row| row.name.ends_with(".si"))
                    .count(),
                16
            );
        }
    }
}

#[test]
fn initial_enum_refuses_unrepresented_or_aliased_values_before_plan() {
    use ibcmd_restructure::{
        brace::{Brace, NIL_UUID, parse_row_strict, serialize_row},
        descriptor::{Coll, layout},
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let source = source_with_enums(profile, false, None, false, None, true);
        let id = Uuid::from_u128(initial_enums::OWNER_IDS[1]).to_string();
        let class = layout("Enum")
            .unwrap()
            .collections
            .iter()
            .find(|(_, kind)| matches!(kind, Coll::EnumValues))
            .unwrap()
            .0;
        for fault in [
            "count",
            "duplicate",
            "nil",
            "owner-alias",
            "adoption",
            "revision",
        ] {
            let mut input = source.clone();
            let mut tree = parse_row_strict(&inflate(&input.staged_rows[&id]).unwrap()).unwrap();
            let values = tree
                .as_list_mut()
                .unwrap()
                .iter_mut()
                .filter_map(Brace::as_list_mut)
                .find(|fields| fields.first().and_then(Brace::as_atom) == Some(class))
                .unwrap();
            match fault {
                "count" => values[1] = Brace::num(7),
                "duplicate" => values[3] = values[2].clone(),
                "nil" | "owner-alias" => {
                    let header = &mut values[2].as_list_mut().unwrap()[0].as_list_mut().unwrap()[1];
                    header.as_list_mut().unwrap()[1].as_list_mut().unwrap()[2] =
                        Brace::atom(if fault == "nil" { NIL_UUID } else { &id });
                }
                "adoption" => values[2].as_list_mut().unwrap()[1] = Brace::num(1),
                "revision" => {
                    values[2].as_list_mut().unwrap()[0].as_list_mut().unwrap()[0] = Brace::num(99)
                }
                _ => unreachable!(),
            }
            input
                .staged_rows
                .insert(id.clone(), deflate(&serialize_row(&tree)).unwrap());
            let before = input.staged_rows.clone();
            assert!(
                plan(
                    &input,
                    &BootstrapOptions {
                        profile,
                        ..options()
                    }
                )
                .is_err(),
                "accepted {fault} on {profile:?}"
            );
            assert_eq!(input.staged_rows, before);
        }
        let mut unknown = source;
        unknown
            .staged_rows
            .insert(format!("{id}.unknown"), deflate(b"0").unwrap());
        regenerate_versions(&mut unknown);
        assert!(
            plan(
                &unknown,
                &BootstrapOptions {
                    profile,
                    ..options()
                }
            )
            .is_err()
        );
    }
}

#[test]
fn initial_enum_refuses_unconsumed_owner_slot_payloads() {
    use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
    use ibcmd_restructure_engine::restructure::caches::slots::{
        OwnerSlotRole, RecordMap, owner_record,
    };

    let mut accepted = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let source = source_with_enums(profile, false, None, false, None, true);
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        plan(&source, &options).expect("positive control");
        let id = Uuid::from_u128(initial_enums::OWNER_IDS[1]).to_string();
        for role in [
            OwnerSlotRole::Characteristics,
            OwnerSlotRole::StandardAttributes,
            OwnerSlotRole::WrappedHeader,
        ] {
            let mut input = source.clone();
            let mut tree = parse_row_strict(&inflate(&input.staged_rows[&id]).unwrap()).unwrap();
            let range = {
                let (record, _) = owner_record(&tree).unwrap();
                RecordMap::inspect("Enum", record)
                    .unwrap()
                    .shared_present_slots()
                    .find(|fact| fact.role() == role)
                    .unwrap()
                    .actual_range()
                    .unwrap()
            };
            let record = tree.as_list_mut().unwrap()[1].as_list_mut().unwrap();
            let [slot] = &mut record[range] else {
                panic!("expected one owner slot for {role:?}");
            };
            match role {
                OwnerSlotRole::Characteristics => {
                    *slot = parse_row_strict(b"{0,{0,42}}").unwrap();
                }
                OwnerSlotRole::StandardAttributes => {
                    *slot = parse_row_strict(b"{1,{1,0,42}}").unwrap();
                }
                OwnerSlotRole::WrappedHeader => {
                    let header = &mut slot.as_list_mut().unwrap()[1];
                    header.as_list_mut().unwrap()[8] = Brace::num(42);
                }
                _ => unreachable!(),
            }
            input
                .staged_rows
                .insert(id.clone(), deflate(&serialize_row(&tree)).unwrap());
            let before = input.staged_rows.clone();
            if plan(&input, &options).is_ok() {
                accepted.push((profile, role));
            }
            assert_eq!(input.staged_rows, before);
        }
    }
    assert!(
        accepted.is_empty(),
        "accepted opaque owner state: {accepted:?}"
    );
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
    assert_eq!(one.preserved_platform_state.len(), 3);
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
    let mut module = deflate(b"\xef\xbb\xbf// Plain module\r\n").unwrap();
    module.push(42);
    input
        .staged_rows
        .insert("6d1c2a0e-1cd0-4f00-9a00-000000000001.0".into(), module);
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
    use ibcmd_restructure_engine::restructure::{
        caches::root::{collections, kind_of_class},
        plan::configuration_uuid,
    };
    let root = configuration_uuid(&input.staged_rows["root"]).unwrap();
    let tree = ibcmd_metadata_model::metadata_model::brace::parse_row(
        &inflate(&input.staged_rows[&root]).unwrap(),
    )
    .unwrap();
    collections(&tree)
        .into_iter()
        .find(|collection| kind_of_class(&collection.class) == Some(kind))
        .unwrap()
        .objects
}

#[test]
fn initial_declared_member_lengths_reach_schema_xdto_and_both_sql_renderers() {
    use ibcmd_restructure::{
        postgres::Renderer,
        schema::{SqlType, create_index_sql, create_table_sql},
        service_cache::rows,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for digits in 5..=9 {
            let input = member_source_input(
                profile,
                false,
                Some(1),
                true,
                Some(MemberSource {
                    line_length: digits,
                    full_types: true,
                }),
            );
            let mut opts = options();
            opts.profile = profile;
            let result = plan(&input, &opts).unwrap();
            assert_eq!(result.created_tables.len(), 4);
            let xdto = result
                .params
                .iter()
                .find(|row| row.name == rows::XDTO)
                .unwrap();
            let text =
                ibcmd_restructure_engine::restructure::caches::xdto_types::XdtoModel::from_stored(
                    &xdto.bytes,
                )
                .unwrap()
                .xml;
            assert_eq!(
                text.matches(&format!("upperBound=\"{}\"", 10u64.pow(digits) - 1))
                    .count(),
                2
            );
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
                assert!(text.contains(marker), "missing XDTO {marker}");
            }
            let renderer = Renderer::new(63).unwrap();
            for (kind, base) in [("Catalog", 1000u128), ("Document", 2000u128)] {
                let object = descriptor_names(&input, kind).pop().unwrap();
                let table_kind = if kind == "Catalog" {
                    "Reference"
                } else {
                    "Document"
                };
                let owner = result.names.number_of(&object, table_kind).unwrap();
                let vt = result
                    .names
                    .number_of(&Uuid::from_u128(base * 10).to_string(), "VT")
                    .unwrap();
                let line = result
                    .names
                    .number_of(&Uuid::from_u128(base * 10).to_string(), "LineNo")
                    .unwrap();
                let field = result
                    .names
                    .number_of(&Uuid::from_u128(base * 10 + 26).to_string(), "Fld")
                    .unwrap();
                let table_name = format!("_{table_kind}{owner}_VT{vt}");
                let table = result
                    .created_tables
                    .iter()
                    .find(|table| table.name == table_name)
                    .unwrap();
                let line_name = format!("_LineNo{line}");
                assert_eq!(
                    table
                        .columns
                        .iter()
                        .find(|column| column.name == line_name)
                        .unwrap()
                        .sql_type,
                    SqlType::Numeric(digits, 0)
                );
                assert_eq!(table.indexes.len(), 2);
                assert_eq!(
                    table.indexes[1].columns,
                    vec![
                        format!("_Fld{field}RRef"),
                        format!("_{table_kind}{owner}_IDRRef")
                    ]
                );
                let mssql = create_table_sql(table, "");
                assert!(
                    mssql.contains(&line_name) && mssql.contains(&format!("numeric({digits}, 0)"))
                );
                let ms_index = create_index_sql(&table.name, &table.indexes[1], "");
                assert!(ms_index.contains(&format!("_Fld{field}RRef")));
                let pg = renderer.create_table(table, "").unwrap().join("\n");
                assert!(
                    pg.contains(&line_name.to_ascii_lowercase())
                        && pg.contains(&format!("numeric({digits},0)"))
                );
                assert!(pg.contains(&format!("_fld{field}rref")));
            }
        }
    }
}

#[test]
fn initial_multiple_members_allocate_mains_first_and_bind_registry_parents() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(2),
            true,
            Some(MemberSource {
                line_length: 9,
                full_types: false,
            }),
        );
        let mut opts = options();
        opts.profile = profile;
        let result = plan(&input, &opts).unwrap();
        assert_eq!(result.created_tables.len(), 6);
        assert_eq!(result.names.entries.len(), 16);
        assert_eq!(result.names.max, 70);
        let mains: Vec<_> = result
            .names
            .entries
            .iter()
            .filter(|entry| matches!(entry.kind.as_str(), "Reference" | "Document"))
            .map(|entry| entry.number)
            .collect();
        assert_eq!(mains.len(), 3);
        let first_member = result
            .names
            .entries
            .iter()
            .filter(|entry| matches!(entry.kind.as_str(), "Fld" | "VT" | "LineNo"))
            .map(|entry| entry.number)
            .min()
            .unwrap();
        assert!(mains.iter().all(|n| *n < first_member));
        for base in [1000u128, 2000u128, 3000u128] {
            let own = result
                .names
                .number_of(&Uuid::from_u128(base + 1).to_string(), "Fld")
                .unwrap();
            let section = Uuid::from_u128(base * 10).to_string();
            let vt = result.names.number_of(&section, "VT").unwrap();
            let line = result.names.number_of(&section, "LineNo").unwrap();
            let attr = result
                .names
                .number_of(&Uuid::from_u128(base * 10 + 5).to_string(), "Fld")
                .unwrap();
            assert_eq!([own + 1, own + 2, own + 3], [vt, line, attr]);
        }
        let registry = result
            .params
            .iter()
            .find(|row| row.name == ibcmd_restructure::service_cache::rows::REGISTRY)
            .unwrap();
        let registry =
            ibcmd_restructure_engine::si::parse(&inflate(&registry.bytes).unwrap()).unwrap();
        for base in [1000u128, 2000u128, 3000u128] {
            let section = Uuid::from_u128(base * 10).to_string();
            let child = Uuid::from_u128(base * 10 + 5).to_string();
            assert!(
                registry
                    .records
                    .iter()
                    .any(|record| record.uuid == child && record.parent == section)
            );
        }
    }
}

#[test]
fn initial_inline_members_refuse_malformed_counts_duplicate_ids_and_unknown_reference() {
    use ibcmd_metadata_model::metadata_model::{
        brace::{Brace, parse_row, serialize_row},
        export::object_names,
    };
    use ibcmd_restructure_engine::restructure::caches::facts::DOCUMENT_TABULAR_SECTIONS;

    fn document_section(tree: &mut Brace) -> &mut [Brace] {
        let Brace::List(fields) = tree else {
            unreachable!()
        };
        let sections = fields
            .iter_mut()
            .find_map(|field| match field {
                Brace::List(parts)
                    if parts.first().and_then(Brace::as_atom)
                        == Some(DOCUMENT_TABULAR_SECTIONS) =>
                {
                    Some(parts)
                }
                _ => None,
            })
            .unwrap();
        let Brace::List(section) = &mut sections[2] else {
            unreachable!()
        };
        section
    }

    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut opts = options();
        opts.profile = profile;
        let initial = member_source_input(
            profile,
            false,
            Some(1),
            true,
            Some(MemberSource {
                line_length: 5,
                full_types: true,
            }),
        );
        let document = descriptor_names(&initial, "Document").pop().unwrap();
        let catalog = descriptor_names(&initial, "Catalog").pop().unwrap();
        let original = inflate(&initial.staged_rows[&document]).unwrap();
        for digits in [0, 4, 10, u32::MAX] {
            // Compile valid XML first, then isolate malformed input to the
            // stored descriptor boundary exercised by the planner.
            let mut tree = parse_row(&original).unwrap();
            let Brace::List(envelope) = &mut document_section(&mut tree)[0] else {
                unreachable!()
            };
            let [_, _, precision] = envelope.as_mut_slice() else {
                unreachable!()
            };
            assert_eq!(precision.as_atom(), Some("5"));
            *precision = Brace::num(i64::from(digits));
            let mut damaged = initial.clone();
            damaged
                .staged_rows
                .insert(document.clone(), deflate(&serialize_row(&tree)).unwrap());
            assert!(
                format!("{:#}", plan(&damaged, &opts).unwrap_err())
                    .contains("invalid tabular line-number length")
            );
        }
        let mut damaged = initial.clone();
        let raw = String::from_utf8(inflate(&damaged.staged_rows[&document]).unwrap()).unwrap();
        damaged.staged_rows.insert(
            document.clone(),
            deflate(
                raw.replace(
                    &Uuid::from_u128(2001).to_string(),
                    &Uuid::from_u128(1001).to_string(),
                )
                .as_bytes(),
            )
            .unwrap(),
        );
        assert!(
            format!("{:#}", plan(&damaged, &opts).unwrap_err())
                .contains("duplicate initial metadata identity")
        );
        let mut damaged = initial.clone();
        let mut tree = parse_row(&inflate(&damaged.staged_rows[&document]).unwrap()).unwrap();
        let Brace::List(fields) = &mut tree else {
            unreachable!()
        };
        let class = ibcmd_restructure_engine::restructure::caches::members::DOCUMENT_ATTRIBUTES;
        let attr = fields
            .iter_mut()
            .find_map(|field| match field {
                Brace::List(parts) if parts.first().and_then(Brace::as_atom) == Some(class) => {
                    Some(parts)
                }
                _ => None,
            })
            .unwrap();
        attr[1] = Brace::num(0);
        damaged
            .staged_rows
            .insert(document.clone(), deflate(&serialize_row(&tree)).unwrap());
        assert!(
            format!("{:#}", plan(&damaged, &opts).unwrap_err())
                .contains("member collection count mismatch")
        );
        let mut damaged = initial.clone();
        let mut tree = parse_row(&inflate(&damaged.staged_rows[&document]).unwrap()).unwrap();
        let Brace::List(fields) = &mut tree else {
            unreachable!()
        };
        let attributes = fields
            .iter_mut()
            .find_map(|field| match field {
                Brace::List(parts) if parts.first().and_then(Brace::as_atom) == Some(class) => {
                    Some(parts)
                }
                _ => None,
            })
            .unwrap();
        let Brace::List(item) = &mut attributes[2] else {
            unreachable!()
        };
        item[1] = Brace::num(1);
        damaged
            .staged_rows
            .insert(document.clone(), deflate(&serialize_row(&tree)).unwrap());
        assert!(
            format!("{:#}", plan(&damaged, &opts).unwrap_err())
                .contains("unadmitted attribute adoption state")
        );

        let mut damaged = initial.clone();
        let mut tree = parse_row(&inflate(&damaged.staged_rows[&document]).unwrap()).unwrap();
        let Brace::List(attributes) = &mut document_section(&mut tree)[2] else {
            unreachable!()
        };
        let link = Uuid::from_u128(20026).to_string();
        let attribute = attributes
            .iter_mut()
            .skip(2)
            .find(|item| {
                String::from_utf8(serialize_row(item))
                    .unwrap()
                    .contains(&link)
            })
            .unwrap();
        let Brace::List(item) = attribute else {
            unreachable!()
        };
        let Brace::List(record) = &mut item[0] else {
            unreachable!()
        };
        record[2] = Brace::num(0);
        damaged
            .staged_rows
            .insert(document.clone(), deflate(&serialize_row(&tree)).unwrap());
        assert!(
            format!("{:#}", plan(&damaged, &opts).unwrap_err())
                .contains("whether the platform indexes it is not known")
        );

        // Mutate a known reference pattern only, leaving its target's
        // generated identity intact and every collection count correct.
        let mut damaged = initial.clone();
        let tree = parse_row(&inflate(&damaged.staged_rows[&catalog]).unwrap()).unwrap();
        let ref_type = object_names("Catalog", &tree)
            .unwrap()
            .types
            .into_iter()
            .find(|t| t.category == "Ref")
            .unwrap()
            .type_id;
        let raw = String::from_utf8(inflate(&damaged.staged_rows[&document]).unwrap()).unwrap();
        assert!(raw.contains(&ref_type));
        damaged.staged_rows.insert(
            document.clone(),
            deflate(
                raw.replace(&ref_type, &Uuid::from_u128(9000000).to_string())
                    .as_bytes(),
            )
            .unwrap(),
        );
        assert!(plan(&damaged, &opts).is_err());
    }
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

#[test]
fn first_scope_does_not_publish_unclassified_signature_or_wrong_module_owner() {
    let mut signed = input();
    let id = ibcmd_restructure_engine::restructure::plan::configuration_uuid(
        &signed.staged_rows["root"],
    )
    .unwrap();
    signed.staged_rows.insert(
        "root".into(),
        deflate(format!("{{2,{id},{{1}}}}").as_bytes()).unwrap(),
    );
    assert!(plan(&signed, &options()).is_err());

    let mut source = input();
    let id = ibcmd_restructure_engine::restructure::plan::configuration_uuid(
        &source.staged_rows["root"],
    )
    .unwrap();
    let facts = root::export::configuration_service_facts(
        &ibcmd_metadata_model::metadata_model::brace::parse_row(
            &inflate(&source.staged_rows[&id]).unwrap(),
        )
        .unwrap(),
    )
    .unwrap();
    let body = deflate(b"\xef\xbb\xbf// Module\r\n").unwrap();
    use ibcmd_compiler_families::compiler::families::assets::{
        SourceAssetRegistry, SourceAssetRole,
    };
    let route = SourceAssetRegistry
        .routes_for_family("Configuration")
        .find(|route| route.role() == SourceAssetRole::ManagedApplicationModule)
        .unwrap();
    let name = format!("{}{}", facts.module_group_uuid, route.suffix());
    source.staged_rows.insert(name.clone(), body.clone());
    regenerate_versions(&mut source);
    assert!(
        plan(&source, &options())
            .unwrap()
            .asset_rows
            .contains(&name)
    );
    source.staged_rows.remove(&name);
    source
        .staged_rows
        .insert(format!("{id}{}", route.suffix()), body);
    regenerate_versions(&mut source);
    assert!(plan(&source, &options()).is_err());
}

#[test]
fn initial_core_name_ledger_refuses_duplicate_numbers_and_unbounded_entries() {
    for text in [
        "{52,{2,{00000000-0000-0000-0000-000000000000,\"A\",2},{00000000-0000-0000-0000-000000000000,\"B\",2}}}",
        "{52,{1,{00000000-0000-0000-0000-000000000000,\"A\",53}}}",
    ] {
        let mut input = input();
        input
            .params
            .insert("DBNames".into(), deflate(text.as_bytes()).unwrap());
        assert!(plan(&input, &options()).is_err());
    }
    let mut input = input();
    input
        .params
        .insert("DBNamesVersion-DBNames".into(), b"invalid".to_vec());
    assert!(plan(&input, &options()).is_err());
    input.params.remove("DBNamesVersion-DBNames");
    input.params.insert(
        "DBNamesVersion-DBNames-Ext-opaque".into(),
        b"unresolved".to_vec(),
    );
    assert!(plan(&input, &options()).is_err());
}

#[test]
fn initial_dbnames_requires_complete_serialized_delimiters() {
    let original = input();
    assert!(plan(&original, &options()).is_ok());
    for text in ["{52,,{0}}", "{52,{0},}", "{52{0}}"] {
        let mut source = original.clone();
        source
            .params
            .insert("DBNames".into(), deflate(text.as_bytes()).unwrap());
        let error = plan(&source, &options()).unwrap_err();
        assert!(
            error.to_string().contains("DBNames has invalid framing"),
            "{error:#}"
        );
    }
}

#[test]
fn initial_dbschema_requires_complete_serialized_delimiters() {
    let original = input();
    assert!(plan(&original, &options()).is_ok());
    for text in ["{0,,{0}}", "{0,{0},}", "{0{0}}"] {
        let mut source = original.clone();
        source.schema = text.as_bytes().to_vec();
        let error = plan(&source, &options()).unwrap_err();
        assert!(
            error.to_string().contains("DBSchema has invalid framing"),
            "{error:#}"
        );
    }
}

#[test]
fn initial_qualified_metadata_names_are_case_insensitively_unique() {
    use ibcmd_metadata_model::metadata_model::{brace::parse_row, export::object_names};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        // Catalog.CovTemplate and Document.CovTemplate are distinct logical
        // names. Their equal unqualified spelling does not conflict.
        assert!(plan(&object_input(profile, false, Some(1)), &options).is_ok());

        for variant in [["CovTemplate", "covtemplate"], ["Товар", "товар"]] {
            let mut source = object_input(profile, false, Some(2));
            let ids = descriptor_names(&source, "Catalog");
            assert_eq!(ids.len(), 2);
            for (id, replacement) in ids.iter().zip(variant) {
                let bytes = inflate(&source.staged_rows[id]).unwrap();
                let names = object_names("Catalog", &parse_row(&bytes).unwrap()).unwrap();
                let (_, name) = names.full_name.split_once('.').unwrap();
                let changed = String::from_utf8(bytes)
                    .unwrap()
                    .replace(&format!("\"{name}\""), &format!("\"{replacement}\""));
                source
                    .staged_rows
                    .insert(id.clone(), deflate(changed.as_bytes()).unwrap());
            }
            let error = plan(&source, &options).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("duplicate qualified metadata name"),
                "{error:#}"
            );
        }
    }
}

#[test]
fn mixed_initial_tables_preserve_the_recorded_core_schema_and_allocation_ledger() {
    use ibcmd_restructure_engine::restructure::{names::DbNames, schema::DbSchema};
    let core_schema =
        include_bytes!("../../../docs/apply/evidence/native-create-8.3.27/DBSchema.txt");
    let core_names =
        include_bytes!("../../../docs/apply/evidence/native-create-8.3.27/DBNames.txt");
    let schema_before = DbSchema::parse(core_schema).unwrap();
    let names_before = DbNames::parse(core_names).unwrap();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut source = object_input(profile, false, Some(2));
        source.schema = core_schema.to_vec();
        source
            .params
            .insert("DBNames".into(), deflate(core_names).unwrap());
        source.params.insert(
            "DBNamesVersion-DBNames".into(),
            ibcmd_restructure_engine::restructure::names::version_row(&Uuid::new_v4().to_string()),
        );
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let result = plan(&source, &options).unwrap();
        assert_eq!(result.created_tables.len(), 3);
        assert_eq!(result.schema.len(), schema_before.len() + 3);
        assert!(result.names.entries.starts_with(&names_before.entries));
        assert_eq!(result.names.max, names_before.max + 6);
        for index in 0..schema_before.len() {
            let name = schema_before.view(index).unwrap().name();
            let actual = result.schema.position(name).unwrap();
            assert_eq!(
                result.schema.tables()[actual],
                schema_before.tables()[index]
            );
        }
    }
}

#[test]
fn initial_generated_type_identity_cannot_alias_metadata() {
    use ibcmd_metadata_model::metadata_model::{brace::parse_row, export::object_names};
    let mut input = object_input(BootstrapProfile::Platform85, false, Some(1));
    let id = descriptor_names(&input, "Catalog").pop().unwrap();
    let bytes = inflate(&input.staged_rows[&id]).unwrap();
    let names = object_names("Catalog", &parse_row(&bytes).unwrap()).unwrap();
    let generated = &names.types[0].type_id;
    let changed = String::from_utf8(bytes).unwrap().replace(generated, &id);
    input
        .staged_rows
        .insert(id, deflate(changed.as_bytes()).unwrap());
    assert!(plan(&input, &options()).is_err());
}

#[path = "bootstrap/styles.rs"]
mod styles;
