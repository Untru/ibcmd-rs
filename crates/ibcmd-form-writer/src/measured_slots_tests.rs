use super::*;

#[test]
fn normalize_import_spellings() -> Result<()> {
    for (alias, expected) in [
        ("GroupBox", "StrongSeparation"),
        ("Margin", "NormalSeparation"),
        ("Line", "WeakSeparation"),
    ] {
        assert_eq!(
            parse_form_group_representation_xml(FormReadMode::PreserveExplicit, alias)?,
            parse_form_group_representation_xml(FormReadMode::PreserveExplicit, expected)?
        );
    }
    for tag in ["Form", "UsualGroup", "Page"] {
        let rule = ibcmd_schema::form_slots::property(tag, "ChildrenAlign").unwrap();
        for (alias, expected) in &rule.replacement {
            assert_eq!(
                ibcmd_schema::form_slots::canonical(tag, "ChildrenAlign", alias),
                expected.as_deref().unwrap()
            );
        }
    }
    Ok(())
}
