//! Locked retained Enum ordinals and an exact, transaction-sealed inverse.
use std::{collections::BTreeSet, fmt::Write as _, fs, io::Write as _, path::Path, sync::Arc};

use anyhow::{Result, ensure};
use ibcmd_restructure_engine::restructure::bootstrap::{
    EnumOrderTransition, ExistingEnumOrderProjection, ServiceRow,
};
use sha2::{Digest, Sha256};

use super::{
    ConfigApplyOptions, RecoveryBlobs,
    enum_reduction::BoundReduction,
    first::{
        self,
        catalog::{Catalog, GeneratedProof},
    },
    model::{hex_lower, hex_upper, quote_ident, quote_string},
    sqlgen::{ScriptInputs, code},
};
use crate::{
    snapshot::{ConfigurationSnapshot, logical_stored_row, mssql},
    sql::{ScriptVariables, SqlClient, SqlSession},
};

#[derive(Clone, Debug)]
pub(crate) struct BoundRuntime {
    source: Arc<ConfigurationSnapshot>,
    changes: Arc<Vec<EnumOrderTransition>>,
    caches: Arc<Vec<ServiceRow>>,
    catalog: Arc<GeneratedProof>,
    reduction: Option<Arc<BoundReduction>>,
    pub(super) guard: String,
    pub(super) publish: String,
    post_guard: String,
    reverse: String,
}

fn exact_rows(sql: &mut String, changes: &[EnumOrderTransition], postimage: bool) -> Result<()> {
    for change in changes {
        change.ordinal_maps()?;
        let group = if postimage {
            &change.after
        } else {
            &change.before
        };
        first::assert_initial_records(sql, group.definition(), Some(group), false, None, 0)?;
    }
    Ok(())
}

fn updates(changes: &[EnumOrderTransition], reverse: bool) -> Result<String> {
    let mut sql = String::new();
    for change in changes {
        let (old, new) = change.ordinal_maps()?;
        let (before, after) = if reverse { (new, old) } else { (old, new) };
        let [id, order] = change.before.columns() else {
            anyhow::bail!("Enum order columns differ")
        };
        let table = quote_ident(change.before.table())?;
        let id = quote_ident(&id.name)?;
        let order = quote_ident(&order.name)?;
        for (reference, ordinal) in &before {
            crate::cancel::check()?;
            if let Some(next) = after.get(reference) {
                if next == ordinal {
                    continue;
                }
                writeln!(
                    sql,
                    "UPDATE dbo.{table} SET {order}={next} WHERE {id}=0x{} AND {order}={ordinal}; IF @@ROWCOUNT<>1 THROW 57304,'Enum order update did not match exactly one bound row',1;",
                    hex_upper(reference)
                )?;
            } else {
                writeln!(
                    sql,
                    "DELETE FROM dbo.{table} WHERE {id}=0x{} AND {order}={ordinal}; IF @@ROWCOUNT<>1 THROW 57304,'Enum recovery did not delete exactly one bound row',1;",
                    hex_upper(reference)
                )?;
            }
        }
        for (reference, ordinal) in after.iter().filter(|(id, _)| !before.contains_key(*id)) {
            crate::cancel::check()?;
            writeln!(
                sql,
                "INSERT INTO dbo.{table}({id},{order}) VALUES (0x{},{ordinal}); IF @@ROWCOUNT<>1 THROW 57304,'Enum addition did not insert exactly one bound row',1;",
                hex_upper(reference)
            )?;
        }
    }
    exact_rows(&mut sql, changes, !reverse)?;
    Ok(sql)
}

impl BoundRuntime {
    pub(super) fn plan(
        client: &dyn SqlClient,
        database: &str,
        source: ConfigurationSnapshot,
        proof: ExistingEnumOrderProjection,
        scope_guard: &str,
    ) -> Result<Self> {
        ensure!(!proof.tables.is_empty(), "Enum order projection is empty");
        let reduction =
            BoundReduction::bind(client, database, &source, &proof.tables, scope_guard)?
                .map(Arc::new);
        let mut names: BTreeSet<String> = [
            "Config",
            "ConfigSave",
            "Params",
            "Files",
            "DBSchema",
            "SchemaStorage",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        for change in &proof.tables {
            ensure!(
                names.insert(change.before.table().to_owned()),
                "duplicate Enum relation in publication"
            );
        }
        let names = names.into_iter().collect::<Vec<_>>();
        // The source snapshot and generated relation are checked in a
        // read-only transaction before creating even a recovery artifact.
        let catalog = Catalog::read(client, database)?;
        let behavior = catalog.generated_admission(&names)?;
        let mut guard = behavior.clone();
        exact_rows(&mut guard, &proof.tables, false)?;
        let mut preflight = String::new();
        first::assert_snapshot(&mut preflight, &source)?;
        preflight.push_str(scope_guard);
        preflight.push_str(&guard);
        let catalog = GeneratedProof::retained_preflight(client, database, names, &preflight)?;
        guard.push_str(&catalog.guard_sql());
        if let Some(reduction) = &reduction {
            writeln!(
                guard,
                "EXEC sys.sp_executesql N'{}';",
                quote_string(&reduction.guard)
            )?;
        }
        let mut post_guard = scope_guard.to_owned();
        post_guard.push_str(&behavior);
        exact_rows(&mut post_guard, &proof.tables, true)?;
        let reverse = updates(&proof.tables, true)?;
        let mut publish = String::new();
        if let Some(reduction) = &reduction {
            publish.push_str(&reduction.publish);
        }
        publish.push_str(&updates(&proof.tables, false)?);
        Ok(Self {
            source: Arc::new(source),
            changes: Arc::new(proof.tables),
            caches: Arc::new(proof.params),
            catalog: Arc::new(catalog),
            reduction,
            guard,
            publish,
            post_guard,
            reverse,
        })
    }

    pub(super) fn require_script(&self, input: &ScriptInputs) -> Result<()> {
        ensure!(
            input.identical_generation.is_none()
                && input.generations.is_empty()
                && !input.reset_change_registrations
                && input.structure_sql.is_none()
                && input.scheduled_jobs.is_none()
                && input.retained_registration.is_none()
                && input.removed_rows.is_empty()
                && input.dropped_rows.is_empty()
                && !input.help_services_guard_sql.is_empty(),
            "retained Enum order SQL requires the complete ordinary exclusive scope"
        );
        Ok(())
    }

    fn seal(
        &self,
        session: &mut dyn SqlSession,
        options: &ConfigApplyOptions,
        dir: &Path,
        token: &str,
    ) -> Result<()> {
        crate::cancel::check()?;
        let post = mssql::read_session(session, &options.database)?;
        post.validate()?;
        ensure!(
            post.staged.is_empty()
                && post.published_schema == self.source.published_schema
                && post.schema_storage == self.source.schema_storage,
            "Enum publication changed schema or left a stage"
        );
        for service in self.caches.iter() {
            ensure!(
                logical_stored_row("Params", &post.params, &service.name)?.as_ref()
                    == Some(&service.bytes),
                "Enum publication cache differs from shared projection"
            );
        }
        let catalog = GeneratedProof::capture_retained(session, self.catalog.names.clone())?;
        ensure!(
            catalog.digest == self.catalog.digest,
            "retained Enum/core catalog identity changed during publication"
        );
        let reduction = self
            .reduction
            .as_ref()
            .map(|bound| bound.seal(session))
            .transpose()?;
        // The artifact restores only configuration rows changed by the
        // publication and the generated ordinals. It never deletes or
        // rebuilds retained tables or rewrites unrelated application rows.
        let mut restore = first::transaction(&options.database)?;
        restore.push_str(&crate::mssql_platform_profile::session_visibility_gate(
            code::NO_VIEW_SERVER_STATE,
        ));
        writeln!(
            restore,
            "IF EXISTS(SELECT 1 FROM sys.dm_exec_sessions WHERE is_user_process=1 AND session_id<>@@SPID AND database_id=DB_ID()) THROW {},'another session is connected to the recovery database',1;",
            code::OTHER_SESSIONS
        )?;
        first::assert_snapshot(&mut restore, &post)?;
        restore.push_str(&self.post_guard);
        restore.push_str(&catalog.guard_sql());
        // An inverse that removes newly introduced identities must also
        // prove that application data has not changed since publication.
        // Capture under the still-held transaction and keep only digests.
        let mut membership_changed = false;
        for change in self.changes.iter() {
            let (before, after) = change.ordinal_maps()?;
            membership_changed |= before.keys().ne(after.keys());
        }
        let keeps = options.recovery_blobs == RecoveryBlobs::Changed;
        let data_guard = if membership_changed && keeps {
            let excluded = self
                .catalog
                .names
                .iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>();
            Some(super::enum_membership_recovery::capture(
                session, &excluded,
            )?)
        } else {
            None
        };
        if let Some(data_guard) = &data_guard {
            restore.push_str(&data_guard.catalog);
            restore.push_str(&data_guard.records);
        }
        if let Some(reduction) = &reduction {
            restore.push_str(&reduction.callbacks);
            restore.push_str(&reduction.guard);
        }
        for (table, before, after) in [
            ("Config", &self.source.active, &post.active),
            ("ConfigSave", &self.source.staged, &post.staged),
            ("Params", &self.source.params, &post.params),
            ("Files", &self.source.files, &post.files),
        ] {
            first::services(&mut restore, table, after, before)?;
        }
        restore.push_str(&self.reverse);
        if let Some(reduction) = &reduction {
            restore.push_str(&reduction.restore);
        }
        first::assert_snapshot(&mut restore, &self.source)?;
        writeln!(
            restore,
            "EXEC sys.sp_executesql N'{}';",
            quote_string(&catalog.guard_sql())
        )?;
        first::finish(&mut restore, false);
        let mut finalize = None;
        if let Some(reduction) = &reduction
            && reduction.schema.is_some()
        {
            if keeps {
                let data_guard = data_guard.as_ref().ok_or_else(|| {
                    anyhow::anyhow!("retained Enum reduction lacks the complete public catalog")
                })?;
                let mut script = first::transaction(&options.database)?;
                script.push_str(&crate::mssql_platform_profile::session_visibility_gate(
                    code::NO_VIEW_SERVER_STATE,
                ));
                writeln!(
                    script,
                    "IF EXISTS(SELECT 1 FROM sys.dm_exec_sessions WHERE is_user_process=1 AND session_id<>@@SPID AND database_id=DB_ID()) THROW {},'another session is connected to the finalization database',1;",
                    code::OTHER_SESSIONS
                )?;
                script.push_str(&reduction.callbacks);
                writeln!(
                    script,
                    "EXEC sys.sp_executesql N'{}';",
                    quote_string(&data_guard.catalog)
                )?;
                script.push_str(&reduction.guard);
                script.push_str(&reduction.discard);
                writeln!(
                    script,
                    "EXEC sys.sp_executesql N'{}';",
                    quote_string(&data_guard.catalog)
                )?;
                first::finish(&mut script, false);
                finalize = Some(script);
            } else {
                session.query_rows(&reduction.discard, &[])?;
            }
        }
        let manifest = serde_json::json!({"schema_version":if reduction.is_some(){2}else{1},"kind":if reduction.is_some(){"sqlserver_retained_enum_reduction"}else{"sqlserver_retained_enum_order"},"state":"sealed_before_commit","database":options.database,"token":token,"source_sha256":hex_lower(&self.source.fingerprint()?),"output_sha256":hex_lower(&post.fingerprint()?),"catalog_sha256":catalog.digest,"catalog_relations":catalog.names,"transitions":self.changes.as_ref(),"restore_sql_sha256":keeps.then(||hex_lower(&Sha256::digest(restore.as_bytes()))),"includes_preimage_bytes":keeps,"retained_schema":reduction.as_ref().filter(|_|keeps).and_then(|reduction|reduction.schema.as_ref()),"finalize_sql_sha256":finalize.as_ref().map(|sql|hex_lower(&Sha256::digest(sql.as_bytes())))});
        if keeps {
            write_new(dir, "enum-order-restore.sql", restore.as_bytes())?;
        }
        if let Some(finalize) = finalize {
            write_new(dir, "enum-reduction-finalize.sql", finalize.as_bytes())?;
        }
        write_new(
            dir,
            "enum-order-runtime.json",
            &serde_json::to_vec_pretty(&manifest)?,
        )?;
        Ok(())
    }

    pub(super) fn execute(
        &self,
        client: &dyn SqlClient,
        input: &ScriptInputs,
        options: &ConfigApplyOptions,
        dir: &Path,
        token: &str,
    ) -> Result<Option<String>> {
        let work = super::sqlgen::render_enum_order_work(input)?;
        let mut precommit = |session: &mut dyn SqlSession| self.seal(session, options, dir, token);
        let receipt =
            client.run_script_with_precommit(&work, ScriptVariables::Refuse, &mut precommit)?;
        let confirmed = serde_json::json!({"state":"commit_confirmed","session_id":receipt.session_id,"database_id":receipt.database_id});
        Ok(write_new(dir,"enum-order-commit-confirmed.json",&serde_json::to_vec_pretty(&confirmed)?).err().map(|error|format!("Enum transaction committed with a verified receipt, but writing its confirmation failed: {error:#}")))
    }
}

fn write_new(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(name))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_restructure::initial::enumeration;

    #[test]
    fn ordinal_dml_requires_the_exact_old_identity_and_never_replaces_the_relation() {
        let before = enumeration(53, &[[1; 16], [2; 16], [3; 16]])
            .unwrap()
            .records;
        let after = enumeration(53, &[[2; 16], [3; 16], [1; 16]])
            .unwrap()
            .records;
        let transition = EnumOrderTransition {
            owner: "synthetic".into(),
            before,
            after,
        };
        let forward = updates(std::slice::from_ref(&transition), false).unwrap();
        let reverse = updates(std::slice::from_ref(&transition), true).unwrap();
        for sql in [&forward, &reverse] {
            assert_eq!(sql.matches("UPDATE dbo.").count(), 3);
            assert_eq!(sql.matches("IF @@ROWCOUNT<>1").count(), 3);
            assert!(sql.contains("WITH(TABLOCKX,HOLDLOCK))<>3"));
            for forbidden in ["DELETE FROM", "DROP TABLE", "INSERT INTO", "ALTER TABLE"] {
                assert!(!sql.contains(forbidden));
            }
        }
        assert!(forward.contains(&format!(
            "SET [_EnumOrder]=2 WHERE [_IDRRef]=0x{} AND [_EnumOrder]=0",
            hex_upper(&[1; 16])
        )));
        assert!(reverse.contains(&format!(
            "SET [_EnumOrder]=0 WHERE [_IDRRef]=0x{} AND [_EnumOrder]=2",
            hex_upper(&[1; 16])
        )));
        let mut invalid = transition.clone();
        invalid.after = invalid.before.clone();
        assert!(updates(&[invalid], false).is_err());
        let mut replacement = transition;
        replacement.after = enumeration(53, &[[1; 16], [2; 16], [4; 16]])
            .unwrap()
            .records;
        for reverse in [false, true] {
            let sql = updates(std::slice::from_ref(&replacement), reverse).unwrap();
            assert_eq!(sql.matches("DELETE FROM dbo.").count(), 1);
            assert_eq!(sql.matches("INSERT INTO dbo.").count(), 1);
        }
    }
}
