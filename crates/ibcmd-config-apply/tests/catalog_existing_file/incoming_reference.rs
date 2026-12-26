//! A product retains its direct reference when the unit's Code column grows.
use super::*;
use ibcmd_platform_spec::platform;
use ibcmd_restructure::schema::{DbSchema, TypeEntry};

// Resolve the only incoming reference from the published schema, independently
// of the allocation order of the two catalogs and their fields.
fn reference_column(path: &Path, products: &str, units: &str) -> anyhow::Result<String> {
    let mut session = open_for_write(path)?;
    let snapshot = file::read(&mut session)?;
    let schema = DbSchema::parse_strict(&snapshot.configuration.published_schema)?;
    let target = TypeEntry::new("R", 0, 0, units.trim_start_matches('_'), 3);
    let fields = schema.named(products.trim_start_matches('_'))?.fields()?;
    let field = fields
        .iter()
        .find(|field| field.types.as_slice() == std::slice::from_ref(&target))
        .expect("UnitOfMeasure must still refer to the units table");
    Ok(format!("_{}RREF", field.name.to_uppercase()))
}

#[test]
fn widening_unit_code_preserves_product_reference() -> anyhow::Result<()> {
    use BootstrapProfile::{Platform83, Platform85};
    for (build, profile, structural) in [
        ("8.3.27.2214", Platform83, Some(exact_build(Platform83))),
        ("8.5.1.1150", Platform85, None),
        ("8.5.1.1529", Platform85, Some(exact_build(Platform85))),
    ] {
        let target = platform::parse(build)?;
        let scratch = fixture();
        let path = &scratch.0;
        let apply =
            || file_apply::apply_with_target(path, Some(profile), None, structural, Some(target));
        let catalogs = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage")
            .join(build)
            .join("combined/native/Catalogs");
        // Use the two paths understood by stage_catalog_xml. Keep the original
        // product attribute and its type pointing to the second catalog.
        let products = fs::read_to_string(catalogs.join("CovBindingProducts.xml"))?
            .replace("CovBindingProducts", "CovTemplate")
            .replace("CovBindingUnits", "OtherCatalog");
        let units = fs::read_to_string(catalogs.join("CovBindingUnits.xml"))?
            .replace("CovBindingUnits", "OtherCatalog");
        let stage =
            |xml: &str| stage_catalog_xml(path, profile, products.clone(), Some(xml), false);
        let owner = stage(&units);
        apply()?;

        let registry = names(&mut FileDb::open(path)?);
        let product = format!(
            "_Reference{}",
            registry.number_of(&owner, "Reference").unwrap()
        );
        let unit = registry
            .entries
            .iter()
            .find(|entry| entry.kind == "Reference" && entry.uuid != owner)
            .unwrap();
        let table = format!("_Reference{}", unit.number);
        let column = reference_column(path, &product, &table)?;
        let rows = flat_properties::populate(path, &table);
        let db = FileDb::open(path)?;
        let fields = &db.table(&table).unwrap().fields;
        let id = fields.iter().position(|f| f.name == "_IDRREF").unwrap();
        let code = fields.iter().position(|f| f.name == "_CODE").unwrap();
        let linked = &rows[1][id];
        assert_ne!(linked, &Cell::Binary(vec![0; 16]));
        let fields = &db.table(&product).unwrap().fields;
        let link = fields.iter().position(|f| f.name == column).unwrap();
        let record = fields
            .iter()
            .map(|field| match field.name.as_str() {
                "_IDRREF" => Cell::Binary(vec![42; 16]),
                "_VERSION" => Cell::RowVersion([12; 16]),
                "_MARKED" => Cell::Bool(false),
                "_PREDEFINEDID" => Cell::Binary(vec![0; 16]),
                "_CODE" => Cell::String("P1".into()),
                "_DESCRIPTION" => Cell::String("Product".into()),
                name if name == column => linked.clone(),
                other => panic!("unexpected product field {other}"),
            })
            .collect::<ibcmd_filedb::Row>();
        drop(db);
        open_for_write(path)?.mutate(&[Mutation::Rows {
            table: &product,
            rows: std::slice::from_ref(&record),
        }])?;

        let verify = |length: u32| -> anyhow::Result<()> {
            assert_eq!(reference_column(path, &product, &table)?, column);
            let mut db = FileDb::open(path)?;
            assert_eq!(names(&mut db), registry);
            assert_eq!(
                flat_properties::properties(&mut db, "CONFIG", &unit.uuid),
                (i64::from(length), 2)
            );
            assert_eq!(db.table(&table).unwrap().fields[code].length, length);
            let stored = db.rows(&product)?;
            assert_eq!(stored.as_slice(), std::slice::from_ref(&record));
            let units = db.rows(&table)?;
            let found = units
                .iter()
                .find(|row| row[id] == stored[0][link])
                .expect("stored product reference must resolve");
            assert_eq!(found[code], rows[1][code], "{build}");
            db.verify_table_indexes(&table)?;
            db.verify_table_indexes(&product)?;
            Ok(())
        };
        let wide = units.replace("<CodeLength>9</CodeLength>", "<CodeLength>11</CodeLength>");
        assert_eq!(stage(&wide), owner);
        verify(9)?;
        assert_eq!(apply()?.restructured_tables, 1, "{build}");
        verify(11)?;
    }
    Ok(())
}
