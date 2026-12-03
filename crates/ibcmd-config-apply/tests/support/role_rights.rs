//! Compact generated Role and its actual declared Catalog target. These are
//! constructed from the public fixture descriptors, never a captured app.

use std::{collections::BTreeMap, fs, path::PathBuf, sync::Arc};

use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
use ibcmd_restructure::names::deflate;
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;

pub(crate) struct RoleStage {
    pub(crate) packed: BTreeMap<String, Vec<u8>>,
    pub(crate) row: String,
    pub(crate) catalog: String,
    pub(crate) changed: Vec<u8>,
}

pub(crate) fn role_stage(profile: BootstrapProfile) -> RoleStage {
    let (runtime, dialect, empty) = match profile {
        BootstrapProfile::Platform83 => ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
        BootstrapProfile::Platform85 => ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
    };
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let scaffold = repo.join("file-infobase").join(empty);
    let public = repo.join(format!("1c-fixtures/coverage/{runtime}/combined/native"));
    let anchor = PathBuf::from("role-existing-activation");
    let configuration = fs::read_to_string(scaffold.join("Configuration.xml"))
        .unwrap()
        .replace(
            "</ChildObjects>",
            "<Catalog>CovTemplate</Catalog><Role>CovObjectRights</Role></ChildObjects>",
        );
    let files = vec![
        (
            anchor.join("Configuration.xml"),
            Arc::new(configuration.as_bytes().to_vec()),
        ),
        (
            anchor.join("Languages/Русский.xml"),
            Arc::new(fs::read(scaffold.join("Languages/Русский.xml")).unwrap()),
        ),
        (
            anchor.join("Catalogs/CovTemplate.xml"),
            Arc::new(fs::read(public.join("Catalogs/CovTemplate.xml")).unwrap()),
        ),
        (
            anchor.join("Roles/CovObjectRights.xml"),
            Arc::new(fs::read(public.join("Roles/CovObjectRights.xml")).unwrap()),
        ),
    ];
    let compiler = DescriptorContext::with_files(&anchor, dialect, &files).unwrap();
    let facts = root::configuration_facts(configuration.as_bytes()).unwrap();
    let catalog = compiler
        .index
        .uuid_of("Catalog.CovTemplate")
        .unwrap()
        .to_owned();
    let role = compiler
        .index
        .uuid_of("Role.CovObjectRights")
        .unwrap()
        .to_owned();
    let row = format!("{role}.0");
    let mut packed = BTreeMap::from([
        ("root".to_owned(), deflate(&root::root_row(&facts)).unwrap()),
        (
            "version".to_owned(),
            deflate(&root::version_row(&facts).unwrap()).unwrap(),
        ),
    ]);
    for entry in compiler.index.objects.values() {
        let xml = &files
            .iter()
            .find(|(path, _)| path == &entry.path)
            .unwrap()
            .1;
        packed.insert(
            entry.uuid.clone(),
            deflate(&compile_descriptor(&entry.kind, &entry.path, xml, &compiler).unwrap())
                .unwrap(),
        );
    }
    // The ordinary native Role body: Read and View on the actual Catalog.
    let rights = |read| {
        format!(
            "{{10,{{1,{{{{1,{catalog},0,0}},{{0,1c87578f-9e09-4ec0-a991-5629c87b1588,{read},aa6448f2-be0f-42ea-ba26-1af7f52b5b65,1}}}}}},{{0}},4294967295,1,0,4294967295}}"
        )
    };
    packed.insert(row.clone(), deflate(rights(1).as_bytes()).unwrap());
    let changed = deflate(rights(0).as_bytes()).unwrap();
    let names = packed.keys().cloned().collect::<Vec<_>>();
    packed.insert(
        "versions".into(),
        deflate(&root::versions_row(&names, || {
            uuid::Uuid::new_v4().to_string()
        }))
        .unwrap(),
    );
    RoleStage {
        packed,
        row,
        catalog,
        changed,
    }
}
