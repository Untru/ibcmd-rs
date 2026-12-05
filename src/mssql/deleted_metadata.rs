//! Inline metadata retirements are separate from physical Config files.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;

fn prepared_inline_deletions(
    _old: &BTreeMap<String, Vec<u8>>,
    _staged: &BTreeMap<String, &[u8]>,
    _physical_deleted: &[String],
    _whole: bool,
) -> Result<BTreeSet<String>> {
    Ok(BTreeSet::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::Path, sync::Arc};
    use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
    use ibcmd_module_blob::deflate_raw;

    const OWNER: &str = "5eab8a1b-070f-4dcf-bdcc-a259c62c3693";
    const ATTRIBUTE: &str = "c60cdc87-198a-4f6e-8f17-76bcb1b1914b";

    fn active() -> BTreeMap<String, Vec<u8>> {
        let base = Path::new("synthetic-source");
        let configuration = String::from_utf8(include_bytes!("../../tests/fixtures/file-infobase/empty-xml-8.3.27/Configuration.xml").to_vec()).unwrap().replace("</ChildObjects>", "<Catalog>_ДемоПартнеры</Catalog></ChildObjects>");
        let catalog = format!(r#"<MetaDataObject version="2.20"><Catalog uuid="{OWNER}"><Properties><Name>_ДемоПартнеры</Name></Properties></Catalog></MetaDataObject>"#);
        let config_path = base.join("Configuration.xml");
        let files = vec![
            (config_path.clone(), Arc::new(configuration.as_bytes().to_vec())),
            (base.join("Languages/Русский.xml"), Arc::new(include_bytes!("../../tests/fixtures/file-infobase/empty-xml-8.3.27/Languages/Русский.xml").to_vec())),
            (base.join("Catalogs/_ДемоПартнеры.xml"), Arc::new(catalog.into_bytes())),
        ];
        let context = DescriptorContext::with_files(base, "2.20", &files).unwrap();
        let facts = root::configuration_facts(configuration.as_bytes()).unwrap();
        let descriptor = compile_descriptor("Configuration", &config_path, configuration.as_bytes(), &context).unwrap();
        BTreeMap::from([
            ("root".to_string(), deflate_raw(&root::root_row(&facts)).unwrap()),
            (facts.uuid, deflate_raw(&descriptor).unwrap()),
            (OWNER.into(), include_bytes!("../../tests/fixtures/native-evidence/restructure/catalog-reference20-new.deflate").to_vec()),
        ])
    }

    #[test]
    fn patch_and_complete_stage_list_only_retained_inline_attribute_omissions() {
        let old = active();
        let reduced = include_bytes!("../../tests/fixtures/native-evidence/restructure/catalog-reference20-old.deflate");
        let patch = BTreeMap::from([(OWNER.to_string(), reduced.as_slice())]);
        assert_eq!(prepared_inline_deletions(&old, &patch, &["other.0".into()], false).unwrap(), BTreeSet::from([ATTRIBUTE.to_string()]));
        let mut whole = old.iter().map(|(name, blob)| (name.clone(), blob.as_slice())).collect::<BTreeMap<_, _>>();
        whole.insert(OWNER.into(), reduced);
        assert_eq!(prepared_inline_deletions(&old, &whole, &[], true).unwrap(), BTreeSet::from([ATTRIBUTE.to_string()]));
        assert!(prepared_inline_deletions(&old, &BTreeMap::new(), &[], false).unwrap().is_empty());
        // The owner remains declared: a missing complete row or a physical
        // deletion of that same row is not an inline attribute retirement.
        assert!(prepared_inline_deletions(&old, &patch, &[OWNER.into()], false).is_err());
        whole.remove(OWNER);
        assert!(prepared_inline_deletions(&old, &whole, &[], true).is_err());
    }
}
