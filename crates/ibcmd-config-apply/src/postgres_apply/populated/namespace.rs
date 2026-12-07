//! Explicitly managed, closed database-resident originals.
use super::super::physical::query_on;
use super::super::{catalog, context, physical};
use crate::{
    snapshot::postgres::RelationName,
    sql::{SqlParam, postgres::PgConnection},
};
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::postgres::Renderer;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use uuid::Uuid;

const COMMENT_FORMAT: &str = "ibcmd-postgres-retained-generation-v1:";
const RESERVED_SCHEMA_PREFIX: &str = "ibcmd_recovery_";

fn generated_schema_name(name: &str) -> bool {
    name.strip_prefix(RESERVED_SCHEMA_PREFIX)
        .is_some_and(|suffix| {
            suffix.len() == 32
                && Uuid::parse_str(suffix).is_ok_and(|id| id.simple().to_string() == suffix)
        })
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Lease {
    pub generation: [u8; 16],
    source: [u8; 32],
    context: String,
    database: context::Database,
    owner: i64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Seal {
    postimage: [u8; 32],
    public_generation: [u8; 32],
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Owned {
    lease: Lease,
    metadata: Metadata,
    seal: Option<Seal>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Metadata {
    name: String,
    oid: i64,
    owner: i64,
    acl: Value,
    comment: Option<String>,
    labels: Value,
    closed: bool,
}

/// Default ACLs determine CREATE SCHEMA privacy. The added dependency is
/// exclusive to populated publication; old first/body/empty paths keep theirs.
pub(super) fn catalogs() -> Vec<&'static str> {
    catalog::PERSISTENT
        .iter()
        .copied()
        .chain([
            "pg_default_acl",
            "pg_am",
            "pg_collation",
            "pg_tablespace",
            "pg_extension",
            "pg_proc",
            "pg_operator",
            "pg_conversion",
            "pg_opclass",
            "pg_opfamily",
            "pg_ts_config",
            "pg_ts_dict",
            "pg_ts_parser",
            "pg_ts_template",
        ])
        .chain(catalog::PUBLICATION_CATALOGS.iter().copied())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn read(connection: &mut PgConnection, name: &str) -> Result<Option<Metadata>> {
    let mut values = Vec::new();
    query_on(
        connection,
        "SELECT json_build_object('name',n.nspname::text,'oid',n.oid::bigint,'owner',n.nspowner::bigint,'acl',to_json(n.nspacl),'comment',obj_description(n.oid,'pg_namespace'),'labels',(SELECT json_agg(json_build_object('provider',s.provider,'label',s.label) ORDER BY s.provider) FROM pg_seclabel s WHERE s.classoid='pg_namespace'::regclass AND s.objoid=n.oid),'closed',NOT EXISTS(SELECT 1 FROM aclexplode(coalesce(n.nspacl,acldefault('n',n.nspowner))) p WHERE p.grantee<>n.nspowner))::text FROM pg_namespace n WHERE n.nspname=$1",
        &[SqlParam::Text(name)],
        &mut |mut row| {
            values.push(serde_json::from_str(&row.take_text(0)?)?);
            Ok(())
        },
    )?;
    ensure!(values.len() <= 1, "duplicate PostgreSQL namespace name");
    Ok(values.pop())
}

pub(super) fn oid(connection: &mut PgConnection, name: &str) -> Result<i64> {
    Ok(read(connection, name)?
        .context("required PostgreSQL namespace missing")?
        .oid)
}

fn owner(c: &mut PgConnection) -> Result<i64> {
    let mut owners = Vec::new();
    query_on(
        c,
        "SELECT oid::bigint FROM pg_roles WHERE rolname=current_user",
        &[],
        &mut |row| {
            owners.push(row.i64(0)?);
            Ok(())
        },
    )?;
    ensure!(
        owners.len() == 1,
        "current PostgreSQL role identity missing"
    );
    Ok(owners[0])
}

fn public_identity(c: &mut PgConnection) -> Result<[u8; 32]> {
    physical::generation_identity(c)
}

/// Refusal-only admission on every nonempty main metadata publication.
/// The owner holds the complete public table lockset first; all own lease
/// creation/recovery/finalization serializes on the same locks. An exact
/// generated namespace without its measured marker is not ownership, but
/// must refuse publication instead of stranding an unclassified original.
pub(in crate::postgres_apply) fn require_resolved_generation(c: &mut PgConnection) -> Result<()> {
    let mut names = Vec::new();
    query_on(
        c,
        "SELECT nspname::text FROM pg_catalog.pg_namespace WHERE pg_catalog.starts_with(nspname::text,$1) OR pg_catalog.starts_with(coalesce(pg_catalog.obj_description(oid,'pg_namespace'),''),$2) ORDER BY nspname",
        &[
            SqlParam::Text(RESERVED_SCHEMA_PREFIX),
            SqlParam::Text(COMMENT_FORMAT),
        ],
        &mut |mut row| {
            names.push(row.take_text(0)?);
            Ok(())
        },
    )?;
    for name in names {
        let metadata = read(c, &name)?.context("namespace vanished under catalog locks")?;
        let Some(payload) = metadata
            .comment
            .as_deref()
            .and_then(|v| v.strip_prefix(COMMENT_FORMAT))
        else {
            ensure!(
                !generated_schema_name(&name),
                "unclassified retained PostgreSQL namespace has no recognized ownership marker"
            );
            continue;
        };
        let (lease, seal) = serde_json::from_str::<(Lease, Option<Seal>)>(payload)
            .context("unclassified retained PostgreSQL generation marker")?;
        let seal =
            seal.context("unsealed retained PostgreSQL namespace requires explicit recovery")?;
        if lease.database != context::database(c)?
            || lease.name() != name
            || lease.owner != metadata.owner
            || !metadata.closed
            || !metadata.labels.is_null()
            || lease.context.len() != 64
            || !lease.context.bytes().all(|b| b.is_ascii_hexdigit())
        {
            anyhow::bail!("unclassified retained PostgreSQL namespace ownership");
        }
        let current_identity = public_identity(c)?;
        ensure!(
            seal.public_generation == current_identity,
            "a retained own PostgreSQL generation has changed public identity; refusing another main metadata publication"
        );
        let owned = Owned {
            lease,
            metadata,
            seal: Some(seal),
        };
        owned.require_current(c)?;
        anyhow::bail!(
            "an intact retained PostgreSQL generation {} binds the current public identity; reset any later stage and use postgres-config-finalize with its artifact, or recover it before another main metadata publication; successor-chain support is not yet implemented",
            owned.name()
        );
    }
    Ok(())
}

impl Lease {
    pub(super) fn new(
        c: &mut PgConnection,
        generation: Uuid,
        source: [u8; 32],
        context: String,
    ) -> Result<Self> {
        Ok(Self {
            generation: *generation.as_bytes(),
            source,
            context,
            database: context::database(c)?,
            owner: owner(c)?,
        })
    }
    pub(super) fn name(&self) -> String {
        format!(
            "{RESERVED_SCHEMA_PREFIX}{}",
            Uuid::from_bytes(self.generation).simple()
        )
    }
    fn comment(&self, seal: Option<Seal>) -> Result<String> {
        Ok(format!(
            "{COMMENT_FORMAT}{}",
            serde_json::to_string(&(self, seal))?
        ))
    }
    pub(super) fn require_source(
        &self,
        generation: Uuid,
        source: [u8; 32],
        context: &str,
    ) -> Result<()> {
        ensure!(
            self.generation == *generation.as_bytes()
                && self.source == source
                && self.context == context,
            "retained namespace lease belongs to a different publication source"
        );
        Ok(())
    }
    /// Read-only before artifact/DDL. No grant, revoke or role statement.
    pub(super) fn preflight(&self, c: &mut PgConnection, renderer: &Renderer) -> Result<()> {
        renderer.identifier(&self.name())?;
        let mut capabilities = Vec::new();
        query_on(
            c,
            "WITH caller AS(SELECT oid FROM pg_roles WHERE rolname=current_user), rights AS(SELECT r.oid,coalesce((SELECT d.defaclacl FROM pg_default_acl d WHERE d.defaclrole=r.oid AND d.defaclnamespace=0 AND d.defaclobjtype='n'),acldefault('n',r.oid)) acl FROM caller r) SELECT has_database_privilege(current_database(),'CREATE'),has_schema_privilege('public','CREATE') AND has_schema_privilege('public','USAGE'),NOT EXISTS(SELECT 1 FROM pg_event_trigger),NOT EXISTS(SELECT 1 FROM rights r CROSS JOIN LATERAL aclexplode(r.acl) p WHERE p.grantee<>r.oid),EXISTS(SELECT 1 FROM rights r CROSS JOIN LATERAL aclexplode(r.acl) p WHERE p.grantee=r.oid AND p.privilege_type='USAGE') AND EXISTS(SELECT 1 FROM rights r CROSS JOIN LATERAL aclexplode(r.acl) p WHERE p.grantee=r.oid AND p.privilege_type='CREATE')",
            &[],
            &mut |row| {
                capabilities.push((
                    row.i64(0)?,
                    row.i64(1)?,
                    row.i64(2)?,
                    row.i64(3)?,
                    row.i64(4)?,
                ));
                Ok(())
            },
        )?;
        ensure!(
            capabilities.len() == 1,
            "missing PostgreSQL retained namespace capabilities"
        );
        let (database, public, event_hooks, private_acl, owner_rights) = capabilities.remove(0);
        ensure!(
            database == 1 && public == 1,
            "populated PostgreSQL exact recovery requires existing database CREATE and public schema CREATE/USAGE privileges"
        );
        ensure!(
            event_hooks == 1,
            "unrepresented PostgreSQL DDL event trigger"
        );
        ensure!(
            private_acl == 1 && owner_rights == 1,
            "PostgreSQL default schema ACL does not create a closed owner-controlled recovery namespace"
        );
        ensure!(
            read(c, &self.name())?.is_none(),
            "retained PostgreSQL generation namespace already exists"
        );
        Ok(())
    }
    pub(super) fn create(&self, c: &mut PgConnection, renderer: &Renderer) -> Result<Owned> {
        self.preflight(c, renderer)?;
        let quoted = renderer.identifier(&self.name())?;
        physical::command(
            c,
            &format!("CREATE SCHEMA {quoted} AUTHORIZATION CURRENT_USER"),
            "CREATE SCHEMA",
        )?;
        let comment = self.comment(None)?;
        physical::command(
            c,
            &format!(
                "COMMENT ON SCHEMA {quoted} IS '{}'",
                comment.replace('\'', "''")
            ),
            "COMMENT",
        )?;
        let metadata =
            read(c, &self.name())?.context("new retained PostgreSQL namespace missing")?;
        ensure!(
            metadata.closed
                && metadata.owner == self.owner
                && metadata.comment.as_deref() == Some(comment.as_str())
                && metadata.labels.is_null(),
            "created PostgreSQL recovery namespace is not closed and bound"
        );
        Ok(Owned {
            lease: self.clone(),
            metadata,
            seal: None,
        })
    }
}

impl Owned {
    pub(super) fn require_lease(&self, lease: &Lease) -> Result<()> {
        ensure!(
            &self.lease == lease,
            "retained namespace publication lease differs"
        );
        Ok(())
    }
    pub(super) fn name(&self) -> &str {
        &self.metadata.name
    }
    pub(super) fn oid(&self) -> i64 {
        self.metadata.oid
    }
    pub(super) fn relation(&self, table: &str) -> Result<RelationName> {
        RelationName::new(self.name(), table)
    }
    pub(super) fn require_current(&self, c: &mut PgConnection) -> Result<()> {
        ensure!(
            context::database(c)? == self.lease.database,
            "retained PostgreSQL generation belongs to another database"
        );
        ensure!(
            self.metadata.name == self.lease.name()
                && self.metadata.closed
                && self.metadata.owner == self.lease.owner
                && self.metadata.comment.as_deref()
                    == Some(self.lease.comment(self.seal)?.as_str()),
            "invalid retained PostgreSQL namespace ownership lease"
        );
        ensure!(
            read(c, self.name())?.as_ref() == Some(&self.metadata),
            "retained PostgreSQL namespace identity, owner, ACL, marker or label changed"
        );
        Ok(())
    }
    pub(super) fn binding(&self) -> Result<Vec<u8>> {
        let mut stable = self.clone();
        stable.metadata.comment = None;
        stable.seal = None;
        Ok(serde_json::to_vec(&stable)?)
    }
    pub(super) fn seal(
        &mut self,
        c: &mut PgConnection,
        renderer: &Renderer,
        digest: [u8; 32],
    ) -> Result<()> {
        self.require_current(c)?;
        ensure!(
            self.seal.is_none(),
            "retained PostgreSQL namespace is already sealed"
        );
        let seal = Seal {
            postimage: digest,
            public_generation: public_identity(c)?,
        };
        let comment = self.lease.comment(Some(seal))?;
        physical::command(
            c,
            &format!(
                "COMMENT ON SCHEMA {} IS '{}'",
                renderer.identifier(self.name())?,
                comment.replace('\'', "''")
            ),
            "COMMENT",
        )?;
        self.seal = Some(seal);
        self.metadata.comment = Some(comment);
        self.require_current(c)
    }
    pub(super) fn require_seal(&self, digest: [u8; 32]) -> Result<()> {
        ensure!(
            self.seal.is_some_and(|seal| seal.postimage == digest),
            "retained PostgreSQL postimage seal differs"
        );
        Ok(())
    }
    pub(super) fn require_public_generation(&self, c: &mut PgConnection) -> Result<()> {
        let seal = self
            .seal
            .context("missing retained PostgreSQL public generation seal")?;
        ensure!(
            seal.public_generation == public_identity(c)?,
            "retained PostgreSQL public generation definition changed"
        );
        Ok(())
    }
    pub(super) fn require_inventory(
        &self,
        c: &mut PgConnection,
        tables: &[(String, i64)],
    ) -> Result<()> {
        self.require_current(c)?;
        let names = tables.iter().map(|(name, _)| name).collect::<BTreeSet<_>>();
        let ids = tables.iter().map(|(_, id)| id).collect::<BTreeSet<_>>();
        ensure!(
            names.len() == tables.len()
                && ids.len() == tables.len()
                && ids
                    .iter()
                    .all(|id| u32::try_from(**id).is_ok_and(|v| v > 0)),
            "invalid retained PostgreSQL relation inventory"
        );
        let expected = serde_json::to_string(tables)?;
        let mut bad = Vec::new();
        query_on(
            c,
            r#"WITH expected AS (
          SELECT e->>0 AS name,(e->>1)::bigint AS oid FROM json_array_elements($2::json) e
        ) SELECT
          (SELECT count(*) FROM expected e LEFT JOIN pg_class c ON c.oid::bigint=e.oid AND c.relnamespace=$1::oid AND c.relname=e.name AND c.relkind='r' WHERE c.oid IS NULL)
          +(SELECT count(*) FROM pg_class c WHERE c.relnamespace=$1::oid AND NOT (
            (c.relkind='r' AND EXISTS(SELECT 1 FROM expected e WHERE c.oid::bigint=e.oid AND c.relname=e.name))
            OR (c.relkind='i' AND EXISTS(SELECT 1 FROM pg_index i JOIN expected e ON i.indrelid::bigint=e.oid WHERE i.indexrelid=c.oid))))
          +(SELECT count(*) FROM pg_type t WHERE t.typnamespace=$1::oid AND NOT EXISTS(
            SELECT 1 FROM expected e JOIN pg_class c ON c.oid::bigint=e.oid JOIN pg_type r ON r.oid=c.reltype WHERE t.oid=r.oid OR t.oid=r.typarray))
          +(SELECT count(*) FROM pg_constraint k WHERE k.connamespace=$1::oid AND NOT EXISTS(SELECT 1 FROM expected e WHERE k.conrelid::bigint=e.oid))
          +(SELECT count(*) FROM pg_proc WHERE pronamespace=$1::oid)
          +(SELECT count(*) FROM pg_operator WHERE oprnamespace=$1::oid)
          +(SELECT count(*) FROM pg_collation WHERE collnamespace=$1::oid)
          +(SELECT count(*) FROM pg_conversion WHERE connamespace=$1::oid)
          +(SELECT count(*) FROM pg_opclass WHERE opcnamespace=$1::oid)
          +(SELECT count(*) FROM pg_opfamily WHERE opfnamespace=$1::oid)
          +(SELECT count(*) FROM pg_ts_config WHERE cfgnamespace=$1::oid)
          +(SELECT count(*) FROM pg_ts_dict WHERE dictnamespace=$1::oid)
          +(SELECT count(*) FROM pg_ts_parser WHERE prsnamespace=$1::oid)
          +(SELECT count(*) FROM pg_ts_template WHERE tmplnamespace=$1::oid)
          +(SELECT count(*) FROM pg_statistic_ext WHERE stxnamespace=$1::oid)
          +(SELECT count(*) FROM pg_extension WHERE extnamespace=$1::oid)
          +(SELECT count(*) FROM pg_default_acl WHERE defaclnamespace=$1::oid)
        "#,
            &[SqlParam::I64(self.oid()), SqlParam::Text(&expected)],
            &mut |row| {
                bad.push(row.i64(0)?);
                Ok(())
            },
        )?;
        ensure!(
            bad == [0],
            "unexpected/missing object in retained PostgreSQL namespace"
        );
        Ok(())
    }
    pub(super) fn drop_empty(&self, c: &mut PgConnection, renderer: &Renderer) -> Result<()> {
        self.require_current(c)?;
        physical::command(
            c,
            &format!("DROP SCHEMA {} RESTRICT", renderer.identifier(self.name())?),
            "DROP SCHEMA",
        )
    }
}
