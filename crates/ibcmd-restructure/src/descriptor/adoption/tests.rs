use super::*;
use std::io::Write;

const ID: &str = "00000000-0000-0000-0000-000000000015";

fn ordinary() -> String {
    format!("{{1,{{3,{{1,0,{ID}}},\"Own\",{{0}},\"\",0,0,{NIL_UUID},0}}}}")
}

#[test]
fn subscription_notify_is_only_an_ordinary_source_property_state() {
    let source = L::EVENT_SUBSCRIPTION_SOURCE;
    let header = |tail: &str| format!("{{3,{{1,0,{ID}}},\"Own\",{{0}},\"\",{tail}}}");
    let valid = header(&format!("1,1,{source},4,{NIL_UUID},0"));
    let got = normalize_descriptor(&valid).unwrap();
    assert_eq!(got.adopted.len(), 1);
    assert_eq!(
        got.adopted[0].properties,
        vec![(source.to_owned(), L::STATE_NOTIFY)]
    );
    assert!(normalize_descriptor(&header(&format!("1,1,{ID},4,{NIL_UUID},0"))).is_err());
    assert!(normalize_descriptor(&header(&format!("1,0,{NIL_UUID},1,{source},4,{{0}}"))).is_err());
}

#[test]
fn missing_comma_after_identity_is_not_proof_of_non_adoption() {
    let text = ordinary().replace("},\"Own\"", "}\"Own\"");
    assert!(adopted_object_from_plain(ID, text.as_bytes(), false).is_err());
}

#[test]
fn missing_comma_after_name_is_not_proof_of_non_adoption() {
    let text = ordinary().replace("\"Own\",{0}", "\"Own\"{0}");
    assert!(adopted_object_from_plain(ID, text.as_bytes(), false).is_err());
}

#[test]
fn an_empty_tail_field_is_not_proof_of_non_adoption() {
    let text = ordinary().replace(",0,0,", ",0,,0,");
    assert!(adopted_object_from_plain(ID, text.as_bytes(), false).is_err());
}

fn packed(bytes: &[u8]) -> Vec<u8> {
    let mut encoder =
        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

#[test]
fn unreadable_uuid_descriptor_is_not_an_empty_adoption_list() {
    for bytes in [b"not a deflate stream".to_vec(), packed(&[0xff])] {
        assert!(adopted_objects([(ID, bytes.as_slice())]).is_err());
    }
}

#[test]
fn a_foreign_first_header_cannot_prove_non_adoption() {
    let text = "{1,{3,{1,0,00000000-0000-0000-0000-000000000016},\"N\",{0},\"\",1,0,00000000-0000-0000-0000-000000000000,0}}";
    let bytes = packed(text.as_bytes());
    assert!(adopted_objects([(ID, bytes.as_slice())]).is_err());
}

#[test]
fn malformed_ordinary_tail_is_not_proof_of_non_adoption() {
    let text = format!(
        "{{1,{{3,{{1,0,{ID}}},\"N\",{{0}},\"\",0,999,00000000-0000-0000-0000-000000000000,0}}}}"
    );
    let bytes = packed(text.as_bytes());
    assert!(adopted_objects([(ID, bytes.as_slice())]).is_err());
}

#[test]
fn trailing_compressed_input_is_not_a_complete_descriptor() {
    let text = format!(
        "{{1,{{3,{{1,0,{ID}}},\"N\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}}}"
    );
    let mut bytes = packed(text.as_bytes());
    bytes.extend_from_slice(b"trailing");
    assert!(adopted_objects([(ID, bytes.as_slice())]).is_err());
}

#[test]
fn exact_header_spellings_keep_names_and_explicit_mapping() {
    let base = "00000000-0000-0000-0000-000000000016";
    for (version, identity, tail) in [
        ("3", "1", format!("1,0,{base},0")),
        ("2", "1", format!("1,0,{base}")),
        ("1", "0", "1,0".into()),
    ] {
        let text = format!(
            "{{1,{{{version},{{{identity},0,{ID}}},\"Русский, \"\"имя\"\"\",{{0}},\"\",{tail}}}}}"
        );
        let bytes = packed(text.as_bytes());
        let objects = adopted_objects([(ID, bytes.as_slice())]).unwrap();
        assert_eq!(objects.len(), 1);
        assert_eq!(objects[0].uuid, ID);
        assert_eq!(objects[0].name, "Русский, \"имя\"");
        assert_eq!(
            objects[0].extends.as_deref(),
            if version == "1" { None } else { Some(base) }
        );
    }
}

#[test]
fn quoted_lookalikes_and_adopted_children_are_not_owner_adoptions() {
    use crate::brace::Brace;
    let fake = format!("{{3,{{1,0,{ID}}},\"Fake\",{{0}},\"\",1,0,{NIL_UUID},0}}");
    let header = Brace::list(vec![
        Brace::num(3),
        Brace::list(vec![Brace::num(1), Brace::num(0), Brace::atom(ID)]),
        Brace::str("Own"),
        Brace::list(vec![Brace::num(0)]),
        Brace::str(fake),
        Brace::num(0),
        Brace::num(0),
        Brace::atom(NIL_UUID),
        Brace::num(0),
    ]);
    let plain = crate::brace::serialize_row(&Brace::list(vec![Brace::num(1), header]));
    let bytes = packed(&plain);
    assert!(
        adopted_objects([(ID, bytes.as_slice())])
            .unwrap()
            .is_empty()
    );
    let text = format!(
        "{{1,{{3,{{1,0,{ID}}},\"Own\",{{0}},\"\",0,0,{NIL_UUID},0}},{{3,{{1,0,00000000-0000-0000-0000-000000000016}},\"Child\",{{0}},\"\",1,0,{NIL_UUID},0}}}}"
    );
    let bytes = packed(text.as_bytes());
    assert!(
        adopted_objects([(ID, bytes.as_slice())])
            .unwrap()
            .is_empty()
    );
}

#[test]
fn unsupported_headers_and_counts_do_not_disappear() {
    for tail in [
        "5,0,x,0",
        "1,18446744073709551615",
        "1,1,not-a-property,2,x,0",
        "1,0,not-an-extended-uuid,0",
    ] {
        let text = format!("{{1,{{3,{{1,0,{ID}}},\"Name\",{{0}},\"\",{tail}}}}}");
        let bytes = packed(text.as_bytes());
        assert!(adopted_objects([(ID, bytes.as_slice())]).is_err(), "{tail}");
    }
}

#[test]
fn a_localized_value_list_is_not_a_metadata_header() {
    let text = format!(
        "{{1,{{3,{{1,0,{ID}}},\"Own\",{{0}},\"\",0,0,{NIL_UUID},0}},{{1,{{0,\"ru\",\"Caption\"}},\"Value\"}}}}"
    );
    let bytes = packed(text.as_bytes());
    assert!(
        adopted_objects([(ID, bytes.as_slice())])
            .unwrap()
            .is_empty()
    );
}

#[test]
fn the_manifest_configuration_root_cannot_be_an_ordinary_owner_descriptor() {
    let text = format!("{{1,{{3,{{1,0,{ID}}},\"Own\",{{0}},\"\",0,0,{NIL_UUID},0}}}}");
    assert!(adopted_object_from_plain(ID, text.as_bytes(), true).is_err());
    assert!(
        adopted_object_from_plain(ID, text.as_bytes(), false)
            .unwrap()
            .is_none()
    );
}
