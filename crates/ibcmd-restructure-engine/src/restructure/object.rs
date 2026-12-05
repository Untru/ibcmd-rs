//! The objects a restructure reads: catalogs and documents, by the facts their tables depend on.
//!
//! Both are `{1,<owner record>,<n>,<collection>...}` rows (see [`crate::restructure::catalog`]); the
//! owner record's slots come from the layout of `metadata_model::objects`, the attribute wrappers differ
//! (a catalog's carries `Use`, a document's does not) and so do the class ids of the collections. What
//! the plan needs from either is the same: the attributes in metadata order with their types, the tabular
//! sections, and a *shape* -- the values of the object's own properties that decide the standard fields
//! and indexes of its table, which must not change in the same stage.

use anyhow::{Context, Result, bail, ensure};
use ibcmd_restructure::service_cache::EXCHANGE_PLAN_KIND;

use crate::metadata_model::brace::Brace;
use crate::restructure::catalog::{
    ATTRIBUTES, AttributeFacts, CatalogFacts, DOCUMENT_ATTRIBUTES, DOCUMENT_TABULAR_SECTIONS,
    OwnerRecord, SectionFacts, attribute_body, md_base, number_at, record_positions, section,
};
use ibcmd_restructure::schema::{
    account_chart_layout as accounts, business_task_layout as workflow,
    calculation_layout as calculation, characteristic_chart_layout as characteristics,
    information_register_layout as information,
};

mod retained_information_register;
pub use retained_information_register::RetainedInformationRegister;
mod retained_physical;
pub use retained_physical::RetainedPhysicalOwner;
pub(crate) use retained_physical::WorkflowShape;

/// The kinds the plan handles, in the order the platform walks the kinds of a configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectKind {
    ExchangePlan,
    Catalog,
    Document,
    CharacteristicChart,
    AccountChart,
    CalculationChart,
    BusinessProcess,
    Task,
    InformationRegister,
}

impl ObjectKind {
    /// The shared metadata-family identity, for typed descriptor/cache routing.
    pub fn metadata_kind(self) -> &'static str {
        match self {
            Self::ExchangePlan => EXCHANGE_PLAN_KIND,
            Self::Catalog => ibcmd_restructure::service_cache::CATALOG_KIND,
            Self::Document => ibcmd_restructure::service_cache::DOCUMENT_KIND,
            Self::CharacteristicChart => characteristics::KIND,
            Self::AccountChart => accounts::KIND,
            Self::CalculationChart => calculation::CHART_KIND,
            Self::BusinessProcess => workflow::BUSINESS_PROCESS,
            Self::Task => workflow::TASK,
            Self::InformationRegister => information::KIND,
        }
    }

    /// The kind in `DBNames` that names the main table (`Reference20`, `Document39`).
    pub fn table_kind(self) -> &'static str {
        match self {
            Self::ExchangePlan => ibcmd_restructure::names::EXCHANGE_NODE_KIND,
            Self::Catalog => "Reference",
            Self::Document => "Document",
            Self::CharacteristicChart => characteristics::TABLE_KIND,
            Self::AccountChart => accounts::TABLE_KIND,
            Self::CalculationChart => calculation::CHART_TABLE,
            Self::BusinessProcess => workflow::PROCESS_TABLE,
            Self::Task => workflow::TASK_TABLE,
            Self::InformationRegister => information::TABLE_KIND,
        }
    }

    /// The XDTO type of the object (`CatalogObject.X`).
    pub fn xdto_object(self) -> &'static str {
        match self {
            Self::ExchangePlan => "ExchangePlanObject",
            Self::Catalog => "CatalogObject",
            Self::Document => "DocumentObject",
            Self::CharacteristicChart => characteristics::OBJECT_XDTO,
            Self::AccountChart => accounts::OBJECT_XDTO,
            Self::CalculationChart => "ChartOfCalculationTypesObject",
            Self::BusinessProcess => "BusinessProcessObject",
            Self::Task => "TaskObject",
            Self::InformationRegister => information::RECORD_XDTO,
        }
    }

    /// The properties an object of this kind has before its attributes, in the XDTO model.
    pub fn xdto_standard(self) -> &'static [&'static str] {
        match self {
            Self::ExchangePlan => &[
                "Ref",
                "DeletionMark",
                "Code",
                "Description",
                "SentNo",
                "ReceivedNo",
                "ThisNode",
            ],
            Self::Catalog => &[
                "IsFolder",
                "Ref",
                "DeletionMark",
                "Parent",
                "Owner",
                "Code",
                "Description",
                "PredefinedDataName",
            ],
            Self::Document => &["Ref", "DeletionMark", "Date", "Number", "Posted"],
            Self::CharacteristicChart => &[
                "IsFolder",
                "Ref",
                "DeletionMark",
                "Parent",
                "Code",
                "Description",
                "ValueType",
                "PredefinedDataName",
            ],
            Self::AccountChart => &[
                "Ref",
                "DeletionMark",
                "Parent",
                "Code",
                "Description",
                "Order",
                "Type",
                "OffBalance",
                "PredefinedDataName",
            ],
            Self::CalculationChart => &[
                "Ref",
                "DeletionMark",
                "Code",
                "Description",
                "ActionPeriodIsBasic",
                "PredefinedDataName",
            ],
            Self::BusinessProcess => &[
                "Ref",
                "DeletionMark",
                "Date",
                "Number",
                "Completed",
                "HeadTask",
                "Started",
            ],
            Self::Task => &[
                "Ref",
                "DeletionMark",
                "Date",
                "Number",
                "Description",
                "BusinessProcess",
                "RoutePoint",
                "Executed",
            ],
            // Dimensions and resources are owner-specific anchors, not
            // standard fields. The register uses its separate typed block.
            Self::InformationRegister => &[],
        }
    }

    /// The fields an object of this kind has before its attributes, in `DBSchema`.
    pub fn standard_fields(self) -> &'static [&'static str] {
        match self {
            Self::ExchangePlan => &[
                "ID",
                "Version",
                "Marked",
                "Code",
                "Description",
                "SentNo",
                "ReceivedNo",
                "PredefinedID",
                "LastUpdate",
            ],
            Self::Catalog => &[
                "ID",
                "Version",
                "Marked",
                "PredefinedID",
                "OwnerID",
                "ParentID",
                "Folder",
                "Code",
                "Description",
            ],
            Self::Document => &[
                "ID",
                "Version",
                "Marked",
                "Date_Time",
                "NumberPrefix",
                "Number",
                "Posted",
            ],
            Self::CharacteristicChart => &[
                "ID",
                "Version",
                "Marked",
                "PredefinedID",
                "ParentID",
                "Folder",
                "Code",
                "Description",
                "Type",
            ],
            Self::AccountChart => &[
                "ID",
                "Version",
                "Marked",
                "PredefinedID",
                "ParentID",
                "Code",
                "Description",
                "OrderField",
                "Kind",
                "OffBalance",
            ],
            Self::CalculationChart => &[
                "ID",
                "Version",
                "Marked",
                "PredefinedID",
                "Code",
                "Description",
                "BaseAsAct",
            ],
            Self::BusinessProcess => &[
                "ID",
                "Version",
                "Marked",
                "Date_Time",
                "Completed",
                "Number",
                "HeadTask",
                "Started",
            ],
            Self::Task => &[
                "ID",
                "Version",
                "Marked",
                "BusinessProcess",
                "Point",
                "Date_Time",
                "Number",
                "Name",
                "Executed",
            ],
            Self::InformationRegister => &[],
        }
    }

    /// The class of the collection of the object's attributes in the descriptor and in the search
    /// information (`cf4abea7-...` for a catalog, `45e46cbc-...` for a document).
    pub fn attribute_class(self) -> &'static str {
        match self {
            Self::ExchangePlan => {
                crate::restructure::caches::members::attribute_class(EXCHANGE_PLAN_KIND)
                    .expect("schema-declared exchange plan attributes")
            }
            Self::Catalog => ATTRIBUTES,
            Self::Document => DOCUMENT_ATTRIBUTES,
            Self::InformationRegister => information::ATTRIBUTE_CLASS,
            _ => ibcmd_restructure::descriptor::layout(self.metadata_kind())
                .expect("retained physical owner layout")
                .collections
                .iter()
                .find_map(|(class, collection)| {
                    matches!(
                        collection,
                        ibcmd_restructure::descriptor::Coll::Children(
                            ibcmd_metadata_model::metadata_model::metadata_kind::ATTRIBUTE_KIND,
                            _
                        )
                    )
                    .then_some(*class)
                })
                .expect("schema-declared direct attribute collection"),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ExchangePlan => "exchange plan",
            Self::Catalog => "catalog",
            Self::Document => "document",
            _ => self.metadata_kind(),
        }
    }

    /// The additional retained families have exact physical projections,
    /// independent of the Catalog and Document initial-creation paths.
    pub fn retained_physical(kind: &str) -> Option<Self> {
        Some(match kind {
            characteristics::KIND => Self::CharacteristicChart,
            accounts::KIND => Self::AccountChart,
            calculation::CHART_KIND => Self::CalculationChart,
            workflow::BUSINESS_PROCESS => Self::BusinessProcess,
            workflow::TASK => Self::Task,
            information::KIND => Self::InformationRegister,
            _ => return None,
        })
    }
}

/// Retained direct fields of an ordinary ExchangePlan. All bytes of the
/// owner record and the other member collections are part of its shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetainedExchangePlan {
    pub uuid: String,
    pub name: String,
    pub ref_type: String,
    pub attributes: Vec<AttributeFacts>,
    shape: Brace,
    members: Vec<Brace>,
    code_length: u32,
    description_length: u32,
    code_variable: bool,
}

impl RetainedExchangePlan {
    pub fn parse(row: &Brace) -> Result<Self> {
        use crate::restructure::caches::facts::ObjectFacts as CacheFacts;
        use ibcmd_restructure::descriptor::{
            Coll, owner_collections, validate_complete_member_collections,
        };
        validate_complete_member_collections(EXCHANGE_PLAN_KIND, row)?;
        let facts = CacheFacts::parse(EXCHANGE_PLAN_KIND, row)?;
        ensure!(
            facts.number("DistributedInfoBase")? == 0
                && facts.number("DataHistory")? == 0
                && facts.number("IncludeConfigurationExtensions")? == 0,
            "retained own ExchangePlan attributes require ordinary registration-free storage without history or extensions"
        );
        ensure!(
            facts.slot("BasedOn")? == &Brace::List(vec![Brace::num(0), Brace::num(0)]),
            "retained ExchangePlan has an unproved BasedOn relation"
        );
        let ref_type = facts.generated_type("Ref")?.type_id.clone();
        let class = ObjectKind::ExchangePlan.attribute_class();
        let mut attributes = Vec::new();
        let mut members = Vec::new();
        let mut identities = std::collections::BTreeSet::new();
        for (actual, collection, values) in owner_collections(EXCHANGE_PLAN_KIND, row)? {
            if actual == class {
                for item in values {
                    let attr = document_attribute(item)?;
                    ensure!(
                        attr.indexing == Some(0) && identities.insert(attr.uuid.clone()),
                        "retained ExchangePlan own attribute index or identity is unproved"
                    );
                    attributes.push(attr);
                    members.push(item.clone());
                }
            } else if matches!(collection, Coll::TabularSections { .. }) {
                ensure!(
                    values.is_empty(),
                    "retained ExchangePlan tabular-section storage requires its own typed transition"
                );
            }
        }
        let mut shape = row.clone();
        let collections = shape
            .as_list_mut()
            .context("retained owner shape is not a list")?;
        let collection = collections
            .iter_mut()
            .find_map(|member| {
                let list = member.as_list_mut()?;
                (list.first().and_then(Brace::as_atom) == Some(class)).then_some(list)
            })
            .context("retained ExchangePlan own attribute collection absent")?;
        collection.truncate(2);
        collection[1] = Brace::num(0);
        let code_length = u32::try_from(facts.number("CodeLength")?)?;
        let description_length = u32::try_from(facts.number("DescriptionLength")?)?;
        let code_variable = match facts.number("CodeAllowedLength")? {
            0 => false,
            1 => true,
            _ => bail!("invalid retained ExchangePlan code length mode"),
        };
        Ok(Self {
            uuid: facts.uuid,
            name: facts.name,
            ref_type,
            attributes,
            shape,
            members,
            code_length,
            description_length,
            code_variable,
        })
    }

    pub fn check_attribute_membership(&self, after: &Self) -> Result<()> {
        ensure!(
            self.uuid == after.uuid && self.shape == after.shape,
            "retained ExchangePlan non-attribute descriptor shape changed"
        );
        let old_ids = self
            .attributes
            .iter()
            .map(|a| &a.uuid)
            .collect::<std::collections::BTreeSet<_>>();
        let new_ids = after
            .attributes
            .iter()
            .map(|a| &a.uuid)
            .collect::<std::collections::BTreeSet<_>>();
        let retained_before = self
            .attributes
            .iter()
            .zip(&self.members)
            .filter(|(attr, _)| new_ids.contains(&attr.uuid))
            .map(|(_, member)| member);
        let retained_after = after
            .attributes
            .iter()
            .zip(&after.members)
            .filter(|(attr, _)| old_ids.contains(&attr.uuid))
            .map(|(_, member)| member);
        ensure!(
            retained_before.eq(retained_after),
            "retained ExchangePlan attributes were reordered or changed"
        );
        ensure!(
            old_ids != new_ids,
            "retained ExchangePlan transition has no own attribute membership change"
        );
        Ok(())
    }

    pub(crate) fn base_entry(&self, number: u64) -> Result<Brace> {
        ibcmd_restructure::schema::node_main_entry_with_shape(
            number,
            self.code_length,
            self.description_length,
            self.code_variable,
        )
    }
}

/// The same exact narrow descriptor transition is consumed by the Node
/// registration namespace proof. It does not admit a changed registration
/// identity or arbitrary descriptor modification.
pub fn retained_exchange_attribute_membership(old: &Brace, new: &Brace) -> Result<()> {
    RetainedExchangePlan::parse(old)?.check_attribute_membership(&RetainedExchangePlan::parse(new)?)
}

/// A document's descriptor as the table structure needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentFacts {
    pub uuid: String,
    pub name: String,
    pub number_type: i64,
    pub number_length: i64,
    pub number_periodicity: i64,
    pub number_allowed_length: i64,
    pub check_unique: i64,
    pub posting: i64,
    pub data_history: i64,
    pub attributes: Vec<AttributeFacts>,
    pub sections: Vec<SectionFacts>,
}

/// `{<record>,0}` with `record = {v,<body>,<Indexing>,<FullTextSearch>,<DataHistory>[,0,{1,nil}]}`.
fn document_attribute(item: &Brace) -> Result<AttributeFacts> {
    let record = item
        .as_list()
        .and_then(|item| item.first())
        .and_then(Brace::as_list)
        .context("an attribute item has no record")?;
    let body = record.get(1).context("an attribute record has no body")?;
    let mut facts = attribute_body(body)?;
    facts.indexing = Some(number_at(record, 2, "Indexing")?);
    Ok(facts)
}

impl DocumentFacts {
    pub fn parse(row: &Brace) -> Result<Self> {
        let root = row.as_list().context("a document row is not a list")?;
        if root.first().and_then(Brace::as_atom) != Some("1") {
            bail!("not a descriptor row");
        }
        let values = root
            .get(1)
            .and_then(Brace::as_list)
            .context("a document row has no owner record")?;
        let tag: i64 = values
            .first()
            .and_then(Brace::as_atom)
            .and_then(|tag| tag.parse().ok())
            .context("a document row has no tag")?;
        if tag != 40 {
            bail!("not a document row (tag {tag})");
        }
        let (positions, header) = record_positions("Document", tag)?;
        let record = OwnerRecord {
            values,
            positions,
            header,
        };
        let wrapped = values
            .get(record.header)
            .and_then(Brace::as_list)
            .and_then(|wrapped| wrapped.get(1))
            .context("a document row has no header")?;
        let (uuid, name) = md_base(wrapped)?;
        let count: usize = root
            .get(2)
            .and_then(Brace::as_atom)
            .and_then(|count| count.parse().ok())
            .context("a document row has no collection count")?;
        let mut attributes = Vec::new();
        let mut sections = Vec::new();
        for collection in root.iter().skip(3).take(count) {
            let items = collection.as_list().context("a collection is not a list")?;
            let class = items
                .first()
                .and_then(Brace::as_atom)
                .context("a collection has no class")?;
            if class == DOCUMENT_ATTRIBUTES {
                for item in items.iter().skip(2) {
                    attributes.push(
                        document_attribute(item).with_context(|| format!("document {name}"))?,
                    );
                }
            } else if class == DOCUMENT_TABULAR_SECTIONS {
                for item in items.iter().skip(2) {
                    sections
                        .push(section(item, false).with_context(|| format!("document {name}"))?);
                }
            }
        }
        Ok(Self {
            uuid,
            name,
            number_type: record.number("NumberType")?,
            number_length: record.number("NumberLength")?,
            number_periodicity: record.number("NumberPeriodicity")?,
            number_allowed_length: record.number("NumberAllowedLength")?,
            check_unique: record.number("CheckUnique")?,
            posting: record.number("Posting")?,
            data_history: record.number("DataHistory")?,
            attributes,
            sections,
        })
    }
}

/// A catalog or a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObjectFacts {
    ExchangePlan(RetainedExchangePlan),
    Catalog(CatalogFacts),
    Document(DocumentFacts),
    RetainedPhysical(RetainedPhysicalOwner),
    RetainedInformationRegister(RetainedInformationRegister),
}

impl ObjectFacts {
    /// Reads a descriptor row (the inflated text, parsed); the record tag tells the kind.
    pub fn parse(row: &Brace) -> Result<Self> {
        let tag = row
            .as_list()
            .and_then(|root| root.get(1))
            .and_then(Brace::as_list)
            .and_then(|values| values.first())
            .and_then(Brace::as_atom)
            .context("a descriptor row has no owner record")?;
        match tag {
            "56" | "57" => CatalogFacts::parse(row).map(Self::Catalog),
            "40" => DocumentFacts::parse(row).map(Self::Document),
            other => bail!("the record tag {other} is neither a catalog nor a document"),
        }
    }

    pub fn kind(&self) -> ObjectKind {
        match self {
            Self::ExchangePlan(_) => ObjectKind::ExchangePlan,
            Self::Catalog(_) => ObjectKind::Catalog,
            Self::Document(_) => ObjectKind::Document,
            Self::RetainedPhysical(facts) => facts.kind,
            Self::RetainedInformationRegister(_) => ObjectKind::InformationRegister,
        }
    }

    pub fn uuid(&self) -> &str {
        match self {
            Self::ExchangePlan(facts) => &facts.uuid,
            Self::Catalog(facts) => &facts.uuid,
            Self::Document(facts) => &facts.uuid,
            Self::RetainedPhysical(facts) => &facts.uuid,
            Self::RetainedInformationRegister(facts) => &facts.uuid,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::ExchangePlan(facts) => &facts.name,
            Self::Catalog(facts) => &facts.name,
            Self::Document(facts) => &facts.name,
            Self::RetainedPhysical(facts) => &facts.name,
            Self::RetainedInformationRegister(facts) => &facts.name,
        }
    }

    pub fn attributes(&self) -> &[AttributeFacts] {
        match self {
            Self::ExchangePlan(facts) => &facts.attributes,
            Self::Catalog(facts) => &facts.attributes,
            Self::Document(facts) => &facts.attributes,
            Self::RetainedPhysical(facts) => &facts.attributes,
            Self::RetainedInformationRegister(facts) => &facts.attributes,
        }
    }

    pub fn sections(&self) -> &[SectionFacts] {
        match self {
            Self::ExchangePlan(_) => &[],
            Self::Catalog(facts) => &facts.sections,
            Self::Document(facts) => &facts.sections,
            Self::RetainedPhysical(_) => &[],
            Self::RetainedInformationRegister(_) => &[],
        }
    }

    /// The values of the object's own properties that decide its standard fields and indexes, by
    /// name. Two rows of one object must agree on all of them for the plan to be a plain attribute add.
    pub fn shape(&self) -> Vec<(&'static str, i64)> {
        match self {
            Self::ExchangePlan(_) => Vec::new(),
            Self::RetainedPhysical(_) => Vec::new(),
            Self::RetainedInformationRegister(_) => Vec::new(),
            Self::Catalog(facts) => vec![
                ("Hierarchical", i64::from(facts.hierarchical)),
                ("HierarchyType", facts.hierarchy_type),
                ("CodeLength", facts.code_length),
                ("CodeType", facts.code_type),
                ("CodeAllowedLength", facts.code_allowed_length),
                ("DescriptionLength", facts.description_length),
                ("Owners", facts.owners),
                ("DataHistory", facts.data_history),
            ],
            Self::Document(facts) => vec![
                ("NumberType", facts.number_type),
                ("NumberLength", facts.number_length),
                ("NumberPeriodicity", facts.number_periodicity),
                ("NumberAllowedLength", facts.number_allowed_length),
                ("CheckUnique", facts.check_unique),
                ("Posting", facts.posting),
                ("DataHistory", facts.data_history),
            ],
        }
    }

    /// What the plan does not cover: the object is refused before anything is planned. `own_attributes`: the
    /// change touches the object's own attributes (the place of a new field, the nullability of a field), not
    /// only its tabular sections; the owner field of a subordinate catalog is not covered for those.
    pub fn check_supported(&self, own_attributes: bool) -> Result<()> {
        match self {
            Self::ExchangePlan(_) => {}
            Self::RetainedPhysical(_) => {}
            Self::RetainedInformationRegister(_) => {}
            Self::Catalog(facts) => {
                if facts.owners != 0 && own_attributes {
                    bail!(
                        "catalog {} is subordinate to owners: its owner field is not covered",
                        facts.name
                    );
                }
                if facts.data_history != 0 {
                    bail!("catalog {} keeps data history: not supported", facts.name);
                }
            }
            Self::Document(facts) => {
                if facts.data_history != 0 {
                    bail!("document {} keeps data history: not supported", facts.name);
                }
            }
        }
        Ok(())
    }

    /// Whether the field of an attribute is nullable. In a hierarchical catalog with folders an
    /// attribute that only items have (`Use` = `ForItem`) is NULL for folders and one that only folders
    /// have (`ForFolder`) is NULL for items; `ForFolderAndItem` is a plain field (measured: 229 of 229
    /// `ForItem` attributes of the БСП, and the types case for `ForFolder`).
    pub fn nullable(&self, attribute: &AttributeFacts, has_folder: bool) -> bool {
        match self {
            Self::ExchangePlan(_) => false,
            Self::Catalog(_) => has_folder && matches!(attribute.usage, Some(0) | Some(1)),
            Self::Document(_) => false,
            Self::RetainedPhysical(facts) => facts.nullable(attribute, has_folder),
            Self::RetainedInformationRegister(_) => false,
        }
    }
}
