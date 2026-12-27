use std::{fs, path::Path};

/// The pinned root, both languages and one Catalog, with no other objects.
pub fn write(source: &Path, build: &str, name: &str) -> String {
    let native = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/1c-fixtures/coverage")
        .join(build)
        .join("combined/native");
    fs::create_dir_all(source.join("Languages")).unwrap();
    fs::create_dir(source.join("Catalogs")).unwrap();
    let root = fs::read_to_string(native.join("Configuration.xml")).unwrap();
    let (begin, rest) = root.split_once("<ChildObjects>").unwrap();
    let (children, end) = rest.split_once("</ChildObjects>").unwrap();
    let mut kept = String::new();
    for line in children.split_inclusive('\n') {
        if let Some(name) = line
            .trim()
            .strip_prefix("<Language>")
            .and_then(|s| s.strip_suffix("</Language>"))
        {
            let file = format!("Languages/{name}.xml");
            fs::copy(native.join(&file), source.join(file)).unwrap();
        } else if line.trim() != format!("<Catalog>{name}</Catalog>") && !line.trim().is_empty() {
            continue;
        }
        kept.push_str(line);
    }
    fs::write(
        source.join("Configuration.xml"),
        format!("{begin}<ChildObjects>{kept}</ChildObjects>{end}"),
    )
    .unwrap();
    let file = format!("Catalogs/{name}.xml");
    let original = fs::read_to_string(native.join(&file)).unwrap();
    fs::write(source.join(file), &original).unwrap();
    original
}
