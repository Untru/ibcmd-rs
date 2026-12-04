//! Read retained distributed registration scope under PostgreSQL table locks.
use super::{PgConnection, Renderer, physical, query_on};
use crate::{
    portable::registrations::{
        self as reg, FileEntry, Layout, NodeRow, ObservedScope, RegisterRows, Registration,
        Transition,
    },
    snapshot::ConfigurationSnapshot,
    sql::SqlParam,
};
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::schema::PhysicalTable;
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn read(
    connection: &mut PgConnection,
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    inventory: &BTreeSet<String>,
) -> Result<Option<ObservedScope>> {
    let inventory = inventory.iter().cloned().collect::<Vec<_>>();
    let Some(layout) = Layout::bind(source, profile, &inventory)? else {
        return Ok(None);
    };
    let renderer = Renderer::new(physical::identifier_bound(connection)?)?;
    let mut nodes = BTreeMap::new();
    for node in &layout.nodes {
        physical::verify_created_definition(connection, &node.definition, &renderer)?;
        let relation = physical::qualified(&node.definition.name.to_ascii_lowercase())?;
        let mut observed = Vec::new();
        let fields = [reg::NODE_ID, reg::NODE_PREDEFINED, reg::NODE_MARKED]
            .map(|field| renderer.identifier(field))
            .into_iter()
            .collect::<Result<Vec<_>>>()?;
        query_on(
            connection,
            &format!(
                "SELECT {},{},{}::text FROM {relation}",
                fields[0], fields[1], fields[2]
            ),
            &[],
            &mut |mut row| {
                observed.push(NodeRow {
                    id: row.take_binary(0)?.as_slice().try_into()?,
                    predefined: row.take_binary(1)?.as_slice().try_into()?,
                    marked: row.take_text(2)?.parse()?,
                });
                Ok(())
            },
        )?;
        nodes.insert(node.definition.name.clone(), observed);
    }
    let registers = read_registers(connection, &layout.register, &renderer)?;
    Ok(Some(ObservedScope::read(&layout, nodes, registers)?))
}

struct Fields {
    register: String,
    files: String,
    id: String,
    kind: String,
    node: String,
    object: String,
    message: String,
    file_id: String,
    key: String,
    name: String,
    name_type: String,
}

fn fields(
    connection: &mut PgConnection,
    definitions: &[PhysicalTable],
    renderer: &Renderer,
) -> Result<Fields> {
    ensure!(
        definitions.len() == 2,
        "PostgreSQL registration pair is incomplete"
    );
    let find = |name: &str| {
        definitions
            .iter()
            .find(|table| table.name.eq_ignore_ascii_case(name))
            .context("PostgreSQL registration relation missing")
    };
    let register = find(reg::REGISTER)?;
    let files = find(reg::FILES)?;
    for definition in [register, files] {
        physical::verify_created_definition(connection, definition, renderer)?;
    }
    let column = |definition: &PhysicalTable, name: &str| {
        let column = definition
            .columns
            .iter()
            .find(|column| column.name.eq_ignore_ascii_case(name))
            .context("PostgreSQL registration field absent")?;
        renderer.identifier(&column.name)
    };
    ensure!(
        register.columns.len() == 5 && files.columns.len() == 3,
        "PostgreSQL registration columns differ"
    );
    let filename = files
        .columns
        .iter()
        .find(|column| column.name.eq_ignore_ascii_case(reg::FILE_NAME))
        .context("PostgreSQL registration filename field absent")?;
    Ok(Fields {
        register: physical::qualified(&register.name.to_ascii_lowercase())?,
        files: physical::qualified(&files.name.to_ascii_lowercase())?,
        id: column(register, reg::NODE_ID)?,
        kind: column(register, reg::REGISTER_NODE_TYPE)?,
        node: column(register, reg::REGISTER_NODE)?,
        object: column(register, reg::REGISTER_OBJECT)?,
        message: column(register, reg::REGISTER_MESSAGE)?,
        file_id: column(files, reg::FILE_REGISTER_ID)?,
        key: column(files, reg::FILE_KEY)?,
        name: column(files, reg::FILE_NAME)?,
        name_type: renderer.column_type(filename)?,
    })
}

fn file_rows_query(f: &Fields) -> String {
    // The native filename column uses a character type. Ask the protocol
    // client for its text OID explicitly rather than a generic Other cell.
    format!(
        "SELECT {},{},{}::text FROM {}",
        f.file_id, f.key, f.name, f.files
    )
}

fn file_insert_query(f: &Fields) -> String {
    // The protocol parameter is text but the native extension's mvarchar
    // column does not accept an implicit text assignment. Use the actual
    // previously verified physical column type, including its bound.
    format!(
        "INSERT INTO {} ({},{},{}) VALUES ($1::bytea,$2::bytea,$3::text::{}) RETURNING {},{}",
        f.files, f.file_id, f.key, f.name, f.name_type, f.file_id, f.key
    )
}

fn read_registers(
    connection: &mut PgConnection,
    definitions: &[PhysicalTable],
    renderer: &Renderer,
) -> Result<RegisterRows> {
    let f = fields(connection, definitions, renderer)?;
    let mut rows = RegisterRows::default();
    query_on(
        connection,
        &format!(
            "SELECT {},{},{},{},{}::text FROM {}",
            f.id, f.kind, f.node, f.object, f.message, f.register
        ),
        &[],
        &mut |mut row| {
            crate::cancel::check()?;
            let message = if row.value(4)?.is_null() {
                None
            } else {
                Some(row.take_text(4)?.parse()?)
            };
            rows.registrations.push(Registration {
                id: row.take_binary(0)?.as_slice().try_into()?,
                node_type: row.take_binary(1)?.as_slice().try_into()?,
                node: row.take_binary(2)?.as_slice().try_into()?,
                object: row.take_binary(3)?.as_slice().try_into()?,
                message,
            });
            Ok(())
        },
    )?;
    query_on(connection, &file_rows_query(&f), &[], &mut |mut row| {
        crate::cancel::check()?;
        rows.files.push(FileEntry {
            registration: row.take_binary(0)?.as_slice().try_into()?,
            key: row.take_binary(1)?.as_slice().try_into()?,
            file: row.take_text(2)?,
        });
        Ok(())
    })?;
    rows.registrations.sort();
    rows.files.sort();
    Ok(rows)
}

pub(super) fn changed_names(transition: Option<&Transition>) -> Vec<String> {
    transition
        .filter(|transition| transition.changed())
        .map_or_else(Vec::new, |transition| {
            transition
                .preimage
                .definitions
                .iter()
                .map(|table| table.name.to_ascii_lowercase())
                .collect()
        })
}

fn exact_mutation(
    connection: &mut PgConnection,
    statement: &str,
    params: &[SqlParam<'_>],
    id: &[u8; 16],
    key: Option<&[u8; 4]>,
) -> Result<()> {
    let mut count = 0;
    query_on(connection, statement, params, &mut |mut row| {
        ensure!(
            row.take_binary(0)?.as_slice() == id,
            "PostgreSQL registration mutation changed identity"
        );
        if let Some(key) = key {
            ensure!(
                row.take_binary(1)?.as_slice() == key,
                "PostgreSQL registration mutation changed file key"
            );
        }
        count += 1;
        Ok(())
    })?;
    ensure!(
        count == 1,
        "PostgreSQL registration mutation did not affect its exact row"
    );
    Ok(())
}

fn rewrite(
    connection: &mut PgConnection,
    definitions: &[PhysicalTable],
    before: &RegisterRows,
    after: &RegisterRows,
    renderer: &Renderer,
) -> Result<()> {
    ensure!(
        &read_registers(connection, definitions, renderer)? == before,
        "PostgreSQL registration preimage changed"
    );
    let f = fields(connection, definitions, renderer)?;
    let old_files = before
        .files
        .iter()
        .map(|row| ((row.registration, row.key), row))
        .collect::<BTreeMap<_, _>>();
    let new_files = after
        .files
        .iter()
        .map(|row| ((row.registration, row.key), row))
        .collect::<BTreeMap<_, _>>();
    let old_rows = before
        .registrations
        .iter()
        .map(|row| (row.id, row))
        .collect::<BTreeMap<_, _>>();
    let new_rows = after
        .registrations
        .iter()
        .map(|row| (row.id, row))
        .collect::<BTreeMap<_, _>>();
    for (key, row) in &old_files {
        crate::cancel::check()?;
        if let Some(target) = new_files.get(key) {
            ensure!(
                *target == *row,
                "PostgreSQL registration historical key changed"
            );
        } else {
            exact_mutation(
                connection,
                &format!(
                    "DELETE FROM {} WHERE {}=$1::bytea AND {}=$2::bytea RETURNING {},{}",
                    f.files, f.file_id, f.key, f.file_id, f.key
                ),
                &[
                    SqlParam::Binary(&row.registration),
                    SqlParam::Binary(&row.key),
                ],
                &row.registration,
                Some(&row.key),
            )?;
        }
    }
    for (id, row) in &old_rows {
        crate::cancel::check()?;
        if let Some(target) = new_rows.get(id) {
            ensure!(
                row.node_type == target.node_type
                    && row.node == target.node
                    && row.object == target.object,
                "PostgreSQL registration pair changed"
            );
            if row.message != target.message {
                let mut args = vec![SqlParam::Binary(id)];
                let value = if let Some(value) = target.message {
                    args.push(SqlParam::I64(value));
                    "$2::numeric"
                } else {
                    "NULL"
                };
                exact_mutation(
                    connection,
                    &format!(
                        "UPDATE {} SET {}={value} WHERE {}=$1::bytea RETURNING {}",
                        f.register, f.message, f.id, f.id
                    ),
                    &args,
                    id,
                    None,
                )?;
            }
        } else {
            exact_mutation(
                connection,
                &format!(
                    "DELETE FROM {} WHERE {}=$1::bytea RETURNING {}",
                    f.register, f.id, f.id
                ),
                &[SqlParam::Binary(id)],
                id,
                None,
            )?;
        }
    }
    for (id, row) in &new_rows {
        crate::cancel::check()?;
        if !old_rows.contains_key(id) {
            let mut args = vec![
                SqlParam::Binary(id),
                SqlParam::Binary(&row.node_type),
                SqlParam::Binary(&row.node),
                SqlParam::Binary(&row.object),
            ];
            let value = if let Some(value) = row.message {
                args.push(SqlParam::I64(value));
                "$5::numeric"
            } else {
                "NULL"
            };
            exact_mutation(
                connection,
                &format!(
                    "INSERT INTO {} ({},{},{},{},{}) VALUES ($1::bytea,$2::bytea,$3::bytea,$4::bytea,{value}) RETURNING {}",
                    f.register, f.id, f.kind, f.node, f.object, f.message, f.id
                ),
                &args,
                id,
                None,
            )?;
        }
    }
    for (key, row) in &new_files {
        crate::cancel::check()?;
        if !old_files.contains_key(key) {
            exact_mutation(
                connection,
                &file_insert_query(&f),
                &[
                    SqlParam::Binary(&row.registration),
                    SqlParam::Binary(&row.key),
                    SqlParam::Text(&row.file),
                ],
                &row.registration,
                Some(&row.key),
            )?;
        }
    }
    ensure!(
        &read_registers(connection, definitions, renderer)? == after,
        "PostgreSQL registration postimage differs"
    );
    Ok(())
}

pub(super) fn execute(
    connection: &mut PgConnection,
    source: &ConfigurationSnapshot,
    inventory: &BTreeSet<String>,
    transition: Option<&Transition>,
    renderer: &Renderer,
) -> Result<()> {
    let Some(transition) = transition else {
        return Ok(());
    };
    let preimage = &transition.preimage;
    let Some(ObservedScope::Live(actual)) = read(connection, source, preimage.profile, inventory)?
    else {
        anyhow::bail!("PostgreSQL live registration scope changed");
    };
    preimage.require_same(&actual)?;
    if transition.changed() {
        rewrite(
            connection,
            &preimage.definitions,
            &preimage.before,
            &transition.after,
            renderer,
        )?;
    }
    Ok(())
}

pub(super) fn verify(
    connection: &mut PgConnection,
    transition: Option<&Transition>,
    renderer: &Renderer,
) -> Result<()> {
    if let Some(transition) = transition {
        ensure!(
            read_registers(connection, &transition.preimage.definitions, renderer)?
                == transition.after,
            "PostgreSQL registration postimage differs"
        );
    }
    Ok(())
}

pub(super) fn restore(
    connection: &mut PgConnection,
    transition: Option<&Transition>,
    renderer: &Renderer,
) -> Result<()> {
    if let Some(transition) = transition
        && transition.changed()
    {
        rewrite(
            connection,
            &transition.preimage.definitions,
            &transition.after,
            &transition.preimage.before,
            renderer,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_filename_is_requested_as_protocol_text() {
        let fields = Fields {
            register: String::new(),
            files: "public.\"files\"".into(),
            id: String::new(),
            kind: String::new(),
            node: String::new(),
            object: String::new(),
            message: String::new(),
            file_id: "\"owner\"".into(),
            key: "\"key\"".into(),
            name: "\"filename\"".into(),
            name_type: "public.mvarchar(128)".into(),
        };
        assert_eq!(
            file_rows_query(&fields),
            "SELECT \"owner\",\"key\",\"filename\"::text FROM public.\"files\""
        );
        assert_eq!(
            file_insert_query(&fields),
            "INSERT INTO public.\"files\" (\"owner\",\"key\",\"filename\") VALUES ($1::bytea,$2::bytea,$3::text::public.mvarchar(128)) RETURNING \"owner\",\"key\""
        );
    }
}
