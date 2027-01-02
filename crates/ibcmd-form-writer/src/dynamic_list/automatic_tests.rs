use super::automatic::{common_fields, projected_fields, table_fields};
use super::{DOCUMENT, FieldMap, parse_list_path};
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn empty_map_has_no_loaded_secondary_names() {
    let map = FieldMap::default();
    assert_eq!(map.pairs(&[], false)[0].1, r#"{"B",1}"#);
    let pairs = map.pairs(&[], true);
    assert_eq!(
        pairs,
        [(
            "FieldsMapSecondaryNamesLoaded".to_owned(),
            r#"{"B",0}"#.to_owned()
        )]
    );
}

#[test]
fn explicit_aliases_keep_local_names_and_virtual_rank_gaps() {
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    let text = "ВЫБРАТЬ T.Ссылка КАК Ссылка, T.ПометкаУдаления КАК ПометкаУдаления, \
                T.Код КАК Код ИЗ Справочник.Probe КАК T";
    let xml = "<MetaDataObject><Catalog><Properties><Name>Probe</Name>\
               <Hierarchical>false</Hierarchical><Owners/></Properties></Catalog></MetaDataObject>";
    let query = parse(text).unwrap();
    let fields = projected_fields(&query, "Catalog.Probe", xml).unwrap();
    let paths = ["Rows.Ссылка", "Rows.Код"]
        .map(|path| (false, parse_list_path(path, "Rows", &[]).unwrap()));
    let map = FieldMap::from_query_fields(fields, &paths).unwrap();
    assert_eq!(map.id_of("Ссылка", &None).as_deref(), Some("3"));
    assert_eq!(map.id_of("Код", &None).as_deref(), Some("4"));
    for query in [
        text.replace(" КАК Код", ""),
        text.replace("T.ПометкаУдаления КАК ПометкаУдаления, ", ""),
        format!("{text} ОБЪЕДИНИТЬ {text}"),
    ] {
        assert!(projected_fields(&parse(&query).unwrap(), "Catalog.Probe", xml).is_none());
    }
}

#[test]
fn document_paths_require_projected_keys_and_exact_result_names() {
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    let text = "ВЫБРАТЬ T.Ссылка, T.ПометкаУдаления, T.Номер, T.Дата, T.Проведен \
                ИЗ Документ.Probe КАК T";
    let xml = "<MetaDataObject><Document><Properties><Name>Probe</Name></Properties></Document></MetaDataObject>";
    let query = parse(text).unwrap();
    let fields = projected_fields(&query, "Document.Probe", xml).unwrap();
    let path = |name| [(false, parse_list_path(name, "Rows", &[]).unwrap())];
    let map = FieldMap::from_query_fields(fields.clone(), &path("Rows.Номер")).unwrap();
    assert_eq!(map.id_of("Номер", &None).as_deref(), Some("2"));
    assert!(FieldMap::from_query_fields(fields, &path("Rows.Number")).is_none());
    let incomplete = parse(&text.replace("T.Дата, ", "")).unwrap();
    assert!(projected_fields(&incomplete, "Document.Probe", xml).is_none());
}

#[test]
fn document_search_counts_sections_but_not_their_columns() {
    let xml = "<MetaDataObject><Document><Properties><Name>Doc</Name>\
        <NumberLength>9</NumberLength></Properties><ChildObjects>\
        <TabularSection><Properties><Name>Lines</Name></Properties><ChildObjects>\
        <Attribute><Properties><Name>Amount</Name></Properties></Attribute>\
        </ChildObjects></TabularSection></ChildObjects></Document></MetaDataObject>";
    let fields = table_fields(xml, DOCUMENT, "Doc").unwrap();
    let paths = ["Rows.Number", "Rows.Date", "Rows.Ref"]
        .map(|path| (false, parse_list_path(path, "Rows", &[]).unwrap()));
    let map = FieldMap::from_query_fields(fields, &paths).unwrap();
    let ids = map.entries.iter().map(|e| e.id).collect::<Vec<_>>();
    assert_eq!(ids, [4, 5, 10]);
    assert!(table_fields(&xml.replace(">9<", ">0<"), DOCUMENT, "Doc").is_none());
}

#[test]
fn register_and_common_fields_require_their_own_declarations() {
    let xml = "<MetaDataObject><InformationRegister><Properties><Name>Rates</Name>\
        <WriteMode>Independent</WriteMode>\
        <InformationRegisterPeriodicity>Day</InformationRegisterPeriodicity>\
        </Properties><ChildObjects><Dimension><Properties><Name>Unit</Name></Properties>\
        </Dimension><Resource><Properties><Name>Price</Name></Properties></Resource>\
        </ChildObjects></InformationRegister></MetaDataObject>";
    let fields = table_fields(xml, "InformationRegister", "Rates").unwrap();
    assert_eq!(
        fields,
        BTreeSet::from(["Price", "Unit", "Period"].map(String::from))
    );
    let bound = xml.replace("Independent", "RecorderSubordinate");
    assert!(table_fields(&bound, "InformationRegister", "Rates").is_none());

    let attr = "<MetaDataObject><CommonAttribute><Properties><Name>Region</Name>\
        <AutoUse>DontUse</AutoUse><DataSeparation>DontUse</DataSeparation>\
        <SeparatedDataUse>Independently</SeparatedDataUse><Content><xr:Item><xr:Metadata>InformationRegister.Rates\
        </xr:Metadata><xr:Use>Use</xr:Use></xr:Item></Content>\
        </Properties></CommonAttribute></MetaDataObject>";
    let mut index = BTreeMap::new();
    common_fields(attr, "Region", &mut index).unwrap();
    assert_eq!(index["InformationRegister.Rates"], ["Region"]);
    let separated = attr.replace("DataSeparation>DontUse", "DataSeparation>Separate");
    assert!(common_fields(&separated, "Region", &mut index).is_none());
    let explicit = separated.replace("Independently", "IndependentlyAndSimultaneously");
    common_fields(&explicit, "Region", &mut BTreeMap::new()).unwrap();
    let automatic = separated.replace("AutoUse>DontUse", "AutoUse>Use");
    common_fields(&automatic, "Region", &mut index).unwrap();
    assert_eq!(index["InformationRegister.Rates"], ["Region"]);
    assert!(common_fields(&attr.replace("DontUse", "Unknown"), "Region", &mut index).is_none());
}

#[test]
fn joined_results_take_keys_only_from_the_main_source() {
    use super::available::{Declarations, projection};
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    let text = "ВЫБРАТЬ T.Ссылка КАК Ссылка, T.Код КАК Код, T.Наименование КАК Наименование, \
                U.ПометкаУдаления КАК D ИЗ Справочник.Probe КАК T \
                ЛЕВОЕ СОЕДИНЕНИЕ Справочник.Other КАК U ПО T.Link = U.Ссылка";
    let xml = "<MetaDataObject><Catalog><Properties><Name>Probe</Name>\
               <Hierarchical>false</Hierarchical><Owners/></Properties></Catalog></MetaDataObject>";
    let fields = |text: &str| {
        projection(
            &parse(text)?,
            "Catalog.Probe",
            xml,
            &Declarations::default(),
        )
    };
    let paths = ["Rows.Код", "Rows.D", "Rows.Ссылка"]
        .map(|path| (false, parse_list_path(path, "Rows", &[]).unwrap()));
    let map = FieldMap::from_query_fields(fields(text).unwrap(), &paths).unwrap();
    let ids = map.entries.iter().map(|e| e.id).collect::<Vec<_>>();
    assert_eq!(ids, [3, 4, 7]);
    let main = text.replace("U.ПометкаУдаления", "T.ПометкаУдаления");
    assert!(!fields(&main).unwrap().contains("DeletionMark"));
    assert!(fields(&text.replace("Other", "Probe")).is_none());
    assert!(fields(&format!("{text} ОБЪЕДИНИТЬ ВСЕ {text}")).is_none());
    assert!(fields(&text.replace("КАК D", "КАК Код")).is_none());
    let extended = text.replace("ЛЕВОЕ", "{ЛЕВОЕ") + "}";
    assert_eq!(fields(&extended), fields(text));
    assert!(fields(&extended.replace("Other", "probe")).is_none());
    assert_eq!(
        fields(&extended.replace("Other", "Probe.Lines")),
        fields(text)
    );
    let aliases = ["ПометкаУдаления", "пометкаУдаления", "deletionMark"];
    for alias in aliases {
        assert!(fields(&text.replace("КАК D", &format!("КАК {alias}"))).is_none());
    }
    let filtered = "ВЫБРАТЬ T.Ссылка КАК X ИЗ Справочник.Probe КАК T {ГДЕ T.Код КАК Код}";
    assert_eq!(
        fields(filtered).unwrap(),
        BTreeSet::from(["DeletionMark", "X"].map(String::from))
    );
    assert!(fields(&filtered.replace(" КАК T {", " {")).is_none());
}

#[test]
fn explicit_list_fields_localize_implicit_results_and_unselected_keys() {
    use super::available::{Declarations, projection};
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    let text = "ВЫБРАТЬ T.Ссылка, T.Код, T.Наименование, T.Представление КАК Caption \
                ИЗ Справочник.Probe КАК T";
    let xml = "<MetaDataObject><Catalog><Properties><Name>Probe</Name>\
               <Hierarchical>false</Hierarchical><Owners/></Properties></Catalog></MetaDataObject>";
    let query = parse(text).unwrap();
    for expression in [
        "ПРЕДСТАВЛЕНИЕ(T.Код)",
        "ПРЕДСТАВЛЕНИЕССЫЛКИ(T.Ссылка)",
        "T.ПредставлениеСсылки",
    ] {
        let other = parse(&text.replace("T.Представление", expression)).unwrap();
        assert!(projection(&other, "Catalog.Probe", xml, &Declarations::default()).is_none());
    }
    let select = |decl: &Declarations| projection(&query, "Catalog.Probe", xml, decl).unwrap();
    assert_eq!(
        select(&Declarations::default()),
        BTreeSet::from(["Code", "Description", "Ref", "DeletionMark"].map(String::from))
    );
    let field = |name: &str, restriction: &str| {
        format!(
            "<Field><dcssch:dataPath>{name}</dcssch:dataPath><dcssch:field>{name}</dcssch:field>\
             <dcssch:useRestriction>{restriction}</dcssch:useRestriction></Field>"
        )
    };
    let settings = [
        field("Код", "<dcssch:field>true</dcssch:field>"),
        field("Наименование", "<dcssch:group>true</dcssch:group>"),
        field("ПометкаУдаления", ""),
        field("SortKey", ""),
    ]
    .concat();
    let children = super::direct_children(&settings).unwrap();
    let decl = Declarations::read(&children).unwrap();
    assert_eq!(
        select(&decl),
        BTreeSet::from(["Наименование", "Ref", "ПометкаУдаления"].map(String::from))
    );
    for name in ["ПометкаУдаления", "DeletionMark"] {
        let settings = field(name, "<dcssch:field>true</dcssch:field>");
        let decl = Declarations::read(&super::direct_children(&settings).unwrap()).unwrap();
        assert!(projection(&query, "Catalog.Probe", xml, &decl).is_none());
    }
}

#[test]
fn hidden_keys_depend_on_the_physical_table() {
    use super::available::{Declarations, projection};
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    let xml = "<MetaDataObject><Document><Properties><Name>Doc</Name></Properties>\
               </Document></MetaDataObject>";
    let query = parse("ВЫБРАТЬ T.Ссылка КАК X, T.Дата КАК D ИЗ Документ.Doc КАК T").unwrap();
    let decl = Declarations::default();
    let fields = projection(&query, "Document.Doc", xml, &decl).unwrap();
    assert_eq!(
        fields,
        BTreeSet::from(["D", "X", "DeletionMark", "Posted"].map(String::from))
    );
    let xml = "<MetaDataObject><InformationRegister><Properties><Name>Rates</Name>\
               <WriteMode>Independent</WriteMode>\
               <InformationRegisterPeriodicity>Second</InformationRegisterPeriodicity>\
               </Properties><ChildObjects><Dimension><Properties><Name>Ссылка</Name>\
               </Properties></Dimension></ChildObjects></InformationRegister></MetaDataObject>";
    let fields = |text: &str| projection(&parse(text)?, "InformationRegister.Rates", xml, &decl);
    let text = "ВЫБРАТЬ T.Цена КАК X ИЗ РегистрСведений.Rates КАК T";
    assert_eq!(
        fields(text).unwrap(),
        BTreeSet::from(["Period", "Ссылка", "X"].map(String::from))
    );
    assert!(fields(&text.replace(" ИЗ", " {ВЫБРАТЬ X} ИЗ")).is_none());
    let xml = xml.replace("Ссылка", "Организация");
    for spelling in ["Организация", "организация", "ОРГАНИЗАЦИЯ"] {
        let text = format!("ВЫБРАТЬ T.{spelling} КАК Орг, 1 КАК Z ИЗ РегистрСведений.Rates КАК T");
        let query = parse(&text).unwrap();
        assert_eq!(
            projection(&query, "InformationRegister.Rates", &xml, &decl).unwrap(),
            BTreeSet::from(["Period", "Орг", "Z"].map(String::from))
        );
    }
}

#[test]
fn list_keys_follow_the_physical_source_even_under_an_alias() {
    use super::available::{Declarations, projection};
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    let keys = |kind: &str, source: &str, member: &str| {
        let xml = format!(
            "<MetaDataObject><{kind}><Properties><Name>Probe</Name>\
             <RegisterType>Balance</RegisterType></Properties></{kind}></MetaDataObject>"
        );
        let text = format!("ВЫБРАТЬ T.{member} КАК X, 1 КАК Z ИЗ {source}.Probe КАК T");
        projection(
            &parse(&text)?,
            &format!("{kind}.Probe"),
            &xml,
            &Declarations::default(),
        )
    };
    assert_eq!(
        keys("DocumentJournal", "ЖурналДокументов", "Ссылка").unwrap(),
        BTreeSet::from(["Date", "DeletionMark", "Posted", "X", "Z"].map(String::from))
    );
    for (kind, source) in [("BusinessProcess", "БизнесПроцесс"), ("Task", "Задача")]
    {
        assert_eq!(
            keys(kind, source, "Ссылка").unwrap(),
            BTreeSet::from(["Date", "DeletionMark", "X", "Z"].map(String::from))
        );
        assert!(keys(kind, source, "Дата").is_none());
    }
    assert_eq!(
        keys("AccumulationRegister", "РегистрНакопления", "Регистратор").unwrap(),
        BTreeSet::from(["LineNumber", "Period", "X", "Z"].map(String::from))
    );
    assert!(keys("AccountingRegister", "РегистрБухгалтерии", "Регистратор").is_none());
}

#[test]
fn plan_and_characteristic_queries_keep_physical_keys_and_implicit_version() {
    use super::available::{Declarations, projection};
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    for (kind, source, hierarchy) in [
        ("ExchangePlan", "ПланОбмена", false),
        (
            "ChartOfCharacteristicTypes",
            "ПланВидовХарактеристик",
            false,
        ),
        ("ChartOfCharacteristicTypes", "ПланВидовХарактеристик", true),
    ] {
        let xml = format!(
            "<MetaDataObject><{kind}><Properties><Name>Probe</Name>\
             <Hierarchical>{hierarchy}</Hierarchical></Properties></{kind}></MetaDataObject>"
        );
        let fields = |member: &str| {
            let query = format!("ВЫБРАТЬ T.{member} КАК X, T.ВерсияДанных ИЗ {source}.Probe КАК T");
            projection(
                &parse(&query)?,
                &format!("{kind}.Probe"),
                &xml,
                &Declarations::default(),
            )
        };
        let mut expected = BTreeSet::from(["DataVersion", "DeletionMark", "X"].map(String::from));
        if hierarchy {
            expected.extend(["IsFolder", "Parent"].map(String::from));
        }
        assert_eq!(fields("Ссылка").unwrap(), expected);
        assert!(fields("Код").is_none());
    }
}

#[test]
fn register_filter_keeps_unselected_dimensions_in_the_search() {
    use super::available::{Declarations, manual_map};
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    let xml = "<MetaDataObject><InformationRegister><Properties><Name>Rates</Name>\
               <WriteMode>Independent</WriteMode>\
               <InformationRegisterPeriodicity>Second</InformationRegisterPeriodicity>\
               </Properties><ChildObjects><Dimension><Properties><Name>Factor</Name>\
               </Properties></Dimension><Dimension><Properties><Name>ObjectKey</Name>\
               </Properties></Dimension></ChildObjects></InformationRegister></MetaDataObject>";
    let text = "ВЫБРАТЬ 0 КАК A, 0 КАК H, T.Price КАК Q, 0 КАК Z, 0 КАК Я \
                ИЗ РегистрСведений.Rates КАК T {ГДЕ T.Factor = &K}";
    let paths = ["Rows.A", "Rows.H", "Rows.Q", "Rows.Z", "Rows.Я"]
        .map(|path| (false, parse_list_path(path, "Rows", &[]).unwrap()));
    let search = |text: &str| {
        manual_map(
            &parse(text)?,
            "InformationRegister.Rates",
            xml,
            &Declarations::default(),
            false,
            &paths,
        )
    };
    let map = search(text).unwrap();
    assert_eq!(
        paths
            .each_ref()
            .map(|(_, path)| map.required_id(path).unwrap()),
        ["1", "3", "7", "11", "15"]
    );
    assert!(search(&text.replace(" ИЗ", " {ВЫБРАТЬ A, Z} ИЗ")).is_none());
}

#[test]
fn marked_standard_names_resolve_only_when_the_canonical_field_is_available() {
    use super::available::{Declarations, manual_map};
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    let xml = "<MetaDataObject><Catalog><Properties><Name>Probe</Name>\
               <Hierarchical>false</Hierarchical><Owners/></Properties></Catalog></MetaDataObject>";
    let search = |extra: &str, names: &[&str]| {
        let query = parse(&format!(
            "ВЫБРАТЬ T.Ссылка КАК X, 1 КАК Z{extra} ИЗ Справочник.Probe КАК T"
        ))?;
        let paths = names
            .iter()
            .map(|name| (true, parse_list_path(name, "Rows", &[]).unwrap()))
            .collect::<Vec<_>>();
        let map = manual_map(
            &query,
            "Catalog.Probe",
            xml,
            &Declarations::default(),
            false,
            &paths,
        )?;
        let ids = paths
            .iter()
            .map(|(_, path)| map.required_id(path).unwrap())
            .collect::<Vec<_>>();
        Some((map, ids))
    };
    for marker in ["~Rows.Код", "~Rows.Code"] {
        let (map, ids) = search(", T.Код", &[marker, "Rows.Z"]).unwrap();
        assert_eq!(ids, ["1", "4"]);
        assert_eq!(map.entries[0].name, "Code");
        assert_eq!(map.entries[0].variant, None);
        assert_eq!(search("", &[marker, "Rows.Z"]).unwrap().1, ["4", "7"]);
        assert_eq!(
            search(", T.Код", &["Rows.Z", marker]).unwrap().1,
            ["4", "5"]
        );
    }
    let names = ["~Rows.код", "~Rows.Code", "Rows.Code", "Rows.Z"];
    let (map, ids) = search(", T.Код", &names).unwrap();
    assert_eq!(ids, ["1", "1", "1", "4"]);
    assert_eq!(map.entries.len(), 2);
    let marked = map.marked_ids();
    assert_eq!(marked[&("код".to_owned(), None)], "1");
    assert_eq!(marked[&("Code".to_owned(), None)], "1");
    assert_eq!(
        search("", &["~Rows.ПометкаУдаления", "Rows.Z"]).unwrap().1,
        ["1", "3"]
    );
    assert_eq!(
        search(", T.Код КАК Код", &["~Rows.Code", "Rows.Z"])
            .unwrap()
            .1,
        ["5", "8"]
    );
}

#[test]
fn marked_misses_revisit_unbound_names_but_reuse_their_own_ids() {
    let fields =
        BTreeSet::from(["DeletionMark", "Код", "Наименование", "Ссылка"].map(String::from));
    let path = |s: &str| (true, parse_list_path(s, "Rows", &[]).unwrap());
    let paths = [
        "~Rows.A",
        "~Rows.B",
        "Rows.Код",
        "~Rows.DefaultPicture",
        "~Rows.X",
        "~Rows.A",
    ]
    .map(path);
    assert!(FieldMap::from_query_fields(fields.clone(), &paths).is_none());
    for (params, expected) in [(false, [5, 10, 12, 16]), (true, [6, 12, 14, 19])] {
        let map = FieldMap::from_search_fields(
            fields.clone(),
            &paths,
            Some(params),
            &BTreeSet::new(),
            &[],
        )
        .unwrap();
        let ids = map.entries.iter().map(|e| e.id).collect::<Vec<_>>();
        assert_eq!(ids, expected);
        assert_eq!(map.required_id(&paths[5].1), Some(expected[0].to_string()));
        assert_eq!(map.required_id(&paths[3].1).as_deref(), Some("10000000"));
        assert_eq!(map.entries[0].variant, Some(None));
        assert_eq!(map.entries[2].variant, None);
    }
    for bad in [
        "~Rows.Код",
        "~Rows.код",
        "~Rows.A~Rows.B",
        "~Rows.A.B",
        "Rows.Missing",
    ] {
        assert!(
            FieldMap::from_search_fields(
                fields.clone(),
                &[path(bad)],
                Some(false),
                &BTreeSet::new(),
                &[]
            )
            .is_none()
        );
    }
}

#[test]
fn a_parameter_group_costs_one_step_even_for_multiple_parameters() {
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    for (expr, expected) in [
        ("1 КАК A // &Ignored", Some(false)),
        (r#""&Ignored" КАК A"#, Some(false)),
        ("&A + &B КАК C", Some(true)),
        (
            "1 КАК A ИЗ РегистрСведений.Rates.СрезПоследних КАК T",
            Some(true),
        ),
        ("1 КАК A ИЗ РегистрНакопления.Flow.Обороты КАК T", None),
    ] {
        let query = parse(&format!("ВЫБРАТЬ {expr}")).unwrap();
        assert_eq!(query.parameter_group(), expected);
    }
}

#[test]
fn a_leading_numeric_result_keeps_its_explicit_name() {
    use super::available::{Declarations, projection};
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    let fields = |text: &str| projection(&parse(text)?, "", "", &Declarations::default());
    let text = "ВЫБРАТЬ 1 КАК НомерСтроки, &Flag КАК Флаг";
    assert_eq!(
        fields(text).unwrap(),
        BTreeSet::from(["НомерСтроки", "Флаг"].map(String::from))
    );
    assert!(fields(&text.replace("1 КАК НомерСтроки", "1")).is_none());
    assert!(fields(&text.replace("&Flag КАК", "КАК")).is_none());
}

#[test]
fn calculated_names_cannot_claim_either_spelling_of_a_table_field() {
    use super::available::Declarations;

    let accepted = |manual: bool, name: &str| {
        let settings = format!(
            "<ManualQuery>{manual}</ManualQuery><MainTable>Catalog.Probe</MainTable>\
             <CalculatedField><dcssch:dataPath>{name}</dcssch:dataPath>\
             <dcssch:expression>1</dcssch:expression></CalculatedField>"
        );
        Declarations::read(&super::direct_children(&settings).unwrap()).is_some()
    };
    for manual in [true, false] {
        for name in [
            "ПометкаУдаления",
            "пометкаудаления",
            "DeletionMark",
            "Код",
            "CODE",
        ] {
            assert!(!accepted(manual, name));
        }
        assert!(accepted(manual, "Дата"));
    }
}

#[test]
fn calculated_fields_are_searched_before_physical_fields_in_both_orders() {
    use super::available::Declarations;

    let ordinary = [
        "Code",
        "DeletionMark",
        "Description",
        "Lines",
        "Link",
        "Predefined",
        "PredefinedDataName",
        "Ref",
        "SortKey",
    ];
    let field = |name: &str| {
        format!(
            "<CalculatedField><dcssch:dataPath>{name}</dcssch:dataPath>\
                 <dcssch:expression>1</dcssch:expression></CalculatedField>"
        )
    };
    for (first, second, expected) in [("Z", "B", [3, 5, 6, 13]), ("B", "Z", [3, 4, 5, 12])] {
        let settings = super::direct_children(&[field(first), field(second)].concat()).unwrap();
        let decl = Declarations::read(&settings).unwrap();
        let paths = ["Code", first, second, "Ref"].map(|n| {
            (
                false,
                parse_list_path(&format!("Rows.{n}"), "Rows", &[]).unwrap(),
            )
        });
        let search = |fields| {
            FieldMap::from_search_fields(fields, &paths, Some(false), &decl.calculated, &[])
        };
        let map = search(BTreeSet::from(ordinary.map(String::from))).unwrap();
        assert_eq!(
            map.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
            expected
        );
        let mut conflict = BTreeSet::from(ordinary.map(String::from));
        conflict.insert("z".to_string());
        assert!(search(conflict).is_none());
    }
    let duplicate = super::direct_children(&field("Z").repeat(2)).unwrap();
    assert!(Declarations::read(&duplicate).is_none());
}

#[test]
fn a_section_star_contributes_one_outer_name() {
    use super::available::{Declarations, projection};
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    let xml = "<MetaDataObject><Catalog><Properties><Name>Probe</Name>\
               <Hierarchical>false</Hierarchical><Owners/></Properties>\
               <ChildObjects><TabularSection><Properties><Name>Lines</Name></Properties>\
               <ChildObjects><Attribute><Properties><Name>Amount</Name></Properties></Attribute>\
               </ChildObjects></TabularSection></ChildObjects></Catalog></MetaDataObject>";
    let fields = |star: &str| {
        let query = parse(&format!(
            "ВЫБРАТЬ T.Ссылка КАК X, {star}, 1 КАК Z, 1 КАК Я ИЗ Справочник.Probe КАК T"
        ))?;
        projection(&query, "Catalog.Probe", xml, &Declarations::default())
    };
    let paths = ["Rows.Z", "Rows.Я", "~Rows.Absent"]
        .map(|path| (false, parse_list_path(path, "Rows", &[]).unwrap()));
    let map = FieldMap::from_search_fields(
        fields("T.Lines.*").unwrap(),
        &paths,
        Some(false),
        &BTreeSet::new(),
        &[],
    )
    .unwrap();
    assert_eq!(
        map.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
        [4, 8, 12]
    );
    for bad in ["T.*", "U.Lines.*", "T.Unknown.*", "T.Lines.*, T.Lines.*"] {
        assert!(fields(bad).is_none());
    }
}

#[test]
fn a_flat_catalog_keeps_the_reference_rank_when_the_query_omits_it() {
    use super::available::{Declarations, projection};
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    let text = "ВЫБРАТЬ T.Код КАК A, T.Наименование КАК Z ИЗ Справочник.Probe КАК T";
    let xml = "<MetaDataObject><Catalog><Properties><Name>Probe</Name>\
               <Hierarchical>false</Hierarchical><Owners/></Properties></Catalog></MetaDataObject>";
    let fields = |text: &str, xml: &str| {
        projection(
            &parse(text)?,
            "Catalog.Probe",
            xml,
            &Declarations::default(),
        )
    };
    let paths =
        ["Rows.A", "Rows.Z"].map(|path| (false, parse_list_path(path, "Rows", &[]).unwrap()));
    let map = FieldMap::from_query_fields(fields(text, xml).unwrap(), &paths).unwrap();
    assert_eq!(map.required_id(&paths[1].1).as_deref(), Some("4"));
    assert!(fields(text, &xml.replace("false", "true")).is_none());
    assert!(fields(&text.replace(" ИЗ", " {ВЫБРАТЬ A} ИЗ"), xml).is_none());
}

#[test]
fn a_query_only_union_binds_by_the_first_result_names() {
    use super::available::{Declarations, projection};
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    let text = "ВЫБРАТЬ T.Код КАК Код, T.Наименование КАК Наименование, T.Ссылка КАК Ссылка \
                ИЗ Справочник.Probe КАК T ОБЪЕДИНИТЬ ВСЕ \
                ВЫБРАТЬ U.Код КАК А, U.Наименование КАК Б, U.Ссылка КАК В ИЗ Справочник.Other КАК U";
    let fields = |text: &str| projection(&parse(text)?, "", "", &Declarations::default());
    let paths = ["Rows.Код", "Rows.Ссылка"]
        .map(|path| (false, parse_list_path(path, "Rows", &[]).unwrap()));
    let map = FieldMap::from_query_fields(fields(text).unwrap(), &paths).unwrap();
    assert_eq!(map.required_id(&paths[1].1).as_deref(), Some("3"));
    assert!(fields(&text.replace(" КАК Код", "")).is_none());
    assert!(fields(&format!("{text}; {text}")).is_none());

    let first = parse(text).unwrap();
    let required = |path: &str| {
        let marked = (true, parse_list_path(path, "Rows", &[])?);
        let map = super::available::manual_map(
            &first,
            "",
            "",
            &Declarations::default(),
            false,
            &[marked.clone(), paths[0].clone(), paths[1].clone()],
        )?;
        Some((map.required_id(&marked.1)?, map.required_id(&paths[1].1)?))
    };
    assert_eq!(
        required("~Rows.DefaultPicture"),
        Some(("10000000".to_string(), "3".to_string()))
    );
    assert_eq!(required("~Rows.Absent"), None);
}

#[test]
fn automatic_list_standards_depend_on_the_declared_table_kind() {
    use super::automatic::table_fields_for_search;

    let fields = |kind: &str, props: &str, child: &str| {
        let xml = format!(
            "<MetaDataObject><{kind}><Properties><Name>Probe</Name>{props}</Properties>\
             <ChildObjects><{child}><Properties><Name>Extra</Name></Properties></{child}>\
             </ChildObjects></{kind}></MetaDataObject>"
        );
        table_fields_for_search(&xml, kind, "Probe", true)
    };
    let names = |text: &str| {
        text.split_whitespace()
            .map(String::from)
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(fields("Enum", "", "EnumValue").unwrap(), names("Order Ref"));
    assert_eq!(
        fields("DocumentJournal", "", "Column").unwrap(),
        names("Date DeletionMark Extra Number Posted Ref Type")
    );
    let number = "<NumberLength>9</NumberLength>";
    assert_eq!(
        fields("BusinessProcess", number, "Attribute").unwrap(),
        names("Completed Date DeletionMark Extra HeadTask Number Ref Started")
    );
    assert!(fields("BusinessProcess", "", "Attribute").is_none());
    let kind = "ChartOfCharacteristicTypes";
    let props = "<CodeLength>9</CodeLength><DescriptionLength>25</DescriptionLength>\
                 <Hierarchical>true</Hierarchical>";
    let mut expected =
        names("Code DeletionMark Description Extra Predefined PredefinedDataName Ref ValueType");
    assert_eq!(
        fields(kind, &props.replace("true", "false"), "Attribute").unwrap(),
        expected
    );
    expected.extend(["IsFolder", "Parent"].map(String::from));
    assert_eq!(fields(kind, props, "Attribute").unwrap(), expected);
}

#[test]
fn automatic_movement_search_counts_point_in_time_and_the_applicable_record_type() {
    use super::automatic::table_fields_for_search;

    let fields = |kind: &str, plain| {
        let xml = format!(
            "<MetaDataObject><AccumulationRegister><Properties><Name>Totals</Name>\
             <RegisterType>{kind}</RegisterType></Properties><ChildObjects><Resource>\
             <Properties><Name>Amount</Name></Properties></Resource></ChildObjects>\
             </AccumulationRegister></MetaDataObject>"
        );
        table_fields_for_search(&xml, "AccumulationRegister", "Totals", plain)
    };
    let mut balance = fields("Balance", true).unwrap();
    assert!(balance.contains("PointInTime"));
    let paths = [
        "Rows.Period",
        "Rows.Active",
        "Rows.Recorder",
        "Rows.LineNumber",
        "Rows.RecordType",
        "Rows.Amount",
    ]
    .map(|path| (false, parse_list_path(path, "Rows", &[]).unwrap()));
    let map = FieldMap::from_query_fields(balance.clone(), &paths).unwrap();
    assert_eq!(
        paths
            .each_ref()
            .map(|(_, path)| map.required_id(path).unwrap()),
        ["4", "5", "9", "11", "14", "15"]
    );
    assert!(balance.remove("RecordType"));
    assert_eq!(fields("Turnovers", true).unwrap(), balance);
    assert!(fields("Balance", false).is_none());
    assert!(fields("Unknown", true).is_none());
}

#[test]
fn automatic_search_accounts_for_number_length_and_recorder_fields() {
    use super::automatic::table_fields_for_search;

    let doc = "<MetaDataObject><Document><Properties><Name>Doc</Name>\
               <NumberLength>0</NumberLength></Properties><ChildObjects/></Document></MetaDataObject>";
    let search = |xml: &str| table_fields_for_search(xml, DOCUMENT, "Doc", true);
    assert_eq!(
        search(doc).unwrap(),
        BTreeSet::from(["Date", "DeletionMark", "PointInTime", "Posted", "Ref"].map(String::from))
    );
    assert!(search(&doc.replace(">0<", ">?<")).is_none());

    let xml = "<MetaDataObject><InformationRegister><Properties><Name>Rates</Name>\
               <WriteMode>RecorderSubordinate</WriteMode>\
               <InformationRegisterPeriodicity>Second</InformationRegisterPeriodicity>\
               </Properties><ChildObjects><Resource><Properties><Name>Price</Name></Properties>\
               </Resource></ChildObjects></InformationRegister></MetaDataObject>";
    let search = |xml: &str| table_fields_for_search(xml, "InformationRegister", "Rates", true);
    let fields = search(xml).unwrap();
    let paths =
        ["Rows.Price", "Rows.Recorder"].map(|s| (false, parse_list_path(s, "Rows", &[]).unwrap()));
    let map = FieldMap::from_query_fields(fields, &paths).unwrap();
    assert_eq!(map.required_id(&paths[0].1).as_deref(), Some("4"));
    assert_eq!(map.required_id(&paths[1].1).as_deref(), Some("8"));
    assert!(search(&xml.replace("Second", "RecorderPosition")).is_none());
    assert!(search(&xml.replace("RecorderSubordinate", "Unknown")).is_none());
}

#[test]
fn document_search_retains_a_joined_register_result_without_adding_register_keys() {
    use super::available::{Declarations, projection};
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    let xml = "<MetaDataObject><Document><Properties><Name>Invoice</Name></Properties>\
               </Document></MetaDataObject>";
    let fields = |table: &str, field: &str| {
        let query = parse(&format!(
            "ВЫБРАТЬ T.Ссылка КАК X, {field} ИЗ Документ.Invoice КАК T \
             ЛЕВОЕ СОЕДИНЕНИЕ {table} КАК U ПО ИСТИНА"
        ))?;
        projection(&query, "Document.Invoice", xml, &Declarations::default())
    };
    let table = "РегистрСведений.Rates";
    assert_eq!(
        fields(table, "U.Price").unwrap(),
        BTreeSet::from(["X", "Price", "Date", "DeletionMark", "Posted"].map(String::from))
    );
    for field in ["U.Период", "U.Period", "U.Дата", "V.Price"] {
        assert!(fields(table, field).is_none());
    }
    assert!(fields("Справочник.Items", "U.Price").is_none());
}

#[test]
fn independent_register_star_searches_declared_fields_and_a_parameter() {
    use super::available::{Declarations, projection};
    use ibcmd_form_body::form_body::parse_form_dynamic_list_query_selection_diagnostic as parse;

    let xml = "<MetaDataObject><InformationRegister><Properties><Name>Rates</Name>\
               <WriteMode>Independent</WriteMode>\
               <InformationRegisterPeriodicity>Second</InformationRegisterPeriodicity>\
               </Properties><ChildObjects><Resource><Properties><Name>Price</Name></Properties>\
               </Resource></ChildObjects></InformationRegister></MetaDataObject>";
    let select = |items: &str| {
        let query = parse(&format!("ВЫБРАТЬ {items} ИЗ РегистрСведений.Rates КАК T"))?;
        projection(
            &query,
            "InformationRegister.Rates",
            xml,
            &Declarations::default(),
        )
    };
    let fields = select("T.*, &Flag КАК A").unwrap();
    assert_eq!(
        fields,
        BTreeSet::from(["A", "Period", "Price"].map(String::from))
    );
    let paths = ["Rows.Price", "Rows.A"].map(|s| (false, parse_list_path(s, "Rows", &[]).unwrap()));
    let map = FieldMap::from_query_fields(fields, &paths).unwrap();
    assert_eq!(map.required_id(&paths[1].1).as_deref(), Some("4"));
    for other in [
        "U.*, &Flag КАК A",
        "T.*, &Flag КАК Price",
        "T.*, 1 КАК A",
        "T.*",
    ] {
        assert!(select(other).is_none());
    }
}
