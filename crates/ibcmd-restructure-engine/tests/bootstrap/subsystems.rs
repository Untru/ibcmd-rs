use super::*;
use ibcmd_restructure::{
    brace::parse_row_strict,
    service_cache::{CACHE_C40AAFD6, CACHE_CF8B5E0F, rows},
};
use ibcmd_restructure_engine::restructure::caches::{help_props::HelpProps, synonyms::Synonyms};

fn caches(
    plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan,
) -> BTreeMap<String, Vec<u8>> {
    plan.params
        .iter()
        .filter(|r| r.name.ends_with(".si"))
        .map(|r| (r.name.clone(), inflate(&r.bytes).unwrap()))
        .collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn restage_versions(input: &mut BootstrapInput) {
    let names: Vec<String> = input
        .staged_rows
        .keys()
        .filter(|k| k.as_str() != "versions")
        .cloned()
        .collect();
    input.staged_rows.insert(
        "versions".into(),
        deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
    );
}

fn subsystem_source(profile: BootstrapProfile, mixed: bool) -> BootstrapInput {
    source_with_additions(
        profile,
        false,
        mixed.then_some(1),
        mixed,
        None,
        SourceAdditions {
            subsystems: true,
            ..Default::default()
        },
    )
    .0
}

/// Exact SHA-256 digests of all 16 `.si` caches measured on native
/// 1C:Enterprise 8.3.27.2214 and 8.5.1.1529 for `initial_subsystems`.
#[test]
fn initial_subsystems_match_all_16_native_si_digests_on_8_3_27_and_8_5_1() {
    type DigestCase<'a> = (BootstrapProfile, bool, [(&'a str, &'a str); 16]);
    let cases: &[DigestCase<'_>] = &[
        (
            BootstrapProfile::Platform83,
            false,
            [
                (
                    "0b698dcd-501d-42d9-892d-5a9157bc996a.si",
                    "4cd8bbc6f5e968624d15c37f21dd76ee0178957e3622c76ae017ed8a2ff1f94b",
                ),
                (
                    "1a621f0f-5568-4183-bd9f-f6ef670e7090.si",
                    "09ac1f37e916f9bc67a7a24cb434100fbecbb8d9d763dc08e470c37bf95e2778",
                ),
                (
                    "215d232c-9c9e-4f7c-8a87-142cd3797264.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "2203278d-ef4f-4f68-98f1-feb257d53ecc.si",
                    "d88494315e2937c4b3604235ddc47f263ae763ab2429501da9f8cbd0efb4e3b6",
                ),
                (
                    "42ed49cc-765d-4314-bc2d-af425af7bf13.si",
                    "09bde39394fb740132e9b4d93298b3e7d9695ae69c906577473d1b7e20ef2e65",
                ),
                (
                    "59274b8d-4447-4bf4-9d29-bfa099a1de37.si",
                    "f374722114f1b795936758ed74803bcc8918b8444ea37c4cfd21bb191e5c9c92",
                ),
                (
                    "a07b62f0-1f01-484a-93d9-d42764cedac0.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "c40aafd6-c889-4229-807a-851d0bc5bc97.si",
                    "3f8cde5524176fe059b58cbdffa22d01a560890a48699b2fde13b90b854b8c84",
                ),
                (
                    "c4629235-4823-4320-b8b5-1d08f4c6d612.si",
                    "110c575692a5c778477817ec24de9281b8278ddae8b4dc2b83120f1e9f7607d8",
                ),
                (
                    "c77bc206-5935-48ea-b32e-508a572d94f4.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "cf8b5e0f-5e46-4cf4-bc6f-204eae2c4e8a.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "e05c0074-0404-4b7a-835e-9cacd405960e.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "ea13a2c9-0c2f-40fa-b855-710387e3271d.si",
                    "525e4ca526e2bac5b668b5ac97c7fe6e19f5289e51a94e455f81e3caca333b31",
                ),
                (
                    "facbfffe-feb2-4d30-8930-a557b185e5c4.si",
                    "5190610f80afe7a4f75143843fbe5a1ae6139b639bdf9b66135beddcbd2c905a",
                ),
                (
                    "fd1b2a86-b7df-4f32-84e2-befd4f3a2331.si",
                    "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
                ),
                (
                    "fe8acd6a-22c9-4b5a-aeae-232a1c8324cb.si",
                    "53868d60053416cd1d325fe324998e0a8212f85a7aacc54d41e0b6f3baa6a755",
                ),
            ],
        ),
        (
            BootstrapProfile::Platform83,
            true,
            [
                (
                    "0b698dcd-501d-42d9-892d-5a9157bc996a.si",
                    "4cd8bbc6f5e968624d15c37f21dd76ee0178957e3622c76ae017ed8a2ff1f94b",
                ),
                (
                    "1a621f0f-5568-4183-bd9f-f6ef670e7090.si",
                    "0714f1dc4be1361140bb39983a4b9c04dc79d410091b5fb6e1d8264a1bceba26",
                ),
                (
                    "215d232c-9c9e-4f7c-8a87-142cd3797264.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "2203278d-ef4f-4f68-98f1-feb257d53ecc.si",
                    "1e5e2df819e30a6d3fbf29f877decab2b59cc1b6ef17b3138882ee7bded4d18c",
                ),
                (
                    "42ed49cc-765d-4314-bc2d-af425af7bf13.si",
                    "97e94b893d5702fe542e449b34cf8b2bae6745f7ecac651d35fd55651a212ecc",
                ),
                (
                    "59274b8d-4447-4bf4-9d29-bfa099a1de37.si",
                    "f374722114f1b795936758ed74803bcc8918b8444ea37c4cfd21bb191e5c9c92",
                ),
                (
                    "a07b62f0-1f01-484a-93d9-d42764cedac0.si",
                    "9ca89fe58f376de515d521d6cecc4f5dcb593d8a2c2ccb2e29011b709c048612",
                ),
                (
                    "c40aafd6-c889-4229-807a-851d0bc5bc97.si",
                    "e9c5fa794255b110cc72eee6d0ca606f9dc369de47b8d71dc19b0e032636353d",
                ),
                (
                    "c4629235-4823-4320-b8b5-1d08f4c6d612.si",
                    "88b960a491b7a77a96feb9549646195ed763f921e61f907872b35eac3f1188b8",
                ),
                (
                    "c77bc206-5935-48ea-b32e-508a572d94f4.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "cf8b5e0f-5e46-4cf4-bc6f-204eae2c4e8a.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "e05c0074-0404-4b7a-835e-9cacd405960e.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "ea13a2c9-0c2f-40fa-b855-710387e3271d.si",
                    "c09766aebc3cc399db7a7e26cc2993c9876073c0107545d4ed84dc8d469c99f6",
                ),
                (
                    "facbfffe-feb2-4d30-8930-a557b185e5c4.si",
                    "5190610f80afe7a4f75143843fbe5a1ae6139b639bdf9b66135beddcbd2c905a",
                ),
                (
                    "fd1b2a86-b7df-4f32-84e2-befd4f3a2331.si",
                    "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
                ),
                (
                    "fe8acd6a-22c9-4b5a-aeae-232a1c8324cb.si",
                    "9a21cf78b1dc8f3874563ecfb4d75878f4fe81cf450dd433b57a7efa5152e9d9",
                ),
            ],
        ),
        (
            BootstrapProfile::Platform85,
            false,
            [
                (
                    "0b698dcd-501d-42d9-892d-5a9157bc996a.si",
                    "4cd8bbc6f5e968624d15c37f21dd76ee0178957e3622c76ae017ed8a2ff1f94b",
                ),
                (
                    "1a621f0f-5568-4183-bd9f-f6ef670e7090.si",
                    "4a98ba6722a7649d9ec9c5550ec1024fd213eaf2132b663108038f73ff869b2f",
                ),
                (
                    "215d232c-9c9e-4f7c-8a87-142cd3797264.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "2203278d-ef4f-4f68-98f1-feb257d53ecc.si",
                    "d88494315e2937c4b3604235ddc47f263ae763ab2429501da9f8cbd0efb4e3b6",
                ),
                (
                    "42ed49cc-765d-4314-bc2d-af425af7bf13.si",
                    "09bde39394fb740132e9b4d93298b3e7d9695ae69c906577473d1b7e20ef2e65",
                ),
                (
                    "59274b8d-4447-4bf4-9d29-bfa099a1de37.si",
                    "f374722114f1b795936758ed74803bcc8918b8444ea37c4cfd21bb191e5c9c92",
                ),
                (
                    "a07b62f0-1f01-484a-93d9-d42764cedac0.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "c40aafd6-c889-4229-807a-851d0bc5bc97.si",
                    "3f8cde5524176fe059b58cbdffa22d01a560890a48699b2fde13b90b854b8c84",
                ),
                (
                    "c4629235-4823-4320-b8b5-1d08f4c6d612.si",
                    "110c575692a5c778477817ec24de9281b8278ddae8b4dc2b83120f1e9f7607d8",
                ),
                (
                    "c77bc206-5935-48ea-b32e-508a572d94f4.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "cf8b5e0f-5e46-4cf4-bc6f-204eae2c4e8a.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "e05c0074-0404-4b7a-835e-9cacd405960e.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "ea13a2c9-0c2f-40fa-b855-710387e3271d.si",
                    "525e4ca526e2bac5b668b5ac97c7fe6e19f5289e51a94e455f81e3caca333b31",
                ),
                (
                    "facbfffe-feb2-4d30-8930-a557b185e5c4.si",
                    "5190610f80afe7a4f75143843fbe5a1ae6139b639bdf9b66135beddcbd2c905a",
                ),
                (
                    "fd1b2a86-b7df-4f32-84e2-befd4f3a2331.si",
                    "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
                ),
                (
                    "fe8acd6a-22c9-4b5a-aeae-232a1c8324cb.si",
                    "53868d60053416cd1d325fe324998e0a8212f85a7aacc54d41e0b6f3baa6a755",
                ),
            ],
        ),
        (
            BootstrapProfile::Platform85,
            true,
            [
                (
                    "0b698dcd-501d-42d9-892d-5a9157bc996a.si",
                    "4cd8bbc6f5e968624d15c37f21dd76ee0178957e3622c76ae017ed8a2ff1f94b",
                ),
                (
                    "1a621f0f-5568-4183-bd9f-f6ef670e7090.si",
                    "736183ef300e1207cb4aa4497ac170102c1d34d4a447c87980e8f28862fa1a3d",
                ),
                (
                    "215d232c-9c9e-4f7c-8a87-142cd3797264.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "2203278d-ef4f-4f68-98f1-feb257d53ecc.si",
                    "aefa45a4426444b5b29da93b40ea29408b10573aa0752a707c8cade34e5b2d5b",
                ),
                (
                    "42ed49cc-765d-4314-bc2d-af425af7bf13.si",
                    "2fe4095bfc8c941be083a21b8822dd2321bb8160fc8114659bd0a271d5afc59f",
                ),
                (
                    "59274b8d-4447-4bf4-9d29-bfa099a1de37.si",
                    "f374722114f1b795936758ed74803bcc8918b8444ea37c4cfd21bb191e5c9c92",
                ),
                (
                    "a07b62f0-1f01-484a-93d9-d42764cedac0.si",
                    "a6f73e312234a5a1828805b49542902c97f4a504e08f7a1f27f0403746731d78",
                ),
                (
                    "c40aafd6-c889-4229-807a-851d0bc5bc97.si",
                    "20bccaea5af57615466e895d7bdb23918a72ef7a1407b35c34852f350539d0f3",
                ),
                (
                    "c4629235-4823-4320-b8b5-1d08f4c6d612.si",
                    "7bf37137509678e436a0b5ee665b64d53e03c2577f28b528a4aa819aa6257f02",
                ),
                (
                    "c77bc206-5935-48ea-b32e-508a572d94f4.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "cf8b5e0f-5e46-4cf4-bc6f-204eae2c4e8a.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "e05c0074-0404-4b7a-835e-9cacd405960e.si",
                    "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
                ),
                (
                    "ea13a2c9-0c2f-40fa-b855-710387e3271d.si",
                    "c09766aebc3cc399db7a7e26cc2993c9876073c0107545d4ed84dc8d469c99f6",
                ),
                (
                    "facbfffe-feb2-4d30-8930-a557b185e5c4.si",
                    "5190610f80afe7a4f75143843fbe5a1ae6139b639bdf9b66135beddcbd2c905a",
                ),
                (
                    "fd1b2a86-b7df-4f32-84e2-befd4f3a2331.si",
                    "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
                ),
                (
                    "fe8acd6a-22c9-4b5a-aeae-232a1c8324cb.si",
                    "9aabef7be04f84d11b5b08afee14af4a420e3be2d9eff02684e72a0b198cbb42",
                ),
            ],
        ),
    ];

    for &(profile, mixed, expected) in cases {
        let input = subsystem_source(profile, mixed);
        let output = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let actual = caches(&output);
        assert_eq!(actual.len(), 16);
        for (name, digest) in expected {
            assert_eq!(
                sha256_hex(&actual[name]),
                digest,
                "digest mismatch for {name} (profile={profile:?}, mixed={mixed}):\n{}",
                String::from_utf8_lossy(&actual[name])
            );
        }
    }
}

#[test]
fn initial_subsystems_mix_with_enums_registers_commands_and_functional_options() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let input = source_with_additions(
            profile,
            false,
            Some(1),
            true,
            None,
            SourceAdditions {
                enums: true,
                constants: true,
                information_registers: Some(information_register_source::Case::Plain),
                commands: Some(commands::Case::Compact),
                subsystems: true,
                ..Default::default()
            },
        )
        .0;
        let output = plan(&input, &options).unwrap();
        let cached = caches(&output);
        assert_eq!(cached.len(), 16);

        let help = HelpProps::parse(&cached[rows::HELP_PROPS]).unwrap();
        // Every top-level and nested subsystem (9 top-level + 5 nested = 14) has property 12.
        for id in initial_subsystems::FLAG_SUBSYSTEM_UUIDS
            .iter()
            .copied()
            .chain([
                initial_subsystems::CHILD_1_UUID,
                initial_subsystems::GRANDCHILD_UUID,
                initial_subsystems::CHILD_2_UUID,
                initial_subsystems::SHARED_LEAF_A_UUID,
                initial_subsystems::SHARED_LEAF_B_UUID,
                initial_subsystems::EXTRA_9_UUID,
            ])
        {
            let entry = help
                .entries
                .iter()
                .find(|entry| entry.key == id)
                .unwrap_or_else(|| panic!("missing HELP_PROPS entry for subsystem {id}"));
            assert_eq!(entry.props.len(), 1);
            assert_eq!(entry.props[0].0, "12");
        }

        // Fast-path with Subsystems + CommandGroups (no physical objects).
        let fast = source_with_additions(
            profile,
            false,
            None,
            false,
            None,
            SourceAdditions {
                commands: Some(commands::Case::Compact),
                subsystems: true,
                ..Default::default()
            },
        )
        .0;
        let fast_out = plan(&fast, &options).unwrap();
        let fast_caches = caches(&fast_out);
        let fast_help = HelpProps::parse(&fast_caches[rows::HELP_PROPS]).unwrap();
        let fast_syn = Synonyms::parse(&fast_caches[rows::SYNONYMS]).unwrap();
        assert!(fast_out.created_tables.is_empty());
        assert_eq!(fast_syn.sections[7].entries.len(), 5);
        assert!(
            fast_help
                .entries
                .iter()
                .any(|e| e.key == initial_subsystems::GRANDCHILD_UUID)
        );
        assert!(
            fast_help
                .entries
                .iter()
                .any(|e| e.key == Uuid::from_u128(initial_commands::GROUP_BASE).to_string())
        );

        // Verify c40aafd6 parses cleanly and has 11 content entries and 7 UseOneCommand entries.
        let c40 = parse_row_strict(&fast_caches[CACHE_C40AAFD6]).unwrap();
        let outer = c40.as_list().unwrap();
        assert_eq!(outer[0].as_atom(), Some("1"));
        assert_eq!(outer[1].as_list().unwrap()[0].as_atom(), Some("11"));
        assert_eq!(outer[2].as_list().unwrap()[0].as_atom(), Some("7"));
        assert_eq!(fast_caches[CACHE_CF8B5E0F], b"\xef\xbb\xbf{0,\r\n{0}\r\n}");
    }
}

#[test]
fn initial_subsystem_command_interface_asset_and_fail_closed_guards() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let baseline = subsystem_source(profile, false);
        let base_plan = plan(&baseline, &options).unwrap();
        let base_caches = caches(&base_plan);

        // 1. Valid `.1` (CommandInterface) on both top-level and nested subsystem:
        // admitted in asset_rows and leaves all 16 .si caches byte-identical.
        let mut with_ci = baseline.clone();
        let top_ci = format!("{}.1", initial_subsystems::FLAG_SUBSYSTEM_UUIDS[7]);
        let nested_ci = format!("{}.1", initial_subsystems::CHILD_1_UUID);
        with_ci.staged_rows.insert(
            top_ci.clone(),
            deflate(initial_subsystems::COMMAND_INTERFACE_PAYLOAD).unwrap(),
        );
        with_ci.staged_rows.insert(
            nested_ci.clone(),
            deflate(initial_subsystems::COMMAND_INTERFACE_PAYLOAD).unwrap(),
        );
        restage_versions(&mut with_ci);
        let ci_plan = plan(&with_ci, &options).unwrap();
        assert!(ci_plan.asset_rows.contains(&top_ci));
        assert!(ci_plan.asset_rows.contains(&nested_ci));
        assert_eq!(caches(&ci_plan), base_caches);

        // 2. Malformed `.1` (CommandInterface) is refused fail-closed.
        let mut bad_ci = baseline.clone();
        bad_ci.staged_rows.insert(
            top_ci.clone(),
            deflate(b"\xef\xbb\xbf{99,invalid}").unwrap(),
        );
        restage_versions(&mut bad_ci);
        assert!(plan(&bad_ci, &options).is_err());

        // 3. Help `.0` (valid Help payload with marker `5`) is refused fail-closed
        // for both top-level and nested subsystems by the auxiliary-asset guard.
        for owner in [
            initial_subsystems::FLAG_SUBSYSTEM_UUIDS[0],
            initial_subsystems::CHILD_1_UUID,
        ] {
            let mut with_help = baseline.clone();
            with_help.staged_rows.insert(
                format!("{owner}.0"),
                deflate(b"\xef\xbb\xbf{5,1,\"ru\",{#base64:PGgxPkhlbHA8L2gxPg==},0}").unwrap(),
            );
            restage_versions(&mut with_help);
            let err = plan(&with_help, &options).unwrap_err();
            assert!(
                err.to_string().contains("unmeasured auxiliary asset"),
                "expected subsystem Help refusal, got: {err:#}"
            );
        }

        // 4. Missing nested subsystem descriptor row is refused fail-closed.
        let mut missing_nested = baseline.clone();
        missing_nested
            .staged_rows
            .remove(initial_subsystems::GRANDCHILD_UUID);
        restage_versions(&mut missing_nested);
        assert!(plan(&missing_nested, &options).is_err());

        // 5. Malformed subsystem descriptor row is refused fail-closed.
        let mut malformed = baseline.clone();
        malformed.staged_rows.insert(
            initial_subsystems::FLAG_SUBSYSTEM_UUIDS[0].to_owned(),
            deflate(b"\xef\xbb\xbf{1,{99}}").unwrap(),
        );
        restage_versions(&mut malformed);
        assert!(plan(&malformed, &options).is_err());

        // 6. Duplicate sibling nested subsystem names (case-insensitive) are refused.
        let mut dup_sibling = baseline.clone();
        let child2_bytes =
            inflate(&dup_sibling.staged_rows[initial_subsystems::CHILD_2_UUID]).unwrap();
        let renamed = String::from_utf8(child2_bytes)
            .unwrap()
            .replace("\"ChildTwo\"", "\"childone\"");
        dup_sibling.staged_rows.insert(
            initial_subsystems::CHILD_2_UUID.to_owned(),
            deflate(renamed.as_bytes()).unwrap(),
        );
        restage_versions(&mut dup_sibling);
        assert!(plan(&dup_sibling, &options).is_err());

        // 7. Unbound explicit UUID reference in Content is refused fail-closed.
        let mut unbound_content = baseline.clone();
        let sub_id = initial_subsystems::EXTRA_9_UUID;
        let sub_bytes = inflate(&unbound_content.staged_rows[sub_id]).unwrap();
        let mutated = String::from_utf8(sub_bytes).unwrap().replace(
            "6d1c2a0e-1cd0-4f00-9a00-000000000001",
            "deadbeef-0000-4000-8000-000000000099",
        );
        unbound_content
            .staged_rows
            .insert(sub_id.to_owned(), deflate(mutated.as_bytes()).unwrap());
        restage_versions(&mut unbound_content);
        assert!(plan(&unbound_content, &options).is_err());

        // 8. Duplicate content member UUID in Content is refused fail-closed.
        let mut dup_content = baseline.clone();
        let child1_bytes =
            inflate(&dup_content.staged_rows[initial_subsystems::CHILD_1_UUID]).unwrap();
        let child1_text = String::from_utf8(child1_bytes).unwrap();
        let pic_uuid = Uuid::from_u128(initial_subsystems::PICTURE_ID).to_string();
        let dup_text = child1_text.replace(&pic_uuid, "6d1c2a0e-1cd0-4f00-9a00-000000000001");
        assert_ne!(dup_text, child1_text);
        dup_content.staged_rows.insert(
            initial_subsystems::CHILD_1_UUID.to_owned(),
            deflate(dup_text.as_bytes()).unwrap(),
        );
        restage_versions(&mut dup_content);
        assert!(plan(&dup_content, &options).is_err());

        // 9. Unlisted orphan subsystem descriptor row is refused fail-closed.
        let mut orphan = baseline.clone();
        let copy = inflate(&orphan.staged_rows[initial_subsystems::CHILD_2_UUID]).unwrap();
        let orphan_id = "91000099-0000-4000-8000-000000000099";
        let orphan_text = String::from_utf8(copy)
            .unwrap()
            .replace(initial_subsystems::CHILD_2_UUID, orphan_id);
        orphan
            .staged_rows
            .insert(orphan_id.into(), deflate(orphan_text.as_bytes()).unwrap());
        restage_versions(&mut orphan);
        assert!(plan(&orphan, &options).is_err());
    }
}

#[test]
fn functional_option_targeting_top_level_and_nested_subsystems_populates_cf8b5e0f() {
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/file-infobase");
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let modern = profile == BootstrapProfile::Platform85;
        let (source, version) = if modern {
            (fixtures.join("tiny-source"), "2.21")
        } else {
            (fixtures.join("empty-xml-8.3.27"), "2.20")
        };
        let mut configuration = std::fs::read(source.join("Configuration.xml")).unwrap();
        if !modern {
            configuration = String::from_utf8(configuration)
                .unwrap()
                .replace(
                    "</ChildObjects>",
                    "<CommonModule>ФайловаяБазаПроверка</CommonModule></ChildObjects>",
                )
                .into_bytes();
        }
        let mut files = vec![(
            source.join("Configuration.xml"),
            Arc::new(configuration.clone()),
        )];
        for language in std::fs::read_dir(source.join("Languages")).unwrap() {
            let path = language.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "xml") {
                files.push((path.clone(), Arc::new(std::fs::read(&path).unwrap())));
            }
        }
        let module = std::fs::read_to_string(
            fixtures.join("tiny-source/CommonModules/ФайловаяБазаПроверка.xml"),
        )
        .unwrap()
        .replace("version=\"2.21\"", &format!("version=\"{version}\""));
        files.push((
            source.join("CommonModules/ФайловаяБазаПроверка.xml"),
            Arc::new(module.into_bytes()),
        ));

        initial_subsystems::append(
            &fixtures,
            &source,
            modern,
            false,
            &mut configuration,
            &mut files,
        );

        // Add boolean Constant + FunctionalOption referencing top-level and nested Subsystem.
        let corpus = fixtures.join(format!(
            "../1c-fixtures/coverage/{}/combined/native",
            if modern { "8.5.1.1529" } else { "8.3.27.2214" }
        ));
        let con_tpl = std::fs::read_to_string(corpus.join("Constants/CovTemplate.xml")).unwrap();
        let con_doc =
            ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(con_tpl.as_bytes())
                .unwrap();
        let con_uuid = "92000001-0000-4000-8000-000000000001";
        let con_xml = con_tpl
            .replace(con_doc.object().unwrap().attr("uuid").unwrap(), con_uuid)
            .replace("CovTemplate", "SubFlag")
            .replace(
                "<v8:Type>xs:string</v8:Type>",
                "<v8:Type>xs:boolean</v8:Type>",
            );
        let con_xml = if let Some(s) = con_xml.find("<v8:StringQualifiers>") {
            let e =
                con_xml.find("</v8:StringQualifiers>").unwrap() + "</v8:StringQualifiers>".len();
            format!("{}{}", &con_xml[..s], &con_xml[e..])
        } else {
            con_xml
        };
        files.push((
            source.join("Constants/SubFlag.xml"),
            Arc::new(con_xml.into_bytes()),
        ));

        let fo_uuid = "92000002-0000-4000-8000-000000000002";
        let fo_xml = format!(
            concat!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
                "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" ",
                "xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" ",
                "xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" ",
                "xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"{version}\">\n",
                "\t<FunctionalOption uuid=\"{fo_uuid}\">\n",
                "\t\t<Properties>\n",
                "\t\t\t<Name>SubVisibility</Name>\n",
                "\t\t\t<Synonym/>\n",
                "\t\t\t<Comment/>\n",
                "\t\t\t<Location>Constant.SubFlag</Location>\n",
                "\t\t\t<PrivilegedGetMode>true</PrivilegedGetMode>\n",
                "\t\t\t<Content>\n",
                "\t\t\t\t<xr:Object>Subsystem.InitialSub_H1_CI1_OC1.Subsystem.ChildOne.Subsystem.GrandChild</xr:Object>\n",
                "\t\t\t\t<xr:Object>Subsystem.InitialSub_H1_CI1_OC1</xr:Object>\n",
                "\t\t\t</Content>\n",
                "\t\t</Properties>\n",
                "\t</FunctionalOption>\n",
                "</MetaDataObject>"
            ),
            version = version,
            fo_uuid = fo_uuid,
        );
        files.push((
            source.join("FunctionalOptions/SubVisibility.xml"),
            Arc::new(fo_xml.into_bytes()),
        ));

        configuration = String::from_utf8(configuration)
            .unwrap()
            .replace(
                "</ChildObjects>",
                "<Constant>SubFlag</Constant><FunctionalOption>SubVisibility</FunctionalOption></ChildObjects>",
            )
            .into_bytes();
        files[0].1 = Arc::new(configuration.clone());

        let context = DescriptorContext::with_files(&source, version, &files).unwrap();
        let facts = root::configuration_facts(&configuration).unwrap();
        let mut staged_rows = BTreeMap::new();
        staged_rows.insert("root".into(), deflate(&root::root_row(&facts)).unwrap());
        for entry in context.index.objects.values() {
            let xml = &files.iter().find(|(p, _)| p == &entry.path).unwrap().1;
            let plain = compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap();
            staged_rows.insert(entry.uuid.clone(), deflate(&plain).unwrap());
            if entry.kind == "CommonModule" {
                let text = std::fs::read(
                    fixtures.join("tiny-source/CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl"),
                )
                .unwrap();
                let module =
                    ibcmd_module_blob::pack_module_blob_bytes_base_free(&text, None).unwrap();
                staged_rows.insert(format!("{}.0", entry.uuid), module.blob);
            }
        }
        staged_rows.insert(
            format!("{}.0", Uuid::from_u128(initial_subsystems::PICTURE_ID)),
            deflate(
                format!(
                    "{{1,{{0,0,-1,-1}},{{{{#base64:{}}}}}}}",
                    initial_commands::PNG_BASE64
                )
                .as_bytes(),
            )
            .unwrap(),
        );
        staged_rows.insert(
            "version".into(),
            deflate(&root::version_row(&facts).unwrap()).unwrap(),
        );
        let names = staged_rows.keys().cloned().collect::<Vec<_>>();
        staged_rows.insert(
            "versions".into(),
            deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
        );
        let input = BootstrapInput {
            active_rows: BTreeMap::new(),
            staged_rows,
            params: BTreeMap::from([("DBNames".into(), deflate(b"{52,{0}}").unwrap())]),
            files: BTreeMap::new(),
            schema: b"\xef\xbb\xbf{0,\r\n{0}\r\n}".to_vec(),
        };
        let output = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let cached = caches(&output);
        let cf8 = String::from_utf8(cached[CACHE_CF8B5E0F].clone()).unwrap();
        assert!(cf8.contains(initial_subsystems::FLAG_SUBSYSTEM_UUIDS[7]));
        assert!(cf8.contains(initial_subsystems::GRANDCHILD_UUID));
        assert!(cf8.contains(fo_uuid));
    }
}
