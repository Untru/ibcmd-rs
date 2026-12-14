//! A first base application seeds predefined WebSocket client instances in
//! an existing core relation. Unlike an application table, this relation is
//! not created, dropped or renamed by configuration publication.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::parse_row_strict, websocket_client::WebSocketClient,
};
use ibcmd_restructure::{
    brace::{Brace, serialize_row},
    brace_list,
    configuration_service::inflate_complete_row,
    initial::{
        InitialTableRows, InitialValue, reference_storage_bytes, websocket_client_definition,
    },
    schema::DbSchema,
    service_cache::WebSocketClientLayout as Layout,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

fn connection_parameters(client: &WebSocketClient) -> Result<Vec<u8>> {
    // Native Map assignment replaces the last value for an exact-case key.
    // Map iteration order is implementation-dependent (native controls with
    // four headers showed differing permutations); deterministic output does
    // not interpret that iteration order as part of the transport semantics.
    let mut headers = Vec::new();
    let mut positions = BTreeMap::new();
    for (key, value) in &client.headers {
        if let Some(&position) = positions.get(key) {
            headers[position] = (key, value);
        } else {
            positions.insert(key, headers.len());
            headers.push((key, value));
        }
    }
    let string = |text: &str| brace_list![Brace::str(Layout::MAP_STRING_TAG), Brace::str(text)];
    let mut map = vec![Brace::atom(headers.len())];
    map.extend(
        headers
            .into_iter()
            .rev()
            .map(|(key, value)| brace_list![string(key), string(value)]),
    );
    let tree = brace_list![
        Brace::str(Layout::CONNECTION_STORAGE_TAG),
        Brace::uuid(Layout::CONNECTION_TYPE_UUID),
        brace_list![
            Brace::num(Layout::CONNECTION_VERSION),
            Brace::atom(client.timeout),
            Brace::str(&client.user),
            Brace::str(&client.password),
            Brace::flag(client.use_os_proxy),
            Brace::flag(client.use_os_authentication),
            Brace::num(Layout::CONNECTION_RESERVED),
            Brace::list(
                Layout::CONNECTION_PROXY_DEFAULTS
                    .into_iter()
                    .map(Brace::num)
                    .collect()
            ),
            Brace::list(map),
            Brace::nil_uuid(),
            Brace::num(Layout::CONNECTION_RESERVED),
        ],
    ];
    let plain = serialize_row(&tree);
    let mut result = Layout::CONNECTION_STORAGE_PREFIX.to_vec();
    result.extend(u64::try_from(plain.len())?.to_le_bytes());
    result.extend(plain);
    Ok(result)
}

pub(super) fn records(
    owners: &[(String, Vec<String>)],
    staged: &BTreeMap<String, &Vec<u8>>,
    schema: &DbSchema,
    generation: Uuid,
) -> Result<Vec<InitialTableRows>> {
    let mut rows = Vec::new();
    let mut ids = BTreeSet::new();
    let mut keys = BTreeSet::new();
    for owner in owners
        .iter()
        .filter(|(kind, _)| kind == Layout::KIND)
        .flat_map(|(_, ids)| ids)
    {
        let plain = inflate_complete_row(
            staged
                .get(owner)
                .context("missing WebSocketClient descriptor")?,
        )?;
        let client = WebSocketClient::from_brace(&parse_row_strict(&plain)?)?;
        let metadata = Uuid::parse_str(&client.header.uuid)?;
        ensure!(
            !metadata.is_nil() && &client.header.uuid == owner && keys.insert(metadata),
            "invalid WebSocketClient descriptor identity"
        );
        if !client.predefined {
            continue;
        }
        ensure!(
            !generation.is_nil(),
            "predefined WebSocketClient requires a fresh publication identity"
        );
        let mut digest = Sha256::new();
        digest.update(b"ibcmd-rs/initial-predefined-websocket-client/v1");
        digest.update(generation.as_bytes());
        digest.update(metadata.as_bytes());
        let bytes: [u8; 16] = digest.finalize()[..16].try_into().expect("SHA-256 prefix");
        let identity = uuid::Builder::from_random_bytes(bytes).into_uuid();
        ensure!(
            identity != metadata && ids.insert(identity),
            "duplicate WebSocketClient instance identity"
        );
        use InitialValue as V;
        rows.push(vec![
            V::GeneratedBinary16(reference_storage_bytes(identity.as_bytes())),
            V::Text(metadata.to_string()),
            V::Binary16(reference_storage_bytes(metadata.as_bytes())),
            V::Text(client.server_url.clone()),
            V::Boolean(true),
            V::Blob(connection_parameters(&client)?),
            V::EmptyString,
            V::Boolean(client.auto_connect),
        ]);
    }
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let definition = websocket_client_definition(schema)?;
    Ok(vec![InitialTableRows::new(&definition, rows)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_headers_are_exact_case_last_assignment_map() {
        let client = WebSocketClient {
            header: Default::default(),
            predefined: true,
            auto_connect: false,
            server_url: String::new(),
            user: String::new(),
            password: String::new(),
            headers: vec![
                ("Alpha".into(), "first".into()),
                ("Z".into(), "more".into()),
                ("alpha".into(), "case".into()),
                ("Alpha".into(), "last".into()),
                ("Б".into(), "Unicode".into()),
            ],
            use_os_proxy: false,
            use_os_authentication: false,
            timeout: 30,
        };
        let payload = connection_parameters(&client).unwrap();
        assert_eq!(&payload[..2], &[1, 1]);
        assert_eq!(
            u64::from_le_bytes(payload[2..10].try_into().unwrap()) as usize,
            payload.len() - 10
        );
        let root = parse_row_strict(&payload[10..]).unwrap();
        let header_map = root.at(&[2, 8]).unwrap().as_list().unwrap();
        assert_eq!(header_map[0].as_atom(), Some("4"));
        let pairs = header_map[1..]
            .iter()
            .map(|pair| {
                (
                    pair.at(&[0, 1]).unwrap().as_str().unwrap(),
                    pair.at(&[1, 1]).unwrap().as_str().unwrap(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            pairs,
            BTreeMap::from([
                ("Alpha", "last"),
                ("alpha", "case"),
                ("Z", "more"),
                ("Б", "Unicode")
            ])
        );
    }
}
