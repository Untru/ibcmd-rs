use super::*;

#[test]
fn service_group_count_moves_suffix_only() {
    let mut fields = vec!["0"; 31];
    fields[0] = "22";
    fields[10] = "1";
    fields[14] = "2";
    fields[15] = "2";
    fields[21] = "1";
    fields[24] = "1";
    fields[28] = "3";
    fields[29] = "3";
    let refs = BTreeMap::new();
    let properties = measured_slots::read("ContextMenu", &fields, &refs, false);
    assert!(properties.is_empty(), "{properties:?}");
    fields[12] = "42";
    fields[24] = "0";
    let properties = measured_slots::read("ContextMenu", &fields, &refs, false);
    let mut xml = String::new();
    measured_slots::emit(&mut xml, &properties, 1, false);
    assert!(xml.contains("<Width>42</Width>"));
    assert!(xml.contains("<Visible>false</Visible>"));
    fields[21] = "2";
    assert!(measured_slots::read("ContextMenu", &fields, &refs, false).is_empty());
}
