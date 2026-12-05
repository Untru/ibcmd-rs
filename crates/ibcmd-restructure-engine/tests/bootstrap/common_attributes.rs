use super::*;

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Unused,
    Automatic,
    Indexed,
    Explicit,
    Exclude,
    PlainIndex,
    Reference,
    Composite,
    Separation,
    UnlimitedIndex,
    SequenceUnlimitedIndex,
    StorageIndex,
    EscapedName,
    ValidName,
}

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    mode: Mode,
) {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native/CommonAttributes"
    ));
    let names: &[(&str, u128)] = match mode {
        Mode::Unused
        | Mode::Explicit
        | Mode::Exclude
        | Mode::PlainIndex
        | Mode::Reference
        | Mode::Composite
        | Mode::Separation
        | Mode::UnlimitedIndex
        | Mode::SequenceUnlimitedIndex
        | Mode::StorageIndex
        | Mode::EscapedName
        | Mode::ValidName => &[("CovTemplate", 0x820001)],
        Mode::Automatic => &[("CovAutoUse_Use", 0x820002)],
        Mode::Indexed => &[
            ("CovAutoUse_Use", 0x820002),
            ("CovIndexing_IndexWithAdditionalOrder", 0x820003),
        ],
    };
    let mut children = String::new();
    for &(name, id) in names {
        let bytes = std::fs::read(public.join(format!("{name}.xml"))).unwrap();
        let xml = ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(&bytes).unwrap();
        let old = xml.object().unwrap().attr("uuid").unwrap();
        let mut xml = String::from_utf8(bytes.clone())
            .unwrap()
            .replace(old, &Uuid::from_u128(id).to_string());
        if id == 0x820003 {
            xml = xml.replace("<AutoUse>DontUse</AutoUse>", "<AutoUse>Use</AutoUse>");
        }
        if matches!(mode, Mode::Explicit | Mode::Exclude) {
            let usage = if matches!(mode, Mode::Explicit) {
                "Use"
            } else {
                "DontUse"
            };
            xml = xml.replace("<Content/>", &format!("<Content><xr:Item><xr:Metadata>Catalog.CovTemplate</xr:Metadata><xr:Use>{usage}</xr:Use><xr:ConditionalSeparation/></xr:Item></Content>"));
        }
        if matches!(
            mode,
            Mode::Exclude | Mode::PlainIndex | Mode::Reference | Mode::Composite | Mode::Separation
        ) {
            xml = xml.replace("<AutoUse>DontUse</AutoUse>", "<AutoUse>Use</AutoUse>");
        }
        if matches!(mode, Mode::PlainIndex) {
            xml = xml.replace(
                "<Indexing>DontIndex</Indexing>",
                "<Indexing>Index</Indexing>",
            );
        }
        if matches!(mode, Mode::Reference | Mode::Composite) {
            let start = xml.find("<Type>").unwrap();
            let end = start + xml[start..].find("</Type>").unwrap() + "</Type>".len();
            let extra = if matches!(mode, Mode::Composite) {
                "<v8:Type>xs:boolean</v8:Type>"
            } else {
                ""
            };
            xml.replace_range(
                start..end,
                &format!("<Type>{extra}<v8:Type>cfg:CatalogRef.CovTemplate</v8:Type></Type>"),
            );
            xml = xml.replace(
                "<FillValue xsi:type=\"xs:string\"/>",
                "<FillValue xsi:nil=\"true\"/>",
            );
        }
        if matches!(mode, Mode::Separation) {
            xml = xml.replace(
                "<DataSeparation>DontUse</DataSeparation>",
                "<DataSeparation>Separate</DataSeparation>",
            );
        }
        if matches!(mode, Mode::UnlimitedIndex | Mode::StorageIndex) {
            xml = xml
                .replace("<AutoUse>DontUse</AutoUse>", "<AutoUse>Use</AutoUse>")
                .replace(
                    "<Indexing>DontIndex</Indexing>",
                    "<Indexing>Index</Indexing>",
                );
            if matches!(mode, Mode::UnlimitedIndex) {
                xml = xml.replace("<v8:Length>10</v8:Length>", "<v8:Length>0</v8:Length>");
            } else {
                let start = xml.find("<Type>").unwrap();
                let end = start + xml[start..].find("</Type>").unwrap() + "</Type>".len();
                xml.replace_range(
                    start..end,
                    "<Type><v8:Type>v8:ValueStorage</v8:Type></Type>",
                );
                xml = xml.replace(
                    "<FillValue xsi:type=\"xs:string\"/>",
                    "<FillValue xsi:nil=\"true\"/>",
                );
            }
        }
        if matches!(mode, Mode::SequenceUnlimitedIndex) {
            xml = xml.replace("<Content/>", "<Content><xr:Item><xr:Metadata>Sequence.CovTemplate</xr:Metadata><xr:Use>Use</xr:Use><xr:ConditionalSeparation/></xr:Item></Content>")
                .replace("<Indexing>DontIndex</Indexing>", "<Indexing>Index</Indexing>")
                .replace("<v8:Length>10</v8:Length>", "<v8:Length>0</v8:Length>");
        }
        let (stored_name, xml_name) = if matches!(mode, Mode::EscapedName) {
            xml = xml
                .replace(
                    "<Name>CovTemplate</Name>",
                    "<Name>Sales &amp; Service</Name>",
                )
                .replace("<AutoUse>DontUse</AutoUse>", "<AutoUse>Use</AutoUse>");
            ("Sales & Service", "Sales &amp; Service")
        } else if matches!(mode, Mode::ValidName) {
            xml = xml
                .replace(
                    "<Name>CovTemplate</Name>",
                    "<Name>Продажи-Сервис.2026</Name>",
                )
                .replace("<AutoUse>DontUse</AutoUse>", "<AutoUse>Use</AutoUse>");
            ("Продажи-Сервис.2026", "Продажи-Сервис.2026")
        } else {
            (name, name)
        };
        files.push((
            source.join(format!("CommonAttributes/{stored_name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
        children.push_str(&format!("<CommonAttribute>{xml_name}</CommonAttribute>"));
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

#[test]
fn initial_common_attributes_require_native_xdto_property_names() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                common_attributes: Some(Mode::EscapedName),
                ..Default::default()
            },
        );
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let original = input.staged_rows.clone();
        assert!(
            format!("{:#}", plan(&input, &opts).unwrap_err()).contains("not an XML NCName"),
            "native rejects non-NCName XDTO property at apply"
        );
        assert_eq!(input.staged_rows, original);
        let valid = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                common_attributes: Some(Mode::ValidName),
                ..Default::default()
            },
        );
        plan(&valid, &opts)
            .expect("native accepts Unicode NCNames with hyphens and interior periods");
    }
}

#[test]
fn initial_common_attributes_refuse_unindexable_physical_key_components() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [Mode::UnlimitedIndex, Mode::StorageIndex] {
            let input = member_source_input(
                profile,
                false,
                Some(1),
                true,
                MemberSource {
                    common_attributes: Some(mode),
                    ..Default::default()
                },
            );
            let before = input.staged_rows.clone();
            let opts = BootstrapOptions {
                profile,
                ..options()
            };
            assert!(
                plan(&input, &opts).is_err(),
                "native rejects indexed LOB common attributes"
            );
            assert_eq!(input.staged_rows, before);
        }
    }
}

#[test]
fn initial_common_attributes_resolve_use_maps_and_reference_patterns() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [
            Mode::Explicit,
            Mode::Exclude,
            Mode::PlainIndex,
            Mode::Reference,
            Mode::Composite,
            Mode::Separation,
        ] {
            let input = member_source_input(
                profile,
                false,
                Some(1),
                true,
                MemberSource {
                    common_attributes: Some(mode),
                    own_attributes: true,
                    line_length: Some(5),
                    ..Default::default()
                },
            );
            let opts = BootstrapOptions {
                profile,
                ..options()
            };
            let planned = plan(&input, &opts);
            if matches!(mode, Mode::Separation) {
                assert!(format!("{:#}", planned.unwrap_err()).contains("data-separation"));
                continue;
            }
            let result = planned.unwrap();
            let number = result
                .names
                .number_of(&Uuid::from_u128(0x820001).to_string(), "Fld")
                .unwrap();
            let prefix = format!("_Fld{number}");
            let has_field = |kind: &str| {
                result
                    .created_tables
                    .iter()
                    .filter(|table| table.name.starts_with(kind) && !table.name.contains("_VT"))
                    .any(|table| {
                        table
                            .columns
                            .iter()
                            .any(|column| column.name.starts_with(&prefix))
                    })
            };
            assert_eq!(has_field("_Reference"), !matches!(mode, Mode::Exclude));
            assert_eq!(has_field("_Document"), !matches!(mode, Mode::Explicit));
            if matches!(mode, Mode::Reference | Mode::Composite) {
                let table = result
                    .created_tables
                    .iter()
                    .find(|table| {
                        table.name.starts_with("_Reference") && !table.name.contains("_VT")
                    })
                    .unwrap();
                let name = table.name.trim_start_matches('_');
                let entry = result
                    .schema
                    .named(name)
                    .unwrap()
                    .fields()
                    .unwrap()
                    .into_iter()
                    .find(|field| field.name == format!("Fld{number}"))
                    .unwrap();
                let reference = entry.types.iter().find(|part| part.tag == "R").unwrap();
                assert_eq!((reference.reference.as_str(), reference.k), (name, 3));
                if matches!(mode, Mode::Composite) {
                    assert_eq!(
                        entry
                            .types
                            .iter()
                            .map(|part| part.tag.as_str())
                            .collect::<Vec<_>>(),
                        vec!["E", "L", "R"]
                    );
                }
            }
            if matches!(mode, Mode::PlainIndex) {
                assert!(
                    result
                        .names
                        .number_of(&Uuid::from_u128(0x820001).to_string(), "ByField")
                        .is_some()
                );
            }
        }
    }
}

#[test]
fn initial_common_attributes_follow_physical_owner_first_use() {
    let mut refusals = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [Mode::Unused, Mode::Automatic, Mode::Indexed] {
            let input = member_source_input(
                profile,
                false,
                Some(1),
                true,
                MemberSource {
                    common_attributes: Some(mode),
                    own_attributes: true,
                    line_length: Some(5),
                    ..Default::default()
                },
            );
            let options = BootstrapOptions {
                profile,
                ..options()
            };
            let result = match plan(&input, &options) {
                Ok(result) => result,
                Err(error) => {
                    refusals.push(format!("{profile:?}: {error:#}"));
                    continue;
                }
            };
            let number = |id, kind| {
                result
                    .names
                    .number_of(&Uuid::from_u128(id).to_string(), kind)
            };
            assert_eq!(number(0x820001, "Fld"), None);
            if !matches!(mode, Mode::Unused) {
                let own = number(1001, "Fld").unwrap();
                let shared = number(0x820002, "Fld").unwrap();
                let section = number(10000, "VT").unwrap();
                assert!(own < shared && shared < section);
                if matches!(mode, Mode::Indexed) {
                    let indexed = number(0x820003, "Fld").unwrap();
                    assert!(shared < indexed && indexed < section);
                    assert!(number(0x820003, "ByField").unwrap() > number(20005, "Fld").unwrap());
                }
            }
        }
    }
    assert!(
        refusals.is_empty(),
        "common attribute first-apply refusals: {}",
        refusals.join("; ")
    );
}
