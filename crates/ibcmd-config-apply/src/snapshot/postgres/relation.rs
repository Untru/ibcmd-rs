//! Exact physical PostgreSQL names, including retained private generations.
//! Logical renderer names are a different boundary and may fold there only.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

const PUBLIC_SCHEMA: &str = "public";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub(crate) struct RelationName {
    schema: String,
    name: String,
}

impl RelationName {
    pub(crate) fn new(schema: &str, name: &str) -> Result<Self> {
        let value = Self {
            schema: schema.into(),
            name: name.into(),
        };
        value.require_bound(usize::MAX)?;
        Ok(value)
    }

    pub(crate) fn public(name: &str) -> Result<Self> {
        Self::new(PUBLIC_SCHEMA, name)
    }

    pub(crate) fn is_public(&self) -> bool {
        self.schema == PUBLIC_SCHEMA
    }

    pub(crate) fn schema(&self) -> &str {
        &self.schema
    }
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn require_bound(&self, maximum: usize) -> Result<()> {
        for part in [&self.schema, &self.name] {
            ensure!(
                !part.is_empty() && !part.contains('\0') && part.len() <= maximum,
                "invalid PostgreSQL qualified relation identifier"
            );
        }
        Ok(())
    }

    pub(crate) fn quoted(&self) -> Result<String> {
        self.require_bound(usize::MAX)?;
        Ok(format!(
            "\"{}\".\"{}\"",
            self.schema.replace('"', "\"\""),
            self.name.replace('"', "\"\"")
        ))
    }
}
