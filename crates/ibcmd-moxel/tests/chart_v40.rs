//! Legacy 8.2 `Pie` chart record (`{11},{40,…}`), upgraded to the current
//! `{11},{74,…}` shape the way 8.3.27 does on `config import --out`.
//!
//! Fixture: `tests/fixtures/moxel_chart_v40_raw.txt`, 1 105 bytes — a stored
//! 8.2 chart payload, with the application title replaced by `Тест`. The
//! expected XML is the platform's own 8.3.27.2170 dump of the same record
//! after its `ibcmd infobase config import --out` round-trip (stored `40`
//! became `74`), with the same title substitution. Only the platform's
//! vocabulary UUIDs and layout remain; no application module or object text
//! is kept.

use ibcmd_moxel::parse_and_render_moxel_chart_for_test;

fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn legacy_v40_pie_chart_renders_as_the_native_v74() {
    let raw = include_str!("../../../tests/fixtures/moxel_chart_v40_raw.txt");
    let expected = include_str!("../../../tests/fixtures/moxel_chart_v40_expected.xml");

    let actual = parse_and_render_moxel_chart_for_test(raw).expect("the v40 chart parses");

    assert_eq!(normalize(&actual), normalize(expected));
}

#[test]
fn legacy_v40_chart_refuses_an_unmeasured_fixed_slot() {
    let raw = include_str!("../../../tests/fixtures/moxel_chart_v40_raw.txt");
    let mutated = raw.replacen("{11119017}", "{11119018}", 1);
    assert_ne!(mutated, raw);
    assert!(parse_and_render_moxel_chart_for_test(&mutated).is_none());
}
