//! Dedicated guarded property-only writer. The reader remains SELECT-only.
use super::{
    HeldCommand, MetadataReadScope, PgClient, PgConnection, PgTarget, PostgresMetadataReader,
    TransactionStatus, configuration_relations, held_query, protect_configuration_relations,
};
use crate::sql::postgres::TransactionMarker;
use anyhow::{Context, Result, bail, ensure};

#[doc(hidden)]
pub struct PostgresExtensionPropertyWriter<'a> {
    connection: &'a mut PgConnection,
    marker: TransactionMarker,
    updated: bool,
}

impl PostgresExtensionPropertyWriter<'_> {
    fn require_marker(&self) -> Result<()> {
        ensure!(
            self.connection.transaction_status() == Some(TransactionStatus::InTransaction)
                && self.connection.transaction_marker() == Some(self.marker),
            "PostgreSQL extension property preimage transaction replaced"
        );
        Ok(())
    }
    pub fn reader(&mut self) -> Result<PostgresMetadataReader<'_>> {
        self.require_marker()?;
        Ok(PostgresMetadataReader {
            connection: self.connection,
            scope: MetadataReadScope::ActiveExtension,
        })
    }

    /// The only DML capability: one binary identity/version-bound row.
    /// Values are typed, not caller-supplied SQL.
    pub fn update_selected(
        &mut self,
        id: [u8; 16],
        previous: i32,
        blob: &[u8],
        distributed: bool,
    ) -> Result<()> {
        self.require_marker()?;
        ensure!(
            !self.updated && id != [0; 16] && previous > 0,
            "invalid or repeated extension registry mutation"
        );
        let next = previous
            .checked_add(1)
            .context("PostgreSQL registry epoch overflow")?;
        let hex = |bytes: &[u8]| {
            bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        };
        let flag = if distributed { "true" } else { "false" };
        let statement = format!(
            "UPDATE ONLY public._extensionsinfo SET _extensionzippedinfo=decode('{}','hex'),_usedindistributedinfobase={flag},_updatetime=TIMESTAMP '0001-01-01 00:00:00',_version={next} WHERE _idrref=decode('{}','hex') AND _version={previous}",
            hex(blob),
            hex(&id)
        );
        self.updated = true;
        held_query(
            self.connection,
            HeldCommand::UpdateOne,
            &statement,
            &mut |_| bail!("unexpected PostgreSQL extension update row"),
        )
    }

    /// Delete one binary identity/version-bound registry row and any verified
    /// staged rows owned by its canonical namespace prefix.
    pub fn delete_selected(
        &mut self,
        id: [u8; 16],
        previous: i32,
        staged_prefix: &str,
        expected_staged_rows: usize,
    ) -> Result<()> {
        self.require_marker()?;
        ensure!(
            !self.updated && id != [0; 16] && previous > 0,
            "invalid or repeated extension registry mutation"
        );
        let parsed = uuid::Uuid::parse_str(staged_prefix)
            .context("invalid PostgreSQL extension namespace prefix")?;
        ensure!(
            !parsed.is_nil() && parsed.hyphenated().to_string() == staged_prefix,
            "unclassified PostgreSQL extension namespace prefix"
        );
        let hex = id
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        self.updated = true;
        if expected_staged_rows > 0 {
            let mut clean = None;
            held_query(
                self.connection,
                HeldCommand::Select,
                "SELECT NOT EXISTS (SELECT 1 FROM pg_catalog.pg_trigger WHERE tgrelid='public.configcassave'::regclass AND tgenabled<>'D') AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_rewrite WHERE ev_class='public.configcassave'::regclass)",
                &mut |row| {
                    ensure!(
                        clean.is_none() && row.len() == 1,
                        "invalid PostgreSQL stage delete admission"
                    );
                    clean = Some(row[0].as_deref() == Some(b"t"));
                    Ok(())
                },
            )?;
            ensure!(
                clean == Some(true),
                "unclassified PostgreSQL stage trigger or rule"
            );
            let statement = format!(
                "DELETE FROM ONLY public.configcassave WHERE filename LIKE '{staged_prefix}__%'"
            );
            let tags = self.connection.query_with_tags(&statement, &mut |_| {
                bail!("unexpected PostgreSQL extension stage delete row")
            })?;
            ensure!(
                tags == [format!("DELETE {expected_staged_rows}")]
                    && self.connection.transaction_status()
                        == Some(TransactionStatus::InTransaction)
                    && self.connection.transaction_marker() == Some(self.marker),
                "PostgreSQL extension stage delete count differed from verified preimage"
            );
        }
        let statement = format!(
            "DELETE FROM ONLY public._extensionsinfo WHERE _idrref=decode('{hex}','hex') AND _version={previous}"
        );
        let tags = self.connection.query_with_tags(&statement, &mut |_| {
            bail!("unexpected PostgreSQL extension delete row")
        })?;
        ensure!(
            tags == ["DELETE 1"]
                && self.connection.transaction_status() == Some(TransactionStatus::InTransaction)
                && self.connection.transaction_marker() == Some(self.marker),
            "PostgreSQL extension delete did not affect exactly one row"
        );
        Ok(())
    }
}

/// Exact ordinary active-extension relation admission, with mutually
/// exclusive locks before any MVCC snapshot reads. The callback observes
/// and verifies the whole postimage on the same transaction.
#[doc(hidden)]
pub fn mutate_postgres_active_extension(
    target: &PgTarget,
    change: impl FnOnce(&mut PostgresExtensionPropertyWriter<'_>) -> Result<()>,
) -> Result<()> {
    PgClient::new(target.clone()).with_session(|connection|{
        let mut attempted_commit=false;
        let mut established=false;
        let mut owned_marker=None;
        let result=(||->Result<()>{
            crate::cancel::check()?;
            ensure!(connection.transaction_status()==Some(TransactionStatus::Idle),"PostgreSQL extension update session is not idle");
            let scope=MetadataReadScope::ActiveExtension;
            let admitted=configuration_relations(connection,scope,TransactionStatus::Idle)?;
            let tags=connection.query_with_tags("BEGIN ISOLATION LEVEL REPEATABLE READ",&mut |_|bail!("unexpected extension update BEGIN row"))?;
            ensure!(tags==["BEGIN"]&&connection.transaction_status()==Some(TransactionStatus::InTransaction),"PostgreSQL extension update transaction not established");
            established=true;
            let marker=connection.transaction_marker().context("missing PostgreSQL extension transaction marker")?;
            owned_marker=Some(marker);
            protect_configuration_relations(connection,scope,&admitted,"ACCESS EXCLUSIVE MODE NOWAIT")?;
            held_query(connection,HeldCommand::Set,"SET LOCAL DateStyle='ISO,YMD'",&mut |_|Ok(()))?;
            let mut visible=None;
            held_query(connection,HeldCommand::Select,
                "SELECT NOT EXISTS (SELECT 1 FROM pg_catalog.pg_trigger WHERE tgrelid='public._extensionsinfo'::regclass AND tgenabled<>'D') AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_rewrite WHERE ev_class='public._extensionsinfo'::regclass)",
                &mut |row|{ensure!(visible.is_none()&&row.len()==1,"invalid PostgreSQL registry write admission");visible=Some(row[0].as_deref()==Some(b"t"));Ok(())})?;
            ensure!(visible==Some(true),"unclassified PostgreSQL registry trigger or rule");
            change(&mut PostgresExtensionPropertyWriter{connection,marker,updated:false})?;
            ensure!(configuration_relations(connection,scope,TransactionStatus::InTransaction)?==admitted,"PostgreSQL held extension relation identity changed");
            ensure!(connection.transaction_status()==Some(TransactionStatus::InTransaction)&&connection.transaction_marker()==Some(marker),"PostgreSQL extension update lost its transaction");
            crate::cancel::check()?;
            attempted_commit=true;
            let tags=connection.query_with_tags("COMMIT",&mut |_|bail!("unexpected extension update COMMIT row")).context("PostgreSQL extension update COMMIT outcome is unknown")?;
            ensure!(tags==["COMMIT"]&&connection.transaction_status()==Some(TransactionStatus::Idle),"PostgreSQL extension update COMMIT not confirmed");
            Ok(())
        })();
        if result.is_err(){
            if attempted_commit {
                connection.disconnect();
                return result.context("PostgreSQL extension update completed with unknown transaction outcome");
            }
            match connection.transaction_status() {
                Some(TransactionStatus::Idle) if established=>{
                    connection.disconnect();
                    return result.context("PostgreSQL extension transaction ended before an observed rollback; outcome unknown");
                },
                Some(TransactionStatus::Idle)=>{},
                Some(TransactionStatus::InTransaction|TransactionStatus::FailedTransaction)=>{
                    if established && connection.transaction_marker()!=owned_marker {
                        connection.disconnect();
                        return result.context("PostgreSQL extension transaction identity changed; outcome unknown");
                    }
                    let rollback=connection.query_with_tags("ROLLBACK",&mut |_|bail!("unexpected extension update ROLLBACK row"));
                    if rollback.as_ref().is_ok_and(|tags|tags==&["ROLLBACK"])&&connection.transaction_status()==Some(TransactionStatus::Idle){
                        return result.context("PostgreSQL extension update rolled back");
                    }
                    connection.disconnect();
                    return result.context("PostgreSQL extension update rollback could not be confirmed; session closed");
                }
                None=>{connection.disconnect();return result.context("PostgreSQL extension update session lost; rollback could not be confirmed");}
            }
        }
        result
    })
}
