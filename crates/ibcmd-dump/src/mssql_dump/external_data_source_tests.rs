use super::*;
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    brace::{Brace, parse_row, serialize},
    compile_descriptor,
    index::ConfigIndex,
};

/// The generated ExternalDataSource sources of `tests/common/eds_generated.rs`
/// (the root's `metadata_model::external_data_source::generated`), built
/// through the crates behind the root paths it names as `product::…`.
#[expect(
    dead_code,
    reason = "the fixture serves other tests too; these read only part of it"
)]
mod fixture {
    mod product {
        pub(super) use ibcmd_metadata_model::metadata_model;
    }

    include!("../../../../tests/common/eds_generated.rs");
}

fn compiled(kind: &str, xml: &str, version: &str) -> Brace {
    let context = DescriptorContext {
        root: PathBuf::from("."),
        index: ConfigIndex::default(),
        source: ibcmd_metadata_blob::MetadataSourceContext::new(PathBuf::from(".")),
        version: version.into(),
    };
    parse_row(
        &compile_descriptor(kind, Path::new("generated.xml"), xml.as_bytes(), &context).unwrap(),
    )
    .unwrap()
}

#[expect(
    clippy::result_large_err,
    reason = "moved verbatim in #559; cleanup later"
)]
fn extract(
    text: &str,
    uuid: &str,
    declared: &str,
    version: InfobaseConfigSourceVersion,
) -> std::result::Result<ExtractedMetadataSourceXml, MetadataSourceExtractionDiagnostic> {
    extract_with_current_refs(text, uuid, declared, version, &BTreeMap::new())
}

#[expect(
    clippy::result_large_err,
    reason = "moved verbatim in #559; cleanup later"
)]
fn extract_with_current_refs(
    text: &str,
    uuid: &str,
    declared: &str,
    version: InfobaseConfigSourceVersion,
    object_refs: &BTreeMap<String, String>,
) -> std::result::Result<ExtractedMetadataSourceXml, MetadataSourceExtractionDiagnostic> {
    use ibcmd_metadata_model::metadata_model::{
        export::{ExportContext, NameIndex, export_descriptor},
        objects::parts::Compat,
    };

    let row = metadata_text_row_from_text(uuid, text.into()).ok_or_else(|| {
        MetadataSourceExtractionDiagnostic::legacy_option_none(
            MetadataSourceFailureClass::Malformed,
            "unknown",
            "metadata_row_unavailable",
        )
    })?;
    let (kind, name) = declared.split_once('.').ok_or_else(|| {
        MetadataSourceExtractionDiagnostic::legacy_option_none(
            MetadataSourceFailureClass::Unsupported,
            "unknown",
            "invalid_declared_name",
        )
    })?;
    if kind == "ExternalDataSource" {
        if let Some(eds) = eds_export::build(
            std::slice::from_ref(&row),
            version.as_str(),
            &Default::default(),
        ) && let Some(result) = eds.export_row(
            uuid,
            &ibcmd_module_blob::deflate_raw(text.as_bytes()).unwrap(),
        ) {
            return result.map_err(|_| {
                MetadataSourceExtractionDiagnostic::legacy_option_none(
                    MetadataSourceFailureClass::Unknown,
                    "ExternalDataSource",
                    "eds_export_failed",
                )
            });
        }
        return Err(MetadataSourceExtractionDiagnostic::legacy_option_none(
            MetadataSourceFailureClass::Malformed,
            "ExternalDataSource",
            "eds_export_failed",
        ));
    }
    let mut names = NameIndex::default();
    names.insert_name(uuid, declared);
    for (id, full_name) in object_refs {
        names.insert_name(id, full_name);
    }
    let [major, minor, patch] =
        ibcmd_platform_spec::platform::of_xml_dialect(version.as_str()).release();
    let context = ExportContext {
        names,
        version: version.as_str().to_owned(),
        compat: Compat(major, minor, patch),
    };
    let xml = export_descriptor(kind, text.as_bytes(), &context).map_err(|_| {
        MetadataSourceExtractionDiagnostic::legacy_option_none(
            MetadataSourceFailureClass::Unknown,
            kind,
            "metadata_model_export_failed",
        )
    })?;
    let folder = match kind {
        "ScheduledJob" => "ScheduledJobs",
        _ => kind,
    };
    Ok(ExtractedMetadataSourceXml {
        relative_path: PathBuf::from(format!("{folder}/{name}.xml")),
        xml: xml.into_bytes(),
    })
}

#[test]
fn physical_export_uses_complete_eds_codec_both_dialects() {
    for (dialect, version) in [
        ("2.20", InfobaseConfigSourceVersion::V2_20),
        ("2.21", InfobaseConfigSourceVersion::V2_21),
    ] {
        let text = serialize(&compiled(
            "ExternalDataSource",
            &fixture::external_data_source(dialect, "Automatic", [2, 0, 1]),
            dialect,
        ));
        let row = metadata_text_row_from_text(fixture::OBJECT_UUID, text.clone()).unwrap();
        assert_eq!(row.kind.as_deref(), Some("ExternalDataSource"));
        assert_eq!(row.folder, Some("ExternalDataSources"));
        let output = extract(
            &text,
            fixture::OBJECT_UUID,
            "ExternalDataSource.Source435",
            version,
        )
        .unwrap();
        assert_eq!(
            output.relative_path,
            Path::new("ExternalDataSources/Source435.xml")
        );
        let xml = std::str::from_utf8(&output.xml).unwrap();
        assert_eq!(xml.matches("<xr:GeneratedType ").count(), 3);
        assert!(xml.contains("category=\"CubesManager\""));
        assert!(xml.contains("<ChildObjects/>"));
        assert_eq!(
            compiled("ExternalDataSource", xml, dialect),
            compiled(
                "ExternalDataSource",
                &fixture::external_data_source(dialect, "Automatic", [0, 1, 2]),
                dialect
            )
        );
    }
}

#[test]
fn declared_eds_corruption_never_falls_through_to_another_family_or_header() {
    let valid = compiled(
        "ExternalDataSource",
        &fixture::external_data_source("2.20", "Automatic", [0, 1, 2]),
        "2.20",
    );
    for (path, replacement) in [
        (vec![0], Brace::num(0)),
        (vec![1, 0], Brace::num(19)),
        (vec![1, 1, 0], Brace::num(1)),
        (vec![1, 8], Brace::num(1)),
        (vec![1, 9], Brace::num(7)),
        (vec![3, 1], Brace::num(1)),
    ] {
        let mut row = valid.clone();
        let mut target = &mut row;
        for slot in &path {
            target = &mut target.as_list_mut().unwrap()[*slot];
        }
        *target = replacement;
        let diagnostic = match extract(
            &serialize(&row),
            fixture::OBJECT_UUID,
            "ExternalDataSource.Source435",
            InfobaseConfigSourceVersion::V2_20,
        ) {
            Ok(_) => panic!("damaged EDS exported for {path:?}"),
            Err(error) => error,
        };
        assert_eq!(diagnostic.family, "ExternalDataSource", "{path:?}");
    }
    let diagnostic = match extract(
        &serialize(&valid),
        fixture::JOB_UUID,
        "ExternalDataSource.Source435",
        InfobaseConfigSourceVersion::V2_20,
    ) {
        Ok(_) => panic!("wrong own UUID exported"),
        Err(error) => error,
    };
    assert_eq!(diagnostic.family, "ExternalDataSource");
}

#[test]
fn shared_code_two_scheduled_job_still_uses_its_existing_route() {
    const MODULE_UUID: &str = "43500000-0000-4000-8000-00000000000a";
    for (dialect, version) in [
        ("2.20", InfobaseConfigSourceVersion::V2_20),
        ("2.21", InfobaseConfigSourceVersion::V2_21),
    ] {
        let module = fixture::document(
            dialect,
            &format!(
                r#"<CommonModule uuid="{MODULE_UUID}"><Properties><Name>Handler435</Name><Synonym/><Comment/><Global>false</Global><ClientManagedApplication>false</ClientManagedApplication><Server>true</Server><ExternalConnection>false</ExternalConnection><ClientOrdinaryApplication>false</ClientOrdinaryApplication><ServerCall>false</ServerCall><Privileged>false</Privileged><ReturnValuesReuse>DontUse</ReturnValuesReuse></Properties></CommonModule>"#,
            ),
        );
        let job = fixture::scheduled_job(dialect).replace(
            "<MethodName/>",
            "<MethodName>CommonModule.Handler435.Run</MethodName>",
        );
        let files = vec![
            (
                PathBuf::from("CommonModules/Handler435.xml"),
                std::sync::Arc::new(module.as_bytes().to_vec()),
            ),
            (
                PathBuf::from("ScheduledJobs/Job435.xml"),
                std::sync::Arc::new(job.as_bytes().to_vec()),
            ),
        ];
        let context = DescriptorContext::with_files(Path::new("."), dialect, &files).unwrap();
        let module_row = parse_row(
            &compile_descriptor("CommonModule", &files[0].0, module.as_bytes(), &context).unwrap(),
        )
        .unwrap();
        let current_module =
            ibcmd_metadata_model::metadata_model::export::object_names("CommonModule", &module_row)
                .unwrap();
        assert_eq!(current_module.uuid, MODULE_UUID);
        assert_eq!(current_module.full_name, "CommonModule.Handler435");
        let refs = BTreeMap::from([(current_module.uuid, current_module.full_name)]);
        let job_row = parse_row(
            &compile_descriptor("ScheduledJob", &files[1].0, job.as_bytes(), &context).unwrap(),
        )
        .unwrap();
        let text = serialize(&job_row);
        let row = metadata_text_row_from_text(fixture::JOB_UUID, text.clone()).unwrap();
        assert_eq!(row.kind.as_deref(), Some("ScheduledJob"));
        // An unbound empty handler is still a job the platform writes: its
        // `<MethodName/>` is empty (TEST123/1, 8.3.27.2214). It is not a
        // witness for this physical route, but it must not be refused either.
        assert!(extract(&text, fixture::JOB_UUID, "ScheduledJob.Job435", version).is_err());
        let empty_handler = serialize(&compiled(
            "ScheduledJob",
            &fixture::scheduled_job(dialect),
            dialect,
        ));
        let empty_output = extract_with_current_refs(
            &empty_handler,
            fixture::JOB_UUID,
            "ScheduledJob.Job435",
            version,
            &refs,
        )
        .expect("a job without a method is a valid record");
        let empty_xml = std::str::from_utf8(&empty_output.xml).unwrap();
        assert!(empty_xml.contains("<MethodName/>"), "{empty_xml}");
        let output = extract_with_current_refs(
            &text,
            fixture::JOB_UUID,
            "ScheduledJob.Job435",
            version,
            &refs,
        )
        .unwrap();
        assert_eq!(output.relative_path, Path::new("ScheduledJobs/Job435.xml"));
        let xml = std::str::from_utf8(&output.xml).unwrap();
        assert!(!xml.contains("ExternalDataSource"));
        assert!(xml.contains("<MethodName>CommonModule.Handler435.Run</MethodName>"));
    }
}

#[test]
fn malformed_synonym_counts_do_not_panic_or_publish_physical_xml() {
    let valid = compiled(
        "ExternalDataSource",
        &fixture::external_data_source("2.20", "Automatic", [0, 1, 2]),
        "2.20",
    );
    for count in [
        "-1",
        "9223372036854775807",
        "9223372036854775808",
        "18446744073709551615",
    ] {
        let mut row = valid.clone();
        *row.as_list_mut().unwrap()[1].as_list_mut().unwrap()[1]
            .as_list_mut()
            .unwrap()[1]
            .as_list_mut()
            .unwrap()
            .get_mut(3)
            .unwrap() = Brace::List(vec![Brace::atom(count)]);
        let text = serialize(&row);
        let nominal = metadata_text_row_from_text(fixture::OBJECT_UUID, text.clone()).unwrap();
        assert!(
            nominal.kind.is_none(),
            "corrupt count {count} cannot promote EDS"
        );
        let error = match extract(
            &text,
            fixture::OBJECT_UUID,
            "ExternalDataSource.Source435",
            InfobaseConfigSourceVersion::V2_20,
        ) {
            Ok(_) => panic!("corrupt synonym count {count} published XML"),
            Err(error) => error,
        };
        assert_eq!(error.family, "ExternalDataSource");
    }
}

#[test]
fn compiled_root_projects_owned_eds_before_integration_on_both_routes() {
    use ibcmd_metadata_model::metadata_model::{
        export::{ExportContext, NameIndex, decode_object, object_names},
        objects::parts::Compat,
    };
    const SERVICE_UUID: &str = "43500000-0000-4000-8000-00000000000b";
    for (dialect, _version) in [
        ("2.20", InfobaseConfigSourceVersion::V2_20),
        ("2.21", InfobaseConfigSourceVersion::V2_21),
    ] {
        let eds = fixture::external_data_source(dialect, "Automatic", [0, 1, 2]);
        let service = fixture::document(
            dialect,
            &format!(
                r#"<IntegrationService uuid="{SERVICE_UUID}"><InternalInfo><xr:GeneratedType name="IntegrationServiceManager.Link435" category="Manager"><xr:TypeId>43500000-0000-4000-8000-00000000000c</xr:TypeId><xr:ValueId>43500000-0000-4000-8000-00000000000d</xr:ValueId></xr:GeneratedType></InternalInfo><Properties><Name>Link435</Name><Synonym/><Comment/><ExternalIntegrationServiceAddress/></Properties><ChildObjects/></IntegrationService>"#,
            ),
        );
        // Deliberately reverse authored order; the stored seven-section root
        // and both XML projections must use their shared schema vocabulary.
        let configuration = fixture::configuration(dialect)
            .replace("<ScheduledJob>Job435</ScheduledJob>", "")
            .replace(
                "<ChildObjects>",
                "<ChildObjects><IntegrationService>Link435</IntegrationService>",
            );
        let sources = [
            ("Configuration", "Configuration.xml", configuration),
            (
                "ExternalDataSource",
                "ExternalDataSources/Source435.xml",
                eds,
            ),
            (
                "IntegrationService",
                "IntegrationServices/Link435.xml",
                service,
            ),
        ];
        let files = sources
            .iter()
            .map(|(_, path, xml)| {
                (
                    PathBuf::from(path),
                    std::sync::Arc::new(xml.as_bytes().to_vec()),
                )
            })
            .collect::<Vec<_>>();
        let context = DescriptorContext::with_files(Path::new("."), dialect, &files).unwrap();
        let rows = sources
            .iter()
            .map(|(kind, path, xml)| {
                parse_row(
                    &compile_descriptor(kind, Path::new(path), xml.as_bytes(), &context).unwrap(),
                )
                .unwrap()
            })
            .collect::<Vec<_>>();
        let mut names = NameIndex::default();
        let mut refs = BTreeMap::new();
        for (kind, row) in [
            ("ExternalDataSource", &rows[1]),
            ("IntegrationService", &rows[2]),
        ] {
            let own = object_names(kind, row).unwrap();
            refs.insert(own.uuid.clone(), own.full_name.clone());
            names.add(&own);
        }
        assert_eq!(
            refs.get(fixture::OBJECT_UUID).unwrap(),
            "ExternalDataSource.Source435"
        );
        assert_eq!(
            refs.get(SERVICE_UUID).unwrap(),
            "IntegrationService.Link435"
        );
        let export_context = ExportContext {
            names,
            version: dialect.into(),
            compat: Compat::parse(context.index.compatibility_mode.as_deref().unwrap()).unwrap(),
        };
        let current = decode_object("Configuration", &rows[0], &export_context).unwrap();
        let children = current.child("ChildObjects").unwrap();
        assert_eq!(
            children
                .children
                .iter()
                .map(|child| (child.name.as_str(), child.text.as_str()))
                .collect::<Vec<_>>(),
            [
                ("ExternalDataSource", "Source435"),
                ("IntegrationService", "Link435")
            ]
        );
        let root = serialize(&rows[0]);
        let mut incomplete = refs.clone();
        incomplete.remove(fixture::OBJECT_UUID);
        assert!(
            refs::extension_root_parts(&root, fixture::CONFIGURATION_UUID, &incomplete)
                .unwrap()
                .child_objects
                .is_none()
        );
        let mut wrong_family = refs;
        wrong_family.insert(fixture::OBJECT_UUID.into(), "Form.Source435".into());
        assert!(
            refs::extension_root_parts(&root, fixture::CONFIGURATION_UUID, &wrong_family)
                .unwrap()
                .child_objects
                .is_none()
        );
        let missing_context = ExportContext {
            names: NameIndex::default(),
            version: dialect.into(),
            compat: Compat::parse(context.index.compatibility_mode.as_deref().unwrap()).unwrap(),
        };
        assert!(decode_object("Configuration", &rows[0], &missing_context).is_err());
    }
}
