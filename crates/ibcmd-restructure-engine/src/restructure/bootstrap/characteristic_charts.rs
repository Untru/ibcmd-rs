//! Closed initial characteristic-chart service and physical model.
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use uuid::Uuid;

use ibcmd_metadata_model::metadata_model::{
    bodies_predefined::{
        PredefinedCharacteristic, predefined_suffix, type_description, verified_characteristics,
    },
    brace::{parse_row_strict, serialize_row},
    common::Header,
    export::ObjectNames,
    xml::MetadataXml,
    xml_names::is_ncname,
};
use ibcmd_restructure::{
    brace::Brace,
    configuration_service::inflate_complete_row,
    initial::{InitialTableRows, InitialValue, reference_storage_bytes},
    schema::{
        DbSchema, FieldEntry, PhysicalTable, TableView, characteristic_chart_entry,
        characteristic_chart_layout as l, physical_tables,
    },
    service_cache::TYPE_SET_ORDER,
};

use crate::{
    restructure::{
        caches::{
            facts::ObjectFacts,
            help_props::HelpProps,
            names_tables::{NamesTables, NewTable},
            order::iteration_order,
            registry::initial_class,
            root::{Collection, kind_of_class},
            synonyms::Synonyms,
            type_index::{Entry, Section, TypeSlot},
            type_sets::TypeSets,
            xdto_types::{
                Family, InitialObject, RefNames, attribute_property,
                characteristic_chart_standard_properties,
            },
        },
        common::CommonAttributes,
        entry::{RefTables, pattern_types},
        names::DbNames,
        plan::Running,
    },
    si::NewRecord,
};

pub(super) const KIND: &str = l::KIND;

pub(super) struct Chart {
    pub facts: ObjectFacts,
    slots: Vec<TypeSlot>,
    characteristic_type: String,
    pattern: Vec<Brace>,
    predefined: Vec<PredefinedCharacteristic>,
    rowversion: Option<InitialValue>,
    hierarchical: bool,
    fixed_code: bool,
    code_length: u32,
    description_length: u32,
    include_help: bool,
    standard_commands: bool,
}

pub(super) fn decode(
    xml: &[u8],
    header: Header,
    tree: &Brace,
    names: ObjectNames,
    staged: &std::collections::BTreeMap<String, &Vec<u8>>,
) -> Result<Chart> {
    let facts = ObjectFacts::parse(KIND, tree)?;
    ensure!(
        is_ncname(&format!("{}.{}", l::REFERENCE_XDTO, facts.name))
            && is_ncname(&format!("{}.{}", l::OBJECT_XDTO, facts.name)),
        "invalid characteristic chart XDTO type name"
    );
    let model = MetadataXml::parse(xml)?;
    let object = model.object()?;
    let props = object
        .child("Properties")
        .context("characteristic chart Properties")?;
    ensure!(
        facts.uuid == header.uuid
            && facts.uuid == names.uuid
            && facts.name == header.name
            && names.children.is_empty()
            && facts.sections.is_empty()
            && object
                .child("ChildObjects")
                .is_some_and(|c| c.children.is_empty()),
        "characteristic chart has unrepresented identity or own children"
    );
    for property in [
        "CharacteristicExtValues",
        "Characteristics",
        "BasedOn",
        "DataLockFields",
        "DefaultObjectForm",
        "DefaultFolderForm",
        "DefaultListForm",
        "DefaultChoiceForm",
        "DefaultFolderChoiceForm",
        "AuxiliaryObjectForm",
        "AuxiliaryFolderForm",
        "AuxiliaryListForm",
        "AuxiliaryChoiceForm",
        "AuxiliaryFolderChoiceForm",
    ] {
        ensure!(
            props
                .child(property)
                .is_some_and(|value| value.children.is_empty() && value.text.is_empty()),
            "initial characteristic chart {property} has an unrepresented consequence"
        );
    }
    ensure!(
        props.child_text("DataHistory") == Some(l::NO_HISTORY)
            && props.child_text("CodeSeries") == Some(l::WHOLE_CHART_CODE_SERIES),
        "unmeasured characteristic chart history or code series"
    );
    let flag = |key: &str| -> Result<bool> {
        Ok(props
            .child_text(key)
            .with_context(|| format!("missing {key}"))?
            .parse()?)
    };
    let hierarchical = flag("Hierarchical")?;
    ensure!(
        !hierarchical || flag("FoldersOnTop")?,
        "unmeasured characteristic chart hierarchical folder ordering"
    );
    let code_length = u32::try_from(facts.number("CodeLength")?)?;
    let description_length = u32::try_from(facts.number("DescriptionLength")?)?;
    ensure!(
        code_length > 0 && description_length > 0,
        "unmeasured zero characteristic chart code or description length"
    );
    let fixed_code = match props.child_text("CodeAllowedLength") {
        Some(l::FIXED_CODE) => true,
        Some(l::VARIABLE_CODE) => false,
        _ => anyhow::bail!("unknown characteristic chart code length kind"),
    };
    let pattern = names
        .type_definition
        .context("missing declared characteristic type pattern")?;
    let Some([tag, member]) = pattern.as_list() else {
        anyhow::bail!("unmeasured characteristic chart type pattern");
    };
    let measured = match member.as_list() {
        Some([string, length, qualifier]) => {
            string.as_str() == Some(l::STRING_TAG)
                && length
                    .as_atom()
                    .and_then(|value| value.parse::<u32>().ok())
                    .is_some_and(|len| len > 0)
                && qualifier == &Brace::num(1)
        }
        // The reference must also resolve to a registered catalog below.
        Some([kind, id]) => kind.as_str() == Some("#") && id.as_atom().is_some(),
        _ => false,
    };
    ensure!(
        tag.as_str() == Some(l::PATTERN_TAG) && measured,
        "unmeasured characteristic chart type pattern"
    );
    let suffix =
        predefined_suffix(KIND).context("missing characteristic predefined asset route")?;
    let mut predefined = Vec::new();
    if let Some(blob) = staged.get(&format!("{}.{suffix}", facts.uuid)) {
        let raw = parse_row_strict(&inflate_complete_row(blob)?)?;
        predefined = verified_characteristics(object, &raw)?;
        ensure!(
            !predefined.is_empty(),
            "empty predefined characteristic asset"
        );
        ensure!(
            hierarchical,
            "predefined folders require a hierarchical characteristic chart"
        );
        ensure!(
            !fixed_code && props.child_text("PredefinedDataUpdate") == Some("Auto"),
            "unmeasured characteristic chart code or update policy"
        );
        let mut codes = BTreeSet::new();
        for item in &predefined {
            ensure!(
                item.folder || item.pattern == pattern,
                "predefined characteristic type differs from its owner"
            );
            ensure!(
                is_ncname(&item.name)
                    && !item.code.is_empty()
                    && codes.insert(item.code.to_lowercase()),
                "invalid or duplicate predefined characteristic name or code"
            );
        }
    }
    ensure!(
        facts.generated.len() == l::DESCRIPTOR_GENERATED.len(),
        "characteristic chart generated type count differs"
    );
    let mut generated_identities = BTreeSet::new();
    for (generated, category) in facts.generated.iter().zip(l::DESCRIPTOR_GENERATED) {
        ensure!(
            generated.category == *category,
            "characteristic chart generated category differs"
        );
        for identity in [&generated.type_id, &generated.value_id] {
            let identity = Uuid::parse_str(identity)?;
            ensure!(
                !identity.is_nil()
                    && generated_identities.insert(identity)
                    && TYPE_SET_ORDER
                        .iter()
                        .all(|reserved| Uuid::parse_str(reserved).ok() != Some(identity)),
                "characteristic chart generated identity is nil, aliased or reserved"
            );
        }
    }
    let slots = l::TYPE_INDEX_GENERATED
        .iter()
        .map(|(category, index)| {
            let generated = facts.generated_type(category)?;
            Ok(TypeSlot {
                type_id: generated.type_id.clone(),
                value_id: generated.value_id.clone(),
                index: *index,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let listed = names
        .types
        .iter()
        .flat_map(|g| [&g.type_id, &g.value_id])
        .map(|id| Uuid::parse_str(id))
        .collect::<std::result::Result<BTreeSet<_>, _>>()?;
    ensure!(
        listed == generated_identities && names.types.len() * 2 == generated_identities.len(),
        "generated characteristic graph differs"
    );
    let characteristic_type = facts.generated_type("Characteristic")?.type_id.clone();
    Ok(Chart {
        facts,
        slots,
        characteristic_type,
        pattern: vec![member.clone()],
        predefined,
        rowversion: None,
        hierarchical,
        fixed_code,
        code_length,
        description_length,
        include_help: flag("IncludeHelpInContents")?,
        standard_commands: flag("UseStandardCommands")?,
    })
}

impl Chart {
    pub(super) fn has_predefined(&self) -> bool {
        !self.predefined.is_empty()
    }

    pub(super) fn bind_predefined(
        &mut self,
        identities: &mut BTreeSet<Uuid>,
        backend: Option<super::RowVersionBackend>,
    ) -> Result<()> {
        if !self.has_predefined() {
            return Ok(());
        }
        for item in &self.predefined {
            ensure!(
                identities.insert(super::wire_uuid(&item.id)?),
                "predefined characteristic aliases another metadata identity"
            );
        }
        self.rowversion = Some(match backend {
            Some(super::RowVersionBackend::File) => InitialValue::FileRowVersion,
            Some(super::RowVersionBackend::SqlServer) => InitialValue::SqlServerRowVersion,
            Some(super::RowVersionBackend::Postgres) => InitialValue::PostgresRowVersion,
            None => anyhow::bail!("predefined characteristics require a target backend"),
        });
        Ok(())
    }

    pub(super) fn initial_rows(
        &self,
        table: &PhysicalTable,
        generation: Uuid,
    ) -> Result<Option<InitialTableRows>> {
        use InitialValue as V;
        if !self.has_predefined() {
            return Ok(None);
        }
        ensure!(!generation.is_nil(), "missing chart publication identity");
        let version = self
            .rowversion
            .as_ref()
            .context("missing chart rowversion")?;
        let mut folders = std::collections::BTreeMap::new();
        let mut rows = Vec::with_capacity(self.predefined.len());
        for item in &self.predefined {
            let metadata = super::wire_uuid(&item.id)?;
            // Instance references belong to the database generation. The
            // descriptor UUID is the predefined binding, never the row key.
            let mut digest = Sha256::new();
            digest.update(b"ibcmd-rs/initial-predefined-characteristic/v1");
            digest.update(generation.as_bytes());
            digest.update(metadata.as_bytes());
            let bytes: [u8; 16] = digest.finalize()[..16].try_into()?;
            let instance = uuid::Builder::from_random_bytes(bytes).into_uuid();
            ensure!(
                instance != metadata,
                "characteristic reference aliases its metadata"
            );
            let parent = match item.parent_id.as_deref() {
                Some(id) => *folders
                    .get(id)
                    .context("missing predefined characteristic parent folder")?,
                None => Uuid::nil(),
            };
            let value_type = if item.folder {
                folders.insert(item.id.as_str(), instance);
                V::NullBlob
            } else {
                let body = serialize_row(&type_description(item.pattern.clone()));
                let mut value = vec![1, 1];
                value.extend_from_slice(&u64::try_from(body.len())?.to_le_bytes());
                value.extend_from_slice(&body);
                V::Blob(value)
            };
            rows.push(vec![
                V::reference(instance.as_bytes()),
                version.clone(),
                V::Boolean(false),
                V::Binary16(reference_storage_bytes(metadata.as_bytes())),
                V::reference(parent.as_bytes()),
                // The physical flag is zero for folders and one for leaves.
                V::Boolean(!item.folder),
                V::Text(item.code.clone()),
                V::Text(item.description.clone()),
                value_type,
            ]);
        }
        Ok(Some(InitialTableRows::new(table, rows)?))
    }

    pub(super) fn record(
        &self,
        classes: &mut Vec<String>,
        configuration: &str,
    ) -> Result<NewRecord> {
        Ok(NewRecord {
            uuid: self.facts.uuid.clone(),
            parent: configuration.to_owned(),
            kind: initial_class(classes, l::CLASS)?,
            name: self.facts.name.clone(),
            synonyms: super::escaped_synonyms(self.facts.synonym.clone()),
            flags: (
                u8::from(self.include_help),
                u8::from(self.standard_commands),
            ),
        })
    }
    pub(super) fn bind(&self, common: &CommonAttributes) -> Result<()> {
        let mut names = l::STANDARD_XDTO_PROPERTIES
            .iter()
            .filter(|property| self.hierarchical || !property.hierarchy_only)
            .map(|property| property.name.to_lowercase())
            .collect::<BTreeSet<_>>();
        for field in common.applying(&self.facts.uuid) {
            ensure!(
                !self.has_predefined(),
                "unmeasured predefined characteristic common fields"
            );
            ensure!(
                field.indexing == 0 && !field.separates_data,
                "unmeasured indexed or separated characteristic chart common attribute"
            );
            ensure!(
                is_ncname(&field.name) && names.insert(field.name.to_lowercase()),
                "duplicate or invalid characteristic chart XDTO property"
            );
        }
        Ok(())
    }
    pub(super) fn allocate_main(&self, running: &mut Running) -> Result<()> {
        running.allocate(&self.facts.uuid, l::TABLE_KIND)?;
        Ok(())
    }
    pub(super) fn allocate_state(&self, running: &mut Running) -> Result<()> {
        if self.has_predefined() {
            running.allocate(&self.facts.uuid, l::STATE_KIND)?;
        } else {
            running.reserve();
        }
        Ok(())
    }

    pub(super) fn append_state(
        &self,
        names: &DbNames,
        schema: &mut DbSchema,
        tables: &mut Vec<PhysicalTable>,
    ) -> Result<InitialTableRows> {
        let number = names
            .number_of(&self.facts.uuid, l::STATE_KIND)
            .context("missing predefined chart state")?;
        let entry = ibcmd_restructure::schema::characteristic_state_entry(number)?;
        let physical = physical_tables(&TableView::new(&entry)?)?;
        let [table] = physical.as_slice() else {
            anyhow::bail!("unexpected characteristic state relation count")
        };
        let rows = InitialTableRows::new(table, vec![vec![InitialValue::Boolean(true)]])?;
        tables.extend(physical);
        schema.append_initial(entry)?;
        Ok(rows)
    }

    pub(super) fn append_names(&self, names: &DbNames, tables: &mut NamesTables) -> Result<()> {
        tables.entries.push(
            NewTable {
                kind: KIND,
                name: &self.facts.name,
                object: &self.facts.uuid,
                table_number: names
                    .number_of(&self.facts.uuid, l::TABLE_KIND)
                    .context("characteristic chart table number missing")?,
                ref_type_id: &self.facts.generated_type("Ref")?.type_id,
                predecessor: None,
                successor: None,
            }
            .entry()?,
        );
        Ok(())
    }
    pub(super) fn append_tables(
        &self,
        names: &DbNames,
        refs: &RefTables,
        common: &CommonAttributes,
        schema: &mut DbSchema,
        tables: &mut Vec<PhysicalTable>,
    ) -> Result<()> {
        if let [member] = self.pattern.as_slice()
            && let Some([_, id]) = member.as_list()
        {
            ensure!(
                id.as_atom()
                    .and_then(|id| refs.get(id))
                    .is_some_and(|table| table
                        .starts_with(crate::restructure::entry::Kind::Catalog.table_kind())),
                "characteristic chart reference is not a registered catalog"
            );
        }
        let mut shared = Vec::new();
        for field in common.applying(&self.facts.uuid) {
            let number = names
                .number_of(&field.uuid, "Fld")
                .context("chart common field number missing")?;
            shared.push(FieldEntry::new(
                &format!("Fld{number}"),
                false,
                pattern_types(&field.pattern, refs)?,
            ));
        }
        let entry = characteristic_chart_entry(
            names
                .number_of(&self.facts.uuid, l::TABLE_KIND)
                .context("characteristic chart table number missing")?,
            self.hierarchical,
            self.code_length,
            self.fixed_code,
            self.description_length,
            shared,
        )?;
        tables.extend(physical_tables(&TableView::new(&entry)?)?);
        schema.append_initial(entry)?;
        Ok(())
    }
    pub(super) fn xdto<'a>(
        &'a self,
        common: &CommonAttributes,
        refs: &RefNames,
    ) -> Result<InitialObject<'a>> {
        let attribute_lines = common
            .applying(&self.facts.uuid)
            .into_iter()
            .map(|field| attribute_property(&field.name, &field.pattern, false, refs))
            .collect::<Result<Vec<_>>>()?;
        Ok(InitialObject {
            family: Family::CharacteristicChart,
            name: &self.facts.name,
            standard_lines: characteristic_chart_standard_properties(
                &self.facts.name,
                self.hierarchical,
            ),
            attribute_lines,
            section_blocks: Vec::new(),
        })
    }
}

pub(super) fn append_caches(
    charts: &[Chart],
    all: &[Collection],
    sections: &mut Vec<Section>,
    sets: &mut TypeSets,
    synonyms: &mut Synonyms,
    help: &mut HelpProps,
) -> Result<()> {
    if charts.is_empty() {
        return Ok(());
    }
    let order = iteration_order(charts.iter().map(|chart| chart.facts.uuid.as_str()))?;
    sections.push(Section {
        class: l::CLASS.to_owned(),
        entries: order
            .into_iter()
            .map(|uuid| {
                let chart = charts
                    .iter()
                    .find(|c| c.facts.uuid == uuid)
                    .context("missing characteristic chart type-index owner")?;
                Ok(Entry {
                    object: chart.facts.uuid.clone(),
                    types: chart.slots.clone(),
                })
            })
            .collect::<Result<Vec<_>>>()?,
    });
    let at = sets
        .sets
        .iter()
        .position(|(key, _)| key == l::OBJECT_SET)
        .context("missing characteristic chart object set")?
        + 1;
    let mut patterns = Vec::new();
    for chart in charts {
        let facts = &chart.facts;
        sets.add_object(
            KIND,
            &chart
                .slots
                .iter()
                .map(|slot| (slot.index, slot.type_id.clone()))
                .collect::<Vec<_>>(),
        )?;
        ensure!(
            !sets
                .sets
                .iter()
                .any(|(key, _)| key.eq_ignore_ascii_case(&chart.characteristic_type)),
            "duplicate characteristic chart pattern identity"
        );
        patterns.push((chart.characteristic_type.clone(), chart.pattern.clone()));
        help.entries
            .push(HelpProps::characteristic_chart_entry(facts)?);
        for property in l::PRESENTATIONS {
            let pairs = facts.localized(property)?;
            if !pairs.is_empty() {
                synonyms.add_initial_object(property, &facts.uuid, &pairs, all, &kind_of_class)?;
            }
        }
    }
    sets.sets.splice(at..at, patterns);
    Ok(())
}
