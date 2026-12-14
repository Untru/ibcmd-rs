use ibcmd_moxel::{parse_and_render_moxel_gantt_chart_for_test, split_1c_braced_fields};

#[test]
fn gantt_v17_interval_variants_1106() {
    let donor = include_str!(
        "../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-gantt-multiple-levels/object-payload.txt"
    );
    let cases = include_str!(
        "../../../tests/fixtures/1c-fixtures/tools/coverage/trial_inputs/reports/1106-gantt.csv"
    );
    let fields = split_1c_braced_fields(donor.trim(), 0).unwrap();
    assert_eq!(fields[0], "19");
    assert!(parse_and_render_moxel_gantt_chart_for_test(donor.trim()).is_some());
    let mut failures = Vec::new();
    for (i, line) in cases.lines().skip(1).enumerate() {
        let mut record = fields[..27].to_vec();
        let cells: Vec<_> = line.split(',').collect();
        record[0] = cells[0];
        record[8..12].copy_from_slice(&cells[1..]);
        let text = format!("{{{}}}", record.join(","));
        if parse_and_render_moxel_gantt_chart_for_test(&text).is_none() {
            assert_ne!(i, 0, "control failed: {line}");
            failures.push(line);
        }
    }
    assert!(
        failures.is_empty(),
        "undecoded Gantt settings: {failures:?}"
    );
}
