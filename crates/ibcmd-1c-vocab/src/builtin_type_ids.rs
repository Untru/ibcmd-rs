//! Re-exports the compiler's built-in type table from `ibcmd-format-schema`.

pub use ibcmd_format_schema::builtin_types::{
    FIXED_ARRAY_TYPE, builtin_type_id, builtin_type_qname,
};

#[cfg(test)]
mod tests {
    use ibcmd_format_schema::builtin_types::{BUILTIN_LOCAL_TYPES, BUILTIN_TYPES};

    use super::*;

    /// Every type of this table that the exporter's `builtin_type_reference`
    /// also knows, it names the same.
    #[test]
    fn exporter_table_names_the_same_types() {
        let mut compiler_only = Vec::new();
        for (name, id) in BUILTIN_TYPES
            .iter()
            .map(|entry| (entry.qname, entry.id))
            .chain(BUILTIN_LOCAL_TYPES.iter().copied())
        {
            assert_eq!(builtin_type_id(name), Some(id), "{name}");
            let qname = builtin_type_qname(id).unwrap();
            if qname != name {
                // A second name of the same id (`cfg:AnyRef`), read only.
                continue;
            }
            match crate::builtin_type_reference(id) {
                None => compiler_only.push(qname),
                Some(reference) if reference == qname => {}
                Some(reference) => {
                    assert!(
                        BUILTIN_LOCAL_TYPES.iter().any(|(local, _)| *local == qname),
                        "{qname}: the exporter writes {reference}"
                    );
                    assert_eq!(
                        reference.split_once(':').map(|(_, local)| local),
                        qname.split_once(':').map(|(_, local)| local),
                        "{qname}: {reference}"
                    );
                    assert_eq!(builtin_type_id(reference), Some(id), "{qname}: {reference}");
                }
            }
        }
        assert_eq!(
            compiler_only,
            [
                "v8:FillChecking",
                "dcsset:SettingsComposer",
                "dcsset:Filter",
                "dcsset:DataCompositionComparisonType",
                "dcsset:DataCompositionFieldPlacement",
                "dcscor:DataCompositionSortDirection",
                "dcscor:DataCompositionGroupType",
                "dcscor:DataCompositionPeriodAdditionType",
                "dcscor:Field",
                "ent:ComparisonType",
                "d0p1:ConditionalAppearance",
            ]
        );
    }
}
