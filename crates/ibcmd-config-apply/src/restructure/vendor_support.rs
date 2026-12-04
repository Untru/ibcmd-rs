//! Validation of the configuration's native vendor-support mapping body.

use anyhow::{Context, Result, ensure};

use crate::metadata_model::brace::{Brace, parse_row};
use crate::metadata_model::export::names::own_header;
use crate::restructure::plan::{Inputs, configuration_uuid, row_bytes};
use crate::restructure::reader::{RowSource, rows};
use ibcmd_restructure_engine::text::is_uuid_text;

use crate::mssql_config_apply::versions::inflate_row;

/// The measured 8.3.27 single-parent mapping body.
fn validate(plain: &[u8]) -> Result<()> {
    const TRAILER: [&str; 15] = [
        "0", "0", "0", "1", "0", "0", "0", "1", "0", "1", "0", "1", "1", "1", "1",
    ];
    let tree = parse_row(plain)?;
    let fields = tree.as_list().context("vendor mapping is not a list")?;
    let [
        marker,
        enabled,
        parents,
        parent,
        relation,
        parent_root,
        name,
        version,
        file,
        count,
        rest @ ..,
    ] = fields
    else {
        anyhow::bail!("unknown vendor mapping layout");
    };
    let uuid = |value: &Brace| value.as_atom().is_some_and(is_uuid_text);
    let label = |value: &Brace| value.as_str().is_some_and(|value| !value.is_empty());
    ensure!(
        marker.as_atom() == Some("6")
            && enabled.as_atom() == Some("1")
            && parents.as_atom() == Some("1")
            && relation.as_atom() == Some("1")
            && uuid(parent)
            && uuid(parent_root)
            && label(name)
            && label(version)
            && file
                .as_str()
                .is_some_and(|value| !value.is_empty() && !value.contains(['/', '\\'])),
        "unsupported vendor mapping header"
    );
    let count = count
        .as_atom()
        .and_then(|count| count.parse::<usize>().ok())
        .context("invalid vendor mapping count")?;
    ensure!(
        count
            .checked_mul(4)
            .and_then(|size| size.checked_add(TRAILER.len()))
            == Some(rest.len()),
        "incorrect vendor mapping size"
    );
    let (pairs, trailer) = rest.split_at(count * 4);
    ensure!(
        pairs
            .chunks_exact(4)
            .all(|pair| pair[0].as_atom() == Some("1")
                && pair[1].as_atom() == Some("0")
                && uuid(&pair[2])
                && uuid(&pair[3])),
        "unsupported vendor mapping entry"
    );
    ensure!(
        trailer
            .iter()
            .map(Brace::as_atom)
            .eq(TRAILER.into_iter().map(Some)),
        "unknown vendor mapping trailer"
    );
    Ok(())
}

/// Admit a newly supplied support body only at the configuration's own body
/// UUID. The configuration descriptor is stored under a different UUID.
pub(super) fn new_mapping(source: &mut dyn RowSource, inputs: &Inputs) -> Result<Option<String>> {
    let key = configuration_uuid(&inputs.root_row)?;
    let Some(staged) = inputs.staged.new_descriptors.get(&key) else {
        return Ok(None);
    };
    let staged = parse_row(&row_bytes(staged))?;
    let (owner, _) = own_header(&staged).context("configuration has no body owner")?;
    ensure!(is_uuid_text(&owner), "invalid configuration body owner");
    let file = format!("{owner}.4");
    if !inputs.staged.new_files.contains(&file) || inputs.staged.old_files.contains(&file) {
        return Ok(None);
    }
    let active = inputs
        .staged
        .old_descriptors
        .get(&key)
        .context("active configuration missing")?;
    let active = parse_row(&row_bytes(active))?;
    ensure!(
        own_header(&active).is_some_and(|(existing, _)| existing == owner),
        "the configuration body owner changed"
    );
    let query = format!(
        "SELECT CONVERT(bigint, PartNo), BinaryData FROM dbo.ConfigSave WHERE FileName = N'{file}'"
    );
    let mut payload = None;
    rows(source, &query, |mut row| {
        ensure!(
            payload.is_none() && row.i64(0)? == 0,
            "vendor body is multipart"
        );
        payload = Some(row.take_binary(1)?);
        Ok(())
    })?;
    let payload = payload.context("vendor body was not read")?;
    validate(&inflate_row(&payload)?).with_context(|| format!("vendor support body {file}"))?;
    Ok(Some(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_a_single_parent_with_fixed_mapping_and_trailer() {
        let first = "32732fea-d42b-4837-8b38-5b1da563b05c";
        let second = "75b4418c-077b-4ace-8d2b-001cb5f65ec5";
        let plain = format!(
            "{{6,1,1,{first},1,{second},\"Vendor\",\"1.0\",\"parent.cf\",1,1,0,{first},{second},0,0,0,1,0,0,0,1,0,1,0,1,1,1,1}}"
        );
        validate(plain.as_bytes()).unwrap();
        for malformed in [
            plain.replace("parent.cf", "../parent.cf"),
            plain.replace(",1,1,0,", ",2,1,0,"),
            plain.replace(",1,1,0,", ",1,0,0,"),
            plain.replacen(first, "bad", 1),
        ] {
            assert!(validate(malformed.as_bytes()).is_err());
        }
    }
}
