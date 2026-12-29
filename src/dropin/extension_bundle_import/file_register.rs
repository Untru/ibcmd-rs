//! Named, structural File extension edits. The ordinary CAS overlay owns
//! source custody; only the held File writer may publish these descriptors.
use super::*;
use crate::metadata_model::{
    DescriptorContext,
    xml::{Element, MetadataXml},
};
use crate::mssql_extension_restructure::{boolean_register_update, resource_defaults};

#[derive(Debug)]
pub(super) struct Update {
    path: String,
    old: Element,
    new: Element,
    resource: String,
}

fn descriptor(xml: &[u8]) -> Result<MetadataXml> {
    let doc = MetadataXml::parse(xml)?;
    ensure!(
        doc.root.name == "MetaDataObject"
            && doc.version() == Some("2.20")
            && doc.root.children.len() == 1,
        "expected one File XML 2.20 register descriptor"
    );
    Ok(doc)
}

fn encode(path: &Path, element: &Element) -> Result<Vec<u8>> {
    crate::mssql_extension_restructure::encode_register(
        path,
        element,
        &DescriptorContext::standalone("2.20"),
    )
}

pub(super) fn compile(
    old: &Path,
    edited: &Path,
    path: &str,
    key: &str,
    active: &[u8],
) -> Result<(Update, Vec<u8>)> {
    let before = fs::read(old.join(path))?;
    let after = fs::read(edited.join(path))?;
    let before = descriptor(&before)?;
    let after = descriptor(&after)?;
    crate::mssql_extension_restructure::verify_register_envelope(&before, &after, path)?;
    let prior = before.object()?.clone();
    let mut new = after.object()?.clone();
    ensure!(
        prior.attr("uuid") == Some(key),
        "register preimage differs from the CAS identity"
    );
    let resource = boolean_register_update(&prior, &new)?;
    // Do not discard dormant stored state hidden by a native XML projection.
    let current = encode(&old.join(path), &prior)?;
    let mut decoder =
        PayloadDecoder::with_policy(ResourceLimits::default(), SourceOperationPolicy::Source);
    decoder
        .verify_exact_with_check(PayloadEncoding::RawDeflate, active, &current, &mut check)
        .context("active register storage differs from its complete XML projection")?;
    resource_defaults(&mut new, &resource)?;
    let row = encode(&edited.join(path), &new)?;
    Ok((
        Update {
            path: path.into(),
            old: prior,
            new,
            resource,
        },
        crate::module_blob::deflate_raw(&row)?,
    ))
}

impl Update {
    pub(super) fn verify_export(&self, expected: &Path, actual: &Path) -> Result<()> {
        let diff = crate::mssql_extension_tree_load::diff_trees_normalized(expected, actual)?;
        ensure!(
            diff.added.is_empty()
                && diff.removed.is_empty()
                && diff.changed.iter().all(|p| p == &self.path),
            "File register overlay changed unrelated source: {diff:?}"
        );
        let exported = descriptor(&fs::read(actual.join(&self.path))?)?;
        crate::mssql_extension_restructure::verify_register_export(
            &self.old,
            &self.new,
            &self.resource,
            exported.object()?,
        )
    }
}

use crate::mssql_extension_restructure::register_schema;
use ibcmd_config_apply::file_apply::table_definition;
use ibcmd_filedb::{
    Cell, ConfigRow, FieldKind, Mutation, Row, TableDefinition, Timestamp, WriteSession,
};
use ibcmd_restructure::{
    extension::{NameRequest, NameStep, SchemaPlan, TableChange, allocate_extension_names},
    names::{DbNames, parse_version, version_row},
    schema::DbSchema,
};

pub(super) struct Migration {
    params: Vec<ConfigRow>,
    schemas: Vec<Row>,
    table: TableDefinition,
    rows: Vec<Row>,
}

impl Migration {
    pub(super) fn append<'a>(
        &'a self,
        mutations: &mut Vec<Mutation<'a>>,
        counts: &mut Vec<(usize, usize)>,
    ) {
        mutations.extend([
            Mutation::Config {
                table: "PARAMS",
                rows: &self.params,
            },
            Mutation::Rows {
                table: "SCHEMASTORAGE",
                rows: &self.schemas,
            },
            Mutation::Define {
                definition: &self.table,
                rows: &self.rows,
            },
        ]);
        counts.extend([self.params.len(), self.schemas.len(), self.rows.len()].map(|n| (n, n)));
    }
}

fn replace(row: &mut ConfigRow, bytes: Vec<u8>, now: Timestamp) -> Result<()> {
    row.data_size = u64::try_from(bytes.len())?;
    row.binary = bytes;
    row.modified = now;
    Ok(())
}

impl Update {
    fn allocate(
        &self,
        params: &mut [ConfigRow],
        id: [u8; 16],
        now: Timestamp,
    ) -> Result<(DbNames, DbNames)> {
        let target = format!("DBNames-Ext-{}", extension_namespace_prefix(id));
        let version = format!("DBNamesVersion-{target}");
        let mut books = BTreeMap::new();
        let mut version_row_index = None;
        for (index, row) in params.iter().enumerate() {
            let name = &row.file_name;
            if name == "DBNames" || name.starts_with("DBNames-Ext-") || name == &version {
                ensure!(
                    row.part_no == 0 && row.data_size == u64::try_from(row.binary.len())?,
                    "incomplete File extension namespace {name}"
                );
                if name == &version {
                    uuid::Uuid::parse_str(&parse_version(&row.binary)?)?;
                    ensure!(
                        version_row_index.replace(index).is_none(),
                        "duplicate DBNames version"
                    );
                } else {
                    let book = DbNames::parse_row(&row.binary)?;
                    book.structural_allocation_ledger()?;
                    ensure!(
                        book.entries_of(&self.resource).next().is_none(),
                        "resource UUID already allocated"
                    );
                    ensure!(
                        books.insert(name.clone(), (index, book)).is_none(),
                        "duplicate File DBNames namespace"
                    );
                }
            }
        }
        ensure!(books.contains_key("DBNames"), "missing main DBNames");
        let headers: Vec<_> = books.values().map(|(_, b)| b.max).collect();
        let (index, prior) = books
            .remove(&target)
            .context("missing active File extension namespace")?;
        let (_, system) = books
            .get("DBNames-Ext-1")
            .context("missing system extension namespace")?;
        let (next, _) = allocate_extension_names(
            &prior,
            system,
            &headers,
            &[NameStep::Allocate(NameRequest {
                uuid: self.resource.clone(),
                kind: "Fld".into(),
            })],
        )?;
        next.structural_allocation_ledger()?;
        replace(&mut params[index], next.to_row()?, now)?;
        let index = version_row_index.context("missing extension DBNames version")?;
        replace(
            &mut params[index],
            version_row(&uuid::Uuid::new_v4().to_string()),
            now,
        )?;
        Ok((prior, next))
    }

    pub(super) fn plan(
        &self,
        db: &mut WriteSession,
        id: [u8; 16],
        now: Timestamp,
    ) -> Result<Migration> {
        db.validate_table_layouts(&["PARAMS", "SCHEMASTORAGE"])?;
        let mut params = db.config_rows("PARAMS")?;
        let (before, after) = self.allocate(&mut params, id, now)?;
        let mut schemas = db.rows("SCHEMASTORAGE")?;
        let schema = schemas
            .iter_mut()
            .find_map(|row| match row.as_mut_slice() {
                [Cell::Number(id), _, Cell::Binary(schema), _, _] if id == "1" => Some(schema),
                _ => None,
            })
            .context("missing File extension schema")?;
        let context = DescriptorContext::standalone("2.20");
        let change = TableChange {
            before: Some(register_schema(&self.old, &before, &context)?),
            after: register_schema(&self.new, &after, &context)?,
        };
        let plan = SchemaPlan::build(schema, &[change])?;
        let [table] = plan.tables.as_slice() else {
            anyhow::bail!("expected one existing File register table")
        };
        let mut prior = table_definition(
            &DbSchema::parse_strict(schema)?,
            table
                .before
                .as_ref()
                .context("missing active File register table")?,
        )?;
        let mut next = table_definition(&DbSchema::parse_strict(&plan.after)?, &table.after)?;
        // File 2214 preserves the register's spelling and puts the schema
        // suffix after the ordinal on the physical dimension key as well.
        for definition in [&mut prior, &mut next] {
            let [key] = definition.indexes.as_mut_slice() else {
                anyhow::bail!("expected one File register dimension key")
            };
            ensure!(
                key.name == format!("{}_1", definition.name.to_ascii_uppercase()),
                "unexpected File register dimension index"
            );
            key.name = format!("{}_1X1", definition.name);
            definition.name.push_str("X1");
        }
        db.validate_table_layouts(&[&next.name])?;
        let held = db.table(&next.name).context("missing physical register")?;
        ensure!(
            held.name == prior.name
                && held.fields == prior.fields
                && held.indexes == prior.indexes
                && prior.indexes == next.indexes,
            "physical File register differs from the active schema"
        );
        let count = db.verify_table_indexes(&next.name)?;
        let mut rows = db.rows(&next.name)?;
        ensure!(rows.len() == count, "File register preimage count changed");
        let column = format!(
            "_FLD{}",
            after
                .number_of(&self.resource, "Fld")
                .context("resource allocation missing")?
        );
        migrate(&prior, &next, &column, &mut rows)?;
        *schema = plan.after;
        Ok(Migration {
            params,
            schemas,
            table: next,
            rows,
        })
    }
}

fn migrate(
    before: &TableDefinition,
    after: &TableDefinition,
    column: &str,
    rows: &mut [Row],
) -> Result<()> {
    let at = after
        .fields
        .iter()
        .position(|f| f.name == column && f.kind == FieldKind::Bool && !f.nullable)
        .context("new register resource is not a non-null Boolean")?;
    ensure!(
        after.fields.len() == before.fields.len() + 1
            && after.fields[..at] == before.fields[..at]
            && after.fields[at + 1..] == before.fields[at..],
        "File register migration changes existing columns"
    );
    for row in rows {
        crate::cancel::check()?;
        ensure!(
            row.len() == before.fields.len(),
            "register record width differs from the schema"
        );
        row.try_reserve_exact(1)?;
        row.insert(at, Cell::Bool(false));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &str = "InformationRegisters/Scores.xml";
    const ID: &str = "e7000000-0000-4000-8000-000000000001";
    const BONUS: &str = r#"<Resource uuid="b2f72c5b-3b42-477b-a373-70b46edaef29"><Properties><Name>Bonus</Name><Type><v8:Type>xs:boolean</v8:Type></Type></Properties></Resource>"#;
    fn source() -> String {
        let body = include_str!(
            "../../../tests/fixtures/external/main_filter/cfe/InformationRegisters/ТестРасширение_Рег.xml"
        )
        .replace("ТестРасширение_Рег", "Scores")
        .replace(">Second<", ">Nonperiodical<")
        .replace(">RecorderSubordinate<", ">Independent<")
        .replace(">Ресурс<", ">Score<")
        .replace(">10</v8:Digits>", ">5</v8:Digits>");
        let dimension = r#"<Dimension uuid="e7000000-0000-4000-8000-000000000998"><Properties>
        <Name>Code</Name><Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers>
        <v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength>
        </v8:StringQualifiers></Type><Master>false</Master><MainFilter>true</MainFilter>
        <DenyIncompleteValues>false</DenyIncompleteValues><Indexing>DontIndex</Indexing>
        <FullTextSearch>Use</FullTextSearch><DataHistory>DontUse</DataHistory>
        </Properties></Dimension>"#;
        body.replace("</ChildObjects>", &format!("{dimension}</ChildObjects>"))
    }
    #[test]
    fn file_register_boolean_edit_checks_the_active_descriptor() -> Result<()> {
        let scratch = crate::test_scratch::TestScratch::new("file-register-boolean-edit");
        let old = scratch.join("old");
        let new = scratch.join("new");
        for root in [&old, &new] {
            fs::create_dir_all(root.join("InformationRegisters"))?;
        }
        let before = source();
        fs::write(old.join(PATH), &before)?;
        let after = before.replace("</ChildObjects>", &format!("{BONUS}</ChildObjects>"));
        fs::write(new.join(PATH), &after)?;
        let current = encode(&old.join(PATH), descriptor(before.as_bytes())?.object()?)?;
        let active = crate::module_blob::deflate_raw(&current)?;
        let (update, packed) = compile(&old, &new, PATH, ID, &active)?;
        assert_ne!(active, packed);
        assert_eq!(update.resource, "b2f72c5b-3b42-477b-a373-70b46edaef29");
        assert!(compile(&old, &new, PATH, ID, &packed).is_err());
        let changed_root = after.replacen(
            "<MetaDataObject ",
            r#"<MetaDataObject extra="unsupported" "#,
            1,
        );
        assert_ne!(changed_root, after);
        fs::write(new.join(PATH), changed_root)?;
        let refusal = compile(&old, &new, PATH, ID, &active).unwrap_err();
        assert!(
            refusal.to_string().contains("register XML envelope"),
            "{refusal}"
        );
        fs::write(
            new.join(PATH),
            after.replace(">5</v8:Digits>", ">6</v8:Digits>"),
        )?;
        assert!(compile(&old, &new, PATH, ID, &active).is_err());
        Ok(())
    }

    #[test]
    fn file_register_publication_preserves_rows_and_checks_schema_before_replacement() -> Result<()>
    {
        use crate::restructure::storage::{EMPTY_GENERATION, STATUS_IDLE};
        use ibcmd_filedb::{FileDb, open_for_write};
        use ibcmd_restructure::schema::physical_tables;
        let old = descriptor(source().as_bytes())?.object()?.clone();
        let mut new = descriptor(
            source()
                .replace("</ChildObjects>", &format!("{BONUS}</ChildObjects>"))
                .as_bytes(),
        )?
        .object()?
        .clone();
        let resource = boolean_register_update(&old, &new)?;
        resource_defaults(&mut new, &resource)?;
        let update = Update {
            old,
            new,
            resource,
            path: PATH.into(),
        };
        let original = super::super::tests::fixture(Version::V2_20).unwrap();
        let _lock = crate::test_scratch::extension_export_lock();
        let (scratch, path) = super::super::tests::setup(&original, "file-register-migration");
        let mut db = open_for_write(&path)?;
        let id = db.extension_registry_write_snapshot()?.entries[0]
            .entry
            .physical_id;
        let now = Timestamp::now_local()?;
        let mut params = db.config_rows("PARAMS")?;
        let mut schemas = db.rows("SCHEMASTORAGE")?;
        let target = format!("DBNames-Ext-{}", extension_namespace_prefix(id));
        let system = DbNames {
            max: 500,
            entries: Vec::new(),
        };
        let mut book = system.clone();
        book.append(ID, "InfoRg", 501)?;
        book.append("e7000000-0000-4000-8000-000000000998", "Fld", 502)?;
        book.append("e7000000-0000-4000-8000-000000000999", "Fld", 503)?;
        for (name, binary) in [
            ("DBNames-Ext-1".to_owned(), system.to_row()?),
            (target.clone(), book.to_row()?),
            (format!("DBNamesVersion-{target}"), version_row(ID)),
        ] {
            params.retain(|r| r.file_name != name);
            params.push(ConfigRow {
                file_name: name,
                part_no: 0,
                creation: now,
                modified: now,
                attributes: 0,
                data_size: binary.len() as u64,
                binary,
            });
        }
        let schema = DbSchema::from_tables(vec![register_schema(
            &update.old,
            &book,
            &DescriptorContext::standalone("2.20"),
        )?]);
        let mut table =
            table_definition(&schema, &physical_tables(&schema.named("InfoRg501")?)?[0])?;
        table.name = "_InfoRg501X1".to_owned();
        table.indexes[0].name = "_InfoRg501_1X1".to_owned();
        schemas.push(vec![
            Cell::Number("1".into()),
            Cell::Number(STATUS_IDLE.to_string()),
            Cell::Binary(schema.to_text()),
            Cell::Binary(EMPTY_GENERATION.to_vec()),
            Cell::Binary(EMPTY_GENERATION.to_vec()),
        ]);
        let records = vec![
            vec![Cell::String("A".into()), Cell::Number("7".into())],
            vec![Cell::String("B".into()), Cell::Number("99999".into())],
        ];
        db.mutate(&[
            Mutation::Config {
                table: "PARAMS",
                rows: &params,
            },
            Mutation::Rows {
                table: "SCHEMASTORAGE",
                rows: &schemas,
            },
            Mutation::Define {
                definition: &table,
                rows: &records,
            },
        ])?;
        let before = fs::read(&path)?;
        let mut db = open_for_write(&path)?;
        let snapshot = db.snapshot()?;
        let state = db.extension_registry_write_snapshot()?;
        let registry = db.rows("_EXTENSIONSINFO")?;
        let migration = update.plan(&mut db, id, now)?;
        let mut changes = Vec::new();
        let mut counts = Vec::new();
        migration.append(&mut changes, &mut counts);
        // An invalid registry epoch refuses even after writing all private tables.
        assert!(
            db.publish_extension_at_snapshot_guarded(
                &snapshot,
                changes.clone(),
                &registry,
                state.record_counter,
                |_| Ok(())
            )
            .is_err()
        );
        assert_eq!(fs::read(&path)?, before);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&path))?, original);
        let name = seed_register_archive(&scratch, &path, id)?;
        let tree = scratch.join("source");
        let (active, base) = crate::dropin::extension_save::capture_file_export(
            &mut FileDb::open(&path)?,
            &name,
            Some(Version::V2_20),
        )?;
        let active = Archive::from_active(active)?;
        active.render(&tree, base, "storage:file-configcas")?;
        let root = tree.join("Configuration.xml");
        assert_eq!(activation::identity_version(&active)?, "1.0.0.1");
        let xml = fs::read_to_string(&root)?;
        fs::write(
            root,
            xml.replace("<Version>1.0.0.1</Version>", "<Version>1.0.0.2</Version>"),
        )?;
        let file = tree.join(PATH);
        let updated = fs::read_to_string(&file)?
            .replace("</ChildObjects>", &format!("{BONUS}</ChildObjects>"));
        let import = || super::super::tests::named_file_command(&path, &name, Some(&tree));
        let settled = fs::read(&path)?;
        fs::write(&file, updated.replace(">5</v8:Digits>", ">6</v8:Digits>"))?;
        assert_ne!(import(), 0);
        assert_eq!(fs::read(&path)?, settled);
        fs::write(&file, updated)?;
        assert_eq!(import(), 0);
        assert_eq!(FileDb::open(&path)?.rows(&table.name)?, records);
        // The stage is not authority to overwrite a different held table.
        let apply = || super::super::tests::named_file_command(&path, &name, None);
        let mut drift = table.clone();
        drift.fields[1].name = "_FLD999".to_owned();
        open_for_write(&path)?.mutate(&[Mutation::Define {
            definition: &drift,
            rows: &records,
        }])?;
        let mismatched = fs::read(&path)?;
        assert_ne!(apply(), 0);
        assert_eq!(fs::read(&path)?, mismatched);
        open_for_write(&path)?.mutate(&[Mutation::Define {
            definition: &table,
            rows: &records,
        }])?;
        let prepared = fs::read(&path)?;
        assert_eq!(apply(), 0);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&path))?, prepared);
        let (active, _) = crate::dropin::extension_save::capture_file_export(
            &mut FileDb::open(&path)?,
            &name,
            Some(Version::V2_20),
        )?;
        assert_eq!(
            activation::identity_version(&Archive::from_active(active)?)?,
            "1.0.0.2"
        );
        let mut db = open_for_write(&path)?;
        let mut actual = db.rows(&table.name)?;
        let names = db
            .config_rows("PARAMS")?
            .into_iter()
            .find(|r| r.file_name == target)
            .unwrap();
        let expected_names = migration
            .params
            .iter()
            .find(|r| r.file_name == target)
            .unwrap();
        assert_eq!(names.binary, expected_names.binary);
        let mut expected = records;
        for row in &mut expected {
            row.push(Cell::Bool(false));
        }
        assert_eq!(actual, expected);
        assert_eq!(db.verify_table_indexes(&table.name)?, 2);
        assert_eq!(db.rows("SCHEMASTORAGE")?, migration.schemas);
        assert!(update.plan(&mut db, id, now).is_err());
        actual[0][2] = Cell::Bool(true);
        db.mutate(&[Mutation::Rows {
            table: &table.name,
            rows: &actual,
        }])?;
        assert_eq!(FileDb::open(&path)?.rows(&table.name)?, actual);
        Ok(())
    }

    // Combine the tracked 2214 registry fixture with the synthetic Scores
    // descriptor. This is a fixture builder, not a first-install operation.
    fn seed_register_archive(scratch: &Path, path: &Path, id: [u8; 16]) -> Result<String> {
        use crate::mssql_extensions::update::{
            file_registry_update_epoch, plan_existing_content_publication,
        };
        let mut file = ibcmd_filedb::FileDb::open(path)?;
        let name = file
            .extension_registry_inventory()?
            .into_iter()
            .find(|r| r.physical_id == id)
            .unwrap()
            .name;
        let (active, base) = crate::dropin::extension_save::capture_file_export(
            &mut file,
            &name,
            Some(Version::V2_20),
        )?;
        drop(file);
        let active = Archive::from_active(active)?;
        let seed = scratch.join("seed");
        active.render(&seed, base, "storage:file-configcas")?;
        fs::create_dir(seed.join("InformationRegisters"))?;
        fs::write(seed.join(PATH), source())?;
        let root = seed.join("Configuration.xml");
        let version = activation::identity_version(&active)?;
        let xml = fs::read_to_string(&root)?;
        fs::write(
            &root,
            xml.replace("<Version/>", "<Version>1.0.0.1</Version>")
                .replace(
                    &format!("<Version>{version}</Version>"),
                    "<Version>1.0.0.1</Version>",
                )
                .replace(
                    "</ChildObjects>",
                    "<InformationRegister>Scores</InformationRegister></ChildObjects>",
                ),
        )?;
        let context = DescriptorContext::new(&seed, "2.20")?;
        let descriptor = crate::extension::build::compile_descriptor(
            "Configuration",
            &root,
            &fs::read(&root)?,
            &context,
        )?;
        let register = crate::extension::build::compile_descriptor(
            "InformationRegister",
            &seed.join(PATH),
            source().as_bytes(),
            &context,
        )?;
        let mut rows = active.rows.clone();
        rows.insert(
            active.manifest.identity().configuration_id.to_string(),
            crate::module_blob::deflate_raw(&descriptor)?,
        );
        rows.insert(ID.into(), crate::module_blob::deflate_raw(&register)?);
        let initial = rebuild_manifest(&active, rows)?;
        let mut db = ibcmd_filedb::open_for_write(path)?;
        let mut cas = db.config_rows("CONFIGCAS")?;
        let now = Timestamp::now_local()?;
        for binary in initial.rows.values() {
            let file_name = format!("{:x}", sha1::Sha1::digest(binary));
            if !cas.iter().any(|r| r.file_name == file_name) {
                cas.push(ConfigRow {
                    file_name,
                    creation: now,
                    modified: now,
                    part_no: 0,
                    attributes: 0,
                    data_size: binary.len() as u64,
                    binary: binary.clone(),
                });
            }
        }
        let state = db.extension_registry_write_snapshot()?;
        let item = state
            .entries
            .iter()
            .find(|e| e.entry.physical_id == id)
            .unwrap();
        let epoch = file_registry_update_epoch(item.row_version, state.record_counter)?;
        let counter = state.record_counter + 1;
        let info = plan_existing_content_publication(
            &item.entry.zipped_info,
            epoch.prior_stamp,
            sha1::Sha1::digest(&active.rows["configinfo"]).into(),
            sha1::Sha1::digest(&initial.rows["configinfo"]).into(),
            &activation::identity_version(&active)?,
            &activation::identity_version(&initial)?,
        )?;
        let registry = state.replace_selected_content(id, info, now, epoch.new_row_version)?;
        let snapshot = db.snapshot()?;
        db.mutate_existing_extension_at_snapshot_guarded(
            &snapshot,
            Some(&cas),
            &[],
            &registry,
            counter,
            |_| Ok(()),
        )?;
        Ok(name)
    }
}
