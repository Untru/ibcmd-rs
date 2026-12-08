//! One guarded PostgreSQL transaction for complete extension preparation.
use super::*;
use crate::{
    dropin::{
        extension_query::{pg_binary, pg_number, pg_text, postgres_layout},
        extension_save::{
            read_archive,
            sql::{pg_layout, pg_parts, pg_settled, pg_settled_for_activation},
        },
        extension_update::sql::pg_rows,
    },
    mssql_dump::{
        PostgresExtensionStageScope, PostgresMetadataReader, cas::CasHash,
        read_postgres_active_extension,
    },
    mssql_extensions::{
        inventory::{NativeRegistryEntry, local_stage_members},
        update::{require_existing_content_preimage, require_registry_epoch},
    },
    sql::{
        SqlParam,
        postgres::{PgClient, PgConnection, PgTarget, TransactionStatus, query_on_with_tag},
    },
};
use ibcmd_schema::extension_registry::ExtensionRegistryLayout as RegistryLayout;
use sha2::Sha256;

#[cfg(test)]
#[path = "postgres_tests.rs"]
mod tests;

// The exact native primary key is (FileName,PartNo) on an ordinary permanent
// table, independently recorded in the retained create DDL. No side-effect
// bearing schema features are admitted for the target being written.
const STAGE_LAYOUT: &str = r#"SELECT CASE WHEN
 EXISTS(SELECT 1 FROM pg_catalog.pg_class WHERE oid='public.configcassave'::pg_catalog.regclass AND relkind='r' AND relpersistence='p')
 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_attribute WHERE attrelid='public.configcassave'::pg_catalog.regclass AND attnum>0 AND atthasdef)
 AND (SELECT count(*)=1 AND bool_and(i.indisprimary AND i.indisunique AND i.indisvalid AND i.indisready AND i.indislive AND i.indpred IS NULL AND i.indexprs IS NULL AND i.indnatts=2 AND i.indnkeyatts=2 AND i.indkey::pg_catalog.text='1 7' AND i.indoption::pg_catalog.text='0 0' AND am.amname='btree') FROM pg_catalog.pg_index i JOIN pg_catalog.pg_class c ON c.oid=i.indexrelid JOIN pg_catalog.pg_am am ON am.oid=c.relam WHERE i.indrelid='public.configcassave'::pg_catalog.regclass)
 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_index i CROSS JOIN LATERAL pg_catalog.unnest(i.indclass::oid[]) AS key(id) JOIN pg_catalog.pg_opclass op ON op.oid=key.id JOIN pg_catalog.pg_namespace n ON n.oid=op.opcnamespace WHERE i.indrelid='public.configcassave'::pg_catalog.regclass AND (NOT op.opcdefault OR n.nspname NOT IN('public','pg_catalog')))
 AND (SELECT count(*)=1 AND bool_and(conkey=ARRAY[1,7]::smallint[]) FROM pg_catalog.pg_constraint WHERE conrelid='public.configcassave'::pg_catalog.regclass AND contype='p')
 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_constraint WHERE conrelid='public.configcassave'::pg_catalog.regclass AND (contype NOT IN('p','n') OR NOT convalidated OR condeferrable))
 AND (SELECT count(*)=0 OR (count(*)=7 AND count(DISTINCT conkey[1])=7 AND bool_and(cardinality(conkey)=1 AND conkey[1] BETWEEN 1 AND 7)) FROM pg_catalog.pg_constraint WHERE conrelid='public.configcassave'::pg_catalog.regclass AND contype='n')
 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_constraint WHERE contype='f' AND confrelid='public.configcassave'::pg_catalog.regclass)
 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_trigger WHERE tgrelid='public.configcassave'::pg_catalog.regclass)
 AND NOT EXISTS(SELECT 1 FROM pg_catalog.pg_rewrite WHERE ev_class='public.configcassave'::pg_catalog.regclass)
 THEN 1 ELSE 0 END"#;

fn one_text(reader: &mut PostgresMetadataReader<'_>, sql: &str) -> Result<String> {
    let mut value = None;
    reader.select(sql, &mut |row| {
        ensure!(
            value.is_none() && row.len() == 1,
            "incomplete PostgreSQL stage scalar receipt"
        );
        value = Some(pg_text(&row, 0)?.to_owned());
        Ok(())
    })?;
    value.context("missing PostgreSQL stage scalar receipt")
}

/// Verify the existing active graph and any prepared change in one held
/// read-only snapshot. Publish no prepared state until the PostgreSQL
/// lifecycle is independently established.
pub(super) fn apply_existing(
    target: &PgTarget,
    name: &str,
    version: Version,
    temporary: Option<&Path>,
) -> Result<activation::Report> {
    let has_prepared = read_postgres_active_extension(target, |reader| {
        pg_layout(reader)?;
        let count =
            one_text(reader, "SELECT count(*) FROM ONLY public.configcassave")?.parse::<usize>()?;
        let prepared = if count == 0 {
            pg_settled(reader)?;
            None
        } else {
            pg_settled_for_activation(reader)?;
            require_stage_layout(reader)?;
            Some(read_prepared(reader, count)?)
        };
        let has_prepared = prepared.is_some();
        let mut groups = BTreeMap::<String, BTreeMap<String, Vec<u8>>>::new();
        for (filename, bytes) in prepared.into_iter().flatten() {
            let (prefix, logical) = filename
                .split_once("__")
                .context("unknown extension stage filename")?;
            ensure!(
                !logical.is_empty(),
                "unclassified existing extension stage row"
            );
            groups
                .entry(prefix.to_owned())
                .or_default()
                .insert(logical.to_owned(), bytes);
        }
        let base = has_prepared
            .then(|| reader.extension_base_provider())
            .transpose()?;
        let mut selected = None;
        visit_held_members(
            reader,
            Some(version),
            |inventory| {
                ensure!(
                    inventory.iter().any(|(member, _, _)| member == name),
                    "named existing extension missing from held registry"
                );
                Ok(())
            },
            |member| {
                let prefix = extension_namespace_prefix(member.physical_id);
                if let Some(rows) = groups.remove(&prefix) {
                    let candidate = activation::prepare_member(
                        name,
                        version,
                        &member,
                        rows,
                        base.as_ref().context("missing held base graph")?.clone(),
                        "storage:postgres-configcas",
                        temporary,
                    )?;
                    if candidate.is_some() {
                        selected = candidate;
                    }
                }
                Ok(())
            },
        )?;
        if !has_prepared {
            reader.extension_base_provider()?;
            return Ok(false);
        }
        ensure!(
            groups.is_empty(),
            "unclassified existing extension stage row"
        );
        if let Some(selected) = selected {
            for (name, expected) in &selected.cas {
                verify_retained_cas(reader, CasHash::parse_hex(name)?, expected)?;
            }
        }
        Ok(true)
    })?;
    ensure!(
        !has_prepared,
        "ordinary PostgreSQL extension apply requires independent lifecycle storage evidence; no state was written"
    );
    Ok(activation::Report::no_op(name))
}

/// The complete physical CAS census in the same held snapshot has already
/// admitted the lowercase address and its ordered, contiguous part headers.
fn verify_retained_cas(
    reader: &mut PostgresMetadataReader<'_>,
    hash: CasHash,
    expected: &[u8],
) -> Result<()> {
    let name = hash.to_hex();
    let size = one_text(
        reader,
        &format!(
            "SELECT COALESCE(sum(octet_length(binarydata)), -1)::bigint FROM ONLY public.configcas WHERE lower(filename::text)='{name}'"
        ),
    )?
    .parse::<i64>()?;
    if size == -1 {
        return Ok(());
    }
    ensure!(
        usize::try_from(size)? == expected.len(),
        "immutable retained PostgreSQL CAS size differs"
    );
    // Read through the held callback in bounded slices. No retained CAS body
    // is assembled and a size mismatch is rejected before requesting bytes.
    const CHUNK: usize = 64 * 1024;
    let mut offset = 0usize;
    reader.select(
        &format!(
            "SELECT encode(substring(binarydata FROM byte_offset FOR {CHUNK}),'hex') FROM ONLY public.configcas CROSS JOIN LATERAL pg_catalog.generate_series(1,octet_length(binarydata),{CHUNK}) AS slice(byte_offset) WHERE lower(filename::text)='{name}' ORDER BY partno,byte_offset"
        ),
        &mut |row| {
            ensure!(row.len() == 1, "invalid retained PostgreSQL CAS slice");
            let bytes = pg_binary(&row, 0)?;
            ensure!(
                !bytes.is_empty() && bytes.len() <= CHUNK,
                "invalid retained PostgreSQL CAS slice size"
            );
            let end = offset.checked_add(bytes.len()).context("CAS comparison overflow")?;
            ensure!(
                expected.get(offset..end) == Some(bytes.as_slice()),
                "immutable retained PostgreSQL CAS content collision"
            );
            offset = end;
            Ok(())
        },
    )?;
    ensure!(
        offset == expected.len(),
        "immutable retained PostgreSQL CAS size differs"
    );
    Ok(())
}

fn read_prepared(
    reader: &mut PostgresMetadataReader<'_>,
    count: usize,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let limits = ResourceLimits::default();
    ensure!(
        count <= limits.max_entries(),
        "PostgreSQL prepared stage entry budget exceeded"
    );
    let mut census = super::physical_census::Census::default();
    let mut expected = BTreeMap::new();
    let mut clock = None;
    let mut bytes_total = 0u64;
    reader.select("SELECT filename::text,partno::bigint,creation::text,modified::text,attributes::bigint,datasize::bigint,octet_length(binarydata)::bigint FROM ONLY public.configcassave",&mut |row| {
        ensure!(
            row.len() == 7 && expected.len() < count,
            "invalid held PostgreSQL prepared stage header"
        );
        let name = pg_text(&row, 0)?;
        let created = pg_text(&row, 2)?;
        let total = u64::try_from(pg_number(&row, 5)?)?;
        ensure!(
            pg_number(&row, 1)? == 0
                && pg_number(&row, 4)? == 0
                && created == pg_text(&row, 3)?
                && total == u64::try_from(pg_number(&row, 6)?)?,
            "unclassified physical PostgreSQL prepared stage row"
        );
        super::sql::validate_clock(created, b' ')?;
        let expected_clock = clock.get_or_insert_with(|| created.to_owned());
        ensure!(expected_clock.as_str() == created, "inconsistent PostgreSQL prepared stage clocks");
        bytes_total = bytes_total
            .checked_add(total)
            .context("PostgreSQL prepared stage byte count overflow")?;
        ensure!(
            bytes_total <= limits.max_encoded_bytes()
                && bytes_total <= limits.max_retained_bytes(),
            "PostgreSQL prepared stage payload budget exceeded"
        );
        census.add(false, name, 0, total, 0, Some(total))?;
        ensure!(
            expected.insert(name.to_owned(), total).is_none(),
            "duplicate PostgreSQL prepared stage row"
        );
        Ok(())
    })?;
    ensure!(
        expected.len() == count,
        "incomplete held PostgreSQL prepared stage census"
    );
    census.finish()?;
    let mut rows = BTreeMap::new();
    reader.select(
        "SELECT filename::text,encode(binarydata,'hex') FROM ONLY public.configcassave",
        &mut |row| {
            crate::cancel::check()?;
            ensure!(
                row.len() == 2,
                "invalid PostgreSQL prepared stage payload receipt"
            );
            let name = pg_text(&row, 0)?;
            let total = expected
                .remove(name)
                .context("unexpected PostgreSQL prepared stage payload")?;
            let bytes = pg_binary(&row, 1)?;
            ensure!(
                bytes.len() as u64 == total,
                "PostgreSQL prepared stage payload length differs from its receipt"
            );
            rows.insert(name.to_owned(), bytes);
            Ok(())
        },
    )?;
    ensure!(
        expected.is_empty(),
        "incomplete held PostgreSQL prepared stage payload"
    );
    Ok(rows)
}

type MemberIdentity = (String, [u8; 16], [u8; RegistryLayout::DIGEST_BYTES]);

/// Stage admission must establish the same ordinary content preimage as
/// settled apply, including every unselected registry peer. A preserved
/// byte-for-byte registry is not sufficient if its physical epoch or root
/// Version is already inconsistent. Visit after complete identity admission
/// so no-op apply need not retain all decoded extension archives in memory.
fn visit_held_members(
    reader: &mut PostgresMetadataReader<'_>,
    version: Option<Version>,
    admit: impl FnOnce(&[MemberIdentity]) -> Result<()>,
    mut visit: impl FnMut(Member) -> Result<()>,
) -> Result<()> {
    postgres_layout(reader)?;
    let registry = pg_rows(reader)?;
    let entries = registry
        .values()
        .map(|row| {
            crate::cancel::check()?;
            ensure!(
                row.master == RegistryLayout::EMPTY_FILE_MASTER_NODE,
                "unclassified extension master node"
            );
            require_registry_epoch(&row.blob, row.epoch.stamp()?)?;
            Ok(NativeRegistryEntry::from_fields(
                row.id,
                row.name.clone(),
                row.order,
                row.purpose,
                row.scope,
                row.distributed,
                &row.blob,
            )?)
        })
        .collect::<Result<Vec<_>>>()?;
    let inventory = local_stage_members(&entries)?;
    admit(&inventory)?;
    cas_census(reader)?;
    for (name, physical_id, root) in inventory {
        validate_name(&name)?;
        let active = Archive::from_active(read_archive(cas_digest(root)?, version, |hashes| {
            hashes
                .iter()
                .map(|&hash| Ok((hash, pg_parts(reader, hash)?)))
                .collect()
        })?)?;
        ensure!(
            version == Some(active.version),
            "captured PostgreSQL extension profile differs from source"
        );
        let row = registry
            .get(&physical_id)
            .context("selected registry preimage missing")?;
        require_existing_content_preimage(
            &row.blob,
            row.epoch.stamp()?,
            sha1::Sha1::digest(&active.rows["configinfo"]).into(),
            &activation::identity_version(&active)?,
        )?;
        visit(Member {
            name,
            physical_id,
            active,
        })?;
    }
    Ok(())
}

fn cas_census(reader: &mut PostgresMetadataReader<'_>) -> Result<()> {
    let expected =
        one_text(reader, "SELECT count(*) FROM ONLY public.configcas")?.parse::<u64>()?;
    let mut seen = 0u64;
    let mut census = super::physical_census::Census::default();
    reader.select("SELECT filename::text,partno::bigint,datasize::bigint,attributes::bigint,octet_length(binarydata)::bigint FROM ONLY public.configcas", &mut |row| {
        ensure!(row.len() == 5 && seen < expected, "incomplete physical PostgreSQL CAS census");
        census.add(true, pg_text(&row, 0)?, u32::try_from(pg_number(&row, 1)?)?, u64::try_from(pg_number(&row, 2)?)?, u32::try_from(pg_number(&row, 3)?)?, Some(u64::try_from(pg_number(&row, 4)?)?))?;
        seen += 1;
        Ok(())
    })?;
    ensure!(
        seen == expected,
        "incomplete physical PostgreSQL CAS census"
    );
    census.finish()
}

fn layout(reader: &mut PostgresMetadataReader<'_>) -> Result<()> {
    pg_layout(reader)?;
    require_stage_layout(reader)
}

fn require_stage_layout(reader: &mut PostgresMetadataReader<'_>) -> Result<()> {
    ensure!(
        one_text(reader, STAGE_LAYOUT)? == "1",
        "unmeasured PostgreSQL ConfigCASSave write layout"
    );
    Ok(())
}

fn retained(reader: &mut PostgresMetadataReader<'_>) -> Result<[u8; 32]> {
    let mut digest = Sha256::new();
    // All held extension/main metadata relations except the sole output
    // target. Hash complete explicit rows as an order-independent multiset.
    for &table in Layout::POSTGRES_ACTIVE_RELATIONS {
        if table == "configcassave" {
            continue;
        }
        crate::cancel::check()?;
        digest.update((table.len() as u64).to_le_bytes());
        digest.update(table.as_bytes());
        let mut rows = Vec::new();
        let mut census = super::physical_census::Census::default();
        let (projection, width) = match table {
            "config" | "configsave" | "configcas" | "params" => (
                "filename::text,partno::bigint,creation::text,modified::text,attributes::bigint,datasize::bigint,encode(binarydata,'hex'),octet_length(binarydata)::bigint",
                8,
            ),
            "_extensionsinfo" | "_extensionsinfongs" => (
                "encode(_idrref,'hex'),_extensionorder::bigint,_extname::text,_updatetime::text,_extensionusepurpose::bigint,_extensionscope::bigint,encode(_extensionzippedinfo,'hex'),_masternode::text,_usedindistributedinfobase,_version",
                10,
            ),
            "dbschema" => ("encode(serializeddata,'hex')", 1),
            "schemastorage" => (
                "schemaid::bigint,status::bigint,encode(currentschema,'hex'),encode(newgencreated,'hex'),encode(newgendropped,'hex')",
                5,
            ),
            "_extensionsrestruct" | "_extensionsrestructngs" | "_yearoffset" => {
                ("count(*)::bigint", 1)
            }
            _ => anyhow::bail!("unclassified retained PostgreSQL relation"),
        };
        reader.select(
            &format!("SELECT {projection} FROM ONLY public.{table}"),
            &mut |row| {
                ensure!(
                    row.len() == width,
                    "unclassified PostgreSQL retained row receipt"
                );
                if matches!(table, "config" | "configcas") {
                    let payload = pg_binary(&row, 6)?;
                    let bytes = u64::try_from(payload.len())?;
                    ensure!(
                        bytes == u64::try_from(pg_number(&row, 7)?)?,
                        "PostgreSQL physical payload length differs"
                    );
                    census.add(
                        table == "configcas",
                        pg_text(&row, 0)?,
                        u32::try_from(pg_number(&row, 1)?)?,
                        u64::try_from(pg_number(&row, 5)?)?,
                        u32::from_ne_bytes(i32::try_from(pg_number(&row, 4)?)?.to_ne_bytes()),
                        Some(bytes),
                    )?;
                }
                let mut hash = Sha256::new();
                for value in row {
                    let bytes = value.as_deref().context("NULL retained row")?;
                    hash.update((bytes.len() as u64).to_le_bytes());
                    for chunk in bytes.chunks(8192) {
                        crate::cancel::check()?;
                        hash.update(chunk);
                    }
                }
                rows.try_reserve(1)?;
                rows.push(<[u8; 32]>::from(hash.finalize()));
                Ok(())
            },
        )?;
        census.finish()?;
        rows.sort_unstable();
        digest.update((rows.len() as u64).to_le_bytes());
        for row in rows {
            digest.update(row);
        }
    }
    Ok(digest.finalize().into())
}

fn plan(
    reader: &mut PostgresMetadataReader<'_>,
    input: &mut Input,
    temporary: Option<&Path>,
) -> Result<StagePlan> {
    let mut plan = StagePlan::default();
    let mut members = Vec::new();
    visit_held_members(
        reader,
        input.version(),
        |inventory| input.require_inventory(inventory),
        |member| {
            members.try_reserve(1)?;
            members.push(member);
            Ok(())
        },
    )?;
    if members.is_empty() {
        return Ok(plan);
    }
    let base = reader.extension_base_provider()?;
    for member in members {
        let candidate = input.plan_member(
            &member,
            base.clone(),
            "storage:postgres-configcas",
            temporary,
        )?;
        plan.add(member, candidate)?;
    }
    Ok(plan)
}

fn insert(connection: &mut PgConnection, plan: &StagePlan, clock: &str) -> Result<()> {
    let marker = connection
        .transaction_marker()
        .context("missing held extension transaction")?;
    for (name, bytes) in &plan.rows {
        crate::cancel::check()?;
        ensure!(
            connection.transaction_status() == Some(TransactionStatus::InTransaction)
                && connection.transaction_marker() == Some(marker),
            "PostgreSQL extension transaction lost"
        );
        let (affected, tag) = query_on_with_tag(
            connection,
            "INSERT INTO public.configcassave (filename,creation,modified,attributes,datasize,binarydata,partno) VALUES (CAST($1 AS public.mvarchar),CAST($2 AS timestamp without time zone),CAST($2 AS timestamp without time zone),$3,$4,$5,$6)",
            &[
                SqlParam::Text(name),
                SqlParam::Text(clock),
                SqlParam::I32(0),
                SqlParam::I64(i64::try_from(bytes.len())?),
                SqlParam::Binary(bytes),
                SqlParam::I32(0),
            ],
            &mut |_| anyhow::bail!("unexpected PostgreSQL extension INSERT row"),
        )?;
        ensure!(
            affected == 1
                && tag.as_deref() == Some("INSERT 0 1")
                && connection.transaction_status() == Some(TransactionStatus::InTransaction)
                && connection.transaction_marker() == Some(marker),
            "PostgreSQL extension INSERT receipt differs"
        );
    }
    Ok(())
}

fn verify_rows(
    reader: &mut PostgresMetadataReader<'_>,
    plan: &StagePlan,
    clock: &str,
) -> Result<()> {
    let mut seen = BTreeSet::new();
    reader.select("SELECT filename::text,partno::bigint,creation::text,modified::text,attributes::bigint,datasize::bigint,encode(binarydata,'hex'),octet_length(binarydata)::bigint FROM ONLY public.configcassave",&mut|row|{
        ensure!(row.len()==8,"invalid PostgreSQL extension stage row width");
        let name=pg_text(&row,0)?; let expected=plan.rows.get(name).context("unexpected extension stage row")?;
        ensure!(seen.insert(name.to_owned()) && pg_number(&row,1)?==0 && pg_text(&row,2)?==clock && pg_text(&row,3)?==clock && pg_number(&row,4)?==0 && usize::try_from(pg_number(&row,5)?)?==expected.len() && pg_binary(&row,6)?==*expected && usize::try_from(pg_number(&row,7)?)?==expected.len(),"PostgreSQL extension staged physical postimage differs");
        Ok(())
    })?;
    ensure!(
        seen.iter().eq(plan.rows.keys()),
        "PostgreSQL extension staged row census differs"
    );
    Ok(())
}

trait Proposal {
    fn build(&mut self, reader: &mut PostgresMetadataReader<'_>) -> Result<StagePlan>;
    fn verify_source(&mut self) -> Result<()>;
}

struct InputProposal<'a> {
    input: &'a mut Input,
    temporary: Option<&'a Path>,
}
impl Proposal for InputProposal<'_> {
    fn build(&mut self, reader: &mut PostgresMetadataReader<'_>) -> Result<StagePlan> {
        plan(reader, self.input, self.temporary)
    }
    fn verify_source(&mut self) -> Result<()> {
        self.input.verify()
    }
}

pub(super) fn stage(
    target: &PgTarget,
    input: &mut Input,
    temporary: Option<&Path>,
) -> Result<StagePlan> {
    stage_operation(target, &mut InputProposal { input, temporary })
}

fn stage_operation(target: &PgTarget, proposal: &mut impl Proposal) -> Result<StagePlan> {
    PgClient::new(target.clone()).with_session(|connection| {
        let mut commit_attempted = false;
        let result = (|| {
            let mut held = PostgresExtensionStageScope::begin(connection)?;
            let (plan, before, clock) = held.read(|reader| {
                layout(reader)?;
                pg_settled(reader)?;
                let plan = proposal.build(reader)?;
                let before = retained(reader)?;
                let clock = if plan.rows.is_empty() {
                    String::new()
                } else {
                    let clock = one_text(reader, "SELECT LOCALTIMESTAMP(0)::text")?;
                    super::sql::validate_clock(&clock, b' ')?;
                    clock
                };
                Ok((plan, before, clock))
            })?;
            proposal.verify_source()?;
            insert(held.connection()?, &plan, &clock)?;
            held.read(|reader| {
                layout(reader)?;
                ensure!(
                    retained(reader)? == before,
                    "PostgreSQL retained extension state changed"
                );
                verify_rows(reader, &plan, &clock)
            })?;
            proposal.verify_source()?;
            crate::cancel::check()?;
            let connection = held.connection()?;
            commit_attempted = true;
            let tags = connection.query_with_tags("COMMIT", &mut |_| {
                anyhow::bail!("unexpected extension COMMIT row")
            })?;
            ensure!(
                tags == ["COMMIT"]
                    && connection.transaction_status() == Some(TransactionStatus::Idle),
                "PostgreSQL extension COMMIT completion not confirmed"
            );
            Ok(plan)
        })();
        if result.is_err() {
            match connection.transaction_status() {
                Some(TransactionStatus::InTransaction | TransactionStatus::FailedTransaction) => {
                    let rollback = connection.query_with_tags("ROLLBACK", &mut |_| {
                        anyhow::bail!("unexpected extension rollback row")
                    });
                    if !rollback.as_ref().is_ok_and(|tags| tags == &["ROLLBACK"])
                        || connection.transaction_status() != Some(TransactionStatus::Idle)
                    {
                        connection.disconnect();
                        return result.context(
                            "PostgreSQL extension rollback not confirmed; connection closed",
                        );
                    }
                }
                Some(TransactionStatus::Idle) => {
                    if commit_attempted {
                        return result.context(
                            "extension COMMIT result uncertain; no unchanged-state claim",
                        );
                    }
                }
                None => {
                    connection.disconnect();
                    return result
                        .context("undrained extension session closed; completion not confirmed");
                }
            }
        }
        result
    })
}
