//! Read the complete retained registration scope through the File write lock.
use crate::{
    portable::{
        PublicationPlan,
        registrations::{
            self as reg, FileEntry, Layout, NodeRow, ObservedScope, RegisterRows, Registration,
        },
    },
    snapshot::ConfigurationSnapshot,
};
use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Cell, Mutation, Row, WriteSession};
use ibcmd_restructure::schema::{DbSchema, PhysicalTable};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use std::collections::BTreeMap;

fn verified_rows(
    session: &mut WriteSession,
    schema: &DbSchema,
    definition: &PhysicalTable,
) -> Result<Vec<Row>> {
    let expected = super::tables::definition(schema, definition)?;
    let actual = session
        .tables()
        .filter(|table| table.name.eq_ignore_ascii_case(&expected.name))
        .map(|table| table.name.clone())
        .collect::<Vec<_>>();
    let [name] = actual.as_slice() else {
        anyhow::bail!("File retained registration relation is missing or ambiguous")
    };
    let actual = session
        .table(name)
        .context("File retained registration relation vanished")?;
    ensure!(
        actual.fields == expected.fields && actual.indexes == expected.indexes,
        "File retained registration definition differs"
    );
    session.verify_table_indexes(name)?;
    Ok(session.rows(name)?)
}

pub(super) fn read(
    session: &mut WriteSession,
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<Option<ObservedScope>> {
    let inventory = session
        .tables()
        .map(|table| table.name.clone())
        .collect::<Vec<_>>();
    let Some(layout) = Layout::bind(source, profile, &inventory)? else {
        return Ok(None);
    };
    let schema = DbSchema::parse(&source.published_schema)?;
    let mut nodes = BTreeMap::new();
    let mut registers = RegisterRows::default();
    for node in &layout.nodes {
        let rows = verified_rows(session, &schema, &node.definition)?;
        let column = |name: &str| {
            node.definition
                .columns
                .iter()
                .position(|column| column.name.eq_ignore_ascii_case(name))
                .context("File retained node key column absent")
        };
        let (id, predefined, marked) = (
            column(reg::NODE_ID)?,
            column(reg::NODE_PREDEFINED)?,
            column(reg::NODE_MARKED)?,
        );
        let mut observed = Vec::new();
        for row in rows {
            ensure!(
                row.len() == node.definition.columns.len(),
                "File retained node row is incomplete"
            );
            let (Cell::Binary(id), Cell::Binary(predefined), Cell::Bool(marked)) =
                (&row[id], &row[predefined], &row[marked])
            else {
                anyhow::bail!("File retained node key types differ")
            };
            observed.push(NodeRow {
                id: id.as_slice().try_into()?,
                predefined: predefined.as_slice().try_into()?,
                marked: *marked,
            });
        }
        nodes.insert(node.definition.name.clone(), observed);
    }
    for table in &layout.register {
        let rows = verified_rows(session, &schema, table)?;
        let column = |name: &str| {
            table
                .columns
                .iter()
                .position(|c| c.name.eq_ignore_ascii_case(name))
                .context("File registration column absent")
        };
        if table.name.eq_ignore_ascii_case(reg::REGISTER) {
            let (id, kind, node, object, message) = (
                column(reg::NODE_ID)?,
                column(reg::REGISTER_NODE_TYPE)?,
                column(reg::REGISTER_NODE)?,
                column(reg::REGISTER_OBJECT)?,
                column(reg::REGISTER_MESSAGE)?,
            );
            ensure!(table.columns.len() == 5, "File registration columns differ");
            for row in rows {
                ensure!(
                    row.len() == table.columns.len(),
                    "File registration row is incomplete"
                );
                let message = match &row[message] {
                    Cell::Null => None,
                    Cell::Number(value) => Some(value.parse()?),
                    _ => anyhow::bail!("File registration message type differs"),
                };
                registers.registrations.push(Registration {
                    id: binary(&row[id])?,
                    node_type: binary(&row[kind])?,
                    node: binary(&row[node])?,
                    object: binary(&row[object])?,
                    message,
                });
            }
        } else {
            let (id, key, name) = (
                column(reg::FILE_REGISTER_ID)?,
                column(reg::FILE_KEY)?,
                column(reg::FILE_NAME)?,
            );
            ensure!(
                table.columns.len() == 3,
                "File registration file-list columns differ"
            );
            for row in rows {
                ensure!(
                    row.len() == table.columns.len(),
                    "File registration file-list row incomplete"
                );
                let Cell::String(file) = &row[name] else {
                    anyhow::bail!("File registration filename type differs")
                };
                registers.files.push(FileEntry {
                    registration: binary(&row[id])?,
                    key: binary(&row[key])?,
                    file: file.clone(),
                });
            }
        }
    }
    Ok(Some(ObservedScope::read(&layout, nodes, registers)?))
}

fn binary<const N: usize>(cell: &Cell) -> Result<[u8; N]> {
    let Cell::Binary(bytes) = cell else {
        anyhow::bail!("File registration binary type differs")
    };
    Ok(bytes.as_slice().try_into()?)
}

#[derive(Default)]
pub(super) struct RegistrationMutations(Vec<(String, Vec<Row>)>);

impl RegistrationMutations {
    pub(super) fn mutations(&self) -> Vec<Mutation<'_>> {
        self.0
            .iter()
            .map(|(table, rows)| Mutation::Rows { table, rows })
            .collect()
    }
}

pub(super) fn prepare(
    session: &mut WriteSession,
    source: &ConfigurationSnapshot,
    plan: &PublicationPlan,
) -> Result<RegistrationMutations> {
    let Some(transition) = plan.registration_transition() else {
        return Ok(RegistrationMutations::default());
    };
    let preimage = &transition.preimage;
    let Some(ObservedScope::Live(actual)) = read(session, source, preimage.profile)? else {
        anyhow::bail!("File live registration scope changed before publication");
    };
    preimage.require_same(&actual)?;
    if !transition.changed() {
        return Ok(RegistrationMutations::default());
    }
    let mut result = Vec::new();
    for table in &preimage.definitions {
        let names = session
            .tables()
            .filter(|actual| actual.name.eq_ignore_ascii_case(&table.name))
            .map(|actual| actual.name.clone())
            .collect::<Vec<_>>();
        let [name] = names.as_slice() else {
            anyhow::bail!("File registration relation missing or ambiguous");
        };
        let rows = if table.name.eq_ignore_ascii_case(reg::REGISTER) {
            transition
                .after
                .registrations
                .iter()
                .map(|row| {
                    table
                        .columns
                        .iter()
                        .map(|column| {
                            Ok(match column.name.as_str() {
                                reg::NODE_ID => Cell::Binary(row.id.to_vec()),
                                reg::REGISTER_NODE_TYPE => Cell::Binary(row.node_type.to_vec()),
                                reg::REGISTER_NODE => Cell::Binary(row.node.to_vec()),
                                reg::REGISTER_OBJECT => Cell::Binary(row.object.to_vec()),
                                reg::REGISTER_MESSAGE => row
                                    .message
                                    .map_or(Cell::Null, |value| Cell::Number(value.to_string())),
                                _ => anyhow::bail!("unbound File registration field"),
                            })
                        })
                        .collect::<Result<Row>>()
                })
                .collect::<Result<Vec<_>>>()?
        } else {
            transition
                .after
                .files
                .iter()
                .map(|row| {
                    table
                        .columns
                        .iter()
                        .map(|column| {
                            Ok(match column.name.as_str() {
                                reg::FILE_REGISTER_ID => Cell::Binary(row.registration.to_vec()),
                                reg::FILE_KEY => Cell::Binary(row.key.to_vec()),
                                reg::FILE_NAME => Cell::String(row.file.clone()),
                                _ => anyhow::bail!("unbound File registration file-list field"),
                            })
                        })
                        .collect::<Result<Row>>()
                })
                .collect::<Result<Vec<_>>>()?
        };
        result.push((name.clone(), rows));
    }
    Ok(RegistrationMutations(result))
}
