//! Change exactly one stored row. Require a visible change in the retained
//! consumer as well as byte equality of the complete exported trees.

use super::{
    ITEM, common, dump, owner_members, reference_catalog, reference_list_with_code, rows_of, tree,
};
use anyhow::Result;
use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
use ibcmd_module_blob::{deflate_raw, inflate_raw};
use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
use std::{collections::BTreeMap, fs, path::Path};
use uuid::Uuid;

const CONFIG: &str = "ba46775a-8ecc-49a2-8dc9-f4173b708a73";
const FORM: &str = "5b6f3a52-0c0e-4d0b-9d49-3f7f2f8e1a21.0";
pub(crate) const FORM_XML: &str = "CommonForms/ФормаДаты/Ext/Form.xml";
pub(crate) const VENDOR: &str = "11111111-2222-4333-8444-555555555555";

/// The module group owns the list. The configuration itself owns the
/// doubly deflated supplier file, which has no ConfigDumpInfo entry.
pub(crate) fn vendor_rows(
    config: &str,
    packed_config: &[u8],
    supplier: &[u8],
) -> Result<[(String, Vec<u8>); 2]> {
    use ibcmd_metadata_model::metadata_model::brace::parse_row;

    let descriptor = parse_row(&inflate_raw(packed_config)?)?;
    let group = root::export::configuration_module_group(&descriptor, config)?;
    let list = format!(
        r#"{{6,0,1,{VENDOR},0,11111111-2222-4333-8444-666666666666,"1.0","Vendor","Supplier"}}"#
    );
    let body = deflate_raw(&deflate_raw(supplier)?)?;
    Ok([
        (format!("{group}.4"), deflate_raw(list.as_bytes())?),
        (format!("{config}.{VENDOR}"), body),
    ])
}

struct Rows(BTreeMap<String, Vec<u8>>);

impl Rows {
    fn load(dir: &Path) -> Self {
        let seed = dir.join("rows");
        rows_of(
            &common::fixture("choice_list_dates").join("input.cf"),
            &seed,
        );
        Self(
            common::files(&seed)
                .into_iter()
                .filter_map(|(path, bytes)| {
                    let id = path.strip_suffix("__part0.bin")?;
                    (id != "versions").then(|| (id.to_owned(), bytes))
                })
                .collect(),
        )
    }

    fn plain(&self, id: &str) -> Result<String> {
        Ok(String::from_utf8(inflate_raw(&self.0[id])?)?)
    }

    fn insert(&mut self, id: &str, plain: &[u8]) -> Result<()> {
        self.0.insert(id.to_owned(), deflate_raw(plain)?);
        Ok(())
    }

    fn roster(&mut self, kind: &str, members: &[&str]) -> Result<()> {
        let changes = BTreeMap::from([(
            kind.to_owned(),
            members.iter().map(|s| s.to_string()).collect(),
        )]);
        let body = root::export::patch_root_collections(&inflate_raw(&self.0[CONFIG])?, &changes)?;
        self.insert(CONFIG, &body)
    }

    fn navigation(&mut self, code: u8, target: &str) -> Result<()> {
        let body = self.plain(FORM)?;
        let prefix = body.strip_suffix("{0,0},\r\n{0,0},0,0}").unwrap();
        let panel = r#"{0,1,{3,0,{CODE,TARGET},{0},0,{0,eacad741-96b9-4b3a-bf79-dde9ecead1a1},0,1,{0,{0,{"B",0},0}}}}"#
            .replace("CODE", &code.to_string())
            .replace("TARGET", target);
        self.insert(FORM, format!("{prefix}{panel},{{0,0}},0,0}}").as_bytes())
    }

    fn pair(mut self, dir: &Path, changed: &str, after: &[u8]) -> Result<()> {
        let ids = self.0.keys().cloned().collect::<Vec<_>>();
        let fresh = || Uuid::new_v4().to_string();
        let mut versions = ids
            .iter()
            .map(|id| (id.clone(), fresh()))
            .collect::<BTreeMap<_, _>>();
        for step in ["old", "new"] {
            if step == "new" {
                assert_ne!(inflate_raw(&self.0[changed])?, after);
                self.insert(changed, after)?;
                *versions.get_mut(changed).unwrap() = fresh();
            }
            let mut values = std::iter::once(fresh())
                .chain(versions.values().cloned())
                .chain(std::iter::once(fresh()));
            let inventory = root::versions_row(&ids, || values.next().unwrap());
            let mut entries = self.0.clone();
            entries.insert("versions".into(), deflate_raw(&inventory)?);
            let elements = entries
                .into_iter()
                .map(|(id, bytes)| Format15Element::named(&id, Some(bytes)))
                .collect();
            fs::write(
                dir.join(format!("{step}.cf")),
                write_format15_to_vec(&Format15Document::new(7, elements))?,
            )?;
        }
        Ok(())
    }
}

fn check(dir: &Path, consumers: &[&str]) -> Result<()> {
    compare(dir, consumers, |_| Ok(())).map(|_| ())
}

fn compare(
    dir: &Path,
    consumers: &[&str],
    prepare: impl FnOnce(&Path) -> Result<()>,
) -> Result<serde_json::Value> {
    let old = dir.join("old");
    let new = dir.join("new");
    let synced = dir.join("synced");
    let expected = dir.join("expected");
    rows_of(&dir.join("old.cf"), &old);
    rows_of(&dir.join("new.cf"), &new);
    dump(&old, &synced, &[]);
    dump(&new, &expected, &[]);
    for path in consumers {
        assert_ne!(
            fs::read(synced.join(path))?,
            fs::read(expected.join(path))?,
            "{path}"
        );
    }
    prepare(&synced)?;
    let base = synced.join("ConfigDumpInfo.xml");
    let report = dump(
        &new,
        &synced,
        &["--base".as_ref(), base.as_os_str(), "--sync".as_ref()],
    );
    assert_eq!(tree(&synced), tree(&expected), "{report}");
    Ok(report["incremental"].clone())
}

const CATALOG_XML: &str = "Catalogs/CorpusList.xml";

fn catalog(dir: &Path) -> Result<(Rows, String, String)> {
    let mut rows = Rows::load(dir);
    let (id, _, _) = reference_catalog(dir)?;
    let xml = fs::read_to_string(dir.join(CATALOG_XML))?;
    rows.roster("Catalog", &[&id])?;
    rows.insert(&id, &compile_catalog(dir, &xml)?)?;
    Ok((rows, id, xml))
}

fn compile_catalog(dir: &Path, xml: &str) -> Result<Vec<u8>> {
    compile_descriptor(
        "Catalog",
        &dir.join(CATALOG_XML),
        xml.as_bytes(),
        &DescriptorContext::new(dir, "2.20")?,
    )
}

fn add_list(rows: &mut Rows, dir: &Path, id: &str) -> Result<()> {
    rows.insert(
        &format!("{id}.1c"),
        &reference_list_with_code(dir, ITEM, Some("123456789"))?,
    )
}

pub(crate) fn form_with_predefined_choice(dir: &Path) -> Result<()> {
    let (mut rows, id, _) = catalog(dir)?;
    add_list(&mut rows, dir, &id)?;
    let context = DescriptorContext::new(dir, "2.20")?;
    let ty = context
        .index
        .generated_type_id("CatalogRef.CorpusList")
        .unwrap();
    let nil = Uuid::nil();
    let date = format!("{{0,1,\r\n{{\"D\",20240517134510}},{nil},{nil},");
    let choice = format!("{{0,0,\r\n{{\"U\"}},{ty},{ITEM},");
    let after = rows.plain(FORM)?.replace(&date, &choice);
    rows.pair(dir, FORM, after.as_bytes())
}

/// Add an own catalog to the measured empty extension. Its attribute's
/// FillValue names the list item while only the packed list changes.
pub(crate) fn extension_with_renamed_item(dir: &Path) -> Result<String> {
    use ibcmd_format_schema::configuration_root::CATALOG_CLASS_ID;
    use ibcmd_mssql_extensions::mssql_extension_stage::{
        ConfigInfoIdentity, ExtensionStageRow, generate_container_configinfo_manifest,
    };

    const ROOT: &str = "6a5f6dac-3040-4142-b853-482f745e1e4b";
    const LANGUAGE: &str = "efc14f05-e4ab-4235-8c63-9082143c3ca9";
    let seed = super::fixture("native-evidence/extension-empty/rows");
    let (id, catalog, _) = reference_catalog(dir)?;
    let body = format!("{id}.1c");
    let root = String::from_utf8(inflate_raw(&fs::read(seed.join(format!("{ROOT}.bin")))?)?)?;
    let slot = format!("{{{CATALOG_CLASS_ID},0}}");
    assert_eq!(root.matches(&slot).count(), 1);
    let root = root.replace(&slot, &format!("{{{CATALOG_CLASS_ID},1,{id}}}"));
    let language = fs::read(seed.join(format!("{LANGUAGE}.bin")))?;
    let identity = ConfigInfoIdentity {
        storage_format: 80_327,
        configuration_id: Uuid::parse_str(ROOT)?,
        descriptor: Vec::new(),
        features: Vec::new(),
    };
    let list = String::from_utf8(super::reference_list(dir, ITEM)?)?;
    for (step, name) in [("old", "First"), ("new", "Renamed")] {
        let mut rows = BTreeMap::from([
            (ROOT.to_owned(), deflate_raw(root.as_bytes())?),
            (LANGUAGE.to_owned(), language.clone()),
            (id.clone(), deflate_raw(&catalog)?),
            (
                body.clone(),
                deflate_raw(list.replace("First", name).as_bytes())?,
            ),
        ]);
        let stage = rows
            .iter()
            .map(|(name, bytes)| ExtensionStageRow::new(name, bytes.clone()))
            .collect::<Vec<_>>();
        let manifest = generate_container_configinfo_manifest(&identity, &stage)?;
        rows.insert("configinfo".into(), deflate_raw(&manifest)?);
        let elements = rows
            .into_iter()
            .map(|(id, bytes)| Format15Element::named(&id, Some(bytes)))
            .collect();
        fs::write(
            dir.join(format!("{step}.cfe")),
            write_format15_to_vec(&Format15Document::new(7, elements))?,
        )?;
    }
    Ok(body)
}

const LIST: &str = "Catalogs/CorpusList/Ext/Predefined.xml";

fn change_code_length(dir: &Path) -> Result<()> {
    let (mut rows, id, xml) = catalog(dir)?;
    add_list(&mut rows, dir, &id)?;
    let new = xml.replace("<CodeLength>9", "<CodeLength>3");
    rows.pair(dir, &id, &compile_catalog(dir, &new)?)
}

mod cases;
mod checkpoint;
