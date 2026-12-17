use formats_xml::{
    characteristics,
    emit::{Envelope, render},
};
use morph1c_core::{engine::Decoded, ir::PropertyValue};
use morph1c_pipeline::{Format, registry::FormatRegistry};

fn designer_envelope() -> Envelope {
    Envelope {
        bom: false,
        eol: "\n",
        indent_unit: "\t",
        decl: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>",
        trailing_eol: true,
        escape_gt: true,
        escape_quot: false,
        text_eol: "\n",
    }
}

#[test]
fn edt_characteristics_accepts_omitted_unset_fields_and_emits_designer_defaults() {
    let edt = br#"<root xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:core="http://g5.1c.ru/v8/dt/mcore">
  <characteristics>
    <characteristicTypes>Catalog.ExtraSets.TabularSection.Attributes</characteristicTypes>
    <keyField>Catalog.ExtraSets.TabularSection.Attributes.Attribute.Property</keyField>
    <typesFilterField>Catalog.ExtraSets.TabularSection.Attributes.Attribute.SetName</typesFilterField>
    <typesFilterValue xsi:type="core:StringValue">
      <value>Catalog_Sample</value>
    </typesFilterValue>
    <characteristicValues>Catalog.Sample.TabularSection.Attributes</characteristicValues>
    <objectField>Catalog.Sample.TabularSection.Attributes.StandardAttribute.Ref</objectField>
    <typeField>Catalog.Sample.TabularSection.Attributes.Attribute.Property</typeField>
    <valueField>Catalog.Sample.TabularSection.Attributes.Attribute.Value</valueField>
  </characteristics>
</root>"#;
    let parsed = formats_xml::parse(edt).unwrap();
    let value = match characteristics::decode_edt(&parsed.root) {
        Decoded::Present(v) => v,
        Decoded::Error(e) => panic!("expected Present, got Error: {e}"),
        Decoded::Absent => panic!("expected Present, got Absent"),
    };
    let designer_el = characteristics::emit_designer("", "Characteristics", &value).unwrap();
    let xml = String::from_utf8(render(&designer_envelope(), &designer_el)).unwrap();
    assert!(
        xml.contains("<xr:DataPathField>-1</xr:DataPathField>"),
        "{xml}"
    );
    assert!(
        xml.contains("<xr:MultipleValuesUseField>-1</xr:MultipleValuesUseField>"),
        "{xml}"
    );
    assert!(
        xml.contains("<xr:MultipleValuesKeyField>-1</xr:MultipleValuesKeyField>"),
        "{xml}"
    );
    assert!(
        xml.contains("<xr:MultipleValuesOrderField>-1</xr:MultipleValuesOrderField>"),
        "{xml}"
    );
    assert!(
        xml.contains("from=\"Catalog.Sample.TabularSection.Attributes\""),
        "{xml}"
    );
    assert!(
        xml.contains(
            "<xr:ValueField>Catalog.Sample.TabularSection.Attributes.Attribute.Value</xr:ValueField>"
        ),
        "{xml}"
    );
}

#[test]
fn exchange_plan_attribute_choice_parameters_convert_from_edt_to_designer() {
    let edt = br#"<?xml version="1.0" encoding="UTF-8"?>
<mdclass:ExchangePlan xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:core="http://g5.1c.ru/v8/dt/mcore" xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="11111111-2222-4333-8444-555555555551">
  <name>SamplePlan</name>
  <useStandardCommands>true</useStandardCommands>
  <codeLength>9</codeLength>
  <descriptionLength>25</descriptionLength>
  <codeAllowedLength>Variable</codeAllowedLength>
  <attributes uuid="11111111-2222-4333-8444-555555555552">
    <name>Channel</name>
    <type>
      <types>Boolean</types>
    </type>
    <minValue xsi:type="core:UndefinedValue"/>
    <maxValue xsi:type="core:UndefinedValue"/>
    <choiceParameters>
      <name>Filter.Active</name>
      <value xsi:type="core:BooleanValue">
        <value>true</value>
      </value>
    </choiceParameters>
    <fillValue xsi:type="core:UndefinedValue"/>
  </attributes>
</mdclass:ExchangePlan>"#;

    let edt_reg = FormatRegistry::for_format(Format::Edt).unwrap();
    let des_reg = FormatRegistry::for_format(Format::Designer).unwrap();
    let obj = (edt_reg.get("ExchangePlan").unwrap().read)(edt).unwrap();
    let out =
        String::from_utf8((des_reg.get("ExchangePlan").unwrap().write)(&obj).unwrap()).unwrap();
    assert!(out.contains("<app:item name=\"Filter.Active\">"), "{out}");
    assert!(out.contains("true</app:value>"), "{out}");
}

#[test]
fn information_register_resource_without_min_value_converts_from_edt_to_designer() {
    let edt = br#"<?xml version="1.0" encoding="UTF-8"?>
<mdclass:InformationRegister xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:core="http://g5.1c.ru/v8/dt/mcore" xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="22222222-2222-4333-8444-555555555551">
  <name>SampleRegister</name>
  <useStandardCommands>true</useStandardCommands>
  <resources uuid="22222222-2222-4333-8444-555555555552">
    <name>State</name>
    <type>
      <types>String</types>
      <stringQualifiers>
        <length>20</length>
      </stringQualifiers>
    </type>
    <maxValue xsi:type="core:UndefinedValue"/>
    <fillValue xsi:type="core:UndefinedValue"/>
  </resources>
</mdclass:InformationRegister>"#;

    let edt_reg = FormatRegistry::for_format(Format::Edt).unwrap();
    let des_reg = FormatRegistry::for_format(Format::Designer).unwrap();
    let obj = (edt_reg.get("InformationRegister").unwrap().read)(edt).unwrap();
    let res = obj
        .children
        .iter()
        .find(|child| child.kind.as_str() == "InformationRegister.Resource")
        .unwrap();
    assert!(matches!(
        res.properties
            .iter()
            .find(|(id, _)| *id == morph1c_core::spec::ir_child::F_MIN_VALUE),
        Some((_, PropertyValue::Value(v))) if v.scalar.is_none()
    ));
    let out = String::from_utf8((des_reg.get("InformationRegister").unwrap().write)(&obj).unwrap())
        .unwrap();
    assert!(out.contains("<MinValue xsi:nil=\"true\"/>"), "{out}");
}

#[test]
fn sparse_characteristic_links_preserve_bound_fields_and_reject_invalid_leaves() {
    let decode = |body: &str| {
        let doc = format!(
            "<root><characteristics><keyField>Key</keyField>{body}</characteristics></root>"
        );
        characteristics::decode_edt(&formats_xml::parse(doc.as_bytes()).unwrap().root)
    };
    for (body, object, value) in [
        (
            "<typeField>Kind</typeField><valueField>Data</valueField>",
            "-1",
            "Data",
        ),
        (
            "<objectField>Ref</objectField><typeField>Kind</typeField>",
            "Ref",
            "-1",
        ),
        (
            "<objectField>0</objectField><typeField>Kind</typeField><valueField>0</valueField>",
            "0",
            "0",
        ),
    ] {
        let Decoded::Present(ir) = decode(body) else {
            panic!("{body}")
        };
        let el = characteristics::emit_designer("", "Characteristics", &ir).unwrap();
        let bytes = render(&designer_envelope(), &el);
        let xml = std::str::from_utf8(&bytes).unwrap();
        assert!(xml.contains(&format!("<xr:ObjectField>{object}</xr:ObjectField>")));
        assert!(xml.contains(&format!("<xr:ValueField>{value}</xr:ValueField>")));
        let parsed = formats_xml::parse(&bytes).unwrap();
        let Decoded::Present(back) = characteristics::decode_designer(&parsed.root) else {
            panic!("{xml}")
        };
        assert_eq!(ir, back);
        let edt = characteristics::emit_edt(&back).unwrap();
        let normalized = String::from_utf8(render(&designer_envelope(), &edt[0])).unwrap();
        assert!(normalized.contains(&format!("<objectField>{object}</objectField>")));
        assert!(normalized.contains(&format!("<valueField>{value}</valueField>")));
    }
    for body in [
        "<valueField>Data</valueField>",
        "<objectField>Ref</objectField><objectField>Ref</objectField><typeField>Kind</typeField>",
        "<typeField>Kind</typeField><extra/>",
    ] {
        assert!(matches!(decode(body), Decoded::Error(_)), "{body}");
    }
}

#[test]
fn business_process_top_level_attribute_choice_parameters_roundtrip() {
    let edt = include_bytes!(
        "fixtures/repro-sparse-cases/business-process-attribute-choice-parameters.mdo"
    );
    let edt_reg = FormatRegistry::for_format(Format::Edt).unwrap();
    let des_reg = FormatRegistry::for_format(Format::Designer).unwrap();
    let obj = (edt_reg.get("BusinessProcess").unwrap().read)(edt).unwrap();
    let designer =
        String::from_utf8((des_reg.get("BusinessProcess").unwrap().write)(&obj).unwrap()).unwrap();
    assert!(
        designer.contains("<app:item name=\"Filter.Active\">"),
        "{designer}"
    );
    assert!(designer.contains("false</app:value>"), "{designer}");
    let back = (des_reg.get("BusinessProcess").unwrap().read)(designer.as_bytes()).unwrap();
    let re_edt =
        String::from_utf8((edt_reg.get("BusinessProcess").unwrap().write)(&back).unwrap()).unwrap();
    assert!(
        re_edt.contains("<choiceParameters>") && re_edt.contains("<name>Filter.Active</name>"),
        "{re_edt}"
    );
}

#[test]
fn cct_predefined_folders_accept_missing_type_at_root_and_nested_levels() {
    let edt =
        include_bytes!("fixtures/repro-sparse-cases/cct-predefined-nested-folder-without-type.mdo");
    let edt_reg = FormatRegistry::for_format(Format::Edt).unwrap();
    let obj = (edt_reg.get("ChartOfCharacteristicTypes").unwrap().read)(edt).unwrap();
    let predefined = obj
        .properties
        .iter()
        .find_map(|(id, value)| {
            (*id == morph1c_core::spec::metadata::chart_of_characteristic_types::F_PREDEFINED)
                .then_some(value)
        })
        .expect("predefined field must decode");
    let PropertyValue::List(items) = predefined else {
        panic!("expected predefined list");
    };
    assert_eq!(items.len(), 2);

    // Leaf items without <type> must still fail closed.
    let missing_leaf_type = br#"<r><predefined>
      <items id="32000000-0000-4000-8000-000000000010">
        <name>BadLeaf</name>
        <description>Leaf missing type</description>
        <code>000000010</code>
      </items>
    </predefined></r>"#;
    let parsed = formats_xml::parse(missing_leaf_type).unwrap();
    assert!(matches!(
        formats_xml::predefined_cct::decode_edt(&parsed.root),
        Decoded::Error(ref message) if message.contains("missing <type>")
    ));
}

#[test]
fn text_doc_field_ext_info_border_color_roundtrips() {
    use formats_xml::form::{FormDialect, read_form, write_form};

    let edt = include_bytes!("fixtures/repro-sparse-cases/text-doc-field-border-color.form");
    let body = read_form(FormDialect::Edt, edt).unwrap();
    let designer_bytes = write_form(FormDialect::Designer, &body).unwrap();
    let designer = String::from_utf8(designer_bytes.clone()).unwrap();
    assert!(
        designer.contains("<BorderColor>style:FormBackColor</BorderColor>"),
        "{designer}"
    );
    let back = read_form(FormDialect::Designer, &designer_bytes).unwrap();
    let re_edt = String::from_utf8(write_form(FormDialect::Edt, &back).unwrap()).unwrap();
    assert!(
        re_edt.contains("<borderColor xsi:type=\"core:ColorRef\">")
            && re_edt.contains("<color>Style.FormBackColor</color>"),
        "{re_edt}"
    );
}
