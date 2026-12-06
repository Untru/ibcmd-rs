use std::{collections::BTreeMap, fs, io::Read, path::PathBuf, sync::Arc};

use ibcmd_filedb::{Cell, ConfigRow, FieldKind, FileDb, Mutation, Timestamp, open_for_write};
use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};

use crate::{
    file_apply,
    portable::plan_change,
    restructure::{
        bootstrap::BootstrapProfile,
        names::{DbNames, deflate},
    },
    snapshot::{StoredTimestamp, file},
};

const ATTRIBUTE: &str = r#"<Attribute uuid="9ce70b7a-323a-4aee-b905-14c77f7acba5">
				<Properties>
					<Name>StableText</Name>
					<Synonym>
						<v8:item>
							<v8:lang>ru</v8:lang>
							<v8:content>Stable text</v8:content>
						</v8:item>
					</Synonym>
					<Comment/>
					<Type>
						<v8:Type>xs:string</v8:Type>
						<v8:StringQualifiers>
							<v8:Length>12</v8:Length>
							<v8:AllowedLength>Variable</v8:AllowedLength>
						</v8:StringQualifiers>
					</Type>
					<PasswordMode>false</PasswordMode>
					<Format/>
					<EditFormat/>
					<ToolTip/>
					<MarkNegatives>false</MarkNegatives>
					<Mask/>
					<MultiLine>false</MultiLine>
					<ExtendedEdit>false</ExtendedEdit>
					<MinValue xsi:nil="true"/>
					<MaxValue xsi:nil="true"/>
					<FillFromFillingValue>false</FillFromFillingValue>
					<FillValue xsi:type="xs:string"/>
					<FillChecking>DontCheck</FillChecking>
					<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>
					<ChoiceParameterLinks/>
					<ChoiceParameters/>
					<QuickChoice>Auto</QuickChoice>
					<CreateOnInput>Auto</CreateOnInput>
					<ChoiceForm/>
					<LinkByType/>
					<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>
					<Use>ForItem</Use>
					<Indexing>DontIndex</Indexing>
					<FullTextSearch>Use</FullTextSearch>
					<DataHistory>Use</DataHistory>
				</Properties>
			</Attribute>"#;

pub(in crate::file_apply) struct Scratch(pub(in crate::file_apply) PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn fixture() -> Scratch {
    let path = std::env::temp_dir().join(format!("ibcmd-file-structure-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&path).unwrap();
    let scratch = Scratch(path);
    let input = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/file-infobase/empty.1CD.gz");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(input).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    fs::write(scratch.0.join("1Cv8.1CD"), bytes).unwrap();
    scratch
}

fn rows_with_extra(
    scratch: &Scratch,
    profile: BootstrapProfile,
    width: u32,
    extra_attribute: &str,
) -> BTreeMap<String, Vec<u8>> {
    rows_with_target(scratch, profile, width, extra_attribute, false)
}

fn rows_with_target(
    scratch: &Scratch,
    profile: BootstrapProfile,
    width: u32,
    extra_attribute: &str,
    include_target: bool,
) -> BTreeMap<String, Vec<u8>> {
    rows_with_reference_targets(
        scratch,
        profile,
        width,
        extra_attribute,
        include_target,
        &[],
    )
}

type ReferenceTarget = (&'static str, &'static str, &'static str);

const EXTRA_REFERENCE_TARGETS: &[ReferenceTarget] = &[
    ("Document", "Documents", "CovTemplate"),
    ("Enum", "Enums", "CovTemplate"),
    (
        "ChartOfCharacteristicTypes",
        "ChartsOfCharacteristicTypes",
        "CovTemplate",
    ),
    ("ChartOfAccounts", "ChartsOfAccounts", "CovTemplate"),
    (
        "ChartOfCalculationTypes",
        "ChartsOfCalculationTypes",
        "CovTemplate",
    ),
    ("BusinessProcess", "BusinessProcesses", "CovTemplate"),
    ("Task", "Tasks", "CovTask"),
    ("ExchangePlan", "ExchangePlans", "CovTemplate"),
];

fn rows_with_reference_targets(
    scratch: &Scratch,
    profile: BootstrapProfile,
    width: u32,
    extra_attribute: &str,
    include_target: bool,
    targets: &[ReferenceTarget],
) -> BTreeMap<String, Vec<u8>> {
    rows_with_owner_attributes(
        scratch,
        profile,
        width,
        extra_attribute,
        include_target,
        targets,
        &[],
    )
}

fn rows_with_owner_attributes(
    scratch: &Scratch,
    profile: BootstrapProfile,
    width: u32,
    extra_attribute: &str,
    include_target: bool,
    targets: &[ReferenceTarget],
    owner_attributes: &[(&str, &str)],
) -> BTreeMap<String, Vec<u8>> {
    rows_with_owner_attributes_and_action_period(
        scratch,
        profile,
        width,
        extra_attribute,
        include_target,
        targets,
        owner_attributes,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn rows_with_owner_attributes_and_action_period(
    scratch: &Scratch,
    profile: BootstrapProfile,
    width: u32,
    extra_attribute: &str,
    include_target: bool,
    targets: &[ReferenceTarget],
    owner_attributes: &[(&str, &str)],
    action_period: bool,
) -> BTreeMap<String, Vec<u8>> {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let (folder, version, catalog) = match profile {
        BootstrapProfile::Platform83 => (
            "empty-xml-8.3.27",
            "2.20",
            "1c-fixtures/coverage/8.3.27.2342/catalogs/native/Catalogs/CovTemplate.xml",
        ),
        BootstrapProfile::Platform85 => (
            "empty-xml-8.5.1",
            "2.21",
            "1c-fixtures/coverage/8.5.1.1529/combined/native/Catalogs/CovTemplate.xml",
        ),
    };
    let base = fixtures.join("file-infobase").join(folder);
    let source = scratch.0.join("source");
    let mut configuration=fs::read_to_string(base.join("Configuration.xml")).unwrap().replace("</ChildObjects>","<Catalog>CovTemplate</Catalog><CommonModule>ФайловаяБазаПроверка</CommonModule></ChildObjects>");
    if include_target {
        configuration = configuration.replace(
            "<Catalog>CovTemplate</Catalog>",
            "<Catalog>CovTemplate</Catalog><Catalog>CovTarget</Catalog>",
        );
    }
    for (kind, _, name) in targets {
        configuration = configuration.replace(
            "</ChildObjects>",
            &format!("<{kind}>{name}</{kind}></ChildObjects>"),
        );
    }
    let mut files = vec![(
        source.join("Configuration.xml"),
        Arc::new(configuration.as_bytes().to_vec()),
    )];
    for entry in fs::read_dir(base.join("Languages")).unwrap() {
        let path = entry.unwrap().path();
        files.push((
            source.join("Languages").join(path.file_name().unwrap()),
            Arc::new(fs::read(path).unwrap()),
        ));
    }
    let catalog = fs::read_to_string(fixtures.join(catalog)).unwrap();
    let runtime = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let public = fixtures.join(format!("1c-fixtures/coverage/{runtime}/combined/native"));
    for (kind, folder, name) in targets {
        let path = PathBuf::from(folder).join(format!("{name}.xml"));
        let mut descriptor = fs::read_to_string(public.join(&path)).unwrap();
        if action_period && *kind == "ChartOfCalculationTypes" {
            assert_eq!(
                descriptor
                    .matches("<ActionPeriodUse>false</ActionPeriodUse>")
                    .count(),
                1
            );
            descriptor = descriptor.replace(
                "<ActionPeriodUse>false</ActionPeriodUse>",
                "<ActionPeriodUse>true</ActionPeriodUse>",
            );
        }
        if let Some((_, attributes)) = owner_attributes.iter().find(|(owner, _)| owner == kind) {
            if descriptor.contains("<ChildObjects/>") {
                assert_eq!(descriptor.matches("<ChildObjects/>").count(), 1);
                descriptor = descriptor.replace(
                    "<ChildObjects/>",
                    &format!("<ChildObjects>{attributes}</ChildObjects>"),
                );
            } else {
                assert_eq!(descriptor.matches("</ChildObjects>").count(), 1);
                descriptor =
                    descriptor.replace("</ChildObjects>", &format!("{attributes}</ChildObjects>"));
            }
        }
        files.push((source.join(&path), Arc::new(descriptor.into_bytes())));
    }
    if include_target {
        let doc = ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(catalog.as_bytes())
            .unwrap();
        let object = doc.object().unwrap();
        let mut target = catalog.replace("CovTemplate", "CovTarget").replace(
            object.attr("uuid").unwrap(),
            &uuid::Uuid::from_u128(0x8750000).to_string(),
        );
        for (index, field) in object
            .child("InternalInfo")
            .unwrap()
            .children
            .iter()
            .flat_map(|generated| &generated.children)
            .enumerate()
        {
            target = target.replace(
                &field.text,
                &uuid::Uuid::from_u128(0x8750100 + index as u128).to_string(),
            );
        }
        files.push((
            source.join("Catalogs/CovTarget.xml"),
            Arc::new(target.into_bytes()),
        ));
    }
    let attribute = ATTRIBUTE.replace(
        "<v8:Length>12</v8:Length>",
        &format!("<v8:Length>{width}</v8:Length>"),
    );
    let attributes = if width == 0 {
        extra_attribute.to_owned()
    } else {
        attribute + extra_attribute
    };
    let catalog = if attributes.is_empty() {
        catalog
    } else if catalog.contains("<ChildObjects/>") {
        catalog.replace(
            "<ChildObjects/>",
            &format!("<ChildObjects>{attributes}</ChildObjects>"),
        )
    } else {
        catalog.replace("</ChildObjects>", &format!("{attributes}</ChildObjects>"))
    };
    files.push((
        source.join("Catalogs/CovTemplate.xml"),
        Arc::new(catalog.into_bytes()),
    ));
    let module = fs::read_to_string(
        fixtures.join("file-infobase/tiny-source/CommonModules/ФайловаяБазаПроверка.xml"),
    )
    .unwrap()
    .replace("version=\"2.21\"", &format!("version=\"{version}\""));
    files.push((
        source.join("CommonModules/ФайловаяБазаПроверка.xml"),
        Arc::new(module.into_bytes()),
    ));
    let context = DescriptorContext::with_files(&source, version, &files).unwrap();
    let facts = root::configuration_facts(configuration.as_bytes()).unwrap();
    let mut rows = BTreeMap::from([("root".into(), deflate(&root::root_row(&facts)).unwrap())]);
    for entry in context.index.objects.values() {
        let xml = &files.iter().find(|(p, _)| p == &entry.path).unwrap().1;
        let plain = compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap();
        rows.insert(entry.uuid.clone(), deflate(&plain).unwrap());
        if entry.kind == "CommonModule" {
            let text = fs::read(fixtures.join(
                "file-infobase/tiny-source/CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl",
            ))
            .unwrap();
            rows.insert(
                format!("{}.0", entry.uuid),
                ibcmd_module_blob::pack_module_blob_bytes_base_free(&text, None)
                    .unwrap()
                    .blob,
            );
        }
    }
    rows.insert(
        "version".into(),
        deflate(&root::version_row(&facts).unwrap()).unwrap(),
    );
    let names = rows.keys().cloned().collect::<Vec<_>>();
    rows.insert(
        "versions".into(),
        deflate(&root::versions_row(&names, || {
            uuid::Uuid::new_v4().to_string()
        }))
        .unwrap(),
    );
    rows
}

fn stage(scratch: &Scratch, rows: BTreeMap<String, Vec<u8>>) {
    stage_with_deleted(scratch, rows, &[]);
}

fn stage_with_deleted(scratch: &Scratch, rows: BTreeMap<String, Vec<u8>>, removed: &[&str]) {
    let mut rows = rows
        .into_iter()
        .map(|(file_name, binary)| ConfigRow {
            file_name,
            part_no: 0,
            creation: Timestamp([0; 7]),
            modified: Timestamp([0; 7]),
            attributes: 0,
            data_size: binary.len() as u64,
            binary,
        })
        .collect::<Vec<_>>();
    let mut deleted = format!("\u{feff}{}", removed.len());
    for id in removed {
        deleted.push_str(&format!(",\"{id}\",1"));
    }
    let deleted = deflate(deleted.as_bytes()).unwrap();
    rows.push(ConfigRow {
        file_name: "deleted".into(),
        part_no: 0,
        creation: Timestamp([0; 7]),
        modified: Timestamp([0; 7]),
        attributes: 0,
        data_size: deleted.len() as u64,
        binary: deleted,
    });
    open_for_write(&scratch.0)
        .unwrap()
        .replace("CONFIGSAVE", &rows)
        .unwrap();
}

pub(in crate::file_apply) fn first_catalog_stage(profile: BootstrapProfile) -> Scratch {
    let scratch = fixture();
    let rows = rows_with_extra(&scratch, profile, 12, "");
    stage(&scratch, rows);
    scratch
}

fn staged(profile: BootstrapProfile) -> (Scratch, String, Vec<Cell>) {
    staged_with_target(profile, false)
}

#[test]
fn exact_1529_file_apply_publishes_the_reserved_name_and_repeat() {
    use crate::restructure::plan::NameAllocation;

    let profile = BootstrapProfile::Platform85;
    for (policy, expected, maximum) in [
        (NameAllocation::Platform85_1529, 55, 57),
        (NameAllocation::AppendOnly, 58, 58),
    ] {
        let scratch = fixture();
        stage(&scratch, rows_with_target(&scratch, profile, 0, "", true));
        file_apply::apply(&scratch.0, Some(profile)).unwrap();
        let db = FileDb::open(&scratch.0).unwrap();
        let records = db
            .tables()
            .filter(|table| table.name.starts_with("_Reference"))
            .map(|table| {
                let row = table
                    .fields
                    .iter()
                    .map(|field| match field.kind {
                        FieldKind::Binary => {
                            Cell::Binary(vec![
                                if field.name == "_IDRREF" { 4 } else { 0 };
                                field.length as usize
                            ])
                        }
                        FieldKind::RowVersion => {
                            Cell::RowVersion([1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0])
                        }
                        FieldKind::Bool => Cell::Bool(false),
                        FieldKind::VarString => {
                            Cell::String(if field.name == "_CODE" { "R001" } else { "row" }.into())
                        }
                        ref kind => panic!("unexpected Catalog column type {kind:?}"),
                    })
                    .collect::<Vec<_>>();
                (table.name.clone(), row)
            })
            .collect::<Vec<_>>();
        assert_eq!(records.len(), 2);
        drop(db);
        let changes = records
            .iter()
            .map(|(name, record)| Mutation::Rows {
                table: name,
                rows: std::slice::from_ref(record),
            })
            .collect::<Vec<_>>();
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&changes)
            .unwrap();
        let mut db = FileDb::open(&scratch.0).unwrap();
        let prior = records
            .iter()
            .map(|(name, _)| {
                let fields = db.table(name).unwrap().fields.clone();
                let row = db.rows(name).unwrap().remove(0);
                (
                    name.clone(),
                    fields.into_iter().zip(row).collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>();
        drop(db);
        stage(&scratch, rows_with_target(&scratch, profile, 12, "", true));
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let report =
            file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).unwrap();
        assert_eq!(report.restructured_tables, 1);
        let mut db = FileDb::open(&scratch.0).unwrap();
        let params = db.config_rows("PARAMS").unwrap();
        let names = DbNames::parse_row(
            &params
                .iter()
                .find(|row| row.file_name == "DBNames")
                .unwrap()
                .binary,
        )
        .unwrap();
        assert_eq!(names.max, maximum);
        assert_eq!(
            names.number_of("9ce70b7a-323a-4aee-b905-14c77f7acba5", "Fld"),
            Some(expected)
        );
        let field = format!("_FLD{expected}");
        assert_eq!(
            db.tables()
                .filter(|table| table.name.starts_with("_Reference")
                    && table.fields.iter().any(|column| column.name == field))
                .count(),
            1
        );
        for (name, old) in prior {
            let fields = db.table(&name).unwrap().fields.clone();
            let row = db.rows(&name).unwrap().remove(0);
            let fields = fields.iter().zip(row).collect::<Vec<_>>();
            for (original, value) in old {
                if original.kind != FieldKind::RowVersion {
                    let actual = fields
                        .iter()
                        .find(|(new, _)| new.name == original.name)
                        .unwrap();
                    assert_eq!(actual.1, value);
                }
            }
            if let Some((_, value)) = fields.iter().find(|(new, _)| new.name == field) {
                assert_eq!(*value, Cell::String(String::new()));
            }
        }
        drop(db);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            before
        );
        let applied = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        assert!(
            file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
                .unwrap()
                .nothing_to_apply
        );
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), applied);
    }
}

#[test]
fn exact_1529_retired_field_is_reusable_only_after_the_next_allocation() {
    verify_catalog_retirement(
        BootstrapProfile::Platform85,
        crate::restructure::plan::NameAllocation::Platform85_1529,
    );
}

#[test]
fn exact_1529_vacancy_checks_unrelated_actual_file_columns() {
    use crate::restructure::plan::NameAllocation;
    let profile = BootstrapProfile::Platform85;
    let scratch = fixture();
    stage(&scratch, rows_with_target(&scratch, profile, 0, "", true));
    file_apply::apply(&scratch.0, Some(profile)).unwrap();
    // This relation is absent from both logical DBSchema and DBNames, but
    // physically occupies a separately reserved field number.
    let control = ibcmd_filedb::TableDefinition {
        name: "STRUCTURALCONTROL".into(),
        fields: vec![ibcmd_filedb::Field {
            name: "_FLD55RREF".into(),
            kind: FieldKind::Binary,
            nullable: false,
            length: 16,
            precision: 0,
            case_insensitive: false,
        }],
        indexes: vec![],
    };
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &control,
            rows: &[vec![Cell::Binary(vec![7; 16])]],
        }])
        .unwrap();
    stage(&scratch, rows_with_target(&scratch, profile, 12, "", true));
    let image = scratch.0.join("1Cv8.1CD");
    let prior = fs::read(&image).unwrap();
    let backup = fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap();
    let error = file_apply::apply_with_name_allocation(
        &scratch.0,
        Some(profile),
        NameAllocation::Platform85_1529,
    )
    .unwrap_err();
    assert!(
        format!("{error:#}").contains("vacant field number 55"),
        "{error:#}"
    );
    assert_eq!(fs::read(&image).unwrap(), prior);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        backup
    );
}

#[test]
fn platform83_retired_fields_remain_append_only() {
    verify_catalog_retirement(
        BootstrapProfile::Platform83,
        crate::restructure::plan::NameAllocation::AppendOnly,
    );
}

fn verify_catalog_retirement(
    profile: BootstrapProfile,
    policy: crate::restructure::plan::NameAllocation,
) {
    let scratch = fixture();
    stage(&scratch, rows_with_target(&scratch, profile, 0, "", true));
    file_apply::apply(&scratch.0, Some(profile)).unwrap();
    let ids = (0..5)
        .map(|i| uuid::Uuid::from_u128(0x8750_3100 + i).to_string())
        .collect::<Vec<_>>();
    let attributes = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            ATTRIBUTE
                .replace("9ce70b7a-323a-4aee-b905-14c77f7acba5", id)
                .replace(
                    "<Name>StableText</Name>",
                    &format!("<Name>Retirement{i}</Name>"),
                )
        })
        .collect::<Vec<_>>();
    let image = scratch.0.join("1Cv8.1CD");
    let names = || {
        DbNames::parse_row(
            &FileDb::open(&scratch.0)
                .unwrap()
                .config_rows("PARAMS")
                .unwrap()
                .into_iter()
                .find(|row| row.file_name == "DBNames")
                .unwrap()
                .binary,
        )
        .unwrap()
    };
    let publish = |members: &[usize], removed: &[&str]| {
        let source = members
            .iter()
            .map(|&i| attributes[i].as_str())
            .collect::<String>();
        stage_with_deleted(
            &scratch,
            rows_with_target(&scratch, profile, 0, &source, true),
            removed,
        );
        let preimage = fs::read(&image).unwrap();
        let report = file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
            .unwrap_or_else(|error| panic!("members={members:?}, removed={removed:?}: {error:#}"));
        assert_eq!(report.restructured_tables, 1);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            preimage
        );
        let settled = fs::read(&image).unwrap();
        assert!(
            file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy,)
                .unwrap()
                .nothing_to_apply
        );
        assert_eq!(fs::read(&image).unwrap(), settled);
        names()
    };

    let initial_max = names().max;
    let reusable = policy == crate::restructure::plan::NameAllocation::Platform85_1529;
    let expected = if reusable {
        assert_eq!(initial_max, 57);
        [55, 56, 58, 59, 55]
    } else {
        [
            initial_max + 1,
            initial_max + 2,
            initial_max + 3,
            initial_max + 4,
            initial_max + 5,
        ]
    };
    let physical = |index: usize| format!("_FLD{}", expected[index]);
    assert_eq!(
        publish(&[0], &[]).number_of(&ids[0], "Fld"),
        Some(expected[0])
    );
    assert_eq!(
        publish(&[0, 1], &[]).number_of(&ids[1], "Fld"),
        Some(expected[1])
    );
    let live = publish(&[0, 1, 2], &[]);
    assert_eq!(live.number_of(&ids[2], "Fld"), Some(expected[2]));
    assert_eq!(live.max, expected[2]);

    let db = FileDb::open(&scratch.0).unwrap();
    let host = db
        .tables()
        .find(|table| table.fields.iter().any(|f| f.name == physical(0)))
        .unwrap()
        .clone();
    let row = host
        .fields
        .iter()
        .map(|field| match field.kind {
            FieldKind::Binary => Cell::Binary(vec![
                if field.name == "_IDRREF" { 4 } else { 0 };
                field.length as usize
            ]),
            FieldKind::RowVersion => Cell::RowVersion([0; 16]),
            FieldKind::Bool => Cell::Bool(false),
            FieldKind::VarString => Cell::String(
                if field.name == physical(0) {
                    "retired"
                } else {
                    "keep"
                }
                .into(),
            ),
            ref kind => panic!("unexpected Catalog column type {kind:?}"),
        })
        .collect::<Vec<_>>();
    drop(db);
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Rows {
            table: &host.name,
            rows: &[row],
        }])
        .unwrap();
    let record = || {
        let mut db = FileDb::open(&scratch.0).unwrap();
        let fields = db.table(&host.name).unwrap().fields.clone();
        let row = db.rows(&host.name).unwrap().remove(0);
        db.verify_table_indexes(&host.name).unwrap();
        fields
            .into_iter()
            .zip(row)
            .filter(|(f, _)| f.kind != FieldKind::RowVersion)
            .map(|(f, value)| (f.name, value))
            .collect::<BTreeMap<_, _>>()
    };
    let mut preserved = record();
    assert_eq!(
        preserved.remove(&physical(0)),
        Some(Cell::String("retired".into()))
    );
    let removed = publish(&[1, 2], &[&ids[0]]);
    assert_eq!(
        removed, live,
        "retirement itself must retain the historical name"
    );
    assert_eq!(record(), preserved);

    let next = publish(&[1, 2, 3], &[]);
    assert_eq!(next.number_of(&ids[3], "Fld"), Some(expected[3]));
    assert_eq!(next.max, expected[3]);
    assert_eq!(
        next.number_of(&ids[0], "Fld"),
        (!reusable).then_some(expected[0])
    );
    preserved.insert(physical(3), Cell::String(String::new()));
    assert_eq!(record(), preserved);

    let reused = publish(&[1, 2, 3, 4], &[]);
    assert_eq!(reused.number_of(&ids[4], "Fld"), Some(expected[4]));
    assert_eq!(reused.max, expected[3].max(expected[4]));
    preserved.insert(physical(4), Cell::String(String::new()));
    assert_eq!(
        record(),
        preserved,
        "reused field must receive its empty default, never a retired value"
    );
    for index in 1..=3 {
        assert_eq!(reused.number_of(&ids[index], "Fld"), Some(expected[index]));
    }
    // An unrelated deletion identity is not a license to retire a live name.
    let bogus = uuid::Uuid::from_u128(0x8750_3199).to_string();
    let source = attributes[2..].concat();
    stage_with_deleted(
        &scratch,
        rows_with_target(&scratch, profile, 0, &source, true),
        &[&bogus],
    );
    let preimage = fs::read(&image).unwrap();
    let backup = fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap();
    assert!(file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).is_err());
    assert_eq!(fs::read(&image).unwrap(), preimage);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        backup
    );
}

fn staged_with_target(
    profile: BootstrapProfile,
    include_target: bool,
) -> (Scratch, String, Vec<Cell>) {
    let scratch = fixture();
    stage(
        &scratch,
        rows_with_target(&scratch, profile, 0, "", include_target),
    );
    file_apply::apply(&scratch.0, Some(profile)).unwrap();
    stage(
        &scratch,
        rows_with_target(&scratch, profile, 12, "", include_target),
    );
    file_apply::apply(&scratch.0, Some(profile)).unwrap();
    let (table, record) = seed_catalog_record(&scratch);
    stage(
        &scratch,
        rows_with_target(&scratch, profile, 30, "", include_target),
    );
    (scratch, table, record)
}

fn seed_catalog_record(scratch: &Scratch) -> (String, Vec<Cell>) {
    let mut db = FileDb::open(&scratch.0).unwrap();
    let params = db.config_rows("PARAMS").unwrap();
    let names = DbNames::parse_row(
        &params
            .iter()
            .find(|r| r.file_name == "DBNames")
            .unwrap()
            .binary,
    )
    .unwrap();
    let table = format!(
        "_Reference{}",
        names
            .entries
            .iter()
            .find(|e| e.kind == "Reference")
            .unwrap()
            .number
    );
    let definition = db.table(&table).unwrap().clone();
    drop(db);
    let mut record = definition
        .fields
        .iter()
        .map(|f| match f.kind {
            FieldKind::Binary => Cell::Binary(vec![
                if f.name == "_IDRREF" { 4 } else { 0 };
                f.length as usize
            ]),
            FieldKind::RowVersion => {
                Cell::RowVersion([1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0])
            }
            FieldKind::Bool => Cell::Bool(false),
            FieldKind::Numeric => Cell::Number("0".into()),
            FieldKind::VarString | FieldKind::FixedString => Cell::String(
                match f.name.as_str() {
                    "_CODE" => "R001",
                    "_DESCRIPTION" => "row",
                    _ => "kept α😀",
                }
                .into(),
            ),
            FieldKind::DateTime => Cell::DateTime(Timestamp([0; 7])),
            FieldKind::Image => Cell::Binary(Vec::new()),
            FieldKind::Text => Cell::String(String::new()),
        })
        .collect::<Vec<_>>();
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Rows {
            table: &table,
            rows: &[record.clone()],
        }])
        .unwrap();
    let mut db = FileDb::open(&scratch.0).unwrap();
    record = db.rows(&table).unwrap().remove(0);
    drop(db);
    (table, record)
}

const REFERENCE_ID: &str = "e7dceab2-4d6f-4d72-917e-fa9c12a1b4da";

fn reference_attribute(target: &str) -> String {
    named_reference_attribute("Catalog", target, "CovReference", REFERENCE_ID)
}

fn named_reference_attribute(kind: &str, target: &str, name: &str, id: &str) -> String {
    let mut attribute = ATTRIBUTE
        .replace("9ce70b7a-323a-4aee-b905-14c77f7acba5", id)
        .replace("<Name>StableText</Name>", &format!("<Name>{name}</Name>"))
        .replace(
            "<v8:Type>xs:string</v8:Type>",
            &format!("<v8:Type>cfg:{kind}Ref.{target}</v8:Type>"),
        )
        .replace(
            "<FillValue xsi:type=\"xs:string\"/>",
            "<FillValue xsi:nil=\"true\"/>",
        );
    let begin = attribute.find("<v8:StringQualifiers>").unwrap();
    let end = attribute.find("</v8:StringQualifiers>").unwrap() + "</v8:StringQualifiers>".len();
    attribute.replace_range(begin..end, "");
    attribute
}

#[test]
fn populated_reference_additions_bind_every_retained_reference_family() {
    verify_retained_reference_families(
        &EXTRA_REFERENCE_TARGETS[..EXTRA_REFERENCE_TARGETS.len() - 1],
    );
}

#[test]
fn populated_reference_additions_preserve_registrationless_exchange_plan() {
    verify_retained_reference_families(EXTRA_REFERENCE_TARGETS);
}

#[test]
fn populated_document_and_exchange_plan_own_reference_attributes() {
    verify_populated_document_and_exchange_plan_fields(false);
}

#[test]
fn populated_document_and_exchange_plan_remove_own_reference_attributes() {
    verify_populated_document_and_exchange_plan_fields(true);
}

#[test]
fn source_stage_census_distinguishes_retired_inline_fields_from_physical_rows() {
    use ibcmd_metadata_model::metadata_model::export::{
        removed_retained_direct_attribute_ids, retained_attribute_source_rows,
    };
    use std::collections::BTreeSet;
    let id = uuid::Uuid::from_u128(0x8750_2180).to_string();
    let attribute = named_reference_attribute("Catalog", "CovTemplate", "RetiredRef", &id)
        .replace("<Use>ForItem</Use>", "");
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let scratch = fixture();
        let targets = &EXTRA_REFERENCE_TARGETS[..1];
        let published = rows_with_owner_attributes(
            &scratch,
            profile,
            12,
            "",
            false,
            targets,
            &[("Document", &attribute)],
        );
        let staged = rows_with_owner_attributes(&scratch, profile, 12, "", false, targets, &[]);
        let projection = retained_attribute_source_rows(&published).unwrap();
        assert_eq!(
            removed_retained_direct_attribute_ids(&projection, &staged).unwrap(),
            BTreeSet::from([id.clone()])
        );
        // A direct UUID moved into another owner is not retired, and a
        // case-variant surviving physical row must not be deleted as metadata.
        let catalog_attribute =
            named_reference_attribute("Catalog", "CovTemplate", "RetiredRef", &id);
        let moved = rows_with_owner_attributes(
            &scratch,
            profile,
            12,
            &catalog_attribute,
            false,
            targets,
            &[],
        );
        assert!(removed_retained_direct_attribute_ids(&projection, &moved).is_err());
        let mut physical_alias = staged.clone();
        physical_alias.insert(id.to_ascii_uppercase(), vec![0]);
        assert!(removed_retained_direct_attribute_ids(&projection, &physical_alias).is_err());
        // A UUID in an unrelated opaque collection must not be considered
        // absent merely because the tolerant name index ignores that class.
        use ibcmd_restructure::brace::{Brace, parse_row, serialize_row};
        let mut opaque_alias = staged.clone();
        let catalog_id = opaque_alias
            .iter()
            .find_map(|(key, bytes)| {
                let row = parse_row(&ibcmd_module_blob::inflate_raw(bytes).ok()?).ok()?;
                let names =
                    ibcmd_metadata_model::metadata_model::export::object_names("Catalog", &row)
                        .ok()?;
                (names.uuid == *key && names.full_name == "Catalog.CovTemplate")
                    .then(|| key.clone())
            })
            .unwrap();
        let mut descriptor =
            parse_row(&ibcmd_module_blob::inflate_raw(&opaque_alias[&catalog_id]).unwrap())
                .unwrap();
        let fields = descriptor.as_list_mut().unwrap();
        let next_count = fields.len() - 2;
        fields[2] = Brace::atom(next_count);
        fields.push(Brace::list(vec![
            Brace::uuid(&uuid::Uuid::from_u128(0x8750_fff1).to_string()),
            Brace::num(1),
            Brace::atom(id.to_ascii_uppercase()),
        ]));
        opaque_alias.insert(
            catalog_id,
            ibcmd_module_blob::deflate_raw(&serialize_row(&descriptor)).unwrap(),
        );
        assert!(removed_retained_direct_attribute_ids(&projection, &opaque_alias).is_err());
        assert!(
            removed_retained_direct_attribute_ids(
                &projection,
                &retained_attribute_source_rows(&staged).unwrap()
            )
            .is_err()
        );
        assert!(
            removed_retained_direct_attribute_ids(&staged, &published)
                .unwrap()
                .is_empty()
        );
        assert!(
            removed_retained_direct_attribute_ids(&published, &published)
                .unwrap()
                .is_empty()
        );
        let without_owner = rows_with_owner_attributes(&scratch, profile, 12, "", false, &[], &[]);
        assert!(
            removed_retained_direct_attribute_ids(&published, &without_owner)
                .unwrap()
                .is_empty()
        );
        let blob = ibcmd_module_blob::deleted_row_with_metadata(
            &["asset.1".into()],
            &BTreeSet::from([id.clone()]),
        )
        .unwrap();
        assert_eq!(
            ibcmd_module_blob::parse_deleted_plain(&ibcmd_module_blob::inflate_raw(&blob).unwrap())
                .unwrap(),
            vec![("asset.1".into(), 0), (id.clone(), 1)]
        );
    }
}

#[test]
fn retained_document_retirement_requires_exact_deleted_census_on_both_profiles() {
    use crate::restructure::plan::NameAllocation;
    let targets = &EXTRA_REFERENCE_TARGETS[..1];
    let identity = uuid::Uuid::from_u128(0x8750_2180).to_string();
    let attribute = named_reference_attribute("Catalog", "CovTemplate", "RetiredRef", &identity)
        .replace("<Use>ForItem</Use>", "");
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let policy = match profile {
            BootstrapProfile::Platform83 => NameAllocation::AppendOnly,
            BootstrapProfile::Platform85 => NameAllocation::Platform85_1529,
        };
        let scratch = fixture();
        let source = |attributes: &[(&str, &str)]| {
            rows_with_owner_attributes(&scratch, profile, 12, "", false, targets, attributes)
        };
        stage(&scratch, source(&[]));
        file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).unwrap();
        stage(&scratch, source(&[("Document", attribute.as_str())]));
        file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).unwrap();
        let image = scratch.0.join("1Cv8.1CD");
        let backup_path = ibcmd_filedb::backup_file(&scratch.0);
        for case in ["missing", "empty", "duplicate"] {
            if case == "duplicate" {
                stage_with_deleted(&scratch, source(&[]), &[&identity, &identity]);
            } else {
                stage(&scratch, source(&[]));
                if case == "missing" {
                    let mut db = FileDb::open(&scratch.0).unwrap();
                    let mut rows = db.config_rows("CONFIGSAVE").unwrap();
                    rows.retain(|row| row.file_name != "deleted");
                    drop(db);
                    open_for_write(&scratch.0)
                        .unwrap()
                        .replace("CONFIGSAVE", &rows)
                        .unwrap();
                }
            }
            let before = fs::read(&image).unwrap();
            let backup = fs::read(&backup_path).unwrap();
            let error = file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
                .unwrap_err();
            assert!(
                format!("{error:#}").contains("own field retirement"),
                "{profile:?} {case}: {error:#}"
            );
            assert_eq!(fs::read(&image).unwrap(), before);
            assert_eq!(fs::read(&backup_path).unwrap(), backup);
        }
        stage_with_deleted(&scratch, source(&[]), &[&identity]);
        let mut db = FileDb::open(&scratch.0).unwrap();
        let names = DbNames::parse_row(
            &db.config_rows("PARAMS")
                .unwrap()
                .into_iter()
                .find(|row| row.file_name == "DBNames")
                .unwrap()
                .binary,
        )
        .unwrap();
        drop(db);
        let number = names.number_of(&identity, "Fld").unwrap();
        let ghost = ibcmd_filedb::TableDefinition {
            name: "RETIREMENTCONTROL".into(),
            fields: vec![ibcmd_filedb::Field {
                name: format!("_FLD{number}RREF"),
                kind: FieldKind::Binary,
                nullable: false,
                length: 16,
                precision: 0,
                case_insensitive: false,
            }],
            indexes: vec![],
        };
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &ghost,
                rows: &[vec![Cell::Binary(vec![7; 16])]],
            }])
            .unwrap();
        let before = fs::read(&image).unwrap();
        let backup = fs::read(&backup_path).unwrap();
        let error =
            file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).unwrap_err();
        assert!(
            format!("{error:#}").contains("retiring field number"),
            "{profile:?}: {error:#}"
        );
        assert_eq!(fs::read(&image).unwrap(), before);
        assert_eq!(fs::read(&backup_path).unwrap(), backup);
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Drop { table: &ghost.name }])
            .unwrap();
        let result = file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
            .unwrap_or_else(|error| panic!("{profile:?} complete Document retirement: {error:#}"));
        assert_eq!(result.restructured_tables, 1);
    }
}

#[test]
fn retained_information_register_own_attributes_preserve_keys_and_values() {
    verify_retained_information_register_attributes(false);
}

#[test]
fn retained_information_register_own_reference_preserves_reference_and_keys() {
    verify_retained_information_register_attributes(true);
}

fn verify_retained_information_register_attributes(stable_reference: bool) {
    use crate::restructure::plan::NameAllocation;
    use ibcmd_restructure::brace::{Brace, parse_row_strict};
    use ibcmd_restructure::schema::information_register_layout as layout;
    const TARGETS: &[ReferenceTarget] =
        &[("InformationRegister", "InformationRegisters", "CovTemplate")];
    let resource_id = uuid::Uuid::from_u128(0x8170_4001).to_string();
    let stable_id = uuid::Uuid::from_u128(0x8170_4002).to_string();
    let extra_id = uuid::Uuid::from_u128(0x8170_4003).to_string();
    let member = |id: &str, name: &str| {
        ATTRIBUTE
            .replace("9ce70b7a-323a-4aee-b905-14c77f7acba5", id)
            .replace("StableText", name)
            .replace("<Use>ForItem</Use>", "")
            .replace(
                "</Properties>",
                "<BinaryDataStorageLocationUse>DontUse</BinaryDataStorageLocationUse></Properties>",
            )
    };
    let resource = member(&resource_id, "StoredResource")
        .replace("<Attribute ", "<Resource ")
        .replace("</Attribute>", "</Resource>");
    let stable = if stable_reference {
        named_reference_attribute("Catalog", "CovTemplate", "StableRegisterText", &stable_id)
            .replace("<Use>ForItem</Use>", "")
            .replace(
                "</Properties>",
                "<BinaryDataStorageLocationUse>DontUse</BinaryDataStorageLocationUse></Properties>",
            )
    } else {
        member(&stable_id, "StableRegisterText")
    };
    let extra = member(&extra_id, "NewRegisterText");
    for (profile, policy) in [
        (BootstrapProfile::Platform83, NameAllocation::AppendOnly),
        (
            BootstrapProfile::Platform85,
            NameAllocation::Platform85_1529,
        ),
    ] {
        let scratch = fixture();
        let source = |attributes: &str| {
            let members = format!("{resource}{attributes}");
            rows_with_owner_attributes(
                &scratch,
                profile,
                12,
                "",
                false,
                TARGETS,
                &[(layout::KIND, &members)],
            )
        };
        stage(&scratch, source(""));
        file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).unwrap();
        let catalog = stable_reference.then(|| seed_catalog_record(&scratch));
        let image = scratch.0.join("1Cv8.1CD");
        let backup = ibcmd_filedb::backup_file(&scratch.0);
        let inspect = |path: &std::path::Path| {
            let mut db = FileDb::open(path).unwrap();
            let params = db.config_rows("PARAMS").unwrap();
            let row = |name| &params.iter().find(|r| r.file_name == name).unwrap().binary;
            let names = DbNames::parse_row(row("DBNames")).unwrap();
            let register = names
                .entries
                .iter()
                .find(|entry| entry.kind == layout::TABLE_KIND)
                .unwrap();
            let table = format!("_{}{number}", layout::TABLE_KIND, number = register.number);
            let def = db.table(&table).unwrap().clone();
            let rows = db.rows(&table).unwrap();
            db.verify_table_indexes(&table).unwrap();
            let registry = crate::mssql_config_apply::si::parse(
                &crate::restructure::names::inflate(row(
                    crate::restructure::registry::REGISTRY_ROW,
                ))
                .unwrap(),
            )
            .unwrap();
            let model = crate::restructure::xdto::Model::open(
                &crate::restructure::names::inflate(row(
                    ibcmd_restructure::service_cache::rows::XDTO,
                ))
                .unwrap(),
            )
            .unwrap();
            (
                names,
                table,
                def,
                rows,
                registry,
                String::from_utf8(model.xml().to_vec()).unwrap(),
            )
        };
        let (pre_names, table, original, _, _, _) = inspect(&scratch.0);
        let register_id = &pre_names
            .entries
            .iter()
            .find(|entry| entry.kind == layout::TABLE_KIND)
            .unwrap()
            .uuid;
        let descriptor = source(&stable);
        let tree = parse_row_strict(
            &crate::restructure::names::inflate(&descriptor[register_id]).unwrap(),
        )
        .unwrap();
        use crate::restructure::object::RetainedInformationRegister;
        assert!(RetainedInformationRegister::parse(&tree).is_ok());
        // Exercise the retained planner's exact scope independently of the
        // initial-publication and generic S1 classifiers.
        for slot in [
            layout::PERIODICITY_SLOT,
            layout::WRITE_MODE_SLOT,
            layout::ENABLE_TOTALS_SLICE_FIRST_SLOT,
            layout::ENABLE_TOTALS_SLICE_LAST_SLOT,
            layout::DATA_HISTORY_SLOT,
        ] {
            let mut changed = tree.clone();
            changed.as_list_mut().unwrap()[1].as_list_mut().unwrap()[slot] = Brace::num(1);
            let error = RetainedInformationRegister::parse(&changed).unwrap_err();
            assert!(
                format!("{error:#}")
                    .contains("independent nonperiodic storage without history or totals")
            );
        }
        for class in [layout::FORM_CLASS, layout::COMMAND_CLASS] {
            let mut changed = tree.clone();
            let group = changed
                .as_list_mut()
                .unwrap()
                .iter_mut()
                .find_map(|node| {
                    let items = node.as_list_mut()?;
                    (items.first().and_then(Brace::as_atom) == Some(class)).then_some(items)
                })
                .unwrap();
            assert_eq!(group.len(), 2);
            group[1] = Brace::num(1);
            group.push(Brace::List(vec![]));
            let error = RetainedInformationRegister::parse(&changed).unwrap_err();
            assert!(format!("{error:#}").contains("separate unrepresented member collection"));
        }
        assert_eq!(original.fields.len(), 2);
        let rows = vec![
            vec![
                Cell::String("Key1".into()),
                Cell::String("Resource1".into()),
            ],
            vec![
                Cell::String("Key2".into()),
                Cell::String("Resource2".into()),
            ],
        ];
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Rows {
                table: &table,
                rows: &rows,
            }])
            .unwrap();
        // The first Attribute class does not follow the dimension in the registry,
        // although its field follows the dimension/resource in DBSchema.
        stage(&scratch, source(&stable));
        let before = fs::read(&image).unwrap();
        let report = file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
            .unwrap_or_else(|error| panic!("{profile:?}: first register attribute: {error:#}"));
        assert_eq!(report.restructured_tables, 1);
        assert_eq!(fs::read(&backup).unwrap(), before);
        let (names, _, def, mut stored, registry, xml) = inspect(&scratch.0);
        assert_eq!(def.indexes, original.indexes);
        assert_eq!(&def.fields[..2], &original.fields);
        assert!(
            pre_names
                .entries
                .iter()
                .all(|entry| names.entries.contains(entry))
        );
        assert_eq!(def.fields.len(), 3);
        let stable_number = names.number_of(&stable_id, "Fld").unwrap();
        let (default, retained) = if stable_reference {
            assert_eq!(def.fields[2].name, format!("_FLD{stable_number}RREF"));
            assert_eq!(def.fields[2].kind, FieldKind::Binary);
            assert_eq!(def.fields[2].length, 16);
            let (target_table, target_row) = catalog.as_ref().unwrap();
            let db = FileDb::open(&scratch.0).unwrap();
            let reference_position = db
                .table(target_table)
                .unwrap()
                .fields
                .iter()
                .position(|field| field.name == "_IDRREF")
                .unwrap();
            assert!(
                xml.contains(&crate::restructure::caches::xdto_types::reference_property(
                    "StableRegisterText",
                    "CatalogRef.CovTemplate",
                    false,
                ))
            );
            (
                Cell::Binary(vec![0; 16]),
                target_row[reference_position].clone(),
            )
        } else {
            assert_eq!(def.fields[2].name, format!("_FLD{stable_number}"));
            (Cell::String(String::new()), Cell::String("Retained".into()))
        };
        assert_eq!(stored.len(), rows.len());
        for (before, row) in rows.iter().zip(&mut stored) {
            assert_eq!(&row[..2], before);
            assert_eq!(row[2], default);
            row[2] = retained.clone();
        }
        let owner = names
            .entries
            .iter()
            .find(|entry| entry.kind == layout::TABLE_KIND)
            .unwrap();
        let owner_index = registry.index_of(&owner.uuid).unwrap();
        assert_eq!(
            registry
                .children(owner_index)
                .iter()
                .map(|i| registry.records[*i].name.as_str())
                .collect::<Vec<_>>(),
            ["StoredResource", "StableRegisterText", "CovDimension"]
        );
        assert_eq!(xml.matches("name=\"StableRegisterText\"").count(), 1);
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Rows {
                table: &table,
                rows: &stored,
            }])
            .unwrap();
        let combined = format!("{stable}{extra}");
        let invalid = combined.replace(
            "<Name>StableRegisterText</Name>",
            "<Name>ChangedText</Name>",
        );
        stage(&scratch, source(&invalid));
        let before = fs::read(&image).unwrap();
        let backup_before = fs::read(&backup).unwrap();
        assert!(file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).is_err());
        assert!(
            fs::read(&image).unwrap() == before,
            "refused register apply changed the data file"
        );
        assert!(
            fs::read(&backup).unwrap() == backup_before,
            "refused register apply changed the backup"
        );
        stage(&scratch, source(&combined));
        let mut drifted = ibcmd_filedb::TableDefinition {
            name: table.clone(),
            fields: def.fields.clone(),
            indexes: def.indexes.clone(),
        };
        let original_def = drifted.clone();
        assert!(drifted.indexes.pop().is_some());
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &drifted,
                rows: &stored,
            }])
            .unwrap();
        let before = fs::read(&image).unwrap();
        let backup_before = fs::read(&backup).unwrap();
        assert!(file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).is_err());
        assert!(
            fs::read(&image).unwrap() == before,
            "refused drifted register apply changed the data file"
        );
        assert!(
            fs::read(&backup).unwrap() == backup_before,
            "refused drifted register apply changed the backup"
        );
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &original_def,
                rows: &stored,
            }])
            .unwrap();
        file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).unwrap();
        let (names, _, def, mut after, _, _) = inspect(&scratch.0);
        let extra_number = names.number_of(&extra_id, "Fld").unwrap();
        assert_eq!(names.number_of(&stable_id, "Fld"), Some(stable_number));
        assert_eq!(def.fields[3].name, format!("_FLD{extra_number}"));
        assert_eq!(after.len(), stored.len());
        for (row, prior) in after.iter_mut().zip(&stored) {
            assert_eq!(&row[..3], prior);
            assert_eq!(row[3], Cell::String(String::new()));
            row[3] = Cell::String("Discarded".into());
        }
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Rows {
                table: &table,
                rows: &after,
            }])
            .unwrap();
        stage(&scratch, source(&stable));
        let before = fs::read(&image).unwrap();
        let backup_before = fs::read(&backup).unwrap();
        assert!(file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).is_err());
        assert!(
            fs::read(&image).unwrap() == before,
            "missing retirement marker changed the data file"
        );
        assert!(
            fs::read(&backup).unwrap() == backup_before,
            "missing retirement marker changed the backup"
        );
        stage_with_deleted(&scratch, source(&stable), &[&extra_id]);
        let before = fs::read(&image).unwrap();
        file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).unwrap();
        assert!(
            fs::read(&backup).unwrap() == before,
            "register retirement did not keep its exact preimage"
        );
        let (names, _, def, final_rows, registry, xml) = inspect(&scratch.0);
        assert_eq!(final_rows, stored);
        assert_eq!(def.fields, original_def.fields);
        assert_eq!(def.indexes, original_def.indexes);
        assert_eq!(names.number_of(&extra_id, "Fld"), Some(extra_number));
        assert!(registry.index_of(&extra_id).is_none());
        assert!(!xml.contains("name=\"NewRegisterText\""));

        // The actual backup contains the populated pre-deletion table and its
        // pending stage. Restore it only to a disposable copy and reapply
        // that original stage, checking the entire derived register state.
        let restored = scratch.0.join("restored-register-preimage");
        fs::create_dir(&restored).unwrap();
        fs::copy(&backup, restored.join("1Cv8.1CD")).unwrap();
        assert_eq!(fs::read(restored.join("1Cv8.1CD")).unwrap(), before);
        let (_, _, _, restored_before_rows, _, _) = inspect(&restored);
        assert_eq!(restored_before_rows, after);
        let restored_result =
            file_apply::apply_with_name_allocation(&restored, Some(profile), policy)
                .unwrap_or_else(|error| {
                    panic!("{profile:?} restored register retirement: {error:#}")
                });
        assert_eq!(restored_result.restructured_tables, 1);
        let (
            restored_names,
            restored_table,
            restored_def,
            restored_rows,
            restored_registry,
            restored_xml,
        ) = inspect(&restored);
        assert_eq!(restored_names, names);
        assert_eq!(restored_table, table);
        assert_eq!(restored_def.name, def.name);
        assert_eq!(restored_def.fields, def.fields);
        assert_eq!(restored_def.indexes, def.indexes);
        assert_eq!(restored_rows, final_rows);
        assert_eq!(restored_registry.classes, registry.classes);
        assert_eq!(restored_registry.records, registry.records);
        assert_eq!(restored_xml, xml);
        let read_registry = |path: &std::path::Path| {
            let mut db = FileDb::open(path).unwrap();
            let rows = db.config_rows("PARAMS").unwrap();
            crate::restructure::names::inflate(
                &rows
                    .iter()
                    .find(|row| row.file_name == crate::restructure::registry::REGISTRY_ROW)
                    .unwrap()
                    .binary,
            )
            .unwrap()
        };
        assert_eq!(read_registry(&restored), read_registry(&scratch.0));
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&restored)).unwrap(),
            before
        );
        assert!(
            FileDb::open(&restored)
                .unwrap()
                .config_rows("CONFIGSAVE")
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            file_apply::apply_with_name_allocation(&restored, Some(profile), policy)
                .unwrap()
                .restructured_tables,
            0
        );
        assert_eq!(inspect(&restored).3, final_rows);

        stage(&scratch, source(&stable));
        assert_eq!(
            file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
                .unwrap()
                .restructured_tables,
            0
        );
        assert_eq!(inspect(&scratch.0).3, final_rows);
        if policy == NameAllocation::AppendOnly {
            // Unlike the exact 1529 historical namespace, 27 retains the
            // retired allocation forever and allocates the next field above
            // the published maximum before atomically rebuilding the table.
            let new_id = uuid::Uuid::from_u128(0x8170_4004).to_string();
            let new = member(&new_id, "AfterRetirement");
            stage(&scratch, source(&combined));
            let before = fs::read(&image).unwrap();
            let backup_before = fs::read(&backup).unwrap();
            let error = file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
                .unwrap_err();
            assert!(format!("{error:#}").contains("in DBNames already"));
            assert_eq!(fs::read(&image).unwrap(), before);
            assert_eq!(fs::read(&backup).unwrap(), backup_before);
            stage(&scratch, source(&format!("{stable}{new}")));
            let before = fs::read(&image).unwrap();
            let result = file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
                .unwrap_or_else(|error| panic!("27 append after register retirement: {error:#}"));
            assert_eq!(result.restructured_tables, 1);
            assert_eq!(fs::read(&backup).unwrap(), before);
            let (next, _, next_def, next_rows, reg, xml) = inspect(&scratch.0);
            let number = next.number_of(&new_id, "Fld").unwrap();
            assert_eq!(number, names.max + 1);
            assert_eq!(next.max, number);
            assert_eq!(next.number_of(&extra_id, "Fld"), Some(extra_number));
            assert!(
                names
                    .entries
                    .iter()
                    .all(|entry| next.entries.contains(entry))
            );
            assert_eq!(&next_def.fields[..3], &def.fields);
            assert_eq!(next_def.fields[3].name, format!("_FLD{number}"));
            assert_eq!(next_def.indexes, original.indexes);
            assert_eq!(next_rows.len(), final_rows.len());
            for (prior, row) in final_rows.iter().zip(&next_rows) {
                assert_eq!(&row[..3], prior);
                assert_eq!(row[3], Cell::String(String::new()));
            }
            assert!(reg.index_of(&extra_id).is_none());
            assert!(reg.index_of(&new_id).is_some());
            assert!(!xml.contains("name=\"NewRegisterText\""));
            assert_eq!(xml.matches("name=\"AfterRetirement\"").count(), 1);
            stage(&scratch, source(&format!("{stable}{new}")));
            assert_eq!(
                file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
                    .unwrap()
                    .restructured_tables,
                0
            );
            assert_eq!(inspect(&scratch.0).3, next_rows);
        } else {
            let new_id = uuid::Uuid::from_u128(0x8170_4004).to_string();
            let new = member(&new_id, "AfterRetirement");
            stage(&scratch, source(&format!("{stable}{new}")));
            let before = fs::read(&image).unwrap();
            let backup_before = fs::read(&backup).unwrap();
            let error = file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
                .unwrap_err();
            assert!(
                format!("{error:#}")
                    .contains("register historical name lifetime requires independent measurement")
            );
            assert!(
                fs::read(&image).unwrap() == before,
                "refused historical register apply changed the data file"
            );
            assert!(
                fs::read(&backup).unwrap() == backup_before,
                "refused historical register apply changed the backup"
            );
        }
        if let Some((target_table, target_row)) = catalog {
            let mut db = FileDb::open(&scratch.0).unwrap();
            assert_eq!(db.rows(&target_table).unwrap(), vec![target_row]);
            db.verify_table_indexes(&target_table).unwrap();
        }
    }
}

#[test]
fn unrelated_catalog_own_field_keeps_existing_register_ledger_admission() {
    use crate::restructure::plan::NameAllocation;
    const TARGETS: &[ReferenceTarget] =
        &[("InformationRegister", "InformationRegisters", "CovTemplate")];
    let attribute = ATTRIBUTE
        .replace(
            "9ce70b7a-323a-4aee-b905-14c77f7acba5",
            &uuid::Uuid::from_u128(0x8170_4005).to_string(),
        )
        .replace("StableText", "IndependentCatalogText");
    for (profile, policy) in [
        (BootstrapProfile::Platform83, NameAllocation::AppendOnly),
        (
            BootstrapProfile::Platform85,
            NameAllocation::Platform85_1529,
        ),
    ] {
        let scratch = fixture();
        let source =
            |extra: &str| rows_with_reference_targets(&scratch, profile, 12, extra, false, TARGETS);
        stage(&scratch, source(""));
        file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).unwrap();
        let image = scratch.0.join("1Cv8.1CD");
        let backup = ibcmd_filedb::backup_file(&scratch.0);
        stage(&scratch, source(&attribute));
        let before = fs::read(&image).unwrap();
        let backup_before = fs::read(&backup).unwrap();
        let applied = file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy);
        if policy == NameAllocation::Platform85_1529 {
            // Before independent-register admission this non-reference
            // table was unbound in the 1529 reference-owner ledger. Do not
            // grant new cross-family allocation authority implicitly.
            let error = applied.unwrap_err();
            let error = format!("{error:#}");
            assert!(
                error.contains("unbound application allocation")
                    || error.contains("historical DBNames identity still belongs to the active or staged metadata graph"),
                "unexpected refusal: {error}"
            );
            assert_eq!(fs::read(&image).unwrap(), before);
            assert_eq!(fs::read(&backup).unwrap(), backup_before);
        } else {
            assert_eq!(applied.unwrap().restructured_tables, 1);
        }
    }
}

#[test]
fn retained_chart_process_task_own_fields_preserve_populated_tables() {
    use crate::restructure::plan::NameAllocation;
    let owners = [
        ("ChartOfCharacteristicTypes", "Chrc"),
        ("ChartOfAccounts", "Acc"),
        ("ChartOfCalculationTypes", "CKinds"),
        ("BusinessProcess", "BPr"),
        ("Task", "Task"),
    ];
    let targets = &EXTRA_REFERENCE_TARGETS[2..7];
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let scratch = fixture();
        let make_rows = |attributes: &[(&str, &str)]| {
            rows_with_owner_attributes_and_action_period(
                &scratch, profile, 12, "", false, targets, attributes, true,
            )
        };
        let policy = if profile == BootstrapProfile::Platform85 {
            NameAllocation::Platform85_1529
        } else {
            NameAllocation::AppendOnly
        };
        stage(&scratch, make_rows(&[]));
        file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).unwrap();
        let mut db = FileDb::open(&scratch.0).unwrap();
        let names = DbNames::parse_row(
            &db.config_rows("PARAMS")
                .unwrap()
                .into_iter()
                .find(|row| row.file_name == "DBNames")
                .unwrap()
                .binary,
        )
        .unwrap();
        let mut table_names = Vec::new();
        for (_, kind) in owners {
            table_names.push(format!(
                "_{kind}{}",
                names
                    .entries
                    .iter()
                    .find(|entry| entry.kind == kind)
                    .unwrap()
                    .number
            ));
        }
        // Also preserve populated standard sub-relations and the independent
        // route-point relation during the main-table membership transition.
        let calc_prefix = format!("{}_", table_names[2]).to_ascii_lowercase();
        let points = format!(
            "_BPrPoints{}",
            names
                .entries
                .iter()
                .find(|entry| entry.kind == "BPrPoints")
                .unwrap()
                .number
        );
        let displacement = format!(
            "_CKindsDN{}",
            names
                .entries
                .iter()
                .find(|entry| entry.kind == "CKindsDN")
                .unwrap()
                .number
        );
        table_names.extend(
            db.tables()
                .filter(|table| table.name.to_ascii_lowercase().starts_with(&calc_prefix))
                .map(|table| table.name.clone()),
        );
        assert!(
            table_names.len() > owners.len(),
            "missing calculation standard subtable"
        );
        table_names.push(points);
        table_names.push(displacement);
        let mut tables = Vec::new();
        for table in table_names {
            let def = db.table(&table).unwrap().clone();
            let row = def
                .fields
                .iter()
                .map(|field| match field.kind {
                    FieldKind::Binary => {
                        Cell::Binary(vec![
                            if field.name.ends_with("IDRREF") { 7 } else { 0 };
                            field.length as usize
                        ])
                    }
                    FieldKind::RowVersion => Cell::RowVersion([0; 16]),
                    FieldKind::Bool => Cell::Bool(false),
                    FieldKind::Numeric => Cell::Number("0".into()),
                    FieldKind::VarString | FieldKind::FixedString => Cell::String("123".into()),
                    FieldKind::DateTime => Cell::DateTime(Timestamp([0; 7])),
                    FieldKind::Image => Cell::Binary(Vec::new()),
                    FieldKind::Text => Cell::String(String::new()),
                })
                .collect::<Vec<_>>();
            tables.push((table, def, vec![row]));
        }
        drop(db);
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(
                &tables
                    .iter()
                    .map(|(table, _, rows)| Mutation::Rows { table, rows })
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        let ids = (0..owners.len())
            .map(|n| uuid::Uuid::from_u128(0x8750_3101 + n as u128).to_string())
            .collect::<Vec<_>>();
        let attributes = owners
            .iter()
            .zip(&ids)
            .map(|((kind, _), id)| {
                let attr =
                    named_reference_attribute("Catalog", "CovTemplate", "OwnerReference", id);
                if *kind == "ChartOfCharacteristicTypes" {
                    attr
                } else {
                    attr.replace("<Use>ForItem</Use>", "")
                }
            })
            .collect::<Vec<_>>();
        if profile == BootstrapProfile::Platform83 {
            // The independent incremental creation allocator has not been
            // measured together with a retained physical-family member edit.
            stage(
                &scratch,
                rows_with_owner_attributes_and_action_period(
                    &scratch,
                    profile,
                    12,
                    "",
                    true,
                    targets,
                    &[(owners[0].0, attributes[0].as_str())],
                    true,
                ),
            );
            let unchanged = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
            assert!(
                file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).is_err()
            );
            assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), unchanged);
        }
        // The task's inverse route-point allocation may refer to a real,
        // unchanged companion. An altered actual definition must be rejected
        // even if the untouched logical DBSchema still looks canonical.
        let (point_name, point, point_rows) = tables
            .iter()
            .find(|(name, _, _)| name.to_ascii_lowercase().starts_with("_bprpoints"))
            .unwrap();
        let original_point = ibcmd_filedb::TableDefinition {
            name: point_name.clone(),
            fields: point.fields.clone(),
            indexes: point.indexes.clone(),
        };
        let mut drifted_point = original_point.clone();
        assert!(drifted_point.indexes.pop().is_some());
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &drifted_point,
                rows: point_rows,
            }])
            .unwrap();
        stage(
            &scratch,
            make_rows(&[(owners[4].0, attributes[4].as_str())]),
        );
        let unchanged = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        assert!(file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).is_err());
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), unchanged);
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Define {
                definition: &original_point,
                rows: point_rows,
            }])
            .unwrap();
        // One retained owner per cycle: every physical family must work
        // independently, including preservation of the untouched four.
        let verify = |count: usize, retired: bool| {
            let mut db = FileDb::open(&scratch.0).unwrap();
            let params = db.config_rows("PARAMS").unwrap();
            let row = |name| &params.iter().find(|r| r.file_name == name).unwrap().binary;
            let names = DbNames::parse_row(row("DBNames")).unwrap();
            let registry = crate::mssql_config_apply::si::parse(
                &crate::restructure::names::inflate(row(
                    crate::restructure::registry::REGISTRY_ROW,
                ))
                .unwrap(),
            )
            .unwrap();
            let xdto = crate::restructure::xdto::Model::open(
                &crate::restructure::names::inflate(row(
                    ibcmd_restructure::service_cache::rows::XDTO,
                ))
                .unwrap(),
            )
            .unwrap();
            let xml = std::str::from_utf8(xdto.xml()).unwrap();
            assert_eq!(xml.matches("name=\"OwnerReference\"").count(), count);
            for (index, (table, original, rows)) in tables.iter().enumerate() {
                let actual = db.table(table).unwrap().clone();
                let stored = db.rows(table).unwrap();
                assert_eq!(stored.len(), rows.len());
                for (before, after) in rows.iter().zip(&stored) {
                    for (field, cell) in original.fields.iter().zip(before) {
                        if field.kind != FieldKind::RowVersion {
                            let at = actual
                                .fields
                                .iter()
                                .position(|next| next.name == field.name)
                                .unwrap();
                            assert_eq!(&after[at], cell, "{table}/{}", field.name);
                        }
                    }
                }
                db.verify_table_indexes(table).unwrap();
                assert_eq!(actual.indexes, original.indexes, "{table}");
                let Some(id) = ids.get(index) else {
                    assert_eq!(actual.fields, original.fields, "unchanged relation {table}");
                    continue;
                };
                if index < count {
                    let number = names.number_of(id, "Fld").unwrap();
                    let field = format!("_FLD{number}RREF");
                    let at = actual.fields.iter().position(|f| f.name == field).unwrap();
                    assert_eq!(stored[0][at], Cell::Binary(vec![0; 16]));
                    let record = &registry.records[registry.index_of(id).unwrap()];
                    assert_eq!(
                        record.parent,
                        names
                            .entries
                            .iter()
                            .find(|entry| entry.kind == owners[index].1)
                            .unwrap()
                            .uuid
                    );
                } else {
                    assert_eq!(retired, names.number_of(id, "Fld").is_some());
                    assert!(registry.index_of(id).is_none());
                    assert_eq!(actual.fields, original.fields);
                }
            }
            names
        };
        let mut ledger = names;
        for count in 1..=owners.len() {
            let members = owners
                .iter()
                .zip(&attributes)
                .take(count)
                .map(|((kind, _), attr)| (*kind, attr.as_str()))
                .collect::<Vec<_>>();
            stage(&scratch, make_rows(&members));
            let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
            file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
                .unwrap_or_else(|err| {
                    panic!("{profile:?}, owner {}: {err:#}", owners[count - 1].0)
                });
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
                before
            );
            let names = verify(count, false);
            let occupied = ledger
                .entries
                .iter()
                .map(|entry| entry.number)
                .collect::<std::collections::BTreeSet<_>>();
            let expected = if policy == NameAllocation::Platform85_1529 {
                (1..=ledger.max)
                    .find(|n| !occupied.contains(n))
                    .unwrap_or(ledger.max + 1)
            } else {
                ledger.max + 1
            };
            assert_eq!(names.number_of(&ids[count - 1], "Fld"), Some(expected));
            assert!(
                ledger
                    .entries
                    .iter()
                    .all(|entry| names.entries.contains(entry))
            );
            ledger = names;
        }
        // An indexed field is not part of this measured direct transition.
        let invalid = attributes[0].replace(
            "<Indexing>DontIndex</Indexing>",
            "<Indexing>Index</Indexing>",
        );
        let members = owners
            .iter()
            .zip(&attributes)
            .map(|((kind, _), attr)| (*kind, attr.as_str()))
            .collect::<Vec<_>>();
        let mut invalid_members = members.clone();
        invalid_members[0].1 = &invalid;
        stage(&scratch, make_rows(&invalid_members));
        let unchanged = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        assert!(file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).is_err());
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), unchanged);

        // A same-owner subsequent rebuild must copy an existing nonempty
        // own field, not simply preserve the standard columns and create an
        // empty new field. Exercise addition and inverse on the retained Task.
        let task = owners.len() - 1;
        let table = &tables[task].0;
        let first_number = ledger.number_of(&ids[task], "Fld").unwrap();
        let first_field = format!("_FLD{first_number}RREF");
        let mut db = FileDb::open(&scratch.0).unwrap();
        let prior = db.table(table).unwrap().clone();
        let first_position = prior
            .fields
            .iter()
            .position(|f| f.name == first_field)
            .unwrap();
        let mut rows = db.rows(table).unwrap();
        rows[0][first_position] = Cell::Binary(vec![17; 16]);
        drop(db);
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Rows { table, rows: &rows }])
            .unwrap();
        let extra_id = uuid::Uuid::from_u128(0x8750_31ff).to_string();
        let extra = named_reference_attribute(
            "Catalog",
            "CovTemplate",
            "RetainedSecondReference",
            &extra_id,
        )
        .replace("<Use>ForItem</Use>", "");
        let combined = format!("{}{}", attributes[task], extra);
        let mut two_fields = members.clone();
        two_fields[task].1 = &combined;
        stage(&scratch, make_rows(&two_fields));
        file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).unwrap();
        let mut db = FileDb::open(&scratch.0).unwrap();
        let names = DbNames::parse_row(
            &db.config_rows("PARAMS")
                .unwrap()
                .into_iter()
                .find(|row| row.file_name == "DBNames")
                .unwrap()
                .binary,
        )
        .unwrap();
        assert_eq!(names.number_of(&ids[task], "Fld"), Some(first_number));
        let extra_field = format!("_FLD{}RREF", names.number_of(&extra_id, "Fld").unwrap());
        let actual = db.table(table).unwrap().clone();
        assert_eq!(actual.fields[first_position], prior.fields[first_position]);
        let extra_position = actual
            .fields
            .iter()
            .position(|f| f.name == extra_field)
            .unwrap();
        let rows = db.rows(table).unwrap();
        assert_eq!(rows[0][first_position], Cell::Binary(vec![17; 16]));
        assert_eq!(rows[0][extra_position], Cell::Binary(vec![0; 16]));
        db.verify_table_indexes(table).unwrap();
        drop(db);
        stage_with_deleted(&scratch, make_rows(&members), &[&extra_id]);
        file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).unwrap();
        let mut db = FileDb::open(&scratch.0).unwrap();
        assert_eq!(db.table(table).unwrap().fields, prior.fields);
        assert_eq!(db.table(table).unwrap().indexes, prior.indexes);
        let mut rows = db.rows(table).unwrap();
        assert_eq!(rows[0][first_position], Cell::Binary(vec![17; 16]));
        db.verify_table_indexes(table).unwrap();
        // Subsequent shared validation expects all remaining own fields at
        // their original empty default; restore only the synthetic cell.
        rows[0][first_position] = Cell::Binary(vec![0; 16]);
        drop(db);
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Rows { table, rows: &rows }])
            .unwrap();
        ledger = names;
        assert_eq!(verify(owners.len(), true), ledger);

        for count in (0..owners.len()).rev() {
            let mut db = FileDb::open(&scratch.0).unwrap();
            let table = &tables[count].0;
            let field = format!("_FLD{}RREF", ledger.number_of(&ids[count], "Fld").unwrap());
            let at = db
                .table(table)
                .unwrap()
                .fields
                .iter()
                .position(|f| f.name == field)
                .unwrap();
            let mut rows = db.rows(table).unwrap();
            rows[0][at] = Cell::Binary(vec![9; 16]);
            drop(db);
            open_for_write(&scratch.0)
                .unwrap()
                .mutate(&[Mutation::Rows { table, rows: &rows }])
                .unwrap();
            stage_with_deleted(
                &scratch,
                make_rows(&members[..count]),
                &[ids[count].as_str()],
            );
            file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
                .unwrap_or_else(|err| panic!("{profile:?}, retiring {}: {err:#}", owners[count].0));
            assert_eq!(verify(count, true), ledger);
            assert!(
                file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
                    .unwrap()
                    .nothing_to_apply
            );
        }
    }
}

fn verify_populated_document_and_exchange_plan_fields(verify_removal: bool) {
    use crate::restructure::plan::NameAllocation;
    let targets = EXTRA_REFERENCE_TARGETS
        .iter()
        .copied()
        .filter(|(kind, _, _)| *kind == "Document" || *kind == "ExchangePlan")
        .collect::<Vec<_>>();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let scratch = fixture();
        let policy = if profile == BootstrapProfile::Platform85 {
            NameAllocation::Platform85_1529
        } else {
            NameAllocation::AppendOnly
        };
        stage(
            &scratch,
            rows_with_owner_attributes(&scratch, profile, 12, "", false, &targets, &[]),
        );
        file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).unwrap();
        let mut db = FileDb::open(&scratch.0).unwrap();
        let names = DbNames::parse_row(
            &db.config_rows("PARAMS")
                .unwrap()
                .into_iter()
                .find(|row| row.file_name == "DBNames")
                .unwrap()
                .binary,
        )
        .unwrap();
        let doc = format!(
            "_Document{}",
            names
                .entries
                .iter()
                .find(|e| e.kind == "Document")
                .unwrap()
                .number
        );
        let node = format!(
            "_Node{}",
            names
                .entries
                .iter()
                .find(|e| e.kind == "Node")
                .unwrap()
                .number
        );
        let definition = db.table(&doc).unwrap().clone();
        let row = definition
            .fields
            .iter()
            .map(|field| match field.kind {
                FieldKind::Binary => Cell::Binary(vec![
                    if field.name == "_IDRREF" { 7 } else { 0 };
                    field.length as usize
                ]),
                FieldKind::RowVersion => Cell::RowVersion([0; 16]),
                FieldKind::Bool => Cell::Bool(false),
                FieldKind::Numeric => Cell::Number("0".into()),
                FieldKind::VarString | FieldKind::FixedString => Cell::String("123".into()),
                FieldKind::DateTime => Cell::DateTime(Timestamp([0; 7])),
                FieldKind::Image => Cell::Binary(Vec::new()),
                FieldKind::Text => Cell::String(String::new()),
            })
            .collect::<Vec<_>>();
        drop(db);
        open_for_write(&scratch.0)
            .unwrap()
            .mutate(&[Mutation::Rows {
                table: &doc,
                rows: &[row],
            }])
            .unwrap();
        let mut db = FileDb::open(&scratch.0).unwrap();
        let old = [&doc, &node]
            .iter()
            .map(|name| (db.table(name).unwrap().clone(), db.rows(name).unwrap()))
            .collect::<Vec<_>>();
        assert!(old.iter().all(|(_, rows)| !rows.is_empty()));
        drop(db);
        let ids = [
            uuid::Uuid::from_u128(0x8750_2101).to_string(),
            uuid::Uuid::from_u128(0x8750_2102).to_string(),
        ];
        let attributes = ids
            .iter()
            .zip(["DocumentRefField", "NodeRefField"])
            .map(|(id, name)| {
                named_reference_attribute("Catalog", "CovTemplate", name, id)
                    .replace("<Use>ForItem</Use>", "")
            })
            .collect::<Vec<_>>();
        stage(
            &scratch,
            rows_with_owner_attributes(
                &scratch,
                profile,
                12,
                "",
                false,
                &targets,
                &[
                    ("Document", &attributes[0]),
                    ("ExchangePlan", &attributes[1]),
                ],
            ),
        );
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let report = file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
            .unwrap_or_else(|error| panic!("{profile:?}: {error:#}"));
        assert_eq!(report.restructured_tables, 2);
        let mut db = FileDb::open(&scratch.0).unwrap();
        let names_after = DbNames::parse_row(
            &db.config_rows("PARAMS")
                .unwrap()
                .into_iter()
                .find(|row| row.file_name == "DBNames")
                .unwrap()
                .binary,
        )
        .unwrap();
        assert!(
            names
                .entries
                .iter()
                .all(|entry| names_after.entries.contains(entry))
        );
        let occupied = names
            .entries
            .iter()
            .map(|e| e.number)
            .collect::<std::collections::BTreeSet<_>>();
        let mut expected = if policy == NameAllocation::Platform85_1529 {
            (1..=names.max)
                .filter(|n| !occupied.contains(n))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        expected.extend(names.max + 1..=names.max + 2);
        assert_eq!(names_after.number_of(&ids[1], "Fld"), Some(expected[0]));
        assert_eq!(names_after.number_of(&ids[0], "Fld"), Some(expected[1]));
        let params = db.config_rows("PARAMS").unwrap();
        let plain = |name: &str| {
            crate::restructure::names::inflate(
                &params.iter().find(|r| r.file_name == name).unwrap().binary,
            )
            .unwrap()
        };
        let registry = crate::mssql_config_apply::si::parse(&plain(
            crate::restructure::registry::REGISTRY_ROW,
        ))
        .unwrap();
        let model = crate::restructure::xdto::Model::open(&plain(
            ibcmd_restructure::service_cache::rows::XDTO,
        ))
        .unwrap();
        let xml = std::str::from_utf8(model.xml()).unwrap();
        for (id, owner, name) in [
            (&ids[0], "Document", "DocumentRefField"),
            (&ids[1], "Node", "NodeRefField"),
        ] {
            let record = &registry.records[registry.index_of(id).unwrap()];
            assert_eq!(
                record.parent,
                names
                    .entries
                    .iter()
                    .find(|entry| entry.kind == owner)
                    .unwrap()
                    .uuid
            );
            assert_eq!(record.name, name);
            assert!(
                xml.contains(&crate::restructure::caches::xdto_types::reference_property(
                    name,
                    "CatalogRef.CovTemplate",
                    false
                ))
            );
        }
        for ((prior, rows), id) in old.iter().zip(&ids) {
            let actual = db.table(&prior.name).unwrap().clone();
            let current = db.rows(&prior.name).unwrap();
            assert_eq!(current.len(), rows.len());
            let field = format!("_FLD{}RREF", names_after.number_of(id, "Fld").unwrap());
            let pos = actual.fields.iter().position(|f| f.name == field).unwrap();
            assert_eq!(actual.fields[pos].length, 16);
            for (before, after) in rows.iter().zip(&current) {
                for (f, cell) in prior.fields.iter().zip(before) {
                    if f.kind != FieldKind::RowVersion {
                        let p = actual
                            .fields
                            .iter()
                            .position(|next| next.name == f.name)
                            .unwrap();
                        assert_eq!(&after[p], cell, "{} {}", prior.name, f.name);
                    }
                }
                assert_eq!(after[pos], Cell::Binary(vec![0; 16]));
            }
            db.verify_table_indexes(&prior.name).unwrap();
        }
        drop(db);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            before
        );
        let applied = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        assert!(
            file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
                .unwrap()
                .nothing_to_apply
        );
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), applied);

        if !verify_removal {
            continue;
        }
        // Do not remove only empty columns: give each retired field a real
        // reference value, then verify all original cells and indexes survive.
        let mut db = FileDb::open(&scratch.0).unwrap();
        let populated = old
            .iter()
            .zip(&ids)
            .map(|((prior, _), id)| {
                let field = format!("_FLD{}RREF", names_after.number_of(id, "Fld").unwrap());
                let position = db
                    .table(&prior.name)
                    .unwrap()
                    .fields
                    .iter()
                    .position(|f| f.name == field)
                    .unwrap();
                let mut rows = db.rows(&prior.name).unwrap();
                for row in &mut rows {
                    row[position] = Cell::Binary(vec![9; 16]);
                }
                (prior.name.clone(), rows)
            })
            .collect::<Vec<_>>();
        drop(db);
        let writes = populated
            .iter()
            .map(|(name, rows)| Mutation::Rows { table: name, rows })
            .collect::<Vec<_>>();
        open_for_write(&scratch.0).unwrap().mutate(&writes).unwrap();
        stage_with_deleted(
            &scratch,
            rows_with_owner_attributes(&scratch, profile, 12, "", false, &targets, &[]),
            &[ids[0].as_str(), ids[1].as_str()],
        );
        let before_removal = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let removed = file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
            .unwrap_or_else(|error| panic!("{profile:?} own field retirement: {error:#}"));
        assert_eq!(removed.restructured_tables, 2);
        let mut db = FileDb::open(&scratch.0).unwrap();
        let params = db.config_rows("PARAMS").unwrap();
        let retired_names = DbNames::parse_row(
            &params
                .iter()
                .find(|r| r.file_name == "DBNames")
                .unwrap()
                .binary,
        )
        .unwrap();
        assert_eq!(
            retired_names, names_after,
            "the deletion apply must retain historical numbers"
        );
        let plain = |name: &str| {
            crate::restructure::names::inflate(
                &params.iter().find(|r| r.file_name == name).unwrap().binary,
            )
            .unwrap()
        };
        let registry = crate::mssql_config_apply::si::parse(&plain(
            crate::restructure::registry::REGISTRY_ROW,
        ))
        .unwrap();
        let model = crate::restructure::xdto::Model::open(&plain(
            ibcmd_restructure::service_cache::rows::XDTO,
        ))
        .unwrap();
        let xml = std::str::from_utf8(model.xml()).unwrap();
        for (id, name) in ids.iter().zip(["DocumentRefField", "NodeRefField"]) {
            assert!(registry.index_of(id).is_none());
            assert!(
                !xml.contains(&crate::restructure::caches::xdto_types::reference_property(
                    name,
                    "CatalogRef.CovTemplate",
                    false
                ))
            );
        }
        for (prior, rows) in &old {
            let actual = db.table(&prior.name).unwrap().clone();
            assert_eq!(actual.fields, prior.fields);
            let current = db.rows(&prior.name).unwrap();
            assert_eq!(current.len(), rows.len());
            for (before, after) in rows.iter().zip(&current) {
                for (field, (before, after)) in prior.fields.iter().zip(before.iter().zip(after)) {
                    if field.kind != FieldKind::RowVersion {
                        assert_eq!(before, after, "{} {}", prior.name, field.name);
                    }
                }
            }
            db.verify_table_indexes(&prior.name).unwrap();
        }
        drop(db);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            before_removal
        );
        let applied = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        assert!(
            file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
                .unwrap()
                .nothing_to_apply
        );
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), applied);
    }
}

#[test]
fn retained_exchange_owner_attributes_reject_mixed_identity_or_shape_changes() {
    use crate::restructure::{
        caches::slots::{RecordMap, owner_record},
        plan::NameAllocation,
    };
    use ibcmd_restructure::service_cache::EXCHANGE_PLAN_KIND;
    let targets = &EXTRA_REFERENCE_TARGETS[EXTRA_REFERENCE_TARGETS.len() - 1..];
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for property in ["ThisNode", "CodeLength", "DistributedInfoBase"] {
            let scratch = fixture();
            let policy = if profile == BootstrapProfile::Platform85 {
                NameAllocation::Platform85_1529
            } else {
                NameAllocation::AppendOnly
            };
            stage(
                &scratch,
                rows_with_owner_attributes(&scratch, profile, 12, "", false, targets, &[]),
            );
            file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy).unwrap();
            let mut db = FileDb::open(&scratch.0).unwrap();
            let names = DbNames::parse_row(
                &db.config_rows("PARAMS")
                    .unwrap()
                    .into_iter()
                    .find(|r| r.file_name == "DBNames")
                    .unwrap()
                    .binary,
            )
            .unwrap();
            drop(db);
            let owner = names
                .entries
                .iter()
                .find(|e| e.kind == "Node")
                .unwrap()
                .uuid
                .clone();
            let attr = named_reference_attribute("Catalog", "CovTemplate", "RefNode", REFERENCE_ID)
                .replace("<Use>ForItem</Use>", "");
            let mut rows = rows_with_owner_attributes(
                &scratch,
                profile,
                12,
                "",
                false,
                targets,
                &[("ExchangePlan", &attr)],
            );
            let mut tree = crate::restructure::plan::row_bytes(rows.get(&owner).unwrap());
            let mut raw = ibcmd_restructure::brace::parse_row(&tree).unwrap();
            let (_, tag) = owner_record(&raw).unwrap();
            let map = RecordMap::new(EXCHANGE_PLAN_KIND, tag).unwrap();
            let position = map.names[property];
            let slot = &mut raw.as_list_mut().unwrap()[1].as_list_mut().unwrap()[position];
            *slot = match property {
                "ThisNode" => ibcmd_restructure::brace::Brace::atom(
                    uuid::Uuid::from_u128(0x8750_2600).to_string(),
                ),
                "CodeLength" => ibcmd_restructure::brace::Brace::num(11),
                "DistributedInfoBase" => ibcmd_restructure::brace::Brace::num(1),
                _ => unreachable!(),
            };
            tree = ibcmd_restructure::brace::serialize_row(&raw);
            rows.insert(owner, deflate(&tree).unwrap());
            stage(&scratch, rows);
            let path = scratch.0.join("1Cv8.1CD");
            let before = fs::read(&path).unwrap();
            let backup = fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap();
            let error = file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
                .unwrap_err();
            assert!(
                format!("{error:#}").contains("ExchangePlan"),
                "{profile:?} {property}: {error:#}"
            );
            assert_eq!(fs::read(&path).unwrap(), before);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
                backup
            );
        }
    }
}

#[test]
fn exact_1529_reference_ledger_refuses_unknown_holes_and_unbound_allocations() {
    use crate::restructure::plan::NameAllocation;
    let profile = BootstrapProfile::Platform85;
    for drift in ["unknown-tail", "stale-field", "missing-unrelated-table"] {
        let scratch = fixture();
        stage(
            &scratch,
            rows_with_reference_targets(&scratch, profile, 12, "", false, EXTRA_REFERENCE_TARGETS),
        );
        file_apply::apply(&scratch.0, Some(profile)).unwrap();
        let attribute =
            named_reference_attribute("Catalog", "CovTemplate", "RefSelf", REFERENCE_ID);
        stage(
            &scratch,
            rows_with_reference_targets(
                &scratch,
                profile,
                12,
                &attribute,
                false,
                EXTRA_REFERENCE_TARGETS,
            ),
        );
        let mut params = FileDb::open(&scratch.0)
            .unwrap()
            .config_rows("PARAMS")
            .unwrap();
        let row = params
            .iter_mut()
            .find(|row| row.file_name == "DBNames")
            .unwrap();
        let mut names = DbNames::parse_row(&row.binary).unwrap();
        let expected = match drift {
            "unknown-tail" => {
                names.max += 1;
                "trailing allocation gap"
            }
            "stale-field" => {
                names
                    .entries
                    .iter_mut()
                    .find(|entry| entry.kind == "Fld")
                    .unwrap()
                    .uuid = uuid::Uuid::from_u128(0x875f00).to_string();
                "reference ledger direct field binding"
            }
            "missing-unrelated-table" => {
                names.entries.retain(|entry| entry.kind != "Enum");
                "reference DBNames object binding"
            }
            _ => unreachable!(),
        };
        row.binary = names.to_row().unwrap();
        row.data_size = row.binary.len() as u64;
        open_for_write(&scratch.0)
            .unwrap()
            .replace("PARAMS", &params)
            .unwrap();
        let path = scratch.0.join("1Cv8.1CD");
        let before = fs::read(&path).unwrap();
        let backup = fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap();
        let error = file_apply::apply_with_name_allocation(
            &scratch.0,
            Some(profile),
            NameAllocation::Platform85_1529,
        )
        .unwrap_err();
        assert!(
            format!("{error:#}").contains(expected),
            "{drift}: {error:#}"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            backup
        );
    }
}

fn verify_retained_reference_families(targets: &[ReferenceTarget]) {
    use crate::restructure::{
        caches::names_tables::NamesTables, plan::NameAllocation, xdto::Model,
    };
    use ibcmd_restructure::{
        schema::{DbSchema, TypeEntry},
        service_cache::rows,
    };

    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let scratch = fixture();
        stage(
            &scratch,
            rows_with_reference_targets(&scratch, profile, 12, "", true, targets),
        );
        file_apply::apply(&scratch.0, Some(profile)).unwrap_or_else(|error| {
            panic!("{profile:?} initial reference family fixture: {error:#}")
        });
        let initial_names = DbNames::parse_row(
            &FileDb::open(&scratch.0)
                .unwrap()
                .config_rows("PARAMS")
                .unwrap()
                .into_iter()
                .find(|row| row.file_name == "DBNames")
                .unwrap()
                .binary,
        )
        .unwrap();
        let policy = if profile == BootstrapProfile::Platform85 {
            NameAllocation::Platform85_1529
        } else {
            NameAllocation::AppendOnly
        };
        let (table, record) = seed_catalog_record(&scratch);
        let old_fields = FileDb::open(&scratch.0)
            .unwrap()
            .table(&table)
            .unwrap()
            .fields
            .clone();
        let catalog_targets = [
            ("Catalog", "Catalogs", "CovTemplate"),
            ("Catalog", "Catalogs", "CovTarget"),
        ];
        let attrs = catalog_targets
            .iter()
            .chain(targets)
            .enumerate()
            .map(|(index, (kind, _, target))| {
                let id = uuid::Uuid::from_u128(0x8750_1000 + index as u128).to_string();
                (
                    id,
                    if *kind == "Catalog" {
                        format!("RefCatalog{target}")
                    } else {
                        format!("Ref{kind}")
                    },
                    kind,
                    target,
                )
            })
            .collect::<Vec<_>>();
        let added = attrs
            .iter()
            .map(|(id, name, kind, target)| named_reference_attribute(kind, target, name, id))
            .collect::<String>();
        stage(
            &scratch,
            rows_with_reference_targets(&scratch, profile, 12, &added, true, targets),
        );
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let report = file_apply::apply_with_name_allocation(&scratch.0, Some(profile), policy)
            .unwrap_or_else(|error| {
                panic!("{profile:?} retained reference family publication: {error:#}")
            });
        assert_eq!(report.restructured_tables, 1);
        let mut db = FileDb::open(&scratch.0).unwrap();
        let params = db.config_rows("PARAMS").unwrap();
        let row = |name: &str| {
            &params
                .iter()
                .find(|row| row.file_name == name)
                .unwrap()
                .binary
        };
        let names = DbNames::parse_row(row("DBNames")).unwrap();
        let occupied = initial_names
            .entries
            .iter()
            .map(|entry| entry.number)
            .collect::<std::collections::BTreeSet<_>>();
        let mut expected = if policy == NameAllocation::Platform85_1529 {
            (1..=initial_names.max)
                .filter(|number| !occupied.contains(number))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        expected.extend(initial_names.max + 1..=initial_names.max + attrs.len() as u64);
        assert_eq!(
            attrs
                .iter()
                .map(|(id, _, _, _)| names.number_of(id, "Fld").unwrap())
                .collect::<Vec<_>>(),
            expected[..attrs.len()]
        );
        assert!(
            initial_names
                .entries
                .iter()
                .all(|entry| names.entries.contains(entry))
        );
        let bindings = NamesTables::parse(
            &crate::restructure::names::inflate(row(rows::NAMES_TABLES)).unwrap(),
        )
        .unwrap();
        let xdto = crate::restructure::names::inflate(row(rows::XDTO)).unwrap();
        let model = Model::open(&xdto).unwrap();
        let xml = std::str::from_utf8(model.xml()).unwrap();
        let actual = db.rows(&table).unwrap().remove(0);
        let definition = db.table(&table).unwrap().clone();
        for (field, expected) in old_fields.iter().zip(&record) {
            let position = definition
                .fields
                .iter()
                .position(|next| next.name == field.name)
                .unwrap();
            if field.kind != FieldKind::RowVersion {
                assert_eq!(&actual[position], expected);
            }
        }
        db.verify_table_indexes(&table).unwrap();
        assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
        drop(db);
        let mut session = open_for_write(&scratch.0).unwrap();
        let source = file::read(&mut session).unwrap();
        let schema = DbSchema::parse(
            &source
                .configuration
                .schema_storage
                .iter()
                .find(|row| row.id == 0)
                .unwrap()
                .current_schema,
        )
        .unwrap();
        let fields = schema
            .named(table.trim_start_matches('_'))
            .unwrap()
            .fields()
            .unwrap();
        for (id, name, kind, target) in &attrs {
            let binding = bindings
                .entries
                .iter()
                .find(|entry| entry.name == format!("{kind}.{target}"))
                .unwrap()
                .table
                .as_ref()
                .unwrap();
            let number = names.number_of(id, "Fld").unwrap();
            let field = fields
                .iter()
                .find(|field| field.name == format!("Fld{number}"))
                .unwrap();
            assert_eq!(
                field.types,
                vec![TypeEntry::new("R", 0, 0, &binding.sql, 3)],
                "{kind}"
            );
            assert!(!field.nullable, "{kind}");
            let position = definition
                .fields
                .iter()
                .position(|field| field.name == format!("_FLD{number}RREF"))
                .unwrap();
            assert_eq!(definition.fields[position].length, 16);
            assert_eq!(actual[position], Cell::Binary(vec![0; 16]), "{kind}");
            assert!(
                xml.contains(&crate::restructure::caches::xdto_types::reference_property(
                    name,
                    &format!("{kind}Ref.{target}"),
                    false
                )),
                "{kind} XDTO property"
            );
        }
        drop(session);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            before
        );
        // Compare every unrelated physical relation, including the seeded
        // ExchangePlan own node and the process/task companion relations.
        let restored = scratch.0.join("restored-preimage");
        fs::create_dir(&restored).unwrap();
        fs::copy(
            ibcmd_filedb::backup_file(&scratch.0),
            restored.join("1Cv8.1CD"),
        )
        .unwrap();
        let mut prior = FileDb::open(&restored).unwrap();
        let mut current = FileDb::open(&scratch.0).unwrap();
        let preserved = prior
            .tables()
            .filter(|relation| {
                !relation.name.eq_ignore_ascii_case(&table)
                    && ![
                        "CONFIG",
                        "CONFIGSAVE",
                        "PARAMS",
                        "FILES",
                        "SCHEMASTORAGE",
                        "DBSCHEMA",
                    ]
                    .contains(&relation.name.as_str())
            })
            .map(|relation| relation.name.clone())
            .collect::<Vec<_>>();
        for name in preserved {
            let old = prior.table(&name).unwrap();
            let next = current.table(&name).unwrap();
            assert_eq!(old.fields, next.fields, "{name}");
            assert_eq!(old.indexes, next.indexes, "{name}");
            assert_eq!(
                prior.rows(&name).unwrap(),
                current.rows(&name).unwrap(),
                "{name}"
            );
            assert_eq!(
                prior.verify_table_indexes(&name).unwrap(),
                current.verify_table_indexes(&name).unwrap(),
                "{name}"
            );
        }
        drop(prior);
        drop(current);
        let after = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        assert!(
            file_apply::apply(&scratch.0, Some(profile))
                .unwrap()
                .nothing_to_apply
        );
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), after);
    }
}

#[test]
fn inconsistent_process_point_reference_binding_never_publishes() {
    use crate::restructure::caches::names_tables::NamesTables;
    use ibcmd_restructure::{
        schema::business_task_layout as process, service_cache::rows::NAMES_TABLES,
    };
    // A process and its actual task form a closed minimal target graph.
    let targets = EXTRA_REFERENCE_TARGETS
        .iter()
        .copied()
        .filter(|(kind, _, _)| *kind == process::BUSINESS_PROCESS || *kind == process::TASK)
        .collect::<Vec<_>>();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for drift in ["missing", "alias", "wrong-allocation", "duplicate"] {
            let scratch = fixture();
            stage(
                &scratch,
                rows_with_reference_targets(&scratch, profile, 12, "", false, &targets),
            );
            file_apply::apply(&scratch.0, Some(profile)).unwrap();
            let attribute = named_reference_attribute(
                process::BUSINESS_PROCESS,
                "CovTemplate",
                "CovReference",
                REFERENCE_ID,
            );
            stage(
                &scratch,
                rows_with_reference_targets(&scratch, profile, 12, &attribute, false, &targets),
            );
            let mut db = FileDb::open(&scratch.0).unwrap();
            let mut params = db.config_rows("PARAMS").unwrap();
            drop(db);
            let row = params
                .iter_mut()
                .find(|row| row.file_name == NAMES_TABLES)
                .unwrap();
            let mut names =
                NamesTables::parse(&crate::restructure::names::inflate(&row.binary).unwrap())
                    .unwrap();
            let point_name = format!(
                "{}.CovTemplate.{}",
                process::BUSINESS_PROCESS,
                process::POINTS_SUFFIX
            );
            let position = names
                .entries
                .iter()
                .position(|entry| entry.name == point_name)
                .unwrap();
            let expected = match drift {
                "missing" => {
                    names.entries.remove(position);
                    "BusinessProcess route-point NamesTables binding"
                }
                "alias" => {
                    let main = names
                        .entries
                        .iter()
                        .find(|entry| {
                            entry.name == format!("{}.CovTemplate", process::BUSINESS_PROCESS)
                        })
                        .unwrap()
                        .table
                        .as_ref()
                        .unwrap()
                        .type_id
                        .clone();
                    names.entries[position].table.as_mut().unwrap().type_id = main;
                    "duplicate reference type NamesTables binding"
                }
                "wrong-allocation" => {
                    names.entries[position].table.as_mut().unwrap().number += 1;
                    "BusinessProcess route-point NamesTables identity differs"
                }
                "duplicate" => {
                    names.entries.push(names.entries[position].clone());
                    "duplicate BusinessProcess route-point NamesTables binding"
                }
                _ => unreachable!(),
            };
            row.binary = deflate(&names.render()).unwrap();
            row.data_size = row.binary.len() as u64;
            open_for_write(&scratch.0)
                .unwrap()
                .replace("PARAMS", &params)
                .unwrap();
            let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
            let backup = fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap();
            let error = file_apply::apply(&scratch.0, Some(profile)).unwrap_err();
            assert!(
                format!("{error:#}").contains(expected),
                "{profile:?} {drift}: {error:#}"
            );
            assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
                backup
            );
        }
    }
}

#[test]
fn structural_reference_edit_refuses_a_drifted_registrationless_node_census() {
    use crate::restructure::caches::names_tables::NamesTables;
    use ibcmd_restructure::service_cache::rows::NAMES_TABLES;
    let targets = &EXTRA_REFERENCE_TARGETS[EXTRA_REFERENCE_TARGETS.len() - 1..];
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let scratch = fixture();
        stage(
            &scratch,
            rows_with_reference_targets(&scratch, profile, 12, "", false, targets),
        );
        file_apply::apply(&scratch.0, Some(profile)).unwrap();
        let attribute =
            named_reference_attribute("ExchangePlan", "CovTemplate", "RefExchange", REFERENCE_ID);
        stage(
            &scratch,
            rows_with_reference_targets(&scratch, profile, 12, &attribute, false, targets),
        );
        let mut db = FileDb::open(&scratch.0).unwrap();
        let mut params = db.config_rows("PARAMS").unwrap();
        drop(db);
        let row = params
            .iter_mut()
            .find(|row| row.file_name == NAMES_TABLES)
            .unwrap();
        let mut names =
            NamesTables::parse(&crate::restructure::names::inflate(&row.binary).unwrap()).unwrap();
        let entry = names
            .entries
            .iter_mut()
            .find(|entry| entry.name == "ExchangePlan.CovTemplate")
            .unwrap();
        entry.table.as_mut().unwrap().number += 1;
        row.binary = deflate(&names.render()).unwrap();
        row.data_size = row.binary.len() as u64;
        open_for_write(&scratch.0)
            .unwrap()
            .replace("PARAMS", &params)
            .unwrap();
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let backup = fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap();
        let error = file_apply::apply(&scratch.0, Some(profile)).unwrap_err();
        assert!(
            format!("{error:#}").contains("registration") || format!("{error:#}").contains("Node"),
            "{error:#}"
        );
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            backup
        );
    }
}

#[test]
fn populated_reference_addition_preserves_exact_values_and_both_type_models() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for (target, include_target) in [("CovTemplate", false), ("CovTarget", true)] {
            let attribute = reference_attribute(target);
            let (scratch, table, record) = staged_with_target(profile, include_target);
            let old_fields = FileDb::open(&scratch.0)
                .unwrap()
                .table(&table)
                .unwrap()
                .fields
                .clone();
            stage(
                &scratch,
                rows_with_target(&scratch, profile, 12, &attribute, include_target),
            );
            let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
            let report = file_apply::apply(&scratch.0, Some(profile)).unwrap();
            assert_eq!(report.restructured_tables, 1);
            let mut db = FileDb::open(&scratch.0).unwrap();
            let params = db.config_rows("PARAMS").unwrap();
            let names = DbNames::parse_row(
                &params
                    .iter()
                    .find(|r| r.file_name == "DBNames")
                    .unwrap()
                    .binary,
            )
            .unwrap();
            let number = names.number_of(REFERENCE_ID, "Fld").unwrap();
            let actual = db.rows(&table).unwrap().remove(0);
            let definition = db.table(&table).unwrap();
            for (before_field, expected) in old_fields.iter().zip(&record) {
                let position = definition
                    .fields
                    .iter()
                    .position(|field| field.name == before_field.name)
                    .unwrap();
                if before_field.kind != FieldKind::RowVersion {
                    assert_eq!(&actual[position], expected);
                }
            }
            let field = definition
                .fields
                .iter()
                .position(|f| f.name == format!("_FLD{number}RREF"))
                .unwrap();
            assert_eq!(definition.fields[field].kind, FieldKind::Binary);
            assert_eq!(definition.fields[field].length, 16);
            assert_eq!(actual[field], Cell::Binary(vec![0; 16]));
            db.verify_table_indexes(&table).unwrap();
            let binding = params
                .iter()
                .find(|r| r.file_name == ibcmd_restructure::service_cache::rows::NAMES_TABLES)
                .unwrap();
            let binding = crate::restructure::caches::names_tables::NamesTables::parse(
                &crate::restructure::names::inflate(&binding.binary).unwrap(),
            )
            .unwrap();
            let target_table = binding
                .entries
                .iter()
                .find(|entry| entry.name == format!("Catalog.{target}"))
                .unwrap()
                .table
                .as_ref()
                .unwrap()
                .sql
                .clone();
            let xdto = params
                .iter()
                .find(|r| r.file_name == ibcmd_restructure::service_cache::rows::XDTO)
                .unwrap();
            let plain = crate::restructure::names::inflate(&xdto.binary).unwrap();
            let model = crate::restructure::xdto::Model::open(&plain).unwrap();
            let line = crate::restructure::caches::xdto_types::reference_property(
                "CovReference",
                &format!("CatalogRef.{target}"),
                false,
            );
            assert!(std::str::from_utf8(model.xml()).unwrap().contains(&line));
            assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
            drop(db);
            let mut session = open_for_write(&scratch.0).unwrap();
            let current = file::read(&mut session).unwrap();
            let schema = ibcmd_restructure::schema::DbSchema::parse(
                &current
                    .configuration
                    .schema_storage
                    .iter()
                    .find(|row| row.id == 0)
                    .unwrap()
                    .current_schema,
            )
            .unwrap();
            let view = schema.named(table.trim_start_matches('_')).unwrap();
            let fields = view.fields().unwrap();
            let field = fields
                .iter()
                .find(|field| field.name == format!("Fld{number}"))
                .unwrap();
            assert_eq!(
                field.types,
                vec![ibcmd_restructure::schema::TypeEntry::new(
                    "R",
                    0,
                    0,
                    &target_table,
                    3
                )]
            );
            assert!(!field.nullable);
            drop(session);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
                before
            );
            let after = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
            assert!(
                file_apply::apply(&scratch.0, Some(profile))
                    .unwrap()
                    .nothing_to_apply
            );
            assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), after);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
                before
            );
        }
    }
}

#[test]
fn inconsistent_reference_cache_never_publishes_a_new_field() {
    use crate::restructure::caches::names_tables::NamesTables;
    use ibcmd_restructure::service_cache::rows::NAMES_TABLES;

    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for duplicate in [false, true] {
            let (scratch, _, _) = staged(profile);
            stage(
                &scratch,
                rows_with_extra(&scratch, profile, 12, &reference_attribute("CovTemplate")),
            );
            let mut db = FileDb::open(&scratch.0).unwrap();
            let mut params = db.config_rows("PARAMS").unwrap();
            drop(db);
            let row = params
                .iter_mut()
                .find(|row| row.file_name == NAMES_TABLES)
                .unwrap();
            let mut names =
                NamesTables::parse(&crate::restructure::names::inflate(&row.binary).unwrap())
                    .unwrap();
            let index = names
                .entries
                .iter()
                .position(|entry| entry.name == "Catalog.CovTemplate")
                .unwrap();
            if duplicate {
                names.entries.push(names.entries[index].clone());
            } else {
                let table = names.entries[index].table.as_mut().unwrap();
                table.number += 1;
            }
            row.binary = deflate(&names.render()).unwrap();
            row.data_size = row.binary.len() as u64;
            open_for_write(&scratch.0)
                .unwrap()
                .replace("PARAMS", &params)
                .unwrap();
            let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
            let backup = fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap();
            let error = file_apply::apply(&scratch.0, Some(profile)).unwrap_err();
            let expected = if duplicate {
                "duplicate reference type NamesTables binding"
            } else {
                "reference NamesTables identity is inconsistent"
            };
            assert!(
                format!("{error:#}").contains(expected),
                "{profile:?}: {error:#}"
            );
            assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
                backup
            );
        }
    }
}

#[test]
fn ambiguous_metadata_reference_graph_never_publishes_a_new_field() {
    use crate::restructure::caches::facts::ObjectFacts;
    use crate::restructure::names::inflate;
    use ibcmd_restructure::brace::parse_row_strict;

    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for alias_value in [false, true] {
            let (scratch, _, _) = staged_with_target(profile, true);
            stage(
                &scratch,
                rows_with_target(
                    &scratch,
                    profile,
                    12,
                    &reference_attribute("CovTemplate"),
                    true,
                ),
            );
            let mut db = FileDb::open(&scratch.0).unwrap();
            let mut active = db.config_rows("CONFIG").unwrap();
            let mut staged = db.config_rows("CONFIGSAVE").unwrap();
            drop(db);
            let catalog = |rows: &[ConfigRow], name: &str| {
                rows.iter()
                    .filter(|row| uuid::Uuid::parse_str(&row.file_name).is_ok())
                    .find_map(|row| {
                        let tree = parse_row_strict(&inflate(&row.binary).ok()?).ok()?;
                        let facts = ObjectFacts::parse("Catalog", &tree).ok()?;
                        (facts.name == name).then_some(facts)
                    })
                    .unwrap()
            };
            let reference = catalog(&active, "CovTemplate")
                .generated_type("Ref")
                .unwrap()
                .clone();
            let other = catalog(&active, "CovTarget");
            let replaced = other.generated_type("Object").unwrap().type_id.clone();
            let alias = if alias_value {
                &reference.value_id
            } else {
                &reference.type_id
            };
            for rows in [&mut active, &mut staged] {
                let row = rows
                    .iter_mut()
                    .find(|row| row.file_name == other.uuid)
                    .unwrap();
                let plain = String::from_utf8(inflate(&row.binary).unwrap())
                    .unwrap()
                    .replace(&replaced, alias);
                row.binary = deflate(plain.as_bytes()).unwrap();
                row.data_size = row.binary.len() as u64;
            }
            open_for_write(&scratch.0)
                .unwrap()
                .replace("CONFIG", &active)
                .unwrap();
            open_for_write(&scratch.0)
                .unwrap()
                .replace("CONFIGSAVE", &staged)
                .unwrap();
            let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
            let backup = fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap();
            let error = file_apply::apply(&scratch.0, Some(profile)).unwrap_err();
            assert!(
                format!("{error:#}").contains("ambiguous reference generated identity"),
                "{profile:?}: {error:#}"
            );
            assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
                backup
            );
        }
    }
}

#[test]
fn incomplete_owned_group_does_not_disappear_from_reference_graph() {
    use crate::restructure::names::inflate;
    use ibcmd_metadata_model::metadata_model::export::names::owned_groups;
    use ibcmd_restructure::brace::parse_row_strict;

    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let (scratch, _, _) = staged_with_target(profile, true);
        stage(
            &scratch,
            rows_with_target(
                &scratch,
                profile,
                12,
                &reference_attribute("CovTemplate"),
                true,
            ),
        );
        let mut db = FileDb::open(&scratch.0).unwrap();
        let mut active = db.config_rows("CONFIG").unwrap();
        let mut staged = db.config_rows("CONFIGSAVE").unwrap();
        drop(db);
        let owner = uuid::Uuid::from_u128(0x8750000).to_string();
        for rows in [&mut active, &mut staged] {
            let row = rows.iter_mut().find(|row| row.file_name == owner).unwrap();
            let plain = inflate(&row.binary).unwrap();
            let tree = parse_row_strict(&plain).unwrap();
            let group = owned_groups(&tree)
                .into_iter()
                .find(|group| group.kind == "Form" && group.members.is_empty())
                .unwrap();
            let valid = format!("{{{},0}}", group.class);
            let incomplete = format!("{{{},1}}", group.class);
            let plain = String::from_utf8(plain).unwrap();
            assert_eq!(plain.matches(&valid).count(), 1);
            row.binary = deflate(plain.replace(&valid, &incomplete).as_bytes()).unwrap();
            row.data_size = row.binary.len() as u64;
        }
        open_for_write(&scratch.0)
            .unwrap()
            .replace("CONFIG", &active)
            .unwrap();
        open_for_write(&scratch.0)
            .unwrap()
            .replace("CONFIGSAVE", &staged)
            .unwrap();
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let backup = fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap();
        let error = file_apply::apply(&scratch.0, Some(profile)).unwrap_err();
        assert!(
            format!("{error:#}").contains("malformed owned metadata group"),
            "{profile:?}: {error:#}"
        );
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            backup
        );
    }
}

#[test]
fn complete_file_structure_is_published_with_data_service_state_backup_and_repeat() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let (scratch, table, record) = staged(profile);
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        let (session, source, plan) = planned(&scratch, profile);
        let expected = plan.output().fingerprint().unwrap();
        let report = file_apply::apply_plan(session, &source, &plan).unwrap();
        assert_eq!(report.restructured_tables, 1);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            before
        );
        let mut db = FileDb::open(&scratch.0).unwrap();
        let actual = db.rows(&table).unwrap().remove(0);
        let definition = db.table(&table).unwrap();
        for ((field, actual), old) in definition.fields.iter().zip(&actual).zip(&record) {
            if field.kind != FieldKind::RowVersion {
                assert_eq!(actual, old);
            } else {
                assert_eq!(
                    actual,
                    &Cell::RowVersion([1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0])
                );
            }
        }
        assert!(
            definition
                .fields
                .iter()
                .any(|f| f.name.starts_with("_FLD") && f.length == 30)
        );
        db.verify_table_indexes(&table).unwrap();
        assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
        drop(db);
        let mut session = open_for_write(&scratch.0).unwrap();
        let after = file::read(&mut session).unwrap();
        assert_eq!(after.configuration.fingerprint().unwrap(), expected);
        assert!(after.configuration.validate().unwrap().staged.is_none());
        drop(session);
        let published = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        assert!(
            file_apply::apply(&scratch.0, Some(profile))
                .unwrap()
                .nothing_to_apply
        );
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), published);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            before
        );
    }
}

fn planned(
    scratch: &Scratch,
    profile: BootstrapProfile,
) -> (
    ibcmd_filedb::WriteSession,
    file::FileSnapshot,
    crate::portable::PublicationPlan,
) {
    let mut session = open_for_write(&scratch.0).unwrap();
    let source = file::read(&mut session).unwrap();
    let context = file_apply::read_change_context(&mut session, &source, profile).unwrap();
    let plan = plan_change(
        &source.configuration,
        &context,
        &StoredTimestamp::File(Timestamp::now_utc().0),
    )
    .unwrap();
    assert!(plan.structural_plan().is_some());
    (session, source, plan)
}

#[test]
fn structural_cache_epoch_remains_bound_to_the_complete_final_plan() {
    use ibcmd_restructure::service_cache::{CACHE_ORDER, SI_VERSIONS};
    use uuid::Uuid;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let (scratch, _, _) = staged(profile);
        let (_session, source, plan) = planned(&scratch, profile);
        let structure = plan.structural_plan().unwrap();
        for name in CACHE_ORDER.iter().copied().chain([SI_VERSIONS]) {
            let updates = structure
                .caches
                .iter()
                .filter(|cache| cache.row_name.eq_ignore_ascii_case(name))
                .collect::<Vec<_>>();
            assert_eq!(updates.len(), 1, "{name}");
            let actual = crate::snapshot::logical_stored_row("Params", &plan.output().params, name)
                .unwrap()
                .unwrap();
            assert_eq!(updates[0].row, actual);
            assert_eq!(updates[0].set_creation, name != SI_VERSIONS);
        }
        let old = crate::snapshot::logical_stored_row(
            "Params",
            &source.configuration.params,
            SI_VERSIONS,
        )
        .unwrap()
        .unwrap();
        let new = crate::snapshot::logical_stored_row("Params", &plan.output().params, SI_VERSIONS)
            .unwrap()
            .unwrap();
        let versions = |bytes: &[u8]| {
            crate::mssql_config_apply::si::validate_cache_versions(bytes).unwrap();
            std::str::from_utf8(bytes)
                .unwrap()
                .trim_matches(|ch| ch == '{' || ch == '}' || ch == '\u{feff}')
                .split(',')
                .filter_map(|field| Uuid::parse_str(field.trim()).ok())
                .collect::<std::collections::BTreeSet<_>>()
        };
        assert_eq!(versions(&old).len(), CACHE_ORDER.len());
        assert_eq!(versions(&new).len(), CACHE_ORDER.len());
        assert!(versions(&old).is_disjoint(&versions(&new)));
    }
}

#[test]
fn final_structural_failure_keeps_every_source_and_the_previous_backup() {
    let (scratch, _, _) = staged(BootstrapProfile::Platform83);
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    fs::write(ibcmd_filedb::backup_file(&scratch.0), b"previous recovery").unwrap();
    let (session, source, plan) = planned(&scratch, BootstrapProfile::Platform83);
    let mut calls = 0;
    let error = file_apply::apply_plan_guarded(session, &source, &plan, |_| {
        calls += 1;
        if calls == 2 {
            return Err(ibcmd_filedb::Error::Refused(
                "late structural refusal".into(),
            ));
        }
        Ok(())
    })
    .unwrap_err();
    assert_eq!(calls, 2);
    assert!(error.to_string().contains("late structural"));
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        b"previous recovery"
    );
}

#[test]
fn a_structural_plan_cannot_cross_an_unrelated_physical_change() {
    let (scratch, _, _) = staged(BootstrapProfile::Platform85);
    let (session, source, plan) = planned(&scratch, BootstrapProfile::Platform85);
    let fingerprint = source.configuration.fingerprint().unwrap();
    drop(session);
    let control = ibcmd_filedb::TableDefinition {
        name: "STRUCTURALCONTROL".into(),
        fields: vec![ibcmd_filedb::Field {
            name: "ID".into(),
            kind: FieldKind::Binary,
            nullable: false,
            length: 16,
            precision: 0,
            case_insensitive: false,
        }],
        indexes: vec![],
    };
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &control,
            rows: &[vec![Cell::Binary(vec![4; 16])]],
        }])
        .unwrap();
    fs::write(ibcmd_filedb::backup_file(&scratch.0), b"previous recovery").unwrap();
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    let mut session = open_for_write(&scratch.0).unwrap();
    let fresh = file::read(&mut session).unwrap();
    assert_eq!(fresh.configuration.fingerprint().unwrap(), fingerprint);
    let error = file_apply::apply_plan(session, &fresh, &plan).unwrap_err();
    assert!(error.to_string().contains("context"), "{error:#}");
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        b"previous recovery"
    );
}

#[test]
fn a_corrupt_application_index_is_not_rebuilt_by_public_apply() {
    let (scratch, table, _) = staged(BootstrapProfile::Platform83);
    let db = FileDb::open(&scratch.0).unwrap();
    let at = db.table(&table).unwrap().index_page as usize * db.page_size();
    drop(db);
    let mut bytes = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    bytes[at..at + 2].fill(0);
    fs::write(scratch.0.join("1Cv8.1CD"), &bytes).unwrap();
    fs::write(ibcmd_filedb::backup_file(&scratch.0), b"previous recovery").unwrap();
    let error = file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform83)).unwrap_err();
    assert!(format!("{error:#}").contains("сигнатура"), "{error:#}");
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), bytes);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        b"previous recovery"
    );
}

#[test]
fn an_untrusted_empty_registry_does_not_prove_structural_absence() {
    let (scratch, _, _) = staged(BootstrapProfile::Platform85);
    let db = FileDb::open(&scratch.0).unwrap();
    let table = db.table("_EXTENSIONSINFO").unwrap().clone();
    drop(db);
    let mut definition = ibcmd_filedb::TableDefinition {
        name: table.name,
        fields: table.fields,
        indexes: vec![],
    };
    definition
        .fields
        .iter_mut()
        .find(|f| f.name == "_IDRREF")
        .unwrap()
        .length = 8;
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Define {
            definition: &definition,
            rows: &[],
        }])
        .unwrap();
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    fs::write(ibcmd_filedb::backup_file(&scratch.0), b"previous recovery").unwrap();
    let error = file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85)).unwrap_err();
    assert!(
        error.to_string().contains("schema-owned definition"),
        "{error:#}"
    );
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        b"previous recovery"
    );
}

#[test]
fn actual_orphan_and_prepared_extension_images_are_not_empty_facts() {
    for table in ["CONFIGCAS", "CONFIGCASSAVE"] {
        let (scratch, _, _) = staged(BootstrapProfile::Platform83);
        let row = ConfigRow {
            file_name: "unresolved-extension-image".into(),
            part_no: 0,
            creation: Timestamp([0; 7]),
            modified: Timestamp([0; 7]),
            attributes: 0,
            data_size: 1,
            binary: vec![42],
        };
        open_for_write(&scratch.0)
            .unwrap()
            .replace(table, &[row])
            .unwrap();
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        fs::write(ibcmd_filedb::backup_file(&scratch.0), b"previous recovery").unwrap();
        let error = file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform83)).unwrap_err();
        assert!(format!("{error:#}").contains("extension"), "{error:#}");
        assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
            b"previous recovery"
        );
    }
}

fn generic_record(definition: &ibcmd_filedb::TableDefinition) -> Vec<Cell> {
    definition
        .fields
        .iter()
        .map(|field| match field.kind {
            FieldKind::Binary => Cell::Binary(vec![17; field.length as usize]),
            FieldKind::RowVersion => Cell::RowVersion([1; 16]),
            FieldKind::Bool => Cell::Bool(false),
            FieldKind::Numeric => Cell::Number("0".into()),
            FieldKind::DateTime => Cell::DateTime(Timestamp([0; 7])),
            FieldKind::VarString | FieldKind::FixedString => Cell::String("Fixture".into()),
            FieldKind::Text => Cell::String(format!("0:{}", "0".repeat(32))),
            FieldKind::Image => Cell::Binary(Vec::new()),
        })
        .collect()
}

#[test]
fn a_real_registered_row_with_an_unreadable_envelope_is_not_an_empty_default() {
    let (scratch, _, _) = staged(BootstrapProfile::Platform85);
    let db = FileDb::open(&scratch.0).unwrap();
    let table = db.table("_EXTENSIONSINFO").unwrap().clone();
    drop(db);
    let definition = ibcmd_filedb::TableDefinition {
        name: table.name.clone(),
        fields: table.fields,
        indexes: table.indexes,
    };
    open_for_write(&scratch.0)
        .unwrap()
        .mutate(&[Mutation::Rows {
            table: &table.name,
            rows: &[generic_record(&definition)],
        }])
        .unwrap();
    let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
    fs::write(ibcmd_filedb::backup_file(&scratch.0), b"previous recovery").unwrap();
    let error = file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform85)).unwrap_err();
    assert!(
        format!("{error:#}").contains("registry envelope"),
        "{error:#}"
    );
    assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(
        fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
        b"previous recovery"
    );
}

fn add_predefined(scratch: &Scratch, table: &str, populated: bool) {
    use crate::restructure::schema::{DbSchema, physical_tables};
    use ibcmd_restructure::brace::Brace;
    let mut session = open_for_write(&scratch.0).unwrap();
    let source = file::read(&mut session).unwrap();
    let mut schema = DbSchema::parse(&source.configuration.published_schema).unwrap();
    let mut entry =
        schema.tables()[schema.position(table.trim_start_matches('_')).unwrap()].clone();
    let mut params = session.config_rows("PARAMS").unwrap();
    let book = params
        .iter_mut()
        .find(|r| r.file_name == "DBNames")
        .unwrap();
    let mut names = DbNames::parse_row(&book.binary).unwrap();
    let owner = names
        .entries
        .iter()
        .find(|e| e.kind == "Reference")
        .unwrap()
        .uuid
        .clone();
    let number = names.max + 1;
    names.append(&owner, "RefSInf", number).unwrap();
    book.binary = names.to_row().unwrap();
    book.data_size = book.binary.len() as u64;
    let name = format!("RefSInf{number}");
    let Brace::List(ref mut fields) = entry else {
        panic!()
    };
    fields[0] = Brace::str(&name);
    schema.insert_rebuilt(entry);
    let position = schema.position(&name).unwrap();
    let physical = physical_tables(&schema.view(position).unwrap())
        .unwrap()
        .remove(0);
    let definition = super::super::tables::definition(&schema, &physical).unwrap();
    let text = schema.to_text();
    let storage_slot = session
        .table("SCHEMASTORAGE")
        .unwrap()
        .fields
        .iter()
        .position(|f| f.name == "CURRENTSCHEMA")
        .unwrap();
    let mut storage = session.rows("SCHEMASTORAGE").unwrap();
    storage[0][storage_slot] = Cell::Binary(text.clone());
    let published_slot = session
        .table("DBSCHEMA")
        .unwrap()
        .fields
        .iter()
        .position(|f| f.name == "SERIALIZEDDATA")
        .unwrap();
    let mut published = session.rows("DBSCHEMA").unwrap();
    published[0][published_slot] = Cell::Binary(text);
    let records = if populated {
        vec![generic_record(&definition)]
    } else {
        vec![]
    };
    session
        .mutate(&[
            Mutation::Define {
                definition: &definition,
                rows: &records,
            },
            Mutation::Config {
                table: "PARAMS",
                rows: &params,
            },
            Mutation::Rows {
                table: "DBSCHEMA",
                rows: &published,
            },
            Mutation::Rows {
                table: "SCHEMASTORAGE",
                rows: &storage,
            },
        ])
        .unwrap();
}

#[test]
fn predefined_state_is_read_from_real_records_and_their_schema() {
    for populated in [false, true] {
        let (scratch, table, _) = staged(BootstrapProfile::Platform83);
        add_predefined(&scratch, &table, populated);
        let before = fs::read(scratch.0.join("1Cv8.1CD")).unwrap();
        fs::write(ibcmd_filedb::backup_file(&scratch.0), b"previous recovery").unwrap();
        let result = file_apply::apply(&scratch.0, Some(BootstrapProfile::Platform83));
        if populated {
            let error = result.unwrap_err();
            assert!(
                format!("{error:#}").contains("companion table"),
                "{error:#}"
            );
            assert_eq!(fs::read(scratch.0.join("1Cv8.1CD")).unwrap(), before);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&scratch.0)).unwrap(),
                b"previous recovery"
            );
        } else {
            result.unwrap();
        }
    }
}
