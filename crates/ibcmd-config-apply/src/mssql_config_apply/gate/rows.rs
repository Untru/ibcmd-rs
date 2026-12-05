//! Typed row access for the shared conservative admission algorithm.
use super::super::model::{RowMeta, quote_ident};
use crate::sql::{SqlClient, SqlParam, SqlValue};
use anyhow::Result;
use std::collections::{HashMap, HashSet};

/// The exact payload identity projection used by conservative admission.
/// Publication retains all original headers separately in its source snapshot.
#[derive(Clone, Debug)]
pub struct ConservativeRow {
    pub name: String,
    pub part: i32,
    pub sha256: String,
}
impl ConservativeRow {
    pub fn key(&self) -> (String, i32) {
        (self.name.to_lowercase(), self.part)
    }
}
impl From<&RowMeta> for ConservativeRow {
    fn from(row: &RowMeta) -> Self {
        Self {
            name: row.name.clone(),
            part: row.part,
            sha256: row.sha256.clone(),
        }
    }
}
pub struct ComparedRow {
    pub name: String,
    pub staged: Vec<u8>,
    pub active: Vec<u8>,
}
/// This interface returns typed stored rows, never answers backend SQL strings.
pub trait ConservativeRows {
    fn descriptor_pairs(&self) -> Result<Vec<ComparedRow>>;
    fn root_pairs(&self) -> Result<Vec<(Vec<u8>, Vec<u8>)>>;
    fn active_root(&self) -> Result<Option<Vec<u8>>>;
    fn active_descriptors(&self) -> Result<Vec<(String, Vec<u8>)>>;
    fn body_pairs(&self, names: &[&str]) -> Result<Vec<ComparedRow>>;
}
pub struct ConservativeInput<'a> {
    pub rows: &'a dyn ConservativeRows,
    pub staged: &'a [ConservativeRow],
    pub active: &'a HashMap<(String, i32), ConservativeRow>,
    pub accepted_new_rows: &'a HashSet<String>,
    pub accepted_owner_descriptors: &'a HashSet<String>,
    pub accepted_palette_version: bool,
    pub accepted_optional_leaf_bodies: &'a HashSet<String>,
    pub new_object_kinds: &'a HashMap<String, &'static str>,
    pub consumed_rows: &'a HashSet<String>,
    pub removed_rows: &'a HashSet<String>,
}
pub(super) struct SqlRows<'a> {
    pub client: &'a dyn SqlClient,
    pub database: &'a str,
}
const DESCRIPTOR_PATTERN: &str = "________-____-____-____-____________";
impl ConservativeRows for SqlRows<'_> {
    fn descriptor_pairs(&self) -> Result<Vec<ComparedRow>> {
        let db = quote_ident(self.database)?;
        let query = format!(
            "SELECT s.FileName, s.BinaryData, c.BinaryData FROM {db}.dbo.ConfigSave s JOIN {db}.dbo.Config c ON c.FileName = s.FileName AND c.PartNo = s.PartNo WHERE s.PartNo = 0 AND s.FileName LIKE N'{DESCRIPTOR_PATTERN}' AND HASHBYTES('SHA2_256', s.BinaryData) <> HASHBYTES('SHA2_256', c.BinaryData) ORDER BY s.FileName"
        );
        self.pairs(&query, &[])
    }
    fn root_pairs(&self) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        let db = quote_ident(self.database)?;
        let mut pairs = Vec::new();
        let query = format!(
            "SELECT s.BinaryData, c.BinaryData FROM {db}.dbo.ConfigSave s JOIN {db}.dbo.Config c ON c.FileName = s.FileName AND c.PartNo = s.PartNo WHERE s.PartNo = 0 AND s.FileName IN (N'root')"
        );
        self.client.read_rows(&query, &[], &mut |mut row| {
            pairs.push((row.take_binary(0)?, row.take_binary(1)?));
            Ok(())
        })?;
        Ok(pairs)
    }
    fn active_root(&self) -> Result<Option<Vec<u8>>> {
        let db = quote_ident(self.database)?;
        Ok(self
            .client
            .query_scalar(
                &format!(
                    "SELECT BinaryData FROM {db}.dbo.Config WHERE FileName = N'root' AND PartNo = 0"
                ),
                &[],
            )?
            .and_then(|value| match value {
                SqlValue::Binary(bytes) => Some(bytes),
                _ => None,
            }))
    }
    fn active_descriptors(&self) -> Result<Vec<(String, Vec<u8>)>> {
        let db = quote_ident(self.database)?;
        let mut rows = Vec::new();
        let query = format!(
            "SELECT FileName, BinaryData FROM {db}.dbo.Config WHERE PartNo = 0 AND FileName LIKE N'{DESCRIPTOR_PATTERN}'"
        );
        self.client.read_rows(&query, &[], &mut |mut row| {
            rows.push((row.take_text(0)?, row.take_binary(1)?));
            Ok(())
        })?;
        Ok(rows)
    }
    fn body_pairs(&self, names: &[&str]) -> Result<Vec<ComparedRow>> {
        let db = quote_ident(self.database)?;
        let mut rows = Vec::new();
        for chunk in names.chunks(400) {
            let placeholders = (1..=chunk.len())
                .map(|index| format!("@P{index}"))
                .collect::<Vec<_>>()
                .join(", ");
            let query = format!(
                "SELECT s.FileName, s.BinaryData, c.BinaryData FROM {db}.dbo.ConfigSave s JOIN {db}.dbo.Config c ON c.FileName = s.FileName AND c.PartNo = s.PartNo              WHERE s.PartNo = 0 AND s.FileName IN ({placeholders})"
            );
            let params = chunk
                .iter()
                .map(|name| SqlParam::Text(name))
                .collect::<Vec<_>>();
            rows.extend(self.pairs(&query, &params)?);
        }
        Ok(rows)
    }
}
impl SqlRows<'_> {
    fn pairs(&self, query: &str, params: &[SqlParam<'_>]) -> Result<Vec<ComparedRow>> {
        let mut rows = Vec::new();
        self.client.read_rows(query, params, &mut |mut row| {
            rows.push(ComparedRow {
                name: row.take_text(0)?,
                staged: row.take_binary(1)?,
                active: row.take_binary(2)?,
            });
            Ok(())
        })?;
        Ok(rows)
    }
}
