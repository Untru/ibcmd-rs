use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapInput, BootstrapOptions, BootstrapProfile, plan,
};
use ibcmd_restructure_engine::restructure::names::{deflate, inflate};
use sha2::{Digest, Sha256};
use uuid::Uuid;

fn input() -> BootstrapInput {
    profile_input(BootstrapProfile::Platform85)
}

fn profile_input(profile: BootstrapProfile) -> BootstrapInput {
    property_input(profile, false)
}

fn localized_variant(xml: String) -> String {
    let start = xml.find("<Synonym").unwrap();
    let end = if xml[start..].starts_with("<Synonym/>") {
        start + "<Synonym/>".len()
    } else {
        start + xml[start..].find("</Synonym>").unwrap() + "</Synonym>".len()
    };
    let mut changed = xml;
    changed.replace_range(start..end, concat!(
        "<Synonym><v8:item><v8:lang>en</v8:lang><v8:content>EN &amp; \"quotes\"</v8:content></v8:item>",
        "<v8:item><v8:lang>ru</v8:lang><v8:content>RU &amp; \"quotes\"</v8:content></v8:item></Synonym>"
    ));
    changed
}

fn property_input(profile: BootstrapProfile, nondefault: bool) -> BootstrapInput {
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/file-infobase");
    let (source, version) = match profile {
        BootstrapProfile::Platform83 => (fixtures.join("empty-xml-8.3.27"), "2.20"),
        BootstrapProfile::Platform85 => (fixtures.join("tiny-source"), "2.21"),
    };
    let mut configuration = std::fs::read(source.join("Configuration.xml")).unwrap();
    if profile == BootstrapProfile::Platform83 {
        configuration = String::from_utf8(configuration)
            .unwrap()
            .replace(
                "</ChildObjects>",
                "<CommonModule>ФайловаяБазаПроверка</CommonModule></ChildObjects>",
            )
            .into_bytes();
    }
    if nondefault {
        configuration = localized_variant(
            String::from_utf8(configuration)
                .unwrap()
                .replace(
                    "<IncludeHelpInContents>false",
                    "<IncludeHelpInContents>true",
                )
                .replace("<ScriptVariant>English", "<ScriptVariant>Russian"),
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
            let mut xml = std::fs::read(&path).unwrap();
            if nondefault {
                xml = localized_variant(String::from_utf8(xml).unwrap()).into_bytes();
            }
            files.push((path, Arc::new(xml)));
        }
    }
    let module_path = source.join("CommonModules/ФайловаяБазаПроверка.xml");
    let mut module = std::fs::read_to_string(
        fixtures.join("tiny-source/CommonModules/ФайловаяБазаПроверка.xml"),
    )
    .unwrap()
    .replace("version=\"2.21\"", &format!("version=\"{version}\""));
    if nondefault {
        module = localized_variant(module)
            .replace("<Global>false", "<Global>true")
            .replace(
                "<ClientManagedApplication>false",
                "<ClientManagedApplication>true",
            )
            .replace("<Privileged>false", "<Privileged>true")
            .replace(
                "<ReturnValuesReuse>DontUse",
                "<ReturnValuesReuse>DuringSession",
            );
    }
    files.push((module_path, Arc::new(module.into_bytes())));
    let context = DescriptorContext::with_files(&source, version, &files).unwrap();
    let facts = root::configuration_facts(&configuration).unwrap();
    let mut staged_rows = BTreeMap::new();
    staged_rows.insert("root".into(), deflate(&root::root_row(&facts)).unwrap());
    for entry in context.index.objects.values() {
        let xml = files
            .iter()
            .find(|(path, _)| path == &entry.path)
            .unwrap()
            .1
            .clone();
        let plain = compile_descriptor(&entry.kind, &entry.path, &xml, &context).unwrap();
        staged_rows.insert(entry.uuid.clone(), deflate(&plain).unwrap());
        if entry.kind == "CommonModule" {
            let text = std::fs::read(
                fixtures.join("tiny-source/CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl"),
            )
            .unwrap();
            let module = ibcmd_module_blob::pack_module_blob_bytes_base_free(&text, None).unwrap();
            staged_rows.insert(format!("{}.0", entry.uuid), module.blob);
        }
    }
    staged_rows.insert(
        "version".into(),
        deflate(&root::version_row(&facts).unwrap()).unwrap(),
    );
    let names = staged_rows.keys().cloned().collect::<Vec<_>>();
    staged_rows.insert(
        "versions".into(),
        deflate(&root::versions_row(&names, || Uuid::new_v4().to_string())).unwrap(),
    );
    BootstrapInput {
        active_rows: BTreeMap::new(),
        staged_rows,
        params: BTreeMap::from([("DBNames".into(), deflate(b"{52,{0}}").unwrap())]),
        files: BTreeMap::new(),
        schema: b"\xef\xbb\xbf{0,\r\n{0}\r\n}".to_vec(),
    }
}

#[test]
fn localized_nondefault_module_and_root_flags_match_both_native_references() {
    for (profile, expected) in [
        (
            BootstrapProfile::Platform83,
            "443fb74d20e12048602b4de99c732f27beaaf8ec424306c4dee7976ec686208f",
        ),
        (
            BootstrapProfile::Platform85,
            "7beb9cfb4aa64801ffa17931596de01db6041526ff336da370fd118ed3942672",
        ),
    ] {
        let mut options = options();
        options.profile = profile;
        let before = plan(&profile_input(profile), &options).unwrap();
        let changed = plan(&property_input(profile, true), &options).unwrap();
        for row in &changed.params {
            if row.name == "1a621f0f-5568-4183-bd9f-f6ef670e7090.si" {
                let text = inflate(&row.bytes).unwrap();
                assert_eq!(format!("{:x}", Sha256::digest(&text)), expected);
                let parsed = ibcmd_restructure_engine::si::parse(&text).unwrap();
                let source = std::str::from_utf8(&text).unwrap();
                assert_eq!(source.matches("EN & \"\"quotes\"\"").count(), 3);
                assert_eq!(parsed.records.len(), 3);
            } else if row.name != "siVersions" {
                let old = before
                    .params
                    .iter()
                    .find(|old| old.name == row.name)
                    .unwrap();
                assert_eq!(inflate(&row.bytes).unwrap(), inflate(&old.bytes).unwrap());
            }
        }
    }
}

#[test]
fn the_27_registry_matches_its_independent_native_first_apply() {
    let mut options = options();
    options.profile = BootstrapProfile::Platform83;
    let result = plan(&profile_input(BootstrapProfile::Platform83), &options).unwrap();
    let registry = result
        .params
        .iter()
        .find(|row| row.name == "1a621f0f-5568-4183-bd9f-f6ef670e7090.si")
        .unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(inflate(&registry.bytes).unwrap())),
        "0e291eab0c040538b9d1074c81ddc3e2b8559da57ecd98bb72c3ff1d923e9c9c"
    );
    options.profile = BootstrapProfile::Platform83;
    assert!(plan(&input(), &options).is_err());
}

fn options() -> BootstrapOptions {
    BootstrapOptions {
        profile: BootstrapProfile::Platform85,
        mobile_generation: Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap(),
        cache_generations: BTreeMap::new(),
    }
}

#[test]
fn first_apply_builds_the_sixteen_service_rows_not_just_config_promotion() {
    let result = plan(&input(), &options()).unwrap();
    assert_eq!(result.params.len(), 17);
    assert_eq!(result.files.len(), 1);
    assert_eq!(result.created_tables.len(), 0);
    assert_eq!(result.files[0].name, "MobileVersions.dat");
    assert_eq!(
        result.files[0].bytes,
        b"\xef\xbb\xbf{1,11111111-1111-4111-8111-111111111111}"
    );
    let registry = result
        .params
        .iter()
        .find(|row| row.name == "1a621f0f-5568-4183-bd9f-f6ef670e7090.si")
        .unwrap();
    let plain = inflate(&registry.bytes).unwrap();
    let main = ibcmd_restructure_engine::si::parse(&plain).unwrap();
    assert_eq!(
        main.classes,
        [
            "cf4abeab-37b2-11d4-940f-008048da11f9",
            "9cd510ce-abfc-11d4-9434-004095e12fc7",
            "0fe48980-252d-11d6-a3c7-0050bae0a776"
        ]
    );
    assert_eq!(main.records.len(), 3);
    assert_eq!(main.records[0].name, "Configuration");
    assert_eq!(main.records[1].name, "English");
    assert_eq!(main.records[2].name, "ФайловаяБазаПроверка");
    assert_eq!(
        format!("{:x}", Sha256::digest(&plain)),
        "003fc09093c8b93c89e04623bbfbb2df107114d349a86d8be39fa7084add148b"
    );
}

#[test]
fn seed_cache_bodies_match_the_independent_27_and_85_measurements() {
    let result = plan(&input(), &options()).unwrap();
    for (name, expected) in [
        (
            "0b698dcd-501d-42d9-892d-5a9157bc996a.si",
            "4cd8bbc6f5e968624d15c37f21dd76ee0178957e3622c76ae017ed8a2ff1f94b",
        ),
        (
            "2203278d-ef4f-4f68-98f1-feb257d53ecc.si",
            "d88494315e2937c4b3604235ddc47f263ae763ab2429501da9f8cbd0efb4e3b6",
        ),
        (
            "215d232c-9c9e-4f7c-8a87-142cd3797264.si",
            "0d3ba39df3aa1298eaa8edff205b6d1d8addc68e413402874543b1ada1f6a621",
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
            "c4629235-4823-4320-b8b5-1d08f4c6d612.si",
            "053a732ae3fd6c437fd7ead78b5315d4098e84790a9280a4afb500137a47bc14",
        ),
        (
            "ea13a2c9-0c2f-40fa-b855-710387e3271d.si",
            "525e4ca526e2bac5b668b5ac97c7fe6e19f5289e51a94e455f81e3caca333b31",
        ),
        (
            "fe8acd6a-22c9-4b5a-aeae-232a1c8324cb.si",
            "53868d60053416cd1d325fe324998e0a8212f85a7aacc54d41e0b6f3baa6a755",
        ),
        (
            "facbfffe-feb2-4d30-8930-a557b185e5c4.si",
            "17b783add738e5c487b8521bbae9581b40177ce9661ab9aa39bba402c0c39595",
        ),
        (
            "fd1b2a86-b7df-4f32-84e2-befd4f3a2331.si",
            "5d8e9ed595a54055e766a5562ec3673556947e2aedcfa872abb0c977a7c40f00",
        ),
    ] {
        let row = result.params.iter().find(|row| row.name == name).unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(inflate(&row.bytes).unwrap())),
            expected,
            "{name}"
        );
    }
}

#[test]
fn an_existing_or_incomplete_configuration_is_not_bootstrapped() {
    let original = input();
    let mut existing = original.clone();
    existing.active_rows.insert("damaged".into(), vec![]);
    assert!(plan(&existing, &options()).is_err());
    for name in [
        "root",
        "version",
        "versions",
        "afb733a6-eae8-418b-b73c-fb9eb581e093",
    ] {
        let mut broken = original.clone();
        broken.staged_rows.remove(name);
        assert!(plan(&broken, &options()).is_err(), "accepted absent {name}");
    }
    let mut used = original;
    used.params.insert("siVersions".into(), vec![]);
    assert!(plan(&used, &options()).is_err());
}

#[test]
fn declared_module_assets_are_preserved_but_unknown_rows_are_refused() {
    let mut original = input();
    let asset = "6d1c2a0e-1cd0-4f00-9a00-000000000001.0";
    let module =
        ibcmd_module_blob::pack_module_blob_bytes_base_free(b"\xef\xbb\xbf// Module\r\n", None)
            .unwrap();
    original.staged_rows.insert(asset.into(), module.blob);
    let result = plan(&original, &options()).unwrap();
    assert_eq!(result.asset_rows, [asset]);
    let protected_shape =
        ibcmd_module_blob::pack_module_blob_bytes_base_free(&[0xff, 0x00, 0x91], None).unwrap();
    original
        .staged_rows
        .insert(asset.into(), protected_shape.blob);
    assert_eq!(plan(&original, &options()).unwrap().asset_rows, [asset]);
    original.staged_rows.insert(
        asset.into(),
        deflate(b"\xef\xbb\xbf// Plain module\r\n").unwrap(),
    );
    assert_eq!(plan(&original, &options()).unwrap().asset_rows, [asset]);
    for name in [
        "unclassified",
        "33333333-3333-4333-8333-333333333333",
        "33333333-3333-4333-8333-333333333333.0",
        "6d1c2a0e-1cd0-4f00-9a00-000000000001.99",
    ] {
        let mut bad = original.clone();
        bad.staged_rows.insert(name.into(), vec![]);
        assert!(plan(&bad, &options()).is_err(), "accepted {name}");
    }
}

#[test]
fn explicit_cache_generations_make_the_entire_plan_reproducible() {
    let input = input();
    let initial = plan(&input, &options()).unwrap();
    let mut options = options();
    for row in initial
        .params
        .iter()
        .filter(|row| row.name.ends_with(".si"))
    {
        options
            .cache_generations
            .insert(row.name.clone(), Uuid::new_v4());
    }
    let one = plan(&input, &options).unwrap();
    let two = plan(&input, &options).unwrap();
    assert_eq!(one.params, two.params);
    assert_eq!(one.files, two.files);
    assert_eq!(one.preserved_platform_state.len(), 3);
    options
        .cache_generations
        .insert("missing.si".into(), Uuid::new_v4());
    assert!(plan(&input, &options).is_err());
}

#[test]
fn malformed_module_framing_stops_bootstrap() {
    let mut input = input();
    input
        .staged_rows
        .insert("6d1c2a0e-1cd0-4f00-9a00-000000000001.0".into(), vec![42]);
    assert!(plan(&input, &options()).is_err());
}
