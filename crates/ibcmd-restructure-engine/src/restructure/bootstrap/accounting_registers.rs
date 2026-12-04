//! Verified initial accounting-register graph and native physical/services
//! for the measured zero-extra-dimensions chart and one balance resource.
use crate::{
    restructure::{
        caches::{
            names_tables::{Entry as NameEntry, NamesTables, TableRef},
            order::iteration_order,
            owner_map::Entry as OwnerEntry,
            registry::initial_class,
            root::{Collection, kind_of_class},
            synonyms::Synonyms,
            type_index::{Entry, Section, TypeSlot},
            type_sets::TypeSets,
            xdto_types::{RefNames, accounting_register_blocks, attribute_property},
        },
        common::CommonAttributes,
        create::Created,
        entry::{RefTables, attribute_pattern_types},
        names::DbNames,
        object::ObjectKind,
        plan::Running,
    },
    si::NewRecord,
};
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    common::{Header, Localized, validate_registry_identity},
    export::ObjectNames,
    native_text,
    types::type_pattern,
    xml::MetadataXml,
    xml_names::is_ncname,
};
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID},
    initial::{InitialDateTime, InitialTableRows, InitialValue},
    schema::{
        AccountingRelations, DbSchema, FieldEntry, PhysicalTable, TableView,
        accounting_option_entry, accounting_register_entries, accounting_register_layout as l,
        physical_tables,
    },
    service_cache::{DOCUMENT_KIND, TYPE_SET_ORDER},
};
use std::collections::BTreeSet;
use uuid::Uuid;

pub(super) const KIND: &str = l::KIND;
pub(super) struct AccountingRegister {
    pub header: Header,
    pub generated_identities: BTreeSet<Uuid>,
    slots: Vec<TypeSlot>,
    account_chart: String,
    resource: Header,
    pattern: Brace,
    correspondence: bool,
    splitting: bool,
    include_help: bool,
    standard_commands: bool,
    presentations: Vec<(&'static str, Localized)>,
}

fn native_localized(mut pairs: Localized) -> Localized {
    for (_, text) in &mut pairs {
        *text = native_text(text);
    }
    pairs
}

pub(super) fn decode(
    xml: &[u8],
    mut header: Header,
    names: ObjectNames,
    compiler: &DescriptorContext,
    form_ids: &[String],
) -> Result<AccountingRegister> {
    ensure!(
        names.uuid == header.uuid && names.type_definition.is_none(),
        "invalid accounting register descriptor identity"
    );
    header.synonym = native_localized(header.synonym);
    let doc = MetadataXml::parse(xml)?;
    let owner = doc.object()?;
    let props = owner
        .child("Properties")
        .context("missing accounting register properties")?;
    let flag = |key: &str| -> Result<bool> {
        Ok(props
            .child_text(key)
            .with_context(|| format!("missing accounting register flag {key}"))?
            .parse()?)
    };
    let correspondence = flag("Correspondence")?;
    let splitting = flag("EnableTotalsSplitting")?;
    ensure!(
        !correspondence || !splitting,
        "unmeasured correspondence and totals splitting combination"
    );
    ensure!(
        props
            .child_text("PeriodAdjustmentLength")
            .and_then(|n| n.parse::<u32>().ok())
            == Some(0)
            && props.child_text("FullTextSearch") == Some(l::NO_FULL_TEXT),
        "unmeasured accounting register adjustment or full-text service"
    );
    use ibcmd_metadata_model::metadata_model::registers::owned_forms as register_forms;
    use ibcmd_restructure::service_cache::FORM_KIND;
    ensure!(
        register_forms::unmeasured_references_empty(KIND, props)?,
        "unmeasured accounting register form consequence"
    );
    let account_chart = compiler
        .index
        .uuid_of(
            props
                .child_text("ChartOfAccounts")
                .context("missing accounting chart reference")?,
        )
        .context("unbound accounting chart reference")?
        .to_owned();
    ensure!(
        names.types.len() == l::DESCRIPTOR_CATEGORIES.len(),
        "accounting register generated type count differs"
    );
    let mut generated_identities = BTreeSet::new();
    for (generated, category) in names.types.iter().zip(l::DESCRIPTOR_CATEGORIES) {
        ensure!(
            generated.category == *category,
            "accounting register descriptor category order differs"
        );
        for literal in [&generated.type_id, &generated.value_id] {
            ensure!(
                crate::text::is_uuid_text(literal),
                "invalid accounting register generated UUID spelling"
            );
            let id = Uuid::parse_str(literal)?;
            ensure!(
                !id.is_nil()
                    && generated_identities.insert(id)
                    && TYPE_SET_ORDER
                        .iter()
                        .all(|reserved| !reserved.eq_ignore_ascii_case(literal)),
                "accounting register generated identity nil, aliased or reserved"
            );
        }
    }
    let slots = l::CACHE_CATEGORIES
        .iter()
        .map(|(category, index)| {
            let generated = names
                .types
                .iter()
                .find(|g| g.category == *category)
                .context("accounting register named cache pair missing")?;
            Ok(TypeSlot {
                type_id: generated.type_id.clone(),
                value_id: generated.value_id.clone(),
                index: *index,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let children = owner
        .child("ChildObjects")
        .context("missing accounting register children")?;
    let mut forms = Vec::new();
    let mut inline = Vec::new();
    for child in &children.children {
        if child.name == FORM_KIND {
            forms.push(register_forms::source_member_identity(
                KIND,
                &header.name,
                child,
                compiler,
            )?);
        } else {
            inline.push(child);
        }
    }
    ensure!(
        forms == form_ids,
        "accounting register Form declarations differ from the separately bound cohort"
    );
    let [child] = inline.as_slice() else {
        anyhow::bail!("unmeasured accounting register member inventory")
    };
    ensure!(
        child.name == l::RESOURCE && names.children.len() == 1,
        "unmeasured accounting register child family"
    );
    let p = child
        .child("Properties")
        .context("missing accounting register resource properties")?;
    let mut resource = Header::from_properties(
        child
            .attr("uuid")
            .context("missing accounting register resource identity")?,
        p,
    );
    resource.synonym = native_localized(resource.synonym);
    validate_registry_identity(&resource.name, &resource.synonym)?;
    ensure!(
        names.children.contains(&(
            format!(
                "{KIND}.{}.{}.{name}",
                header.name,
                l::RESOURCE,
                name = resource.name
            ),
            resource.uuid.clone()
        )),
        "accounting register resource does not belong to owner"
    );
    ensure!(
        p.child_text("Balance") == Some(l::RESOURCE_BALANCE),
        "unmeasured accounting register non-balance resource"
    );
    for property in ["AccountingFlag", "ExtDimensionAccountingFlag"] {
        ensure!(
            p.child_text(property).is_some_and(str::is_empty),
            "unmeasured accounting register resource flag binding"
        );
    }
    let pattern = type_pattern(p.child("Type"), compiler)?;
    let Some([head, member]) = pattern.as_list() else {
        anyhow::bail!("unmeasured accounting register resource type")
    };
    let Some([tag, precision, scale, _]) = member.as_list() else {
        anyhow::bail!("unmeasured accounting register resource type")
    };
    let precision = precision.as_atom().and_then(|n| n.parse::<u64>().ok());
    let scale = scale.as_atom().and_then(|n| n.parse::<u64>().ok());
    ensure!(
        head.as_str() == Some(l::PATTERN_TAG)
            && tag.as_str() == Some(l::NUMERIC_TAG)
            && precision
                .zip(scale)
                .is_some_and(|(n, s)| n > 0 && n <= 32 && s <= n),
        "unmeasured accounting register numeric resource total precision"
    );
    let presentations = l::PRESENTATIONS
        .iter()
        .map(|&property| {
            (
                property,
                native_localized(
                    props
                        .child(property)
                        .map(|node| node.localized())
                        .unwrap_or_default(),
                ),
            )
        })
        .collect();
    Ok(AccountingRegister {
        header,
        resource,
        pattern,
        account_chart,
        generated_identities,
        slots,
        correspondence,
        splitting,
        include_help: flag("IncludeHelpInContents")?,
        standard_commands: flag("UseStandardCommands")?,
        presentations,
    })
}

impl AccountingRegister {
    fn chart<'a>(
        &self,
        charts: &'a [super::account_charts::AccountChart],
    ) -> Result<&'a super::account_charts::AccountChart> {
        charts
            .iter()
            .find(|chart| chart.facts.uuid == self.account_chart)
            .context("accounting register requires its verified zero-extra-dimensions chart")
    }
    fn recorder<'a>(&self, created: &'a [Created]) -> Result<&'a Created> {
        let mut docs = Vec::new();
        for doc in created
            .iter()
            .filter(|doc| doc.kind == ObjectKind::Document)
        {
            if doc
                .facts
                .references("RegisterRecords")?
                .contains(&self.header.uuid)
            {
                docs.push(doc);
            }
        }
        let [doc] = docs.as_slice() else {
            anyhow::bail!("accounting register requires one measured recorder")
        };
        Ok(*doc)
    }
    pub(super) fn bind(
        &self,
        charts: &[super::account_charts::AccountChart],
        created: &[Created],
        common: &CommonAttributes,
    ) -> Result<()> {
        self.chart(charts)?;
        self.recorder(created)?;
        let mut names = l::RECORD_STANDARD_NAMES
            .iter()
            .chain(if self.correspondence {
                l::RECORD_CORRESP_NAMES
            } else {
                l::RECORD_NONCORRESP_NAMES
            })
            .map(|name| name.to_lowercase())
            .collect::<BTreeSet<_>>();
        ensure!(
            is_ncname(&self.resource.name) && names.insert(self.resource.name.to_lowercase()),
            "duplicate or invalid accounting register resource XDTO property"
        );
        for field in common.applying(&self.header.uuid) {
            ensure!(
                field.indexing == 0 && !field.separates_data,
                "unmeasured indexed or separated accounting register shared field"
            );
            ensure!(
                is_ncname(&field.name) && names.insert(field.name.to_lowercase()),
                "duplicate or invalid accounting register shared XDTO property"
            );
        }
        Ok(())
    }
    pub(super) fn recorder_owner(&self, created: &[Created]) -> Result<OwnerEntry> {
        Ok(OwnerEntry {
            object: self.header.uuid.clone(),
            owners: vec![self.recorder(created)?.uuid.clone()],
        })
    }
    pub(super) fn allocation_count(&self) -> usize {
        7 + usize::from(self.correspondence)
    }
    pub(super) fn records(
        &self,
        classes: &mut Vec<String>,
        configuration: &str,
        owned: &super::owned_forms::InitialOwnedForms,
    ) -> Result<Vec<NewRecord>> {
        let mut records = vec![
            NewRecord {
                uuid: self.header.uuid.clone(),
                parent: configuration.into(),
                kind: initial_class(classes, l::CLASS)?,
                name: self.header.name.clone(),
                synonyms: super::escaped_synonyms(self.header.synonym.clone()),
                flags: (
                    u8::from(self.include_help),
                    u8::from(self.standard_commands),
                ),
            },
            NewRecord {
                uuid: self.resource.uuid.clone(),
                parent: self.header.uuid.clone(),
                kind: initial_class(classes, l::RESOURCE_CLASS)?,
                name: self.resource.name.clone(),
                synonyms: super::escaped_synonyms(self.resource.synonym.clone()),
                flags: (0, 0),
            },
        ];
        records.extend(owned.records_for_parent(&self.header.uuid, classes)?);
        Ok(records)
    }
    pub(super) fn allocate(&self, running: &mut Running, common: &CommonAttributes) -> Result<()> {
        for field in common.applying(&self.header.uuid) {
            ensure!(
                running.names_after.number_of(&field.uuid, "Fld").is_some(),
                "unmeasured accounting register first common field allocation"
            );
        }
        running.allocate(&self.header.uuid, l::TABLE_KIND)?;
        running.allocate(&self.resource.uuid, "Fld")?;
        running.allocate(&self.header.uuid, l::TOTALS_KIND)?;
        for kind in [l::TURNOVER_DT, l::TURNOVER_CT, l::TURNOVER] {
            running.allocate(&self.resource.uuid, kind)?;
        }
        if self.correspondence {
            running.allocate(&self.header.uuid, l::CORRESPONDENCE_KIND)?;
        }
        Ok(())
    }
    pub(super) fn allocate_option(&self, running: &mut Running) -> Result<()> {
        running.allocate(&self.header.uuid, l::OPTION_KIND)?;
        Ok(())
    }
    pub(super) fn append_names(&self, names: &DbNames, tables: &mut NamesTables) -> Result<()> {
        let number = names
            .number_of(&self.header.uuid, l::TABLE_KIND)
            .context("accounting register table number missing")?;
        let name = format!("{KIND}.{}", self.header.name);
        let russian_name = format!("{}.{}", l::NAME_TABLES_RUSSIAN, self.header.name);
        tables.entries.push(NameEntry {
            name: name.clone(),
            russian_name: russian_name.clone(),
            object: self.header.uuid.clone(),
            a: 1,
            b: 0,
            table: Some(TableRef {
                sql: format!("{}{number}", l::TABLE_KIND),
                number,
                type_id: NIL_UUID.into(),
            }),
        });
        for &(suffix, ru, flag) in l::VIRTUAL_TABLES {
            if flag == 6 && !self.correspondence {
                continue;
            }
            tables.entries.push(NameEntry {
                name: format!("{name}.{suffix}"),
                russian_name: format!("{russian_name}.{ru}"),
                object: self.header.uuid.clone(),
                a: flag,
                b: 1,
                table: None,
            });
        }
        Ok(())
    }
    pub(super) fn append_tables(
        &self,
        names: &DbNames,
        refs: &RefTables,
        common: &CommonAttributes,
        created: &[Created],
        schema: &mut DbSchema,
        tables: &mut Vec<PhysicalTable>,
    ) -> Result<()> {
        let number = |id: &str, kind: &str| {
            names
                .number_of(id, kind)
                .with_context(|| format!("accounting register {kind} number missing"))
        };
        let number_owner = |kind| number(&self.header.uuid, kind);
        let number_resource = |kind| number(&self.resource.uuid, kind);
        let resource = FieldEntry::new(
            &format!("Fld{}", number_resource("Fld")?),
            false,
            attribute_pattern_types(&self.resource.name, &self.pattern, refs)?,
        );
        let shared = common
            .applying(&self.header.uuid)
            .into_iter()
            .map(|field| {
                Ok(FieldEntry::new(
                    &format!("Fld{}", number(&field.uuid, "Fld")?),
                    false,
                    attribute_pattern_types(&field.name, &field.pattern, refs)?,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        let numbers = AccountingRelations {
            main: number_owner(l::TABLE_KIND)?,
            totals: number_owner(l::TOTALS_KIND)?,
            correspondence: self
                .correspondence
                .then(|| number_owner(l::CORRESPONDENCE_KIND))
                .transpose()?,
            turnover_dt: number_resource(l::TURNOVER_DT)?,
            turnover_ct: number_resource(l::TURNOVER_CT)?,
            turnover: number_resource(l::TURNOVER)?,
        };
        for entry in accounting_register_entries(
            &numbers,
            number(&self.recorder(created)?.uuid, DOCUMENT_KIND)?,
            number(
                &self.account_chart,
                ibcmd_restructure::schema::account_chart_layout::TABLE_KIND,
            )?,
            self.splitting,
            &resource,
            shared,
        )? {
            tables.extend(physical_tables(&TableView::new(&entry)?)?);
            schema.append_initial(entry)?;
        }
        Ok(())
    }
    pub(super) fn append_option(
        &self,
        names: &DbNames,
        schema: &mut DbSchema,
        tables: &mut Vec<PhysicalTable>,
        seeds: &mut Vec<InitialTableRows>,
    ) -> Result<()> {
        let entry = accounting_option_entry(
            names
                .number_of(&self.header.uuid, l::OPTION_KIND)
                .context("accounting register option missing")?,
        )?;
        let physical = physical_tables(&TableView::new(&entry)?)?;
        if self.splitting {
            let [table] = physical.as_slice() else {
                anyhow::bail!("accounting option is not one physical table")
            };
            let row = vec![
                InitialValue::Binary16(Uuid::parse_str(&self.header.uuid)?.to_bytes_le()),
                InitialValue::EmptyDateTime,
                InitialValue::Boolean(true),
                InitialValue::UnsignedDecimal(9),
                InitialValue::UnsignedDecimal(1),
                InitialValue::UnsignedDecimal(0),
                InitialValue::LogicalDateTime(InitialDateTime::new(l::SPLIT_MIN_PERIOD)?),
                InitialValue::Boolean(true),
                InitialValue::EmptyDateTime,
            ];
            seeds.push(InitialTableRows::new(table, vec![row])?);
        }
        tables.extend(physical);
        schema.append_initial(entry)?;
        Ok(())
    }
    pub(super) fn xdto(
        &self,
        charts: &[super::account_charts::AccountChart],
        created: &[Created],
        refs: &RefNames,
        common: &CommonAttributes,
    ) -> Result<Vec<String>> {
        let mut properties = vec![attribute_property(
            &self.resource.name,
            &self.pattern,
            false,
            refs,
        )?];
        for field in common.applying(&self.header.uuid) {
            properties.push(attribute_property(
                &field.name,
                &field.pattern,
                false,
                refs,
            )?);
        }
        accounting_register_blocks(
            &self.header.name,
            self.correspondence,
            &self.recorder(created)?.facts.name,
            &self.chart(charts)?.facts.name,
            &properties,
        )
    }
}

pub(super) fn append_caches(
    registers: &[AccountingRegister],
    all: &[Collection],
    sections: &mut Vec<Section>,
    sets: &mut TypeSets,
    synonyms: &mut Synonyms,
) -> Result<()> {
    if registers.is_empty() {
        return Ok(());
    }
    let order = iteration_order(registers.iter().map(|r| r.header.uuid.as_str()))?;
    sections.push(Section {
        class: l::CLASS.to_owned(),
        entries: order
            .into_iter()
            .map(|id| {
                let r = registers
                    .iter()
                    .find(|r| r.header.uuid == id)
                    .context("missing accounting register type-index owner")?;
                Ok(Entry {
                    object: r.header.uuid.clone(),
                    types: r.slots.clone(),
                })
            })
            .collect::<Result<Vec<_>>>()?,
    });
    for register in registers {
        sets.add_object(
            KIND,
            &register
                .slots
                .iter()
                .map(|s| (s.index, s.type_id.clone()))
                .collect::<Vec<_>>(),
        )?;
        for (property, pairs) in &register.presentations {
            if !pairs.is_empty() {
                synonyms.add_initial_object(
                    property,
                    &register.header.uuid,
                    pairs,
                    all,
                    &kind_of_class,
                )?;
            }
        }
    }
    Ok(())
}
