use super::*;
use ibcmd_core::{
    artifact::StorageProfileId,
    storage::{
        CompressionKind, OpaqueStorageMetadata, StorageName, StorageOrigin, StoragePatchOutcome,
        StoragePayloads, StorageProvenance,
    },
};

// The staging compiler binds a single active image for the life of a process.
fn on_both_profiles(
    name: &str,
    run: fn(&str, InfobaseConfigSourceVersion, &str) -> Result<()>,
) -> Result<()> {
    const CHILD: &str = "IBCMD_RS_ACTIVE_TEST_PLATFORM";
    let Ok(platform) = std::env::var(CHILD) else {
        for platform in ["8.3.27.2214", "8.5.1.1150"] {
            let output = std::process::Command::new(std::env::current_exe()?)
                .args([
                    "--exact",
                    &format!("mssql_extension_tree_load::versioned::{name}"),
                    "--nocapture",
                ])
                .env(CHILD, platform)
                .output()?;
            ensure!(
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout)
                        .contains("test result: ok. 1 passed;"),
                "{platform}: {}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        return Ok(());
    };
    let (version, dialect) = match platform.as_str() {
        "8.3.27.2214" => (InfobaseConfigSourceVersion::V2_20, "2.20"),
        "8.5.1.1150" => (InfobaseConfigSourceVersion::V2_21, "2.21"),
        _ => bail!("unexpected platform"),
    };
    run(&platform, version, dialect)
}

#[test]
fn versioned_active_role_update() -> Result<()> {
    on_both_profiles("versioned_active_role_update", |platform, version, _| {
        let work = Scratch::new("versions");
        let status = std::process::Command::new(if cfg!(windows) { "python" } else { "python3" })
            .args([
                "-B",
                "tests/fixtures/1c-fixtures/tools/coverage/extension_transitions.py",
                platform,
            ])
            .arg(&work.0)
            .status()?;
        ensure!(status.success(), "input generation failed");
        let base = work.0.join("base");
        let main = crate::extension::base_context::read(&base, version)?;
        let active = active_image(&work.0.join("before"), version, &base)?;
        let export = work.0.join("active");
        let provider = || {
            let context = main.clone();
            std::sync::Arc::new(move || Some(context.clone()))
                as crate::mssql_dump::extension::BaseIndexProvider
        };
        let report = crate::mssql_dump::extension::export_extension_image_to_source(
            &active,
            &export,
            version,
            Some(provider()),
        )?;
        assert_eq!((report.storage.failed, report.storage.opaque), (0, 0));
        let edit = compile_tree_edit_from_export(
            &work.0.join("report"),
            &active,
            &[],
            &export,
            keys_by_output(&report),
            Some((&main, version)),
            |image, expected| {
                verify_export(image, expected, version, Some(provider()), Some(&main))
            },
        )?
        .edit
        .context("empty edit")?;
        for path in [
            "Roles/Cov_Access/Ext/Rights.xml",
            "CommonTemplates/Cov_Schema/Ext/Template.xml",
            "CommonForms/Cov_Report/Ext/Form.xml",
        ] {
            assert!(
                edit.changed_files.iter().any(|file| file == path),
                "{path}: {:?}",
                edit.changed_files
            );
        }
        Ok(())
    })
}

fn active_image(
    before: &Path,
    version: InfobaseConfigSourceVersion,
    base: &Path,
) -> Result<StorageImage> {
    let compilation =
        crate::extension::build::patch_with_context(before, version, Some(base), None, None, None)?;
    // The installed CAS image stores the content entries without the CFE manifest.
    let mut entries = Vec::new();
    for patch in compilation.patch.into_entries() {
        let (target, outcome) = patch.into_parts();
        let key = target.key().as_str();
        if key == "configinfo" {
            continue;
        }
        let StoragePatchOutcome::Compiled(payload) = outcome else {
            bail!("incomplete row {key}");
        };
        let bytes = payload.into_bytes();
        let unpacked = crate::module_blob::inflate_raw(&bytes)?;
        entries.push(StorageEntry::new(
            StorageName::new(key)?,
            target.key().clone(),
            target.multipart(),
            OpaqueStorageMetadata::empty(),
            StoragePayloads::new(bytes, unpacked)?,
            CompressionKind::raw_deflate(),
            StorageOrigin::new(
                StorageProfileId::parse("mssql-extension-8.3.27")?,
                StorageProvenance::new("generated extension baseline")?,
            ),
        )?);
    }
    Ok(StorageImage::new(entries)?)
}

#[test]
fn sparse_adopted_register_on_active_content_rows() -> Result<()> {
    on_both_profiles(
        "sparse_adopted_register_on_active_content_rows",
        |platform, version, dialect| {
            let work = Scratch::new("sparse-register");
            let status = std::process::Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args(["-B", "-c", r#"
from pathlib import Path
import sys
sys.path.insert(0, "tests/fixtures/1c-fixtures/tools/coverage")
import report_trials as trials
root = Path(sys.argv[1])
runtime = sys.argv[2].rsplit(".", 1)[0].encode()
if runtime == b"8.5.1":
    trials.DONOR = trials.DONOR.parent / sys.argv[2]
cases = dict(trials.extension_cases())
key = next(k for k in cases["1116-sparse"] if k.endswith("ProbeSparseHistory.mdo"))
cases["1116-sparse"] = trials.child(cases["1116-sparse"], key, "InformationRegister",
    '<forms uuid="d1000000-0000-4000-8000-000000000109"><name>PurposeProbe</name></forms>')
for folder, tree in [("base", trials.register_base()), ("before", cases["control-extension"]), ("after", cases["1116-sparse"])]:
    for name, data in tree.items():
        if name == "DT-INF/PROJECT.PMF":
            data = data.replace(b"8.3.27", runtime)
        if folder == "after" and name == trials.CONFIG:
            data = data.replace(b"<version>1.0.0.2</version>", b"<version>1.0.0.3</version>")
        path = root / folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
"#])
        .arg(&work.0).arg(platform).status()?;
            ensure!(status.success(), "input generation failed");
            let convert = |folder: &str| {
                ibcmd_edt::read_directory_project(work.0.join(folder))?.edt_to_xml(
                    &ibcmd_edt::ConversionOptions {
                        edt_version: "2026.1".into(),
                        xml_dialect: dialect.into(),
                        runtime_version: None,
                    },
                )
            };
            let before = convert("before")?;
            let after = convert("after")?;
            let base = work.0.join("base");
            // The same update also binds an existing form to the newly adopted register.
            let donor = Path::new("tests/fixtures/1c-fixtures/coverage")
                .join(platform)
                .join("extensions/restructuring/input/baseline");
            let form_path = "CommonForms/Cov_ActivationForm/Ext/Form.xml";
            for (root, updated) in [(before.stage_root(), false), (after.stage_root(), true)] {
                let config = root.join("Configuration.xml");
                let xml = std::fs::read_to_string(&config)?;
                let xml = xml.replace(
                    "</Language>",
                    "</Language>\r\n\t\t\t<CommonForm>Cov_ActivationForm</CommonForm>",
                );
                std::fs::write(config, xml)?;
                std::fs::create_dir_all(root.join("CommonForms/Cov_ActivationForm/Ext"))?;
                let descriptor = "CommonForms/Cov_ActivationForm.xml";
                std::fs::copy(donor.join(descriptor), root.join(descriptor))?;
                let mut body = std::fs::read_to_string(donor.join(form_path))?;
                if updated {
                    assert!(body.contains("<Attributes/>"));
                    body = body.replace("<Attributes/>", concat!(
                        "<Attributes>\r\n\t\t<Attribute name=\"Rows\" id=\"1\">\r\n",
                        "\t\t\t<Type>\r\n\t\t\t\t<v8:Type>cfg:InformationRegisterRecordSet.ProbeSparseHistory</v8:Type>\r\n",
                        "\t\t\t</Type>\r\n\t\t</Attribute>\r\n\t</Attributes>"
                    ));
                }
                std::fs::write(root.join(form_path), body)?;
            }
            let main = crate::extension::base_context::read(&base, version)?;
            let active = active_image(before.stage_root(), version, &base)?;
            let provider = || {
                let context = main.clone();
                std::sync::Arc::new(move || Some(context.clone()))
                    as crate::mssql_dump::extension::BaseIndexProvider
            };
            let input = after.stage_root();
            let register = "InformationRegisters/ProbeSparseHistory.xml";
            assert!(!std::fs::read_to_string(input.join(register))?.contains("GeneratedType"));
            let export = work.0.join("active");
            let report = crate::mssql_dump::extension::export_extension_image_to_source(
                &active,
                &export,
                version,
                Some(provider()),
            )?;
            let edit = compile_tree_edit_from_export(
                input,
                &active,
                &[],
                &export,
                keys_by_output(&report),
                Some((&main, version)),
                |image, expected| {
                    let back = work.0.join("updated");
                    let report = crate::mssql_dump::extension::export_extension_image_to_source(
                        image,
                        &back,
                        version,
                        Some(provider()),
                    )?;
                    let descriptor = std::fs::read_to_string(back.join(register))?;
                    assert_eq!(descriptor.matches("<xr:GeneratedType ").count(), 7);
                    let record_set = descriptor
                        .split_once(r#"category="RecordSet""#)
                        .context("record set")?
                        .1;
                    let type_id = record_set
                        .split_once("<xr:TypeId>")
                        .context("type ID")?
                        .1
                        .split_once("</xr:TypeId>")
                        .context("end of type ID")?
                        .0;
                    assert!(!main.type_index.contains_key(type_id));
                    let owner =
                        std::fs::read_to_string(input.join("CommonForms/Cov_ActivationForm.xml"))?;
                    let uuid = owner
                        .split_once("uuid=\"")
                        .context("form UUID")?
                        .1
                        .split_once('"')
                        .context("end of form UUID")?
                        .0;
                    let key = format!("{uuid}.0");
                    let entry = image
                        .entries()
                        .iter()
                        .find(|row| row.logical_key().as_str() == key)
                        .context("existing form body")?;
                    let payload = crate::module_blob::inflate_raw(entry.packed_payload())?;
                    assert!(
                        String::from_utf8_lossy(&payload).contains(type_id),
                        "form references a different record set ID than the adopted register"
                    );
                    let warnings =
                        verify_export(image, expected, version, Some(provider()), Some(&main))?;
                    let mut diff = diff_trees_normalized(&back, input)?;
                    assert!(diff.changed.iter().any(|path| path == register));
                    let repeat = compile_tree_edit_from_export(
                        input,
                        image,
                        &[],
                        &back,
                        keys_by_output(&report),
                        Some((&main, version)),
                        |_, _| bail!("unchanged sparse input must not stage another image"),
                    )?;
                    ensure!(repeat.edit.is_none(), "repeat proposed a new image");

                    let mut ctx = crate::load::ExtensionCompileContext::new(&main);
                    let mut repeated = diff.clone();
                    repeated.omit_restored_register_types(&back, input, &mut ctx, version);
                    assert_eq!(
                        ctx.restored[&input.join(register)].as_slice(),
                        descriptor.as_bytes()
                    );

                    // A real edit alongside the omitted types still requires compilation.
                    let source = std::fs::read_to_string(input.join(register))?;
                    let changed =
                        source.replace("<Name>ProbeSparseHistory</Name>", "<Name>NewName</Name>");
                    assert_ne!(source, changed);
                    std::fs::write(input.join(register), changed)?;
                    let mut ctx = crate::load::ExtensionCompileContext::new(&main);
                    diff.omit_restored_register_types(&back, input, &mut ctx, version);
                    assert!(ctx.restored.is_empty());
                    assert!(diff.changed.iter().any(|path| path == register));
                    Ok(warnings)
                },
            )?
            .edit
            .context("empty edit")?;
            assert!(edit.changed_files.iter().any(|path| path == register));
            assert!(edit.changed_files.iter().any(|path| path == form_path));
            Ok(())
        },
    )
}
