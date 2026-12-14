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
    for line in cases.lines().skip(1) {
        let mut record = fields[..27].to_vec();
        let cells: Vec<_> = line.split(',').collect();
        record[0] = cells[0];
        record[8..12].copy_from_slice(&cells[1..]);
        let text = format!("{{{}}}", record.join(","));
        let xml = parse_and_render_moxel_gantt_chart_for_test(&text)
            .unwrap_or_else(|| panic!("undecoded Gantt settings: {line}"));
        let scale = if cells[1] == "3" { "Auto" } else { "AllData" };
        let auto = cells[4] == "1";
        assert!(xml.contains(&format!(
            "<d3p1:keepScaleVariant>{scale}</d3p1:keepScaleVariant>"
        )));
        assert!(xml.contains(&format!(
            "<d3p1:autoFullInterval>{auto}</d3p1:autoFullInterval>"
        )));
    }
    for (slot, invalid) in [(8, "999"), (11, "2")] {
        let mut record = fields[..27].to_vec();
        record[0] = "17";
        record[slot] = invalid;
        assert!(
            parse_and_render_moxel_gantt_chart_for_test(&format!("{{{}}}", record.join(",")))
                .is_none()
        );
    }
}
