//! The `versions` service entry (`{1,N,"",<ver>,"<entry>",<ver>,…}`): a version
//! id per container entry. The pipeline checks it against the entry list, so
//! it follows the adapter's renames, drops and additions.

use anyhow::{Context, Result, bail};

use super::brace;

pub fn rewrite(
    text: &str,
    rename: &[(&str, &str)],
    drop: &[&str],
    add: &[(&str, &str)],
) -> Result<String> {
    let (f, _) =
        brace::fields(brace::strip_bom(text).trim(), 0).context("versions is not a brace list")?;
    if f.first() != Some(&"1") || f.len() < 2 || (f.len() - 2) % 2 != 0 {
        bail!("unsupported versions layout");
    }
    // An older container names both the main row and the object id its names
    // block carries; the adapter stores the row under the object id, so the
    // two entries meet. The stored row is the main row, and its version is
    // the one the object id then carries; the older object-id entry is
    // superseded, whichever of the two the row lists first.
    let mut pairs: Vec<(String, String, bool)> = Vec::new();
    for pair in f[2..].chunks(2) {
        let name = pair[0].trim_matches('"');
        if drop.contains(&name) {
            continue;
        }
        let renamed = rename
            .iter()
            .find(|(from, _)| from.eq_ignore_ascii_case(name));
        let name = renamed.map_or(name, |(_, to)| to);
        if let Some(existing) = pairs
            .iter_mut()
            .find(|(existing, _, _)| existing.eq_ignore_ascii_case(name))
        {
            match (renamed.is_some(), existing.2) {
                (true, false) => {
                    existing.1 = pair[1].to_owned();
                    existing.2 = true;
                }
                (false, true) => {}
                _ => bail!("Config versions row contains duplicate entry {name}"),
            }
            continue;
        }
        pairs.push((name.to_owned(), pair[1].to_owned(), renamed.is_some()));
    }
    pairs.extend(
        add.iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned(), false)),
    );
    let body: Vec<String> = pairs
        .iter()
        .map(|(n, v, _)| format!("\"{n}\",{v}"))
        .collect();
    Ok(format!("\u{feff}{{1,{},{}}}", pairs.len(), body.join(",")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const V: &str = "\u{feff}{1,4,\"\",00000000-0000-0000-0000-00000000000a,\"main\",00000000-0000-0000-0000-00000000000b,\"copyinfo\",00000000-0000-0000-0000-00000000000c,\"root\",00000000-0000-0000-0000-00000000000d}";

    #[test]
    fn renames_drops_and_adds_entries_and_recounts() {
        let out = rewrite(
            V,
            &[("main", "obj")],
            &["copyinfo"],
            &[("types", "00000000-0000-0000-0000-00000000000e")],
        )
        .unwrap();
        assert_eq!(
            out,
            "\u{feff}{1,4,\"\",00000000-0000-0000-0000-00000000000a,\"obj\",00000000-0000-0000-0000-00000000000b,\"root\",00000000-0000-0000-0000-00000000000d,\"types\",00000000-0000-0000-0000-00000000000e}"
        );
    }

    #[test]
    fn odd_pair_list_fails_closed() {
        assert!(rewrite("{1,1,\"\"}", &[], &[], &[]).is_err());
    }

    #[test]
    fn a_renamed_main_row_supersedes_the_older_object_id_entry() {
        // An older container lists the object id and the main row separately;
        // the stored row is the main row, so its version is the object id's.
        for text in [
            "{1,4,\"main\",v1,\"obj\",v2,\"root\",v3,\"versions\",v4}",
            "{1,4,\"obj\",v2,\"main\",v1,\"root\",v3,\"versions\",v4}",
        ] {
            let out = rewrite(text, &[("main", "obj")], &["copyinfo"], &[]).unwrap();
            assert_eq!(out, "\u{feff}{1,3,\"obj\",v1,\"root\",v3,\"versions\",v4}");
        }
    }
}
