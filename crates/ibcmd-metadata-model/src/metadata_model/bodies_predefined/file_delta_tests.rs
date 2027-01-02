use super::{PREDEFINED_REF_TYPE, verify_file_predefined};
use anyhow::Result;
use ibcmd_restructure::{brace::parse_row_strict, extension_routing::FilePredefinedDelta};
use std::collections::BTreeSet;
use uuid::Uuid;

fn tree(service: bool, width: u64, rows: &[(u128, &str, u8)]) -> String {
    let reference = |id| {
        format!(
            r##"{{"#",{PREDEFINED_REF_TYPE},{{1,{}}}}}"##,
            Uuid::from_u128(id)
        )
    };
    let nil = reference(0);
    let strings = if service {
        [r#"{"S"}"#.to_owned(), r#"{"S"}"#.to_owned()]
    } else {
        [r#"{"S",9,1}"#.to_owned(), format!(r#"{{"S",{width},1}}"#)]
    };
    let columns = concat!(
        r##"{7,{0,"",{"Pattern",{"#",REF}},"",0},{1,"",{"Pattern",{"B"}},"",0},"##,
        r##"{2,"",{"Pattern",{"#",REF}},"",0},{3,"",{"Pattern",{"S"}},"",0},"##,
        r#"{4,"",{"Pattern",CODE},"",0},{5,"",{"Pattern",DESC},"",0},{6,"",{"Pattern",{"N"}},"",0}}"#
    )
    .replace("REF", PREDEFINED_REF_TYPE)
    .replace("CODE", &strings[0])
    .replace("DESC", &strings[1]);
    let root = if service {
        format!(r#"2,1,7,{nil},{{"B",1}},{nil},{{"S","Root"}},{{"S",""}},{{"S",""}},{{"N",0}}"#)
    } else {
        format!(r#"2,0,4,{nil},{{"B",1}},{nil},{{"S","Root"}}"#)
    };
    let mut children = Vec::new();
    for (n, &(id, name, state)) in rows.iter().enumerate() {
        let index = if service { rows.len() + 1 - n } else { n + 1 };
        children.push(format!(
            r#"{{2,{index},7,{},{{"B",0}},{nil},{{"S","{name}"}},{{"S","{id}"}},{{"S","Text"}},{{"N",{state}}},0}}"#,
            reference(id)
        ));
    }
    let list = format!("{{1,{},{}}}", rows.len(), children.join(","));
    let roots = format!("{{1,1,{{{root},1,{list}}}}}");
    let high = rows.len() + usize::from(service);
    let data = format!("{{2,7,0,0,1,1,2,2,3,3,4,4,5,5,6,6,{roots},-1,{high}}}");
    let tree = format!("{{1,{columns},{data}}}");
    if service {
        tree
    } else {
        format!("{{0,{tree}}}")
    }
}

#[test]
fn own_items_require_the_exact_union_with_the_main_catalog() -> Result<()> {
    let main = tree(false, 25, &[(7, "Base", 0)]);
    let service = tree(true, 0, &[(9, "Next", 0), (8, "Own", 0), (7, "Base", 0)]);
    let mixed = tree(false, 50, &[(7, "Base", 2), (8, "Own", 0), (9, "Next", 0)]);
    let solo = tree(false, 50, &[(8, "Own", 0), (9, "Next", 0)]);
    let check = |body: &str, merged: &str, expected: &BTreeSet<Uuid>| {
        let delta = FilePredefinedDelta {
            tree: parse_row_strict(merged.as_bytes())?,
            code_length: 9,
            description_length: 50,
            description_extended: true,
        };
        verify_file_predefined(main.as_bytes(), body.as_bytes(), &delta, expected)
    };
    let adopted = BTreeSet::from([Uuid::from_u128(7)]);
    check(&mixed, &service, &adopted)?;
    let plain = mixed.replace("50,1", "25,1");
    let delta = FilePredefinedDelta {
        tree: parse_row_strict(service.as_bytes())?,
        code_length: 9,
        description_length: 25,
        description_extended: false,
    };
    verify_file_predefined(main.as_bytes(), plain.as_bytes(), &delta, &adopted)?;
    assert!(verify_file_predefined(main.as_bytes(), main.as_bytes(), &delta, &adopted).is_err());
    check(&solo, &service, &BTreeSet::new())?;
    assert!(check(&mixed, &service, &BTreeSet::new()).is_err());
    assert!(check(&solo, &service, &adopted).is_err());
    for bad in [
        service.replace("000008", "000003"),
        service.replace("Next", "Other"),
        service.replace(r#"{"S","8"}"#, r#"{"S","X"}"#),
        service.replace(r#"{"N",0}"#, r#"{"N",2}"#),
        tree(true, 0, &[(9, "Next", 0), (8, "Own", 0)]),
    ] {
        assert!(check(&mixed, &bad, &adopted).is_err());
    }
    assert!(check(&mixed.replace("50,1", "25,1"), &service, &adopted).is_err());
    assert!(check(&mixed.replace("000008", "000007"), &service, &adopted).is_err());
    Ok(())
}
