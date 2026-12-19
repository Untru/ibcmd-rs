use ibcmd_moxel::{
    MoxelMerge, normalize_moxel_merge_order, parse_moxel_merge_regions, push_moxel_merge_xml,
};

#[test]
fn preserves_three_identical_column_merges_on_export() {
    let stored = "{3,\
{0,-1,7,-1,0,00000000-0000-0000-0000-000000000000},\
{0,-1,7,-1,0,00000000-0000-0000-0000-000000000000},\
{0,-1,7,-1,0,00000000-0000-0000-0000-000000000000}}";
    let (merges, horizontal, vertical) = parse_moxel_merge_regions(&[stored]);
    assert!(horizontal.is_empty());
    assert!(vertical.is_empty());
    assert_eq!(merges.len(), 3);
    for merge in &merges {
        assert_eq!(
            (merge.row, merge.column, merge.height, merge.width),
            (-1, 0, 0, 7)
        );
        assert_eq!(merge.columns_id, None);
    }

    let mut xml = String::new();
    for merge in &merges {
        push_moxel_merge_xml(&mut xml, merge);
    }
    assert_eq!(xml.matches("<merge>").count(), 3);
    assert_eq!(xml.matches("<r>-1</r>").count(), 3);
    assert_eq!(xml.matches("<c>0</c>").count(), 3);
    assert_eq!(xml.matches("<w>7</w>").count(), 3);
}

#[test]
fn preserves_duplicate_unbounded_merges_while_deduplicating_finite_ones() {
    let mut merges = vec![
        MoxelMerge {
            row: 2,
            column: 0,
            height: 0,
            width: 1,
            columns_id: None,
        },
        MoxelMerge {
            row: 0,
            column: 0,
            height: 0,
            width: 1,
            columns_id: None,
        },
        MoxelMerge {
            row: 0,
            column: 0,
            height: 0,
            width: 1,
            columns_id: None,
        },
        MoxelMerge {
            row: -1,
            column: 0,
            height: 0,
            width: 7,
            columns_id: None,
        },
        MoxelMerge {
            row: -1,
            column: 0,
            height: 0,
            width: 7,
            columns_id: None,
        },
        MoxelMerge {
            row: 1,
            column: -1,
            height: 1,
            width: 0,
            columns_id: None,
        },
        MoxelMerge {
            row: 1,
            column: -1,
            height: 1,
            width: 0,
            columns_id: None,
        },
    ];
    normalize_moxel_merge_order(&mut merges);
    let coords: Vec<(i32, i32, i32, i32)> = merges
        .iter()
        .map(|m| (m.row, m.column, m.height, m.width))
        .collect();
    assert_eq!(
        coords,
        vec![
            (0, 0, 0, 1),
            (2, 0, 0, 1),
            (-1, 0, 0, 7),
            (-1, 0, 0, 7),
            (1, -1, 1, 0),
            (1, -1, 1, 0),
        ]
    );
}
