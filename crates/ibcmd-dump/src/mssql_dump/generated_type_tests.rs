use super::{metadata_text_row_from_text, parse_indexed_generated_types_from_text};
use ibcmd_format_schema::SlotAccounting;
use ibcmd_format_schema::generated_types::OWNERS;
use std::collections::BTreeSet;

#[test]
fn every_owner_revision_indexes_only_its_declared_type_slots() {
    let uuid = "11111111-1111-4111-8111-111111111111";
    let header = format!(
        r#"{{3,{{1,0,{uuid}}},"Sample",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}}"#
    );
    for owner in OWNERS {
        let kind = owner.kind;
        for revision in owner.revisions {
            let mut expected = BTreeSet::new();
            let mut fields = Vec::new();
            for (position, slot) in revision.slots.iter().enumerate() {
                use SlotAccounting::*;
                let id = format!("22222222-2222-4222-8222-{position:012}");
                fields.push(match *slot {
                    RevisionTag => revision.revision_tag.to_owned(),
                    Header => header.clone(),
                    WrappedHeader => format!("{{0,{header}}}"),
                    AttributeBody => format!(r#"{{27,{{2,{header},{{"Pattern"}}}}}}"#),
                    GeneratedTypeId(category) => {
                        if owner.indexes(category) {
                            let ty = owner.types.iter().find(|t| t.category == category).unwrap();
                            expected.insert((
                                id.clone(),
                                format!("cfg:{}.Sample", ty.designer_type_prefix),
                            ));
                        }
                        id
                    }
                    GeneratedValueId(_) => id,
                    ConstDefault(value) => value.to_owned(),
                    _ => "0".to_owned(),
                });
            }
            assert!(!expected.is_empty());
            let raw = format!("{{1,{{{}}},0}}", fields.join(","));
            let row = metadata_text_row_from_text(uuid, raw).unwrap();
            let entries = parse_indexed_generated_types_from_text(&row).unwrap();
            let actual = entries
                .into_iter()
                .map(|e| (e.type_id, e.reference))
                .collect::<BTreeSet<_>>();
            assert_eq!(actual, expected, "{kind:?} {}", revision.revision_tag);
        }
    }
}
