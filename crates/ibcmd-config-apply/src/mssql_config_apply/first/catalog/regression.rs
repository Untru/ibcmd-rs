use super::*;
use sha2::{Digest, Sha256};
#[test]
fn names_transport_preserves_complete_emitted_sql_bytes() {
    let catalog = Catalog {
        fields: BTreeMap::from([(
            "tables".into(),
            vec![
                Field {
                    name: "name".into(),
                    kind: "sysname".into(),
                },
                Field {
                    name: "object_id".into(),
                    kind: "int".into(),
                },
            ],
        )]),
    };
    let names = vec!["b'quoted&<end>".into(), "a".into()];
    let queries = [
        callback_admission(&names).unwrap(),
        catalog.generated_admission(&names).unwrap(),
        catalog.query(&names).unwrap(),
        catalog.storage_query(&names).unwrap(),
    ];
    let hashes = queries
        .iter()
        .map(|s| format!("{:x}", Sha256::digest(s.as_bytes())))
        .collect::<Vec<_>>();
    println!("TRANSPORT-SQL-SHA256 {}", hashes.join(" "));
    assert_eq!(
        hashes.iter().map(String::as_str).collect::<Vec<_>>(),
        [
            "05798aecd1383404fe1b9d763c81605baeda938343c5a7814ef32d709c0ebd02",
            "6728a723e8f22e0ac0907e2965ee670c561b8d18e3272bb9b0c57525877ac6cc",
            "e19e0caf5151efaea4b3d1b3ee096a737fdc27b8b479a635502db7f0f08a12a9",
            "b0ca028d6d26682b64dae377e58d79da6a237435f44e6b6f8e9b84fb80af6ca8",
        ]
    );
    assert!(
        queries
            .iter()
            .all(|s| s.contains("b''quoted&amp;&lt;end&gt;"))
    );
    assert_eq!(
        catalog.query(&names).unwrap(),
        catalog
            .query(&[names[1].clone(), names[0].clone()])
            .unwrap()
    );
}
