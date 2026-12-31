//! Reference selection without running a converter. The integration suite
//! compares the resulting export with a full one.

use super::*;
use crate::test_scratch::TestScratch;

const OWNER: &str = "0aaa0000-0000-4000-8000-000000000001";
const VALUE: &str = "0bbb0000-0000-4000-8000-000000000002";
const TYPE: &str = "0ccc0000-0000-4000-8000-000000000003";

fn entry(name: &str, id: &str) -> DumpInfoEntry {
    DumpInfoEntry {
        name: name.into(),
        id: id.into(),
        config_version: "version".into(),
    }
}

fn sync(base: DumpInfo) -> IncrementalExport {
    IncrementalExport {
        base: Some((CONFIG_DUMP_INFO.into(), base)),
        sync: true,
        native_versions: false,
    }
}

fn enum_checkpoint(dir: &Path) -> Result<Checkpoint> {
    use sha2::{Digest, Sha256};
    let mut checkpoint = Checkpoint::default();
    let path = Path::new("Enums/State.xml");
    let bytes = fs::read(dir.join(path))?;
    checkpoint.record(path, format!("{:x}", Sha256::digest(bytes)));
    Ok(checkpoint)
}

#[test]
fn removed_enum_selects_object_type_and_value_mentions_in_retained_bodies() -> Result<()> {
    let dir = TestScratch::new("sync-enum-bodies");
    fs::create_dir(dir.join("Enums"))?;
    fs::write(
        dir.join("Enums/State.xml"),
        format!(
            r#"<MetaDataObject><Enum uuid="{OWNER}">
            <InternalInfo>
            <GeneratedType name="EnumRef.State" category="Ref"><TypeId>{TYPE}</TypeId></GeneratedType>
            <GeneratedType name="EnumManager.State" category="Manager"><TypeId>0ccc0000-0000-4000-8000-000000000004</TypeId></GeneratedType>
            <GeneratedType name="EnumList.State" category="List"><TypeId>0ccc0000-0000-4000-8000-000000000005</TypeId></GeneratedType>
            </InternalInfo><ChildObjects><EnumValue uuid="{VALUE}"/>
            </ChildObjects></Enum></MetaDataObject>"#
        ),
    )?;
    let base = DumpInfo {
        entries: vec![
            entry("Enum.State", OWNER),
            entry("CommonForm.Editor.Form", "form.0"),
            entry("Role.Reader.Rights", "role.0"),
            entry("Role.Writer.Rights", "writer.0"),
            entry("Subsystem.Menu.CommandInterface", "menu.1"),
            entry("ExchangePlan.Out.Content", "plan.1"),
            entry("Role.Other.Rights", "other.0"),
            entry("CommonModule.Code.Module", "module.0"),
        ],
        parts: BTreeMap::from([(
            (OWNER.into(), VALUE.into()),
            "Enum.State.EnumValue.Open".into(),
        )]),
        ..DumpInfo::default()
    };
    let role_hints: BTreeMap<_, _> = base
        .entries
        .iter()
        .filter(|entry| entry.id != OWNER)
        .map(|entry| {
            (
                entry.id.clone(),
                entry.name.rsplit('.').next().unwrap().to_owned(),
            )
        })
        .collect();
    let mut selection = RowSelection {
        removed: BTreeSet::from([OWNER.to_owned()]),
        unchanged: role_hints.keys().cloned().collect(),
        role_hints,
        ..RowSelection::default()
    };
    let assets = BTreeMap::from([
        (
            "form.0".into(),
            SourceAsset {
                primary_path: "Ext/Form.xml".into(),
                kind: SourceAssetKind::Form {
                    owner_reference: None,
                },
            },
        ),
        (
            "plan.1".into(),
            SourceAsset {
                primary_path: "Ext/Content.xml".into(),
                kind: SourceAssetKind::ExchangePlanContent,
            },
        ),
    ]);
    sync(base).refresh_references(
        &mut selection,
        ReferenceInputs {
            render: &|_| panic!("no descriptor edit"),
            output_dir: &dir,
            checkpoint: &enum_checkpoint(&dir)?,
            names: &ConfigurationNames::default(),
            descriptors: &BTreeMap::new(),
            predefined: &[],
            assets: &assets,
            headers: &[],
        },
        |ids| {
            assert_eq!(
                ids,
                &BTreeSet::from(["writer.0", "role.0", "menu.1", "other.0"].map(str::to_owned))
            );
            ids.iter()
                .map(|id| {
                    let text = match id.as_str() {
                        "writer.0" => format!("{TYPE}.{}", Uuid::nil()),
                        "role.0" => VALUE.to_uppercase(),
                        "menu.1" => OWNER.to_owned(),
                        "other.0" => Uuid::nil().to_string(),
                        _ => panic!("unexpected read of {id}"),
                    };
                    let binary = ibcmd_module_blob::deflate_raw(text.as_bytes())?;
                    Ok(BinaryConfigRow {
                        file_name: id.clone(),
                        part_no: 0,
                        data_size: binary.len() as i64,
                        binary,
                    })
                })
                .collect()
        },
    )?;
    assert_eq!(selection.full_reason, None);
    // The form and plan go straight to conversion. The other four bodies are
    // scanned once and the three matches are read again for conversion.
    assert_eq!(selection.reads.reference_batches, 1);
    assert_eq!(selection.reads.reference_rows, 4);
    assert_eq!(selection.reads.reference_rereads, 3);
    assert_eq!(
        selection.changed,
        BTreeSet::from(["form.0", "writer.0", "role.0", "menu.1", "plan.1"].map(str::to_owned))
    );
    assert_eq!(
        selection
            .role_hints
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["module.0", "other.0"]
    );
    Ok(())
}

#[test]
fn moving_a_module_version_reads_no_retained_bodies() -> Result<()> {
    let mut selection = RowSelection {
        changed: BTreeSet::from(["module.0".to_owned()]),
        unchanged: BTreeSet::from(["role.0".to_owned()]),
        ..RowSelection::default()
    };
    let base = DumpInfo {
        entries: vec![
            entry("CommonModule.Code.Module", "module.0"),
            entry("Role.Reader.Rights", "role.0"),
        ],
        ..DumpInfo::default()
    };
    let expected = selection.clone();
    sync(base).refresh_references(
        &mut selection,
        ReferenceInputs {
            render: &|_| panic!("no descriptor edit"),
            output_dir: Path::new("."),
            checkpoint: &Checkpoint::default(),
            names: &ConfigurationNames::default(),
            descriptors: &BTreeMap::new(),
            predefined: &[],
            assets: &BTreeMap::new(),
            headers: &[],
        },
        |_| panic!("a module edit cannot change targets"),
    )?;
    assert_eq!(selection, expected);
    Ok(())
}

#[test]
fn missing_old_parts_force_full_conversion_even_when_the_last_child_is_gone() -> Result<()> {
    let dir = TestScratch::new("sync-missing-parts");
    fs::create_dir(dir.join("Enums"))?;
    fs::write(
        dir.join("Enums/State.xml"),
        format!(
            r#"<MetaDataObject><Enum uuid="{OWNER}"><ChildObjects>
            <EnumValue uuid="{VALUE}"/></ChildObjects></Enum></MetaDataObject>"#
        ),
    )?;
    let base = DumpInfo {
        entries: vec![
            entry("Enum.State", OWNER),
            entry("Role.Reader.Rights", "role.0"),
        ],
        ..DumpInfo::default()
    };
    let mut selection = RowSelection {
        removed: BTreeSet::from([OWNER.to_owned()]),
        unchanged: BTreeSet::from(["role.0".to_owned()]),
        role_hints: BTreeMap::from([("role.0".into(), "Rights".into())]),
        ..RowSelection::default()
    };
    sync(base).refresh_references(
        &mut selection,
        ReferenceInputs {
            render: &|_| panic!("no descriptor edit"),
            output_dir: &dir,
            checkpoint: &enum_checkpoint(&dir)?,
            names: &ConfigurationNames::default(),
            descriptors: &BTreeMap::new(),
            predefined: &[],
            assets: &BTreeMap::new(),
            headers: &[],
        },
        |_| panic!("the missing old inventory requires full conversion"),
    )?;
    assert!(selection.full_reason.unwrap().contains("inline child"));
    assert!(selection.role_hints.is_empty());
    assert!(selection.unchanged.is_empty());
    assert!(selection.changed.contains("role.0"));
    Ok(())
}
