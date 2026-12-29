//! Initial SQL Server extension namespace on 8.3.27.2214 (#1555).
//! The caller certifies the source trees and holds the main and extension
//! images stable. This batch runs after inserting the registry context, in
//! the same transaction. Never infer the first allocation from an update.
use super::*;
use anyhow::ensure;
use ibcmd_restructure::schema::TypeEntry;
use ibcmd_schema::extension_schema::first_install as layout;

pub(crate) struct Plan {
    pub(crate) sql: String,
    pub(crate) tables: Vec<String>,
    pub(crate) objects: Vec<String>,
}

impl Plan {
    fn from_schema(sql: String, schema: &SchemaPlan, objects: Vec<String>) -> Self {
        let mut tables: Vec<String> = [
            "ConfigCAS",
            "ConfigCASSave",
            "_ExtensionsInfo",
            "_ExtensionsRestruct",
            "SchemaStorage",
            "Params",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        tables.extend(
            schema
                .tables
                .iter()
                .flat_map(ibcmd_restructure::extension::TablePlan::touched_table_names),
        );
        tables.sort();
        tables.dedup();
        Self {
            sql,
            tables,
            objects,
        }
    }
}

/// New or controlled predefined items live outside the owner descriptor.
/// Their records need a separate data migration, even for an adopted catalog.
pub(crate) fn require_supported_assets(root: &Path) -> Result<()> {
    for path in crate::load::relative_files(root)? {
        ensure!(
            !path.contains("/Ext/Predefined"),
            "predefined-data edits require a separate data migration: {path}"
        );
    }
    Ok(())
}

pub(crate) fn prepare(
    sql: &SqlExec,
    database: &str,
    main: &Path,
    extension: &Path,
    proposed: &StorageImage,
    extension_id: [u8; 16],
) -> Result<Plan> {
    require_supported_assets(extension)?;
    let client = sql
        .client()
        .context("first extension requires the built-in SQL client")?;
    with_structural_sql_capability(
        database,
        |q| client.query_rows(q, &[]),
        || {
            let db = quote_ident(database)?;
            let (params, schemas) = names_and_schemas(client, &db)?;
            let state = ExtensionRestructureState {
                params,
                schemas,
                services: Vec::new(),
            };
            build(&state, main, extension, proposed, extension_id)
        },
    )
}

fn owned<'a>(objects: &'a [Object], kind: &'static str) -> impl Iterator<Item = &'a Object> {
    objects.iter().filter(move |o| {
        o.kind == kind
            && o.properties()
                .is_ok_and(|p| p.child_text("ObjectBelonging") != Some("Adopted"))
    })
}

fn allocate(objects: &[Object], main: &DbNames) -> Result<(DbNames, DbNames)> {
    let mut target = DbNames {
        max: 0,
        entries: vec![],
    };
    let mut system = target.clone();
    let mut counter = main.max;
    let mut next = || -> Result<u64> {
        counter = counter
            .checked_add(1)
            .filter(|&n| n <= i32::MAX as u64)
            .context("first extension DBNames counter overflow")?;
        Ok(counter)
    };
    let mut seen = BTreeSet::new();
    let mut add = |uuid: &str, kind: &str, n: u64| -> Result<()> {
        ensure!(
            seen.insert((uuid.to_owned(), kind.to_owned()))
                && !Uuid::parse_str(uuid)?.is_nil()
                && main.entries_of(uuid).next().is_none(),
            "duplicate or conflicting first extension allocation {uuid}:{kind}"
        );
        target.append(uuid, kind, n)
    };
    // Reference targets precede all fields so forward references are valid.
    for kind in ["Catalog", "Document", "Enum"] {
        for o in owned(objects, kind) {
            add(&o.uuid, o.table_kind(), next()?)?;
        }
    }
    for o in owned(objects, "Catalog") {
        for field in o.field_ids()? {
            add(&field, "Fld", next()?)?;
        }
    }
    for h in &layout::HISTORY {
        system.append(&Uuid::nil().to_string(), h.kind, next()?)?;
    }
    for o in owned(objects, "Document") {
        for field in o.field_ids()? {
            add(&field, "Fld", next()?)?;
        }
    }
    for o in owned(objects, "Constant") {
        add(&o.uuid, "Const", next()?)?;
        add(&o.uuid, "Fld", next()?)?;
    }
    for o in owned(objects, "InformationRegister") {
        add(&o.uuid, "InfoRg", next()?)?;
        for field in o.field_ids()? {
            add(&field, "Fld", next()?)?;
        }
    }
    // The catalog companion numbers advance the shared header only.
    for _ in owned(objects, "Catalog") {
        system.max = next()?;
    }
    for o in owned(objects, "ScheduledJob") {
        add(&o.uuid, JobsLayout::TABLE_KIND, next()?)?;
    }
    ensure!(
        !target.entries.is_empty(),
        "no measured initial extension storage"
    );
    Ok((target, system))
}

fn history(layout: &ibcmd_schema::service_relations::Relation, number: u64) -> Brace {
    let fields = layout
        .fields
        .iter()
        .map(|&(name, tag, a, b, nullable)| {
            let mut types = vec![TypeEntry::new(tag, a, b, "", 0)];
            if name == "Node" {
                types.push(TypeEntry::new("R", 0, 0, "", 4));
            }
            FieldEntry::new(name, nullable, types).to_brace()
        })
        .collect();
    let indexes = layout
        .indexes
        .iter()
        .map(|&(name, unique, clustered, fields)| {
            IndexEntry {
                name: name.into(),
                unique,
                clustered,
                fields: fields.iter().map(|s| s.to_string()).collect(),
            }
            .to_brace()
        })
        .collect();
    // System singleton table names omit the numeric suffix.
    Brace::List(vec![
        Brace::str(layout.kind),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        list(fields),
        list(vec![]),
        list(indexes),
        Brace::num(1),
        Brace::str("S"),
        list(vec![]),
        list(vec![]),
        Brace::str(""),
        Brace::num(0),
        Brace::num(0),
    ])
}

fn contained(root: &Element) -> Result<BTreeMap<Uuid, Uuid>> {
    let mut out = BTreeMap::new();
    for item in root
        .child("InternalInfo")
        .context("configuration lacks InternalInfo")?
        .children_named("ContainedObject")
    {
        let key = Uuid::parse_str(
            item.child_text("ClassId")
                .context("missing contained class")?,
        )?;
        let value = Uuid::parse_str(
            item.child_text("ObjectId")
                .context("missing contained identity")?,
        )?;
        ensure!(
            out.insert(key, value).is_none(),
            "duplicate contained class"
        );
    }
    ensure!(!out.is_empty(), "missing contained objects");
    Ok(out)
}

fn identities(
    main: &Path,
    extension: &Path,
    objects: &[Object],
    names: &DbNames,
    context: &DescriptorContext,
) -> Result<IdentityMap> {
    let mut map = IdentityMap::empty();
    let a = MetadataXml::parse(&std::fs::read(main.join("Configuration.xml"))?)?;
    let b = MetadataXml::parse(&std::fs::read(extension.join("Configuration.xml"))?)?;
    ensure!(
        a.version() == Some("2.20") && b.version() == Some("2.20"),
        "first installation requires 2.20 sources"
    );
    let a = a.object()?;
    let b = b.object()?;
    let children = b
        .child("ChildObjects")
        .context("missing extension children")?;
    for child in &children.children {
        ensure!(
            matches!(
                child.name.as_str(),
                "Language"
                    | "Subsystem"
                    | "Role"
                    | "CommonTemplate"
                    | "CommonModule"
                    | "HTTPService"
                    | "ScheduledJob"
                    | "Constant"
                    | "CommonForm"
                    | "Catalog"
                    | "Document"
                    | "Enum"
                    | "DataProcessor"
                    | "InformationRegister"
            ),
            "unmeasured first extension object {}",
            child.name
        );
    }
    map.add_adoption(id(b)?.parse()?, id(a)?.parse()?)?;
    let mut base = contained(a)?;
    for (class, adopted) in contained(b)? {
        map.add_adoption(
            adopted,
            base.remove(&class)
                .context("unknown contained object class")?,
        )?;
    }
    ensure!(base.is_empty(), "incomplete extension root identities");
    let mut sets = BTreeSet::new();
    for o in objects {
        if o.adopted()? {
            ensure!(
                matches!(
                    o.kind.as_str(),
                    "Catalog" | "Constant" | "InformationRegister"
                ) && o.children().is_empty(),
                "unsupported structural adoption: {}",
                o.label()
            );
            let ext = o
                .properties()?
                .child_text("ExtendedConfigurationObject")
                .context("missing adoption target")?;
            let base = MetadataXml::parse(&std::fs::read(
                main.join(&o.family).join(format!("{}.xml", o.name)),
            )?)?;
            let base = base.object()?;
            ensure!(
                base.name == o.kind && id(base)?.eq_ignore_ascii_case(ext),
                "{} does not match the active configuration",
                o.label()
            );
            allocated_base_table(names, ext.parse()?, o.table_kind(), &o.label())?;
            map.add_adoption(o.uuid.parse()?, ext.parse()?)?;
        } else {
            validate_new(o)?;
            if o.kind == "InformationRegister" {
                ensure!(
                    indexed_dimension(o)?.is_none(),
                    "unmeasured initial register index"
                );
            }
            if o.kind == "Enum" {
                validate_new_enumeration(o)?;
            }
            if matches!(o.kind.as_str(), "Catalog" | "Document" | "Enum") {
                let set = crate::metadata_model::types::named_type_id(
                    &format!("cfg:{}Ref", o.kind),
                    context,
                )?;
                sets.insert(Uuid::parse_str(&set)?);
                sets.insert(Uuid::parse_str(
                    ibcmd_restructure::service_cache::ALL_REFERENCE_TYPE_SET,
                )?);
            }
        }
    }
    map.initialize_type_sets(sets)?;
    Ok(map)
}

fn build(
    s: &ExtensionRestructureState,
    main: &Path,
    extension: &Path,
    image: &StorageImage,
    id: [u8; 16],
) -> Result<Plan> {
    let [schema] = s.schemas.as_slice() else {
        bail!("initial extension needs the main schema alone")
    };
    ensure!(
        schema.id == 0
            && schema.status == 100
            && schema.created == EMPTY_GENERATION
            && schema.dropped == EMPTY_GENERATION,
        "initial extension requires an idle database"
    );
    let scope = ServiceScope::from_schemas(&s.schemas, id)?;
    ensure!(
        scope.columns.is_empty(),
        "unmeasured data separation for first installation"
    );
    ensure!(
        s.params.len() == 3 && s.services.is_empty(),
        "existing extension namespaces or services"
    );
    param(s, "DBNamesVersion-DBNames")?;
    let base = DbNames::parse_strict(
        &ibcmd_restructure::configuration_service::inflate_complete_row(
            &param(s, "DBNames")?.data,
        )?,
    )?;
    let objs = objects(extension, image)?;
    let context = DescriptorContext::new(extension, "2.20")?;
    let identities = identities(main, extension, &objs, &base, &context)?;
    let (names, system) = allocate(&objs, &base)?;
    let refs = reference_tables(s, &objs, &names, id, Some(&identities), &[])?;
    let common = common(extension, image)?;
    let mut changes = Vec::new();
    let mut labels = Vec::new();
    for kind in [
        "Catalog",
        "Document",
        "Enum",
        "Constant",
        "InformationRegister",
        "ScheduledJob",
    ] {
        if kind == "Document" {
            for (h, row) in layout::HISTORY.iter().zip(&system.entries) {
                changes.push(TableChange {
                    before: None,
                    after: history(h, row.number),
                });
            }
        }
        for o in owned(&objs, kind) {
            labels.push(o.label());
            let after = if kind == "Enum" {
                ibcmd_restructure::schema::enumeration_entry(
                    names
                        .number_of(&o.uuid, "Enum")
                        .context("unallocated enumeration")?,
                )
            } else {
                table_entry(o, &names, &refs, &context, &common)
                    .with_context(|| format!("cannot create {}", o.label()))?
            };
            changes.push(TableChange {
                before: None,
                after,
            });
        }
    }
    let plan = SchemaPlan::build(&DbSchema::empty().to_text(), &changes)?;
    let mut sql = guard_state(s, &scope);
    sql.push_str("IF @@TRANCOUNT=0 OR XACT_STATE()<>1 THROW 57500,N'Initial extension requires one publication transaction',1;
IF EXISTS(SELECT 1 FROM dbo._ExtensionsRestruct WITH(UPDLOCK,HOLDLOCK)) OR EXISTS(SELECT 1 FROM dbo._ExtensionsRestructNGS WITH(UPDLOCK,HOLDLOCK)) THROW 57500,N'Extension services not empty',1;
IF EXISTS(SELECT 1 FROM sys.triggers WHERE is_disabled=0 AND (parent_class=0 OR parent_id IN (OBJECT_ID(N'dbo.Params'),OBJECT_ID(N'dbo.SchemaStorage'),OBJECT_ID(N'dbo._ExtensionsRestruct')))) THROW 57500,N'Unsupported extension schema trigger',1;
");
    sql.push_str(&plan.ddl()?);
    for table in &plan.tables {
        if table.after.name.starts_with("_Const") {
            sql.push_str(&table.initialize_constant()?);
        }
    }
    for o in owned(&objs, "Enum") {
        let number = names
            .number_of(&o.uuid, "Enum")
            .context("missing enumeration allocation")?;
        for (order, item) in o.children().iter().enumerate() {
            let uuid = Uuid::parse_str(&super::id(item)?)?;
            let physical = ibcmd_restructure::initial::reference_storage_bytes(uuid.as_bytes());
            writeln!(
                sql,
                "INSERT dbo._Enum{number}X1(_IDRRef,_EnumOrder) VALUES(0x{},{order}); IF @@ROWCOUNT<>1 THROW 57506,N'Initial enumeration value not inserted',1;",
                hex_upper(&physical)
            )?;
        }
    }
    let registry = extension_namespace_prefix(id);
    publish_services(&mut sql, &scope, &registry, &identities, &objs, &names)?;
    sql.push_str("DECLARE @FirstExtensionNamesStamp datetime2(0)=DATEADD(year,(SELECT Offset FROM dbo._YearOffset),SYSUTCDATETIME());\n");
    for (suffix, dbnames) in [("1", &system), (registry.as_str(), &names)] {
        let name = format!("DBNames-Ext-{suffix}");
        insert_extension_names_param(&mut sql, &name, &dbnames.to_row()?);
        insert_extension_names_param(
            &mut sql,
            &format!("DBNamesVersion-{name}"),
            &version_row(&Uuid::new_v4().to_string()),
        );
    }
    let empty = hex_upper(EMPTY_GENERATION);
    writeln!(
        sql,
        "INSERT dbo.SchemaStorage(SchemaID,Status,CurrentSchema,NewGenCreated,NewGenDropped) VALUES(1,100,0x{},0x{empty},0x{empty}); IF @@ROWCOUNT<>1 THROW 57505,N'Initial extension schema was not installed',1;",
        hex_upper(&plan.after)
    )?;
    assert_hash(
        &mut sql,
        "SchemaStorage",
        "SchemaID=1 AND Status=100",
        "CurrentSchema",
        &plan.after,
        &format!(" AND NewGenCreated=0x{empty} AND NewGenDropped=0x{empty}"),
    );
    Ok(Plan::from_schema(sql, &plan, labels))
}

fn publish_services(
    sql: &mut String,
    scope: &ServiceScope,
    registry: &str,
    identities: &IdentityMap,
    objs: &[Object],
    names: &DbNames,
) -> Result<()> {
    let mut rows = vec![
        (registry, identities.to_bytes()),
        (
            layout::EXTENSIONS,
            format!("\u{feff}{},\r\n{{1,{registry}}}", layout::EXTENSIONS_CLASS).into_bytes(),
        ),
        (
            layout::EMPTY_DATA,
            format!(
                "\u{feff}{},\r\n{{1,\r\n{{#base64:}}\r\n}}",
                layout::EMPTY_DATA_CLASS
            )
            .into_bytes(),
        ),
    ];
    let jobs = owned(objs, "ScheduledJob")
        .map(|o| {
            let number = names
                .number_of(&o.uuid, JobsLayout::TABLE_KIND)
                .context("unallocated scheduled job")?;
            Ok(ScheduledJob {
                uuid: o.uuid.clone(),
                table: format!("{}{number}", JobsLayout::TABLE_KIND),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    if !jobs.is_empty() {
        rows.push((
            JobsLayout::SERVICE_ID,
            JobService::default().with_group(registry, jobs)?.to_bytes(),
        ));
    }
    let count = rows.len() + 1;
    for (key, bytes) in rows {
        publish_service(
            sql,
            scope,
            Uuid::parse_str(key)?.to_bytes_le(),
            0,
            None,
            &bytes,
        );
    }
    let generation = hex_upper(&Uuid::parse_str(layout::GENERATION)?.to_bytes_le());
    writeln!(
        sql,
        "INSERT dbo._ExtensionsRestruct(_ExtDataID,_RestructData,_RestructDataInt,_RestructDataType) VALUES(0x{generation},0x,1,0); IF @@ROWCOUNT<>1 OR (SELECT COUNT_BIG(*) FROM dbo._ExtensionsRestruct)<>{count} THROW 57505,N'Initial service row census differs',1;"
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_sql_history_schema_has_singleton_x1_tables() -> Result<()> {
        let changes = layout::HISTORY
            .iter()
            .enumerate()
            .map(|(idx, h)| TableChange {
                before: None,
                after: history(h, 81 + idx as u64),
            })
            .collect::<Vec<_>>();
        let plan = SchemaPlan::build(&DbSchema::empty().to_text(), &changes)?;
        let ddl = plan.ddl()?;
        let parsed = DbSchema::parse(&plan.after)?;
        for (i, h) in layout::HISTORY.iter().enumerate() {
            assert_eq!(parsed.named(h.kind)?.number()?, 81 + i as u64);
            assert!(ddl.contains(&format!("_{}X1", h.kind)));
        }
        assert!(ddl.contains("_Node_TYPE"));
        assert_eq!(plan.tables.len(), 4);
        let report = Plan::from_schema(ddl, &plan, vec!["Document.Invoice".into()]);
        assert_eq!(report.tables.len(), 10);
        assert!(
            report
                .tables
                .contains(&"_DataHistoryVersionsExtX1".to_owned())
        );
        assert!(report.tables.contains(&"_ExtensionsRestruct".to_owned()));
        assert_eq!(report.objects, ["Document.Invoice"]);
        Ok(())
    }

    #[test]
    fn first_sql_adopted_predefined_data_requires_migration() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/external/adopted/predefined");
        let err = require_supported_assets(&fixture).unwrap_err();
        assert!(err.to_string().contains("Ext/Predefined.xml"));
    }

    #[test]
    fn first_sql_combined_allocations() -> Result<()> {
        use ibcmd_cf::{archive::decode_archive_uniform, payload::PayloadEncoding};
        use ibcmd_core::{
            artifact::StorageProfileId, limits::ResourceLimits, storage::StorageProvenance,
        };
        let corpus = std::env::var_os("IBCMD_RS_EXTENSION_TEST_CORPUS")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("tests/fixtures/1c-fixtures"));
        let fixture = corpus.join("coverage/8.3.27.2214/extensions/combined-real-world");
        let extension = fixture.join("native/CovCombined");
        let main = fixture.join("input/base");
        let packed = crate::module_blob::decode_base64_mime(&std::fs::read_to_string(
            fixture.join("variants/CovCombined.cfe.b64"),
        )?)
        .context("invalid coverage CFE")?;
        let archive = decode_archive_uniform(
            std::io::Cursor::new(&packed),
            ResourceLimits::for_input_bytes(packed.len() as u64),
            StorageProfileId::parse("mssql-extension-8.3.27")?,
            StorageProvenance::new("public native Coverage first installation")?,
            PayloadEncoding::RawDeflate,
        )?;
        let objects = objects(&extension, archive.image())?;
        let mut base = DbNames {
            max: 0,
            entries: Vec::new(),
        };
        for o in &objects {
            if o.adopted()? {
                base.append(
                    o.properties()?
                        .child_text("ExtendedConfigurationObject")
                        .unwrap(),
                    o.table_kind(),
                    base.max + 1,
                )?;
            }
        }
        base.max = 64;
        let context = DescriptorContext::new(&extension, "2.20")?;
        let map = identities(&main, &extension, &objects, &base, &context)?;
        assert_eq!(map.to_bytes().len(), 2013);
        assert_eq!(
            IdentityMap::parse(&map.to_bytes())?.to_bytes(),
            map.to_bytes()
        );
        let (target, system) = allocate(&objects, &base)?;
        assert_eq!((target.max, target.entries.len()), (128, 56));
        assert_eq!((system.max, system.entries.len()), (126, 4));
        let numbers = |kind: &str| {
            target
                .entries
                .iter()
                .filter(|n| n.kind == kind)
                .map(|n| n.number)
                .collect::<Vec<_>>()
        };
        assert_eq!(numbers("Document"), [69, 70]);
        assert_eq!(numbers("Const"), [89, 91]);
        assert_eq!(numbers("InfoRg"), [93, 98, 103, 109, 115, 121]);
        assert_eq!(numbers("ScheduledJobs"), [127, 128]);
        assert_eq!(
            system.entries.iter().map(|e| e.number).collect::<Vec<_>>(),
            [81, 82, 83, 84]
        );
        assert!(allocate(&objects, &target).is_err());
        Ok(())
    }
}
