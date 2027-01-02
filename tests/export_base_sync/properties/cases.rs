use super::*;

fn check_incremental(dir: &Path, consumers: &[&str]) -> Result<()> {
    let report = compare(dir, consumers, |_| Ok(()))?;
    assert_eq!(report["mode"], "incremental", "{report}");
    Ok(())
}

#[test]
fn code_length_changes_retained_predefined_codes() -> Result<()> {
    let dir = common::temp_dir("sync-code-length");
    change_code_length(&dir)?;
    check_incremental(&dir, &[LIST])
}

#[test]
fn vendor_body_is_exported_without_invalidating_listed_rows() -> Result<()> {
    let dir = common::temp_dir("sync-vendor");
    let (mut rows, id, xml) = catalog(&dir)?;
    let supplier = fs::read(common::fixture("choice_list_dates").join("input.cf"))?;
    let vendors = vendor_rows(CONFIG, &rows.0[CONFIG], &supplier)?;
    rows.0.extend(vendors);
    let new = xml.replace("<CodeLength>9", "<CodeLength>3");
    rows.pair(&dir, &id, &compile_catalog(&dir, &new)?)?;
    check_incremental(&dir, &[CATALOG_XML])?;
    let tree = dir.join("synced");
    let base = tree.join("ConfigDumpInfo.xml");
    let inventory = fs::read_to_string(&base)?;
    assert!(inventory.contains(".ParentConfigurations\""));
    assert!(!inventory.contains(VENDOR));
    let file = tree.join("Ext/ParentConfigurations/Supplier.cf");
    assert_eq!(fs::read(&file)?, supplier);
    fs::write(&file, b"local edit")?;
    let report = dump(
        &dir.join("new"),
        &tree,
        &["--base".as_ref(), base.as_os_str(), "--sync".as_ref()],
    );
    let summary = &report["incremental"];
    assert_eq!(summary["mode"], "incremental", "{summary}");
    assert_eq!(summary["changed_entries"], 0, "{summary}");
    assert_eq!(summary["reads"]["reference_rows"], 0, "{summary}");
    // The platform inventory never records the vendor version. Only its
    // body needs conversion, even with every listed version unchanged.
    assert_eq!(summary["reads"]["conversion_rows"], 1, "{summary}");
    assert_eq!(summary["written_files"], 2, "{summary}");
    assert_eq!(fs::read(file)?, supplier);
    Ok(())
}

#[test]
fn a_supplier_list_rename_rebuilds_the_cf_tree() -> Result<()> {
    let dir = common::temp_dir("cf-rename-vendor");
    let mut rows = Rows::load(&dir);
    let supplier = b"unchanged vendor";
    let vendors = vendor_rows(CONFIG, &rows.0[CONFIG], supplier)?;
    let list = vendors[0].0.clone();
    rows.0.extend(vendors);
    let renamed = rows.plain(&list)?.replace("Supplier", "Renamed");
    rows.pair(&dir, &list, renamed.as_bytes())?;
    let tree = dir.join("indexed");
    for (name, flag) in [("old.cf", "--index"), ("new.cf", "--update")] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", "export"])
            .arg(dir.join(name))
            .arg(&tree)
            .arg(flag)
            .output()?;
        assert!(output.status.success(), "{output:?}");
        if flag == "--update" {
            let report: serde_json::Value = serde_json::from_slice(&output.stdout)?;
            assert_eq!(report["update"]["mode"], "full", "{report}");
            assert_eq!(
                report["update"]["reason"], "a supplier list changed",
                "{report}"
            );
        }
    }
    let files = tree.join("Ext/ParentConfigurations");
    assert!(!files.join("Supplier.cf").exists());
    assert_eq!(fs::read(files.join("Renamed.cf"))?, supplier);
    Ok(())
}

#[test]
fn an_incremental_cf_update_keeps_the_missing_supplier_warning() -> Result<()> {
    let dir = common::temp_dir("cf-update-missing-supplier");
    let mut rows = Rows::load(&dir);
    let other = "22222222-2222-4222-8222-222222222222";
    let vendors = vendor_rows(CONFIG, &rows.0[CONFIG], b"present")?;
    let list = vendors[0].0.clone();
    rows.0.extend(vendors);
    let suppliers = format!(
        r#"{{6,0,2,{VENDOR},0,{CONFIG},"1","A","First",0,{other},0,{CONFIG},"1","B","Second",0,1,0}}"#
    );
    rows.insert(&list, suppliers.as_bytes())?;
    let interface = "00000000-0000-0000-0000-000000000002.a";
    rows.insert(interface, br#"{7,1,1,{0},{0,{0,{"B",1},0}},0,0,0,0,0}"#)?;
    rows.pair(&dir, interface, b"{7,0,0,0,0,0,0}")?;
    let tree = dir.join("tree");
    for (name, flag) in [("old.cf", "--index"), ("new.cf", "--update")] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", "export"])
            .arg(dir.join(name))
            .arg(&tree)
            .arg(flag)
            .output()?;
        let warning = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{warning}");
        assert!(
            warning.lines().any(|line| {
                line.contains("unresolved_parent_configurations")
                    && line.contains(&list)
                    && line.contains("Second.cf")
                    && !line.contains("First.cf")
            }),
            "{warning}"
        );
        if flag == "--update" {
            let report: serde_json::Value = serde_json::from_slice(&output.stdout)?;
            assert_eq!(report["update"]["mode"], "incremental", "{report}");
            assert!(!tree.join("Ext/CommandInterface.xml").exists());
        }
        assert_eq!(
            fs::read(tree.join("Ext/ParentConfigurations/First.cf"))?,
            b"present"
        );
    }
    Ok(())
}

#[test]
fn sync_removes_only_the_renamed_supplier_from_an_existing_tree() -> Result<()> {
    let dir = common::temp_dir("sync-multi-vendor");
    let mut rows = Rows::load(&dir);
    let other = "22222222-2222-4222-8222-222222222222";
    let vendors = vendor_rows(CONFIG, &rows.0[CONFIG], b"first")?;
    let list = vendors[0].0.clone();
    rows.0.extend(vendors);
    rows.insert(&format!("{CONFIG}.{other}"), &deflate_raw(b"second")?)?;
    let old = format!(
        r#"{{6,0,2,{VENDOR},0,{CONFIG},"1","A","First",0,{other},0,{CONFIG},"1","B","Second",0,1,0}}"#
    );
    rows.insert(&list, old.as_bytes())?;
    rows.pair(&dir, &list, old.replace("Second", "Renamed").as_bytes())?;
    let synced = dir.join("synced");
    let files = synced.join("Ext/ParentConfigurations");
    let old_rows = dir.join("old");
    let new_rows = dir.join("new");
    rows_of(&dir.join("old.cf"), &old_rows);
    rows_of(&dir.join("new.cf"), &new_rows);
    dump(&old_rows, &synced, &[]);
    assert_eq!(fs::read(files.join("Second.cf"))?, b"second");
    fs::write(files.join("Local.cf"), b"unlisted")?;
    let base = synced.join("ConfigDumpInfo.xml");
    dump(
        &new_rows,
        &synced,
        &["--base".as_ref(), base.as_os_str(), "--sync".as_ref()],
    );
    assert!(!files.join("Second.cf").exists());
    assert_eq!(fs::read(files.join("First.cf"))?, b"first");
    assert_eq!(fs::read(files.join("Renamed.cf"))?, b"second");
    assert_eq!(fs::read(files.join("Local.cf"))?, b"unlisted");
    Ok(())
}

fn add_interface(rows: &mut Rows, id: &str) -> Result<()> {
    let interface = r#"{7,1,1,{0,TARGET},{0,{0,{"B",1},0}},0,0,0,0,0}"#.replace("TARGET", id);
    rows.insert(
        "00000000-0000-0000-0000-000000000002.a",
        interface.as_bytes(),
    )
}

#[test]
fn adding_an_attribute_reads_the_form_once_and_scans_the_interface() -> Result<()> {
    let dir = common::temp_dir("sync-attribute-reads");
    let (mut rows, id, xml) = catalog(&dir)?;
    add_interface(&mut rows, &id)?;
    let attr = owner_members::attribute_xml("75000000-0000-4000-8000-000000000001", "Extra", true);
    let new = owner_members::append_children(&xml, &attr);
    rows.pair(&dir, &id, &compile_catalog(&dir, &new)?)?;
    let report = compare(&dir, &[CATALOG_XML], |_| Ok(()))?;
    assert_eq!(report["mode"], "incremental", "{report}");
    assert_eq!(report["changed_entries"], 2, "{report}");
    // root, version, the catalog and the retained form. The interface
    // contains the catalog id but no mention of the added attribute.
    assert_eq!(
        report["reads"],
        serde_json::json!({
            "reference_rows": 1, "reference_batches": 1, "reference_rereads": 0,
            "conversion_rows": 4
        }),
        "{report}"
    );
    Ok(())
}

#[test]
fn standard_commands_change_both_command_interfaces() -> Result<()> {
    use super::super::catalog_without_list_form;

    let dir = common::temp_dir("sync-standard-commands");
    let mut rows = Rows::load(&dir);
    // Navigation command 4 is OpenByValue. Without an owner the form
    // keeps the raw command even when standard commands are enabled.
    let owner = catalog_without_list_form("FilterProbe")?;
    let xml = catalog_without_list_form("CorpusList")?.replace(
        "<Owners/>",
        "<Owners><xr:Item>Catalog.FilterProbe</xr:Item></Owners>",
    );
    let owner_path = dir.join("Catalogs/FilterProbe.xml");
    let path = dir.join(CATALOG_XML);
    fs::create_dir_all(dir.join("Catalogs"))?;
    fs::write(&owner_path, &owner)?;
    fs::write(&path, &xml)?;
    let context = DescriptorContext::new(&dir, "2.20")?;
    let owner_id = context.index.uuid_of("Catalog.FilterProbe").unwrap();
    let id = context.index.uuid_of("Catalog.CorpusList").unwrap();
    rows.roster("Catalog", &[owner_id, id])?;
    let compile =
        |path: &Path, xml: &str| compile_descriptor("Catalog", path, xml.as_bytes(), &context);
    rows.insert(owner_id, &compile(&owner_path, &owner)?)?;
    rows.insert(id, &compile(&path, &xml)?)?;
    rows.navigation(4, id)?;
    add_interface(&mut rows, id)?;
    let new = xml.replace("<UseStandardCommands>true", "<UseStandardCommands>false");
    rows.pair(&dir, id, &compile(&path, &new)?)?;
    let interface = "Ext/CommandInterface.xml";
    let report = compare(&dir, &[FORM_XML, interface], |old| {
        assert!(
            fs::read_to_string(old.join(FORM_XML))?
                .contains("Catalog.CorpusList.StandardCommand.OpenByValue")
        );
        assert!(
            fs::read_to_string(old.join(interface))?
                .contains("Catalog.CorpusList.StandardCommand.OpenList")
        );
        Ok(())
    })?;
    assert_eq!(report["mode"], "incremental", "{report}");
    let synced = dir.join("synced");
    assert!(fs::read_to_string(synced.join(FORM_XML))?.contains(&format!("4:{id}")));
    assert!(fs::read_to_string(synced.join(interface))?.contains(&format!("0:{id}")));
    Ok(())
}

#[test]
fn compatibility_changes_retained_form_and_spreadsheet() -> Result<()> {
    use ibcmd_compiler::compiler::bodies::mxl_native::write_native_moxel_body;

    const TEMPLATE: &str = "74000000-0000-4000-8000-000000000001";
    let dir = common::temp_dir("sync-compatibility");
    let mut rows = Rows::load(&dir);
    rows.roster("CommonTemplate", &[TEMPLATE])?;
    let xml = format!(
        r#"<MetaDataObject version="2.20">
<CommonTemplate uuid="{TEMPLATE}"><Properties><Name>Sheet</Name><Synonym/><Comment/>
<TemplateType>SpreadsheetDocument</TemplateType></Properties></CommonTemplate></MetaDataObject>"#
    );
    let descriptor = compile_descriptor(
        "CommonTemplate",
        Path::new("CommonTemplates/Sheet.xml"),
        xml.as_bytes(),
        &DescriptorContext::standalone("2.20"),
    )?;
    rows.insert(TEMPLATE, &descriptor)?;
    let source = r#"<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet">
        <columns><size>1</size></columns>
        <rowsItem><index>0</index><row><c><c><f>1</f></c></c></row></rowsItem>
        <font faceName="Arial" height="9" bold="false" italic="false" underline="false" strikeout="false" kind="Absolute"/>
        <format><font>0</font></format>
    </document>"#;
    let body = write_native_moxel_body(source.as_bytes(), None)?;
    let plain = format!("MOXCEL\0\u{8}\0\u{1}\0\u{c}\0\u{feff}{body}");
    rows.insert(&format!("{TEMPLATE}.0"), plain.as_bytes())?;
    // The platform, XML dialect and V68 root stay at 8.3.27 / 2.20.
    // This configuration mode omits both default scale and the DCS namespace.
    let new = rows.plain(CONFIG)?.replacen(",80327,", ",80306,", 1);
    rows.pair(&dir, CONFIG, new.as_bytes())?;
    check(&dir, &[FORM_XML, "CommonTemplates/Sheet/Ext/Template.xml"])
}

#[test]
fn defined_type_changes_a_retained_fill_value() -> Result<()> {
    const ID: &str = "71000000-0000-4000-8000-000000000001";
    let dir = common::temp_dir("sync-defined-type");
    let (mut rows, catalog_id, xml) = catalog(&dir)?;
    let ty = format!(
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20">
<DefinedType uuid="{ID}"><InternalInfo><xr:GeneratedType name="DefinedType.Selection" category="DefinedType">
<xr:TypeId>71000000-0000-4000-8000-000000000002</xr:TypeId><xr:ValueId>71000000-0000-4000-8000-000000000003</xr:ValueId>
</xr:GeneratedType></InternalInfo><Properties><Name>Selection</Name><Synonym/><Comment/>
<Type><v8:Type>xs:string</v8:Type></Type></Properties></DefinedType></MetaDataObject>"#
    );
    let path = dir.join("DefinedTypes/Selection.xml");
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(&path, &ty)?;
    let context = DescriptorContext::new(&dir, "2.20")?;
    let compile = |xml: &str| compile_descriptor("DefinedType", &path, xml.as_bytes(), &context);
    rows.roster("DefinedType", &[ID])?;
    rows.insert(ID, &compile(&ty)?)?;
    let mut attr =
        owner_members::attribute_xml("71000000-0000-4000-8000-000000000004", "Choice", true);
    let start = attr.find("<Type>").unwrap();
    let end = attr.find("</Type>").unwrap() + "</Type>".len();
    attr.replace_range(
        start..end,
        "<Type><v8:TypeSet>cfg:DefinedType.Selection</v8:TypeSet></Type>",
    );
    let consumer = owner_members::append_children(&xml, &attr);
    rows.insert(&catalog_id, &compile_catalog(&dir, &consumer)?)?;
    rows.pair(&dir, ID, &compile(&ty.replace("xs:string", "xs:boolean"))?)?;
    check(&dir, &[CATALOG_XML])
}

#[test]
fn style_follows_the_configuration_order() -> Result<()> {
    const STYLE: &str = "72000000-0000-4000-8000-000000000001";
    const A: &str = "72000000-0000-4000-8000-000000000002";
    const B: &str = "72000000-0000-4000-8000-000000000003";
    let dir = common::temp_dir("sync-style-order");
    let mut rows = Rows::load(&dir);
    rows.roster("Style", &[STYLE])?;
    rows.roster("StyleItem", &[A, B])?;
    // Same color records as writes_style_body_xml_to_source_layout.
    let header = |id: &str, name: &str| {
        format!(
            r#"{{3,{{1,0,{id}}},"{name}",{{0}},"",0,0,{},0}}"#,
            Uuid::nil()
        )
    };
    rows.insert(
        STYLE,
        format!("{{1,{{3,{}}},0}}", header(STYLE, "Main")).as_bytes(),
    )?;
    for (id, name) in [(A, "First"), (B, "Second")] {
        let item =
            r##"{1,{3,0,{"#",9cd510c7-abfc-11d4-9434-004095e12fc7,2,{3,2,{37}}},HEADER},0}"##
                .replace("HEADER", &header(id, name));
        rows.insert(id, item.as_bytes())?;
    }
    let body = "{1,2,{{0,FIRST},0,{3,0,{13158655}}},{{0,SECOND},0,{3,0,{15658734}}}}"
        .replace("FIRST", A)
        .replace("SECOND", B);
    rows.insert(&format!("{STYLE}.0"), body.as_bytes())?;
    let reversed = root::export::patch_root_collections(
        &inflate_raw(&rows.0[CONFIG])?,
        &BTreeMap::from([("StyleItem".into(), vec![B.into(), A.into()])]),
    )?;
    rows.pair(&dir, CONFIG, &reversed)?;
    check(&dir, &["Styles/Main/Ext/Style.xml"])
}

#[test]
fn master_dimension_changes_retained_navigation_command() -> Result<()> {
    use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema};

    const ID: &str = "73000000-0000-4000-8000-000000000001";
    let dir = common::temp_dir("sync-master-dimension");
    let mut rows = Rows::load(&dir);
    rows.roster("InformationRegister", &[ID])?;
    rows.navigation(3, ID)?;
    let schema =
        ResolvedSchema::resolve_cached(ObjectKind::InformationRegister, ProfileId::V8_3_27);
    let mut types = String::new();
    for ty in schema.produced_types {
        types.push_str(&format!(r#"<xr:GeneratedType name="{}.Rates" category="{}"><xr:TypeId>{}</xr:TypeId><xr:ValueId>{}</xr:ValueId></xr:GeneratedType>"#,
            ty.designer_type_prefix, ty.category, Uuid::new_v4(), Uuid::new_v4()));
    }
    let dimension = |name: &str| {
        owner_members::attribute_xml(&Uuid::new_v4().to_string(), name, false)
            .replace("Attribute", "Dimension")
            .replace("<Indexing>", "<Master>true</Master><MainFilter>true</MainFilter><DenyIncompleteValues>false</DenyIncompleteValues><Indexing>")
            .replace("</Properties>", "<TypeReductionMode>TransformValues</TypeReductionMode></Properties>")
    };
    let xml = format!(
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="2.20">
<InformationRegister uuid="{ID}"><InternalInfo>{types}</InternalInfo><Properties>
<Name>Rates</Name><Synonym/><Comment/><UseStandardCommands>true</UseStandardCommands><EditType>InDialog</EditType>
<DefaultRecordForm/><DefaultListForm/><AuxiliaryRecordForm/><AuxiliaryListForm/>
<InformationRegisterPeriodicity>Nonperiodical</InformationRegisterPeriodicity><WriteMode>Independent</WriteMode>
<MainFilterOnPeriod>false</MainFilterOnPeriod><IncludeHelpInContents>false</IncludeHelpInContents>
<DataLockControlMode>Managed</DataLockControlMode><FullTextSearch>DontUse</FullTextSearch>
<EnableTotalsSliceFirst>false</EnableTotalsSliceFirst><EnableTotalsSliceLast>false</EnableTotalsSliceLast>
<RecordPresentation/><ExtendedRecordPresentation/><ListPresentation/><ExtendedListPresentation/><Explanation/>
<DataHistory>DontUse</DataHistory><UpdateDataHistoryImmediatelyAfterWrite>false</UpdateDataHistoryImmediatelyAfterWrite>
<ExecuteAfterWriteDataHistoryVersionProcessing>false</ExecuteAfterWriteDataHistoryVersionProcessing>
</Properties><ChildObjects>{}{}</ChildObjects></InformationRegister></MetaDataObject>"#,
        dimension("First"),
        dimension("Second")
    );
    let path = dir.join("InformationRegisters/Rates.xml");
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(&path, &xml)?;
    let context = DescriptorContext::new(&dir, "2.20")?;
    let compile =
        |xml: &str| compile_descriptor("InformationRegister", &path, xml.as_bytes(), &context);
    rows.insert(ID, &compile(&xml)?)?;
    rows.pair(
        &dir,
        ID,
        &compile(&xml.replacen("<Master>true", "<Master>false", 1))?,
    )?;
    check_incremental(&dir, &[FORM_XML])
}
