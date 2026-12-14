//! Real combined journals sharing one field with their registered document.
use super::*;
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;

#[derive(Clone, Copy)]
pub(super) struct Mode {
    platform: &'static str,
    indexing: &'static str,
    journal_only: bool,
}

pub(super) fn extend_source(
    _profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    mode: Mode,
) {
    let tree = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/1c-fixtures/coverage")
        .join(mode.platform)
        .join("combined/native");
    let config =
        MetadataXml::parse(&std::fs::read(tree.join("Configuration.xml")).unwrap()).unwrap();
    let objects = config.object().unwrap().child("ChildObjects").unwrap();
    let mut children = String::new();
    let mut add = |kind: &str, folder: &str, name: &str, body: String| {
        let path = format!("{folder}/{name}.xml");
        files.push((source.join(path), Arc::new(body.into_bytes())));
        children.push_str(&format!("<{kind}>{name}</{kind}>"));
    };
    let read = |path: &str| std::fs::read_to_string(tree.join(path)).unwrap();
    add(
        "Document",
        "Documents",
        "CovRecorder",
        read("Documents/CovRecorder.xml"),
    );
    for owner in objects.children_named("DocumentJournal") {
        // The navigation journal owns a separate managed form.
        if owner.text == "CovNavigationJournal" {
            continue;
        }
        add(
            "DocumentJournal",
            "DocumentJournals",
            &owner.text,
            read(&format!("DocumentJournals/{}.xml", owner.text)),
        );
    }
    let mut attr = read("CommonAttributes/CovAutoUse_Use.xml").replace(
        "<Indexing>DontIndex</Indexing>",
        &format!("<Indexing>{}</Indexing>", mode.indexing),
    );
    if mode.journal_only {
        attr=attr.replace("<AutoUse>Use</AutoUse>","<AutoUse>DontUse</AutoUse>").replace("<Content/>","<Content><xr:Item><xr:Metadata>DocumentJournal.CovTemplate</xr:Metadata><xr:Use>Use</xr:Use><xr:ConditionalSeparation/></xr:Item></Content>");
    }
    add(
        "CommonAttribute",
        "CommonAttributes",
        "CovAutoUse_Use",
        attr,
    );
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

#[test]
fn combined_document_journal_reuses_shared_field_and_orders_indexes() {
    for (profile, platform) in [
        (BootstrapProfile::Platform83, "8.3.27.2214"),
        (BootstrapProfile::Platform83, "8.3.27.2342"),
        (BootstrapProfile::Platform85, "8.5.1.1150"),
        (BootstrapProfile::Platform85, "8.5.1.1529"),
    ] {
        for (indexing, journal_only) in [
            ("DontIndex", false),
            ("Index", false),
            ("IndexWithAdditionalOrder", true),
        ] {
            let input = source_with_additions(
                profile,
                false,
                None,
                false,
                None,
                SourceAdditions {
                    journal_fields: Some(Mode {
                        platform,
                        indexing,
                        journal_only,
                    }),
                    ..Default::default()
                },
            )
            .0;
            let opts = BootstrapOptions {
                profile,
                ..options()
            };
            let result =
                plan(&input, &opts).unwrap_or_else(|e| panic!("{platform}/{indexing}: {e:#}"));
            let attribute = descriptor_names(&input, "CommonAttribute").pop().unwrap();
            let field = format!("Fld{}", result.names.number_of(&attribute, "Fld").unwrap());
            let index = result.names.number_of(&attribute, "ByField");
            assert_eq!(index.is_some(), indexing != "DontIndex");
            let doc = descriptor_names(&input, "Document").pop().unwrap();
            let doc = result
                .schema
                .named(&format!(
                    "Document{}",
                    result.names.number_of(&doc, "Document").unwrap()
                ))
                .unwrap();
            let doc_fields = doc.fields().unwrap();
            let doc_field = doc_fields.iter().find(|f| f.name == field);
            assert_eq!(doc_field.is_some(), !journal_only);
            let owners = descriptor_names(&input, "DocumentJournal");
            assert_eq!(owners.len(), 5);
            let mut shared = 0;
            for owner in owners {
                let n = result.names.number_of(&owner, "DocumentJournal").unwrap();
                let view = result.schema.named(&format!("DocumentJournal{n}")).unwrap();
                let fields = view.fields().unwrap();
                if let Some(column) = fields.iter().find(|f| f.name == field) {
                    shared += 1;
                    assert_eq!(column.nullable, journal_only);
                    if let Some(document_field) = doc_field {
                        assert_eq!(column.types, document_field.types);
                    }
                    let indexes = view.indexes().unwrap();
                    assert_eq!(indexes.len(), 2 + usize::from(index.is_some()));
                    assert_eq!(indexes[1].fields, ["Date_Time", "Document", "Marked"]);
                    if let Some(id) = index {
                        let expected = if journal_only {
                            vec![field.as_str(), "Date_Time", "Document", "Marked"]
                        } else {
                            vec![field.as_str(), "Document"]
                        };
                        assert_eq!(indexes[2].fields, expected);
                        assert_eq!(indexes[2].name, format!("ByField{id}"));
                    }
                } else {
                    assert!(journal_only);
                    assert_eq!(fields.len(), 5);
                }
            }
            assert_eq!(shared, if journal_only { 1 } else { 5 });
        }
    }
}
