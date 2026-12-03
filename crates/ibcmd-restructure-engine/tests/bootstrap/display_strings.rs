//! Stored display strings in derived initial service caches.
use super::*;
use ibcmd_metadata_model::metadata_model::export::object_names;
use ibcmd_restructure::{
    brace::{Brace, parse_row_strict},
    service_cache::rows,
};
use ibcmd_restructure_engine::restructure::caches::synonyms::Synonyms;

const REGISTER_PRESENTATIONS: &[&str] = &[
    "ListPresentation",
    "ExtendedListPresentation",
    "Explanation",
];
const FORM_PRESENTATIONS: &[&str] = &["ExtendedPresentation", "Explanation"];
const IR_PRESENTATIONS: &[&str] = &[
    "ListPresentation",
    "ExtendedListPresentation",
    "RecordPresentation",
    "ExtendedRecordPresentation",
    "Explanation",
];

fn presentations(kind: &str) -> &'static [&'static str] {
    match kind {
        "InformationRegister" => IR_PRESENTATIONS,
        // No initial insertion order for nonempty AccumulationRegister
        // presentation properties has been measured yet. Exercise that
        // family's owner and member registry strings here.
        "DocumentJournal" => REGISTER_PRESENTATIONS,
        "CommonForm" | "Constant" => FORM_PRESENTATIONS,
        _ => &[],
    }
}

fn expected(property: &str, crlf: bool) -> String {
    let stored = if crlf { "\r\r\n" } else { "\r\n" };
    format!("{property} first{stored}{property} second \r{stored}{property} third & \"quote\"")
}

fn replace_property(xml: &mut String, property: &str, crlf: bool) {
    let start = format!("<{property}");
    let empty = format!("<{property}/>");
    let end = format!("</{property}>");
    let eol = if crlf { "\r\n" } else { "\n" };
    let replacement = format!(
        "<{property}><v8:item><v8:lang>ru</v8:lang><v8:content>{property} first{eol}{property} second &#13;{eol}{property} third &amp; &quot;quote&quot;</v8:content></v8:item></{property}>"
    );
    let mut offset = 0;
    while let Some(at) = xml[offset..].find(&start) {
        let at = offset + at;
        let after_name = &xml[at + start.len()..];
        if !after_name.starts_with('>') && !after_name.starts_with("/>") {
            offset = at + start.len();
            continue;
        }
        let stop = if xml[at..].starts_with(&empty) {
            at + empty.len()
        } else {
            at + xml[at..].find(&end).unwrap() + end.len()
        };
        xml.replace_range(at..stop, &replacement);
        offset = at + replacement.len();
    }
}

pub(super) fn extend_source(
    root: &std::path::Path,
    files: &mut [(PathBuf, Arc<Vec<u8>>)],
    crlf: bool,
) {
    for (path, bytes) in files {
        let relative = path.strip_prefix(root).unwrap();
        if relative == std::path::Path::new("Configuration.xml")
            || path.extension().is_none_or(|ext| ext != "xml")
        {
            continue;
        }
        let mut xml = String::from_utf8(bytes.as_ref().clone()).unwrap();
        replace_property(&mut xml, "Synonym", crlf);
        let folder = relative
            .components()
            .next()
            .unwrap()
            .as_os_str()
            .to_str()
            .unwrap();
        let kind = match folder {
            "InformationRegisters" => "InformationRegister",
            "AccumulationRegisters" => "AccumulationRegister",
            "DocumentJournals" => "DocumentJournal",
            "CommonForms" => "CommonForm",
            "Constants" => "Constant",
            _ => "",
        };
        for property in presentations(kind) {
            replace_property(&mut xml, property, crlf);
        }
        *bytes = Arc::new(xml.into_bytes());
    }
}

#[test]
fn initial_projected_display_cache_strings_retain_native_line_breaks() {
    let mut mismatches = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for crlf in [false, true] {
            let cases = [
                (
                    "information",
                    MemberSource {
                        information_registers: Some(information_registers::Mode::All),
                        ..Default::default()
                    },
                    &["InformationRegister"][..],
                ),
                (
                    "accumulation",
                    MemberSource {
                        own_attributes: true,
                        accumulation_registers: Some(accumulation_registers::Mode::MembersBalance),
                        ..Default::default()
                    },
                    &["AccumulationRegister"][..],
                ),
                (
                    "sequence",
                    MemberSource {
                        own_attributes: true,
                        registry_cohort: Some(false),
                        sequences: Some(sequences::Mode::Dimension),
                        ..Default::default()
                    },
                    &["Sequence"][..],
                ),
                (
                    "journal",
                    MemberSource {
                        own_attributes: true,
                        registry_cohort: Some(false),
                        document_journals: Some(document_journals::Mode::Column),
                        ..Default::default()
                    },
                    &["DocumentJournal"][..],
                ),
                (
                    "generic",
                    MemberSource {
                        enumerations: true,
                        common_form_descriptors: true,
                        common_resources: Some(common_resources::Case::Mixed),
                        ..Default::default()
                    },
                    &[
                        "Enum",
                        "CommonForm",
                        "CommonPicture",
                        "CommonTemplate",
                        "CommonModule",
                        "Language",
                        "Catalog",
                        "Document",
                    ][..],
                ),
                (
                    "constant",
                    MemberSource {
                        constant_options: Some(constants::Mode::EmptyOptions),
                        ..Default::default()
                    },
                    &["Constant", "FunctionalOption"][..],
                ),
            ];
            for (case, mut members, kinds) in cases {
                members.multiline_display = Some(crlf);
                let input = member_source_input(profile, false, Some(1), true, members);
                let result = plan(
                    &input,
                    &BootstrapOptions {
                        profile,
                        ..options()
                    },
                )
                .unwrap_or_else(|e| panic!("{profile:?}/{crlf}/{case}: {e:#}"));
                let raw = |key| {
                    inflate(&result.params.iter().find(|r| r.name == key).unwrap().bytes).unwrap()
                };
                let registry_bytes = raw(rows::REGISTRY);
                let registry = ibcmd_restructure_engine::si::parse(&registry_bytes).unwrap();
                let cache = Synonyms::parse(&raw(rows::SYNONYMS)).unwrap();
                let synonym = Brace::list(vec![
                    Brace::num(1),
                    Brace::num(1),
                    Brace::list(vec![
                        Brace::str("ru"),
                        Brace::str(expected("Synonym", crlf)),
                    ]),
                ]);
                for kind in kinds {
                    let owners = descriptor_names(&input, kind);
                    assert!(!owners.is_empty(), "{case}/{kind}");
                    for owner in owners {
                        let mut members = vec![owner.clone()];
                        if matches!(
                            *kind,
                            "InformationRegister"
                                | "AccumulationRegister"
                                | "Sequence"
                                | "DocumentJournal"
                                | "Enum"
                        ) {
                            let tree =
                                parse_row_strict(&inflate(&input.staged_rows[&owner]).unwrap())
                                    .unwrap();
                            members.extend(
                                object_names(kind, &tree)
                                    .unwrap()
                                    .children
                                    .into_iter()
                                    .map(|(_, id)| id),
                            );
                        }
                        for id in members {
                            let record = registry.records.iter().find(|r| r.uuid == id).unwrap();
                            let actual = parse_row_strict(
                                &registry_bytes[record.synonyms.0..record.synonyms.1],
                            )
                            .unwrap();
                            if actual != synonym {
                                mismatches.push(format!(
                                    "{profile:?}/{crlf}/{case}/{kind}/{}: registry synonym differs",
                                    record.name
                                ));
                            }
                        }
                        for property in presentations(kind) {
                            let expected =
                                Synonyms::value(&[("ru".into(), expected(property, crlf))]);
                            let matches = cache
                                .sections
                                .iter()
                                .flat_map(|section| &section.entries)
                                .filter(|(id, value)| id == &owner && value == &expected)
                                .count();
                            if matches != 1 {
                                mismatches.push(format!("{profile:?}/{crlf}/{case}/{kind}/{owner}: {property} cache differs"));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "incorrect native display caches ({}):\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}
