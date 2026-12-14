//! First publication of exchange plans with an empty registration list.

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::{Brace, parse_row_strict},
    export::{ExportContext, decode_object, object_names},
    xml_names::is_ncname,
};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    descriptor::layout,
    initial::{
        InitialDateTime, InitialRelation, InitialTableRows, InitialValue, reference_storage_bytes,
    },
    schema::{TableView, node_main_entry_with_shape, physical_tables},
    service_cache::TYPE_SET_ORDER,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::restructure::caches::{
    facts::ObjectFacts,
    plan::reference_type_slots,
    slots::{OwnerSlotRole, RecordMap, owner_record},
};

pub(super) use crate::restructure::caches::root::EXCHANGE_PLAN_KIND as KIND;
pub(super) const TABLE_KIND: &str = "Node";
pub(super) const DISTRIBUTED_REGISTER_KIND: &str = "ConfigChngR";
pub(super) const CONTENT_SUFFIX: &str = "1";

#[derive(Clone, Copy)]
pub enum Seed {
    File(InitialDateTime),
    SqlServer(InitialDateTime),
    Postgres(InitialDateTime),
}

pub(super) struct ExchangePlan {
    pub facts: ObjectFacts,
    this_node: Uuid,
    pub distributed: bool,
    code_length: u32,
    description_length: u32,
    code_variable: bool,
}

pub(super) fn validate_wire(tree: &Brace) -> Result<Uuid> {
    layout(KIND)
        .context("missing ExchangePlan descriptor layout")?
        .validate_empty_initial_members(tree)?;
    let (record, tag) = owner_record(tree)?;
    let map = RecordMap::new(KIND, tag)?;
    ensure!(
        map.slot(record, "BasedOn")? == &Brace::List(vec![Brace::num(0), Brace::num(0)]),
        "unmeasured ExchangePlan BasedOn service consequences"
    );
    let inspected = RecordMap::inspect(KIND, record)?;
    let this_node = inspected
        .shared_present_slots()
        .find_map(|slot| match (slot.role(), slot.actual()) {
            (OwnerSlotRole::ThisNode, [value]) => value.as_atom(),
            _ => None,
        })
        .context("missing ExchangePlan ThisNode")?;
    let this_node = super::wire_uuid(this_node)?;
    ensure!(
        TYPE_SET_ORDER
            .iter()
            .all(|reserved| !reserved.eq_ignore_ascii_case(&this_node.to_string())),
        "reserved ExchangePlan ThisNode identity"
    );
    Ok(this_node)
}

pub(super) fn decode(blob: &[u8], context: &ExportContext) -> Result<ExchangePlan> {
    let tree = parse_row_strict(&inflate_complete_row(blob)?)?;
    let this_node = validate_wire(&tree)?;
    decode_object(KIND, &tree, context)?;
    let facts = ObjectFacts::parse(KIND, &tree)?;
    ensure!(
        facts.number("DataHistory")? == 0 && facts.number("IncludeConfigurationExtensions")? == 0,
        "unmeasured history or extension ExchangePlan effects"
    );
    let flag = |property| match facts.number(property)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => anyhow::bail!("invalid ExchangePlan {property}"),
    };
    let distributed = flag("DistributedInfoBase")?;
    let code_variable = flag("CodeAllowedLength")?;
    let code_length = u32::try_from(facts.number("CodeLength")?)?;
    let description_length = u32::try_from(facts.number("DescriptionLength")?)?;
    let slots = reference_type_slots(&facts)?;
    let names = object_names(KIND, &tree)?;
    ensure!(
        slots.len() == 5
            && slots.iter().map(|slot| slot.index).eq(0..5)
            && names.types.len() == slots.len()
            && names.types.iter().zip(&slots).all(|(name, slot)| {
                is_ncname(&name.name)
                    && name.type_id == slot.type_id
                    && name.value_id == slot.value_id
            }),
        "ExchangePlan generated types differ from measured descriptor"
    );
    for slot in slots {
        ensure!(
            TYPE_SET_ORDER.iter().all(|reserved| {
                !reserved.eq_ignore_ascii_case(&slot.type_id)
                    && !reserved.eq_ignore_ascii_case(&slot.value_id)
            }),
            "reserved ExchangePlan generated type identity"
        );
    }
    Ok(ExchangePlan {
        facts,
        this_node,
        distributed,
        code_length,
        description_length,
        code_variable,
    })
}

pub(super) fn validate_content(blob: &[u8]) -> Result<()> {
    let tree = parse_row_strict(&inflate_complete_row(blob)?)?;
    let fields = tree
        .as_list()
        .context("ExchangePlan content is not a list")?;
    let atoms = fields.iter().map(Brace::as_atom);
    ensure!(
        atoms.clone().eq([Some("1"), Some("0")]) || atoms.eq([Some("2"), Some("0"), Some("0")]),
        "initial empty ExchangePlan cannot have registered objects or extension content"
    );
    Ok(())
}

impl ExchangePlan {
    pub(super) fn initial_node(
        &self,
        number: u64,
        publication: Uuid,
        seed: Seed,
        names: &crate::restructure::names::DbNames,
        common: &crate::restructure::common::CommonAttributes,
    ) -> Result<InitialRelation> {
        let (clock, rowversion) = match seed {
            Seed::File(clock) => (clock, InitialValue::FileRowVersion),
            Seed::SqlServer(clock) => (clock, InitialValue::SqlServerRowVersion),
            Seed::Postgres(clock) => (clock, InitialValue::PostgresRowVersion),
        };
        ensure!(
            !publication.is_nil(),
            "ExchangePlan needs a fresh publication identity"
        );
        let mut hash = Sha256::new();
        hash.update(b"ibcmd-rs/initial-exchange-current-node/v1");
        hash.update(publication.as_bytes());
        hash.update(self.this_node.as_bytes());
        let bytes = hash.finalize()[..16].try_into().expect("SHA-256 prefix");
        let generated = uuid::Builder::from_random_bytes(bytes).into_uuid();
        ensure!(
            generated != self.this_node,
            "ExchangePlan node reference aliases ThisNode"
        );
        let base = node_main_entry_with_shape(
            number,
            self.code_length,
            self.description_length,
            self.code_variable,
        )?;
        let schema_entry =
            crate::restructure::entry::node_entry(&base, &self.facts, names, common)?;
        let base_tables = physical_tables(&TableView::new(&base)?)?;
        let [standard] = base_tables.as_slice() else {
            anyhow::bail!("node base is not a single table");
        };
        let tables = physical_tables(&TableView::new(&schema_entry)?)?;
        let [table] = tables.as_slice() else {
            anyhow::bail!("empty ExchangePlan did not yield one physical node");
        };
        let mut values = vec![
            InitialValue::reference(generated.as_bytes()),
            rowversion,
            InitialValue::Boolean(false),
            if self.code_variable {
                InitialValue::EmptyString
            } else {
                InitialValue::EmptyFixedString
            },
            InitialValue::EmptyString,
            InitialValue::ZeroDecimal,
            InitialValue::ZeroDecimal,
            InitialValue::Binary16(reference_storage_bytes(self.this_node.as_bytes())),
            InitialValue::LogicalDateTime(clock),
        ];
        ensure!(
            table.name == standard.name
                && table.columns.starts_with(&standard.columns)
                && values.len() == standard.columns.len(),
            "exchange node schema changed the measured standard fields"
        );
        for column in table.columns.iter().skip(standard.columns.len()) {
            values.push(ibcmd_restructure::initial::default_attribute_value(column)?);
        }
        let records = InitialTableRows::new(table, vec![values])?;
        Ok(InitialRelation {
            schema_entry,
            records,
        })
    }
}
