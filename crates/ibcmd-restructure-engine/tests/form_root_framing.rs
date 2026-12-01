//! Native public root-frame corpus. No platform or database process is started.
use ibcmd_cf::archive::decode_packed_archive;
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
use ibcmd_form_schema::{
    FormRootMemberKind, FormRootPrefixSchema, form_root_trailer_optional_blocks,
};
use ibcmd_restructure::configuration_service::inflate_complete_row;
use std::path::PathBuf;
const ARCHIVES: &[&str] = &[
    "tests/fixtures/full-matrix/configuration.cf",
    "tests/fixtures/file-infobase/tiny.cf",
    "tests/fixtures/external/empty_root_interface/input.cf",
    "tests/fixtures/external/empty_command/Version8_3_21/input.cf",
    "tests/fixtures/external/adopted/widened/input.cfe",
    "tests/fixtures/ut-chart-policy/explicit-english-zero-series/source.cf",
    "tests/fixtures/external/adopted/form_events/input.cfe",
    "tests/fixtures/external/adopted/subscription/input.cfe",
    "tests/fixtures/external/adopted/foreign_links/input.cfe",
    "tests/fixtures/external/adopted/role/input.cfe",
    "tests/fixtures/external/adopted/exchange_plan/input.cfe",
    "tests/fixtures/external/dynamic_list_default_picture/Version8_3_19/input.cf",
    "tests/fixtures/external/dynamic_list_default_picture/Version8_3_18/input.cf",
    "tests/fixtures/external/default_style/input.cf",
    "tests/fixtures/external/adopted/props_b2/input.cfe",
    "tests/fixtures/external/adopted/document_children/input.cfe",
    "tests/fixtures/external/config_compat/c21_e24/input.cf",
    "tests/fixtures/external/adopted/catalog_object_module/input.cfe",
    "tests/fixtures/external/config_compat/c19_e12/input.cf",
    "tests/fixtures/external/config_compat/c10_e27/input.cf",
    "tests/fixtures/external/adopted/catalog_modules/input.cfe",
    "tests/fixtures/external/configinfo_mismatch/input.cfe",
    "tests/fixtures/external/compat_forms/cf_8_3_19/input.cf",
    "tests/fixtures/external/compat_forms/cf_8_3_18/input.cf",
    "tests/fixtures/external/compat_forms/cfe_8_3_19/input.cfe",
    "tests/fixtures/external/compat_forms/cfe_8_3_18/input.cfe",
    "tests/fixtures/external/adopted/module_b1/input.cfe",
    "tests/fixtures/external/closed_module/input.cfe",
    "tests/fixtures/external/choice_list_dates/input.cf",
    "tests/fixtures/external/v85_form/input.cfe",
    "tests/fixtures/external/v85_extension_inputs/roots_captions_v85/input.cfe",
    "tests/fixtures/external/v85_extension_inputs/adopted_form_no_base/input.cfe",
    "tests/fixtures/eds-matrix/configuration.cf",
    "tests/fixtures/external/old_roots/v66/input.cf",
    "tests/fixtures/external/adopted/props_b1/input.cfe",
    "tests/fixtures/external/adopted/module_b0/input.cfe",
    "tests/fixtures/external/old_roots/v59_form/input.cf",
    "tests/fixtures/external/adopted/module_all/input.cfe",
    "tests/fixtures/external/adopted/form_events_shared/input.cfe",
    "tests/fixtures/external/old_roots/v59/input.cf",
    "tests/fixtures/external/old_roots/v52/input.cf",
    "tests/fixtures/external/old_roots/ext_v66/input.cfe",
    "tests/fixtures/external/adopted/kinds/input.cfe",
    "tests/fixtures/external/adopted/props_b0/input.cfe",
    "tests/fixtures/external/form_events_8_3_22/input.cfe",
    "tests/fixtures/external/form_events/input.cfe",
    "tests/fixtures/external/main_filter/cfe/input.cfe",
    "tests/fixtures/external/extension_roots/values_v85/input.cfe",
    "tests/fixtures/external/adopted/props_all/input.cfe",
    "tests/fixtures/external/main_filter/cf/input.cf",
    "tests/fixtures/external/extension_roots/values/input.cfe",
    "tests/fixtures/external/extension_roots/unknown_property_compat14/input.cfe",
    "tests/fixtures/external/nested_subsystems/input.cf",
    "tests/fixtures/external/extension_roots/unknown_property/input.cfe",
    "tests/fixtures/external/extension_roots/spellings/input.cfe",
    "tests/fixtures/external/home_page/two_variable/input.cf",
    "tests/fixtures/external/home_page/two_equal_bottom/input.cf",
    "tests/fixtures/external/extension_roots/roles/input.cfe",
    "tests/fixtures/external/home_page/two_equal/input.cf",
    "tests/fixtures/external/extension_roots/modules/input.cfe",
    "tests/fixtures/external/home_page/one_column_v85/input.cf",
    "tests/fixtures/external/export_notes/wrong_kind.cf",
    "tests/fixtures/external/export_notes/withheld_form.cf",
    "tests/fixtures/external/export_notes/unresolved_search_form.cf",
    "tests/fixtures/external/export_notes/metadata_miss.cf",
    "tests/fixtures/external/home_page/one_column_top/input.cf",
    "tests/fixtures/external/home_page/one_column/input.cf",
    "tests/fixtures/external/group_behavior_extension/Version8_3_14/input.cfe",
    "tests/fixtures/external/group_behavior/Version8_3_20/input.cf",
    "tests/fixtures/external/group_behavior/Version8_3_19/input.cf",
    "tests/fixtures/external/adopted/predefined/input.cfe",
    "tests/fixtures/external/adopted/module_b2/input.cfe",
    "tests/fixtures/external/test_extension/input.cfe",
    "tests/fixtures/external/template_fonts/input.cfe",
    "tests/fixtures/external/search_form/input.cf",
    "tests/fixtures/external/role_rights/new_true_emt_false/input.cf",
    "tests/fixtures/external/role_rights/new_false_emt_true/input.cf",
    "tests/fixtures/external/page_breaks/horizontal/input.cf",
    "tests/fixtures/external/page_breaks/both/input.cf",
    "tests/fixtures/external/upgrade/exchange_plan/v36.cf",
    "tests/fixtures/external/upgrade/exchange_plan/v35.cf",
    "tests/fixtures/external/upgrade/exchange_plan/old_headers_2.cf",
    "tests/fixtures/external/upgrade/exchange_plan/old_headers.cf",
    "tests/fixtures/external/upgrade/exchange_plan/current.cf",
    "tests/fixtures/external/upgrade/exchange_plan/constant_v14.cf",
    "tests/fixtures/external/unnumbered_additions/Version8_3_18/input.cf",
];

#[test]
fn known_native_form_roots_keep_their_complete_prefix_and_footer_bounds() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut roots = 0;
    for path in ARCHIVES {
        let file = std::fs::File::open(repo.join(path)).unwrap();
        let size = file.metadata().unwrap().len();
        let archive = decode_packed_archive(
            file,
            ResourceLimits::for_input_bytes(size),
            StorageProfileId::parse("storage:test").unwrap(),
        )
        .unwrap();
        for entry in archive.entries() {
            let Ok(plain) = inflate_complete_row(entry.payload()) else {
                continue;
            };
            let Ok(text) = std::str::from_utf8(&plain) else {
                continue;
            };
            let lead = text
                .trim_start_matches('\u{feff}')
                .trim_start()
                .strip_prefix('{')
                .and_then(|rest| rest.split_once(','))
                .map(|(field, _)| field.trim());
            if !matches!(lead, Some("3" | "4")) {
                continue;
            }
            let Ok(mut body) = ibcmd_form_body::parse_form_body_plain(text) else {
                continue;
            };
            if ibcmd_form_body::layout_8_5_1::is_form_body_8_5_1(&body) {
                body = ibcmd_form_body::layout_8_5_1::down_convert_form_body_8_5_1(&body)
                    .unwrap()
                    .0;
            }
            let fields = ibcmd_1c_text::split_1c_braced_fields(&body.layout, 0).unwrap();
            if !matches!(fields.first().map(|field| field.trim()), Some("49" | "50")) {
                continue;
            }
            let prefix = FormRootPrefixSchema::from_raw_layout(&fields, |slot| {
                let Some(value) = fields.get(slot).map(|field| field.trim()) else {
                    return FormRootMemberKind::Other;
                };
                if value.starts_with('{') {
                    FormRootMemberKind::Record
                } else if uuid::Uuid::parse_str(value).is_ok() {
                    FormRootMemberKind::Uuid
                } else if value.parse::<i128>().is_ok() {
                    FormRootMemberKind::Integer
                } else {
                    FormRootMemberKind::Other
                }
            })
            .unwrap_or_else(|| panic!("native required prefix: {path}"));
            assert!(
                form_root_trailer_optional_blocks(
                    fields.first().copied(),
                    &fields[prefix.trailer_start()..]
                )
                .is_some(),
                "native footer: {path}"
            );
            if let Err(error) = body.validate_native_layout() {
                panic!("native control admission: {path}: {error:#}");
            }
            roots += 1;
        }
    }
    assert!(roots >= 222, "lost known native roots: {roots}");
}
