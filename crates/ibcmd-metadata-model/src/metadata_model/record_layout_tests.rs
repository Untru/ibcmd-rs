#[path = "../../../../tests/common/descriptor_report.rs"]
mod descriptor_report;
use descriptor_report::report;

#[test]
fn standalone_report_revision_follows_each_dialect() -> anyhow::Result<()> {
    use super::{DescriptorContext, brace::parse_row, compile_descriptor};
    use std::path::Path;

    let path = Path::new("Reports/FilterProbeReport.xml");
    for (version, tag) in [
        ("2.20", "19"),
        ("2.21", "20"),
        ("2.22", "21"),
        ("2.20", "19"),
    ] {
        let cx = DescriptorContext::standalone(version);
        let xml = report(version);
        let row = parse_row(&compile_descriptor("Report", path, xml.as_bytes(), &cx)?)?;
        assert_eq!(
            row.at(&[1, 0]).and_then(|n| n.as_atom()),
            Some(tag),
            "{version}"
        );
    }
    Ok(())
}

#[test]
fn report_reference_edits_upgrade_only_when_the_field_needs_it() -> anyhow::Result<()> {
    use super::{DescriptorContext, RecordLayout, brace::parse_row, compile_target_descriptor};
    use ibcmd_format_schema::ProfileId::{V8_3_27, V8_5_1, V8_5_4};
    use std::path::Path;

    let path = Path::new("Reports/FilterProbeReport.xml");
    let xml = report("2.20");
    let mut cx = DescriptorContext::standalone("2.20");
    cx.index.compatibility_mode = Some("Version8_3_27".into());
    let old = compile_target_descriptor("Report", path, xml.as_bytes(), &cx, V8_3_27)?;
    let retained = RecordLayout::stored("Report", &parse_row(&old)?)?.unwrap();
    for (field, mode, profile) in [
        ("AuxiliaryVariantForm", "Version8_5_1", V8_5_1),
        ("MainAnalyticsSystemSchema", "Version8_5_4", V8_5_4),
    ] {
        let xml = report(profile.xml_version());
        let edited = xml.replace(
            &format!("<{field}/>"),
            &format!("<{field}>11111111-1111-4111-8111-111111111111</{field}>"),
        );
        cx.version = profile.xml_version().into();
        cx.index.compatibility_mode = Some("Version8_3_27".into());
        assert!(retained.compile(path, edited.as_bytes(), &cx).is_err());
        cx.index.compatibility_mode = Some(mode.into());
        assert_eq!(retained.compile(path, xml.as_bytes(), &cx)?, old);
        assert_eq!(
            retained.compile(path, edited.as_bytes(), &cx)?,
            compile_target_descriptor("Report", path, edited.as_bytes(), &cx, profile)?
        );
    }
    Ok(())
}

#[test]
fn strict_report_check_uses_the_record_even_after_mode_projection() -> anyhow::Result<()> {
    use super::{
        DescriptorContext, brace::parse_row, compile_fresh_descriptor,
        matches_report_writer_layout, root::ConfigurationShape,
    };
    use std::{path::Path, sync::Arc};

    let dir = Path::new("closed-report-record");
    let path = dir.join("Reports/FilterProbeReport.xml");
    for (version, mode, tag) in [
        ("2.21", "Version8_3_27", "20"),
        ("2.21", "Version8_5_1", "20"),
        ("2.21", "DontUse", "20"),
        ("2.22", "Version8_3_27", "21"),
        ("2.22", "Version8_5_1", "21"),
        ("2.22", "DontUse", "21"),
        ("2.22", "Version8_5_4", "21"),
    ] {
        let xml = report(version);
        let configuration = format!(
            r#"<MetaDataObject version="{version}"><Configuration uuid="11111111-1111-4111-8111-111111111111">
            <Properties><Name>C</Name><CompatibilityMode>{mode}</CompatibilityMode></Properties>
            </Configuration></MetaDataObject>"#
        );
        let files = [
            (
                dir.join("Configuration.xml"),
                Arc::new(configuration.into_bytes()),
            ),
            (path.clone(), Arc::new(xml.as_bytes().to_vec())),
        ];
        let mut cx =
            DescriptorContext::with_closed_files(dir, version, &files, ConfigurationShape::V76)?;
        let stored = parse_row(&compile_fresh_descriptor(
            "Report",
            &path,
            xml.as_bytes(),
            &cx,
        )?)?;
        assert_eq!(stored.at(&[1, 0]).and_then(|n| n.as_atom()), Some(tag));
        if mode == "DontUse" {
            cx.index.compatibility_mode = Some("Version8_3_8".into());
        }
        assert!(matches_report_writer_layout(
            &stored,
            &path,
            xml.as_bytes(),
            &cx
        )?);
        let mut corrupt = stored.clone();
        corrupt.as_list_mut().unwrap()[1]
            .as_list_mut()
            .unwrap()
            .push(super::Brace::num(0));
        assert!(matches_report_writer_layout(&corrupt, &path, xml.as_bytes(), &cx).is_err());
        let edited = xml.replace("<Comment/>", "<Comment>changed</Comment>");
        assert!(!matches_report_writer_layout(
            &stored,
            &path,
            edited.as_bytes(),
            &cx
        )?);
    }
    Ok(())
}
