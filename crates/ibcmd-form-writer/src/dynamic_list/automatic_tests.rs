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
