//! The public home-page CF matches the retained native 27 reference input.
use ibcmd_cf::archive::decode_packed_archive;
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
use ibcmd_restructure::configuration_service::inflate_complete_row;
use ibcmd_restructure_engine::restructure::{
    bootstrap::{BootstrapInput, BootstrapOptions, BootstrapProfile, plan},
    names::deflate,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn input() -> BootstrapInput {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/external/home_page/two_variable/input.cf");
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(&bytes)),
        "f2a236f7babbc194655e903e24f7686d25dc368ec6c4d0dd61af047b8db8b86a"
    );
    let file = std::fs::File::open(path).unwrap();
    let archive = decode_packed_archive(
        file,
        ResourceLimits::for_input_bytes(bytes.len() as u64),
        StorageProfileId::parse("storage:test").unwrap(),
    )
    .unwrap();
    let (_, _, entries) = archive.into_parts();
    BootstrapInput {
        active_rows: BTreeMap::new(),
        staged_rows: entries
            .into_iter()
            .map(|entry| entry.into_parts())
            .collect(),
        params: BTreeMap::from([("DBNames".into(), deflate(b"{52,{0}}").unwrap())]),
        files: BTreeMap::new(),
        schema: b"{0,{0}}".to_vec(),
    }
}

// Native Windows 8.3.27.2214 create/import/apply of the exact public CF above.
// Digests only: no extracted native tree, application source or raw SI added.
const NATIVE_27: &[(&str, &str)] = &[
    (
        "0b698dcd-501d-42d9-892d-5a9157bc996a.si",
        "4cd8bbc6f5e968624d15c37f21dd76ee0178957e3622c76ae017ed8a2ff1f94b",
    ),
    (
        "1a621f0f-5568-4183-bd9f-f6ef670e7090.si",
        "3f3aa27919964899b27ff7116a5feba2ce8947707b5f7a9e8c70feec7bcc6789",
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
        "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
    ),
    (
        "c4629235-4823-4320-b8b5-1d08f4c6d612.si",
        "1bd03f28327a627261a00f1ca24660395b5b4b5f5bee7d1b8159df8105890daf",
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
        "17b783add738e5c487b8521bbae9581b40177ce9661ab9aa39bba402c0c39595",
    ),
    (
        "fd1b2a86-b7df-4f32-84e2-befd4f3a2331.si",
        "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
    ),
    (
        "fe8acd6a-22c9-4b5a-aeae-232a1c8324cb.si",
        "53868d60053416cd1d325fe324998e0a8212f85a7aacc54d41e0b6f3baa6a755",
    ),
];

#[test]
fn public_two_form_configuration_reproduces_all_native_service_digests() {
    let input = input();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let result = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            result
                .asset_rows
                .iter()
                .filter(|name| name.ends_with(".8") || name.ends_with(".b"))
                .count(),
            2
        );
        for (name, expected) in NATIVE_27 {
            let row = result.params.iter().find(|row| row.name == *name).unwrap();
            assert_eq!(
                &format!(
                    "{:x}",
                    Sha256::digest(inflate_complete_row(&row.bytes).unwrap())
                ),
                expected,
                "{profile:?} {name}"
            );
        }
    }
}

#[test]
fn a_home_page_cannot_reference_a_form_without_a_declared_bundle() {
    use ibcmd_compiler_families::compiler::bodies::interface_assets::{
        home_page_work_area_plaintext, parse_home_page_work_area_plaintext,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut input = input();
        let name = input
            .staged_rows
            .keys()
            .find(|name| name.ends_with(".8"))
            .unwrap()
            .clone();
        let mut model = parse_home_page_work_area_plaintext(
            &inflate_complete_row(&input.staged_rows[&name]).unwrap(),
        )
        .unwrap();
        model.left_column[0].form =
            ibcmd_core::identity::ObjectUuid::parse("ffffffff-ffff-4fff-8fff-ffffffffffff")
                .unwrap();
        input.staged_rows.insert(
            name,
            deflate(&home_page_work_area_plaintext(&model).unwrap()).unwrap(),
        );
        let error = plan(
            &input,
            &BootstrapOptions {
                profile,
                ..Default::default()
            },
        )
        .unwrap_err();
        assert!(format!("{error:#}").contains("form without an admitted descriptor/bundle"));
    }
}
