//! Admission of main configuration publication in a real locked File environment.

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::WriteSession;

use crate::{
    restructure::schema::{DbSchema, physical_tables},
    snapshot::ConfigurationSnapshot,
};

// The independently retained core schema used by own infobase creation. An
// untrusted target description cannot prove that an empty registry is native.
pub(super) const CORE_SCHEMA: &[u8] =
    include_bytes!("../../../../docs/apply/evidence/native-create-8.3.27/DBSchema.txt");

pub(super) fn require_environment(
    session: &mut WriteSession,
    source: &ConfigurationSnapshot,
) -> Result<()> {
    check_environment(session, source, false)
}

pub(super) fn check_environment(
    session: &mut WriteSession,
    source: &ConfigurationSnapshot,
    allow_separated: bool,
) -> Result<()> {
    ensure!(
        source.schema_storage.iter().all(|row| row.id == 0),
        "File publication has unresolved non-main schema state"
    );
    session.validate_table_layouts(&[
        "CONFIGCAS",
        "CONFIGCASSAVE",
        "_EXTENSIONSINFO",
        "_EXTENSIONSINFONGS",
        "_EXTENSIONSRESTRUCT",
        "_EXTENSIONSRESTRUCTNGS",
    ])?;
    for table in ["CONFIGCAS", "CONFIGCASSAVE"] {
        ensure!(
            session.config_rows(table)?.is_empty(),
            "File publication has unresolved {table} extension state"
        );
    }
    let core = DbSchema::parse(CORE_SCHEMA)?;
    let info = session
        .table("_EXTENSIONSINFO")
        .context("missing extension registry")?;
    let separated =
        allow_separated && info.fields.len() == core.named("ExtensionsInfo")?.fields()?.len() + 2;
    let schema = if separated {
        separated_schema(&core, source, info).context(concat!(
            "unsupported _EXTENSIONSINFO registry layout: separated File apply requires ",
            "a single existing CommonModule edit and four matching empty registries ",
            "with a Boolean flag and nullable numeric(7,0) separator"
        ))?
    } else {
        core
    };
    for (name, role) in REGISTRIES {
        let view = schema.named(name)?;
        for table in physical_tables(&view)? {
            let mut definition = super::tables::definition(&schema, &table)?;
            let native_name = definition.name.to_uppercase();
            // The restored File index carries a trailing @ absent from the logical HPK.
            if separated && role == RegistryRole::Info {
                let hpk = definition
                    .indexes
                    .first_mut()
                    .context("missing separated primary index")?;
                ensure!(
                    hpk.name == format!("{native_name}_S_HPK"),
                    "unexpected separated registry layout"
                );
                hpk.name.push('@');
            }
            if separated {
                ensure!(
                    session
                        .tables()
                        .filter(|t| t.name.eq_ignore_ascii_case(&native_name))
                        .count()
                        == 1,
                    "ambiguous {native_name} registry layout"
                );
            }
            let actual = session
                .table(&native_name)
                .with_context(|| format!("File publication lacks {native_name}"))?;
            ensure!(
                actual.fields == definition.fields && actual.indexes == definition.indexes,
                "unsupported {native_name} registry layout: expected exact fields and indexes of the empty core registries or the measured separated CommonModule profile"
            );
            ensure!(
                session.rows(&native_name)?.is_empty(),
                "File publication has unresolved {native_name} extension state"
            );
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RegistryRole {
    Info,
    Restruct,
}

const REGISTRIES: [(&str, RegistryRole); 4] = [
    ("ExtensionsInfo", RegistryRole::Info),
    ("ExtensionsInfoNGS", RegistryRole::Info),
    ("ExtensionsRestruct", RegistryRole::Restruct),
    ("ExtensionsRestructNGS", RegistryRole::Restruct),
];

fn separator_number(name: &str, prefix: &str) -> Result<u32> {
    let digits = name
        .strip_prefix(prefix)
        .context("unexpected separator column")?;
    let id = digits.parse::<u32>()?;
    ensure!(
        id > 0 && id.to_string() == digits,
        "noncanonical separator number"
    );
    Ok(id)
}

// Build all four expected entries from the independent core. Only the two
// allocated column numbers come from the locked database.
fn separated_schema(
    core: &DbSchema,
    source: &ConfigurationSnapshot,
    info: &ibcmd_filedb::Table,
) -> Result<DbSchema> {
    use ibcmd_restructure::{
        brace::Brace,
        schema::{FieldEntry, TypeEntry},
    };
    ensure!(
        crate::portable::single_common_module_edit(source)?,
        "expected one common module body edit"
    );
    let [.., flag, value] = info.fields.as_slice() else {
        anyhow::bail!("missing separator fields")
    };
    let flag = separator_number(&flag.name, "_DATASEPARATIONUSE")?;
    let value = separator_number(&value.name, "_FLD")?;
    ensure!(flag != value, "duplicate separator number");
    let value = format!("Fld{value}");
    let published = DbSchema::parse_strict(&source.published_schema)?;
    let mut entries = Vec::new();
    let mut numbers = std::collections::BTreeSet::new();
    for (name, role) in REGISTRIES {
        let mut entry =
            core.tables()[core.position(name).context("missing core registry")?].clone();
        let count = core.named(name)?.fields()?.len();
        let additions = [
            FieldEntry::new(
                &format!("DataSeparationUse{flag}"),
                false,
                vec![TypeEntry::new("L", 0, 0, "", 0)],
            ),
            FieldEntry::new(&value, true, vec![TypeEntry::new("N", 7, 0, "", 0)]),
        ];
        for (offset, field) in additions.iter().enumerate() {
            ibcmd_restructure::schema::insert_field(&mut entry, count + offset, field)?;
        }
        // Only edit the trusted CORE_SCHEMA. The Info separator belongs
        // to the owner, the Restruct separator leads its first index.
        let table = entry.as_list_mut().context("invalid core registry")?;
        let [_, _, _, _, _, _, indexes, _, _, separator, ..] = table.as_mut_slice() else {
            anyhow::bail!("missing core registry index or separator")
        };
        match role {
            RegistryRole::Info => {
                *separator = Brace::list(vec![
                    Brace::num(1),
                    Brace::list(vec![Brace::list(vec![Brace::num(1), Brace::str(&value)])]),
                ]);
            }
            RegistryRole::Restruct => {
                let indexes = indexes.as_list_mut().context("invalid core indexes")?;
                let [_, Brace::List(first), _] = indexes.as_mut_slice() else {
                    anyhow::bail!("expected two restructure indexes")
                };
                let [_, _, Brace::List(columns), ..] = first.as_mut_slice() else {
                    anyhow::bail!("missing restructure index columns")
                };
                let [_, key] = columns.as_mut_slice() else {
                    anyhow::bail!("expected single core restructure key")
                };
                *columns = vec![Brace::num(2), Brace::str(&value), key.clone()];
            }
        }
        let actual = published.named(name)?;
        let expected = ibcmd_restructure::schema::TableView::new(&entry)?;
        ensure!(
            published
                .tables()
                .iter()
                .filter(|t| t
                    .as_list()
                    .and_then(|items| items.first())
                    .and_then(Brace::as_str)
                    .is_some_and(|n| n.eq_ignore_ascii_case(name)))
                .count()
                == 1
                && numbers.insert(actual.number()?)
                && actual.same_definition_except_number(&expected),
            "unexpected published {name} schema"
        );
        entries.push(entry);
    }
    Ok(DbSchema::from_tables(entries))
}
