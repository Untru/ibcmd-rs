//! Persistent fields on borrowed catalogues and documents on the measured SQL profile.

use super::*;
use ibcmd_restructure::extension_routing::{
    AdoptedCatalogEnumField, document_field_order, merge_catalogue_contributor,
    merge_document_contributor,
};
use ibcmd_restructure::schema::{TypeEntry, add_adopted_catalogue_date_indexes, insert_field};

pub(super) struct Change {
    adopted: Uuid,
    base: Uuid,
    label: String,
    field: Uuid,
    field_type: FieldType,
    name: String,
    synonyms: Vec<(String, String)>,
    borrowed: Vec<Borrowed>,
}

enum FieldType {
    Enumeration(String),
    Boolean,
    IndexedDate,
    DocumentString(u16),
}

pub(super) struct Borrowed {
    pub(super) adopted: Uuid,
    pub(super) base: Uuid,
    pub(super) name: String,
    pub(super) controls: Vec<Element>,
    form_path: Option<PathBuf>,
}

impl Borrowed {
    pub(super) fn new(object: &Element, name: String, form_path: Option<PathBuf>) -> Result<Self> {
        let props = object
            .child("Properties")
            .context("borrowed descriptor has no properties")?;
        let adopted = Uuid::parse_str(&id(object)?)?;
        let base = Uuid::parse_str(
            props
                .child_text("ExtendedConfigurationObject")
                .context("borrowed descriptor has no base identity")?,
        )?;
        anyhow::ensure!(
            props.child_text("ObjectBelonging") == Some("Adopted")
                && !adopted.is_nil()
                && !base.is_nil()
                && adopted != base,
            "{name} is outside the measured borrowed descriptor layout"
        );
        let controls = props
            .children
            .iter()
            .filter(|property| {
                !matches!(
                    property.name.as_str(),
                    "ObjectBelonging" | "ExtendedConfigurationObject" | "Name" | "Comment"
                )
            })
            .cloned()
            .collect();
        Ok(Self {
            adopted,
            base,
            name,
            controls,
            form_path,
        })
    }

    pub(super) fn verify_properties(&self, base: &Element) -> Result<()> {
        let props = base
            .child("Properties")
            .context("active borrowed counterpart has no properties")?;
        for control in &self.controls {
            anyhow::ensure!(
                props
                    .child(&control.name)
                    .is_some_and(|original| equal(control, original)),
                "{} changes controlled base property {}",
                self.name,
                control.name
            );
        }
        Ok(())
    }
}

fn metadata_name(text: &str) -> Result<&str> {
    anyhow::ensure!(
        !text.is_empty() && text.chars().all(|c| c == '_' || c.is_alphanumeric()),
        "invalid borrowed metadata name {text:?}"
    );
    Ok(text)
}

impl Change {
    pub(super) fn classify(before: &Object, after: &Object) -> Result<Self> {
        let label = after.label();
        anyhow::ensure!(
            before.uuid == after.uuid
                && before.kind == "Catalog"
                && after.kind == "Catalog"
                && before.adopted()?
                && after.adopted()?
                && equal(
                    &without(&before.element, &["ChildObjects"]),
                    &without(&after.element, &["ChildObjects"]),
                ),
            "{label} changes the adopted catalogue header"
        );

        let (old, new) = (before.children(), after.children());
        let [added] = new
            .iter()
            .filter(|item| !old.iter().any(|prior| equal(prior, item)))
            .collect::<Vec<_>>()[..]
        else {
            bail!("{label} must add one owned catalogue attribute");
        };
        let new_without_field = new.iter().filter(|item| !std::ptr::eq(*item, added));
        anyhow::ensure!(
            new.len() == old.len() + 1
                && new_without_field
                    .zip(old)
                    .all(|(item, prior)| equal(prior, item)),
            "{label} changes retained catalogue metadata"
        );
        Self::owned_field(after, added, Vec::new())
    }

    pub(super) fn classify_new(source: &Path, object: &Object) -> Result<Self> {
        let label = object.label();
        anyhow::ensure!(
            object.kind == "Catalog" && object.adopted()?,
            "expected an adopted catalogue"
        );
        let candidates = object
            .children()
            .iter()
            .filter(|child| {
                child.name == "Attribute"
                    && matches!(
                        child
                            .path(&["Properties", "ObjectBelonging"])
                            .map(|e| e.text.trim()),
                        None | Some("Own")
                    )
            })
            .collect::<Vec<_>>();
        let [owned] = candidates.as_slice() else {
            bail!("{label} must contain exactly one owned field");
        };
        let mut borrowed = vec![Borrowed::new(&object.element, label.clone(), None)?];
        for child in object
            .children()
            .iter()
            .filter(|child| !std::ptr::eq(*child, *owned))
        {
            if child.name == "Form" {
                let name = metadata_name(child.text.trim())?;
                let path = PathBuf::from("Catalogs")
                    .join(metadata_name(&object.name)?)
                    .join("Forms")
                    .join(format!("{name}.xml"));
                let xml = MetadataXml::parse(&std::fs::read(source.join(&path))?)?;
                let form = xml.object()?;
                anyhow::ensure!(
                    form.name == "Form"
                        && form
                            .path(&["Properties", "Name"])
                            .is_some_and(|node| node.text.trim() == name),
                    "form descriptor does not match {label}.Form.{name}"
                );
                borrowed.push(Borrowed::new(
                    form,
                    format!("{label}.Form.{name}"),
                    Some(path),
                )?);
                continue;
            }
            anyhow::ensure!(
                matches!(child.name.as_str(), "Attribute" | "TabularSection"),
                "{label} adds an unmeasured borrowed child {}",
                child.name
            );
            let name = child
                .path(&["Properties", "Name"])
                .context("borrowed child lacks a name")?;
            let name = format!(
                "{label}.{}.{}",
                child.name,
                metadata_name(name.text.trim())?
            );
            borrowed.push(Borrowed::new(child, name.clone(), None)?);
            for member in child
                .child("ChildObjects")
                .into_iter()
                .flat_map(|node| &node.children)
            {
                anyhow::ensure!(
                    child.name == "TabularSection"
                        && member.name == "Attribute"
                        && member.child("ChildObjects").is_none(),
                    "{name} has unmeasured nested metadata"
                );
                let field = member
                    .path(&["Properties", "Name"])
                    .context("borrowed section field lacks a name")?;
                borrowed.push(Borrowed::new(
                    member,
                    format!("{name}.Attribute.{}", metadata_name(field.text.trim())?),
                    None,
                )?);
            }
        }
        Self::owned_field(object, owned, borrowed)
    }

    pub(super) fn classify_document(object: &Object) -> Result<Self> {
        let label = object.label();
        let [owned] = object.children() else {
            bail!("{label} must contain exactly one owned document attribute");
        };
        anyhow::ensure!(
            object.kind == "Document" && object.adopted()? && owned.child("ChildObjects").is_none(),
            "{label} is outside the measured document adoption layout"
        );
        let root = Borrowed::new(&object.element, label.clone(), None)?;
        anyhow::ensure!(
            root.controls.iter().all(|child| {
                child.name == "RegisterRecords"
                    && child.children.is_empty()
                    && child.text.trim().is_empty()
            }),
            "{label} changes document properties outside the measured layout"
        );
        Self::owned_field(object, owned, vec![root])
    }

    fn owned_field(after: &Object, added: &Element, borrowed: Vec<Borrowed>) -> Result<Self> {
        let label = after.label();
        let properties = added
            .child("Properties")
            .context("adopted object field lacks properties")?;
        anyhow::ensure!(
            added.name == "Attribute"
                && matches!(properties.child_text("ObjectBelonging"), None | Some("Own"))
                && properties.child("ExtendedConfigurationObject").is_none(),
            "{label} does not add an owned attribute"
        );

        let requires = [
            ("FillFromFillingValue", "false"),
            ("FillChecking", "DontCheck"),
            ("FullTextSearch", "Use"),
            ("DataHistory", "Use"),
        ];
        let declared = properties
            .child("Type")
            .map(|node| node.children.as_slice())
            .with_context(|| format!("{label} attribute must declare one measured type"))?;
        let fill = properties
            .child("FillValue")
            .context("catalogue attribute lacks its default")?;
        let nil_default = fill.attr("nil") == Some("true") && fill.text.trim().is_empty();
        let field_type = match (after.kind.as_str(), declared) {
            ("Document", [ty, qualifiers])
                if ty.name == "Type"
                    && ty.text.trim() == "xs:string"
                    && qualifiers.name == "StringQualifiers"
                    && qualifiers.children.len() == 2
                    && qualifiers.child_text("AllowedLength") == Some("Variable")
                    && fill.attr("type") == Some("xs:string")
                    && fill.text.trim().is_empty() =>
            {
                let length = qualifiers
                    .child_text("Length")
                    .and_then(|value| value.parse().ok())
                    .filter(|number| (1..=4000).contains(number))
                    .with_context(|| format!("{label} has an unmeasured document string length"))?;
                FieldType::DocumentString(length)
            }
            ("Catalog", [ty])
                if ty.name == "Type"
                    && ty.text.trim() == "xs:boolean"
                    && fill.attr("type") == Some("xs:boolean")
                    && fill.text.trim() == "false" =>
            {
                FieldType::Boolean
            }
            ("Catalog", [ty]) if ty.name == "Type" && nil_default => FieldType::Enumeration(
                ty.text
                    .trim()
                    .strip_prefix("cfg:EnumRef.")
                    .filter(|name| !name.is_empty())
                    .with_context(|| {
                        format!("{label} declares an unmeasured catalogue field type")
                    })?
                    .to_owned(),
            ),
            ("Catalog", [ty, qualifiers])
                if ty.name == "Type"
                    && ty.text.trim() == "xs:dateTime"
                    && qualifiers.name == "DateQualifiers"
                    && qualifiers.children.len() == 1
                    && qualifiers.child_text("DateFractions") == Some("DateTime")
                    && nil_default =>
            {
                FieldType::IndexedDate
            }
            _ => bail!(
                "{label} declares an unmeasured type or default for the owned catalogue field"
            ),
        };
        let indexing = if matches!(field_type, FieldType::IndexedDate) {
            "Index"
        } else {
            "DontIndex"
        };
        anyhow::ensure!(
            requires
                .iter()
                .all(|(key, expected)| properties.child_text(key) == Some(expected))
                && properties.child_text("Indexing") == Some(indexing)
                && properties.child_text("Use") == (after.kind == "Catalog").then_some("ForItem")
                && fill.children.is_empty(),
            "{label} attribute defaults or indexing differ from the measured catalogue field"
        );
        let synonyms = properties.child("Synonym").map_or(Ok(Vec::new()), |node| {
            node.children
                .iter()
                .map(|item| {
                    let language = item
                        .child_text("lang")
                        .context("catalogue synonym lacks language")?;
                    let caption = item
                        .child_text("content")
                        .context("catalogue synonym lacks caption")?;
                    Ok((language.to_owned(), caption.to_owned()))
                })
                .collect::<Result<Vec<_>>>()
        })?;
        Ok(Self {
            adopted: Uuid::parse_str(&after.uuid)?,
            base: Uuid::parse_str(
                after
                    .properties()?
                    .child_text("ExtendedConfigurationObject")
                    .context("adopted catalogue has no base identity")?,
            )?,
            label,
            field: Uuid::parse_str(&id(added)?)?,
            field_type,
            name: properties
                .child_text("Name")
                .context("catalogue field lacks a name")?
                .to_owned(),
            synonyms,
            borrowed,
        })
    }

    pub(super) fn adds_adoption(&self) -> bool {
        !self.borrowed.is_empty()
    }

    pub(super) fn proves_catalogue_reference(&self, id: Uuid) -> bool {
        !self.is_document() && self.adopted == id
    }

    fn is_document(&self) -> bool {
        matches!(self.field_type, FieldType::DocumentString(_))
    }

    pub(super) fn add_adoptions(&self, identities: &mut IdentityMap) -> Result<()> {
        for member in &self.borrowed {
            identities
                .add_adoption(member.adopted, member.base)
                .with_context(|| format!("{} has ambiguous borrowed identities", member.name))?;
        }
        Ok(())
    }

    fn prove_borrowed(
        &self,
        sources: &crate::mssql_dump::extension::BaseDescriptorSources,
    ) -> Result<()> {
        fn base_source(
            sources: &crate::mssql_dump::extension::BaseDescriptorSources,
            id: Uuid,
            path: &Path,
        ) -> Result<MetadataXml> {
            let (decoded_path, xml) = sources
                .descriptors
                .get(&id.to_string())
                .with_context(|| format!("active base descriptor {id} is absent"))?;
            anyhow::ensure!(
                decoded_path == path,
                "base descriptor {id} exports under a different path"
            );
            let descriptor = MetadataXml::parse(xml)?;
            anyhow::ensure!(
                Uuid::parse_str(&super::id(descriptor.object()?)?)? == id,
                "base descriptor {id} exports with a different UUID"
            );
            Ok(descriptor)
        }

        fn member_by_id(element: &Element, id: Uuid) -> Option<&Element> {
            if element
                .attr("uuid")
                .and_then(|value| Uuid::parse_str(value).ok())
                == Some(id)
            {
                return Some(element);
            }
            element
                .child("ChildObjects")?
                .children
                .iter()
                .find_map(|child| member_by_id(child, id))
        }

        let (kind, folder) = if self.is_document() {
            ("Document", "Documents")
        } else {
            ("Catalog", "Catalogs")
        };
        let name = self
            .label
            .strip_prefix(kind)
            .and_then(|name| name.strip_prefix('.'))
            .context("adopted object type mismatch")?;
        let path = format!("{folder}/{}.xml", metadata_name(name)?);
        let base = base_source(sources, self.base, Path::new(&path))?;
        anyhow::ensure!(
            base.object()?.name == kind,
            "{} has a different base descriptor kind",
            self.label
        );
        for member in &self.borrowed {
            if let Some(path) = &member.form_path {
                // The form index resolves the owning UUID to a complete path.
                // The general object index can name the same form without its owner.
                let form = base_source(sources, member.base, path)?;
                let descriptor = form.object()?;
                anyhow::ensure!(
                    descriptor.name == "Form",
                    "{} is not an active base form",
                    member.name
                );
                member.verify_properties(descriptor)?;
            } else {
                anyhow::ensure!(
                    sources.references.get(&member.base.to_string()) == Some(&member.name),
                    "{} lacks a matching active base identity {}",
                    member.name,
                    member.base,
                );
                let object = member_by_id(base.object()?, member.base).with_context(|| {
                    format!("{} is missing from the active base object", member.name)
                })?;
                member.verify_properties(object)?;
            }
        }
        Ok(())
    }

    pub(super) fn allocate(&self) -> NameStep {
        NameStep::Allocate(NameRequest {
            uuid: self.field.to_string(),
            kind: "Fld".into(),
        })
    }
}

pub(super) struct Proof {
    pub(super) metadata_fingerprint: Vec<u8>,
    registry: BTreeMap<Uuid, RegistryEntry>,
}

struct RegistryEntry {
    storage_id: [u8; 16],
    order: i64,
    purpose: i64,
}

impl Proof {
    pub(super) fn guard_registry(&self, sql: &mut String, scope: &ServiceScope) {
        let context = scope.registry_context_predicate();
        for entry in self.registry.values() {
            writeln!(sql,
                "IF (SELECT COUNT_BIG(*) FROM dbo._ExtensionsInfo ctx WITH(UPDLOCK,HOLDLOCK) WHERE {context} AND ctx._IDRRef=0x{} AND ctx._ExtensionOrder={} AND ctx._ExtensionUsePurpose={})<>1 THROW 57500,N'Field contributor registry order changed',1;",
                hex_upper(&entry.storage_id), entry.order, entry.purpose
            ).unwrap();
        }
    }
}

pub(super) fn prove(
    changes: &[Change],
    sql: &SqlExec,
    database: &str,
    version: crate::cli::InfobaseConfigSourceVersion,
    scope: &ServiceScope,
) -> Result<Proof> {
    let fingerprint = main_metadata_fingerprint(sql, database)?;
    let mut registry = BTreeMap::new();
    if changes
        .iter()
        .any(|change| change.is_document() || matches!(change.field_type, FieldType::IndexedDate))
    {
        let client = sql
            .client()
            .context("catalogue contributor resolution requires the built-in SQL client")?;
        let db = quote_ident(database)?;
        client.read_rows(
            &format!("USE {db}; SELECT ctx._IDRRef, CONVERT(bigint,ctx._ExtensionOrder), CONVERT(bigint,ctx._ExtensionUsePurpose) FROM dbo._ExtensionsInfo ctx WHERE {}", scope.registry_context_predicate()),
            &[],
            &mut |mut row| {
                let storage_id = row.take_binary(0)?.try_into().map_err(|_| anyhow::anyhow!("invalid registry identifier"))?;
                let id = Uuid::parse_str(&extension_namespace_prefix(storage_id))?;
                anyhow::ensure!(registry.insert(id, RegistryEntry { storage_id, order: row.i64(1)?, purpose: row.i64(2)? }).is_none(), "duplicate global extension registry identifier {id}");
                Ok(())
            },
        )?;
    }
    let ids = changes
        .iter()
        .filter(|change| change.adds_adoption() && !change.is_document())
        .flat_map(|change| {
            std::iter::once(change.base).chain(
                change
                    .borrowed
                    .iter()
                    .filter(|member| member.form_path.is_some())
                    .map(|member| member.base),
            )
        })
        .map(|id| id.to_string())
        .collect();
    let sources =
        crate::mssql_dump::extension::read_base_descriptor_sources(sql, database, &ids, version)
            .context("cannot read the active base metadata for adopted fields")?;
    for change in changes {
        anyhow::ensure!(
            sources.references.get(&change.base.to_string()) == Some(&change.label),
            "{} does not match the active base object identity {}",
            change.label,
            change.base
        );
        // RegisterRecords is printed on every adopted document. The measured
        // empty placeholder does not control the base document's property.
        if change.adds_adoption() && !change.is_document() {
            change.prove_borrowed(&sources)?;
        }
    }
    anyhow::ensure!(
        main_metadata_fingerprint(sql, database)? == fingerprint,
        "main metadata changed during adopted field resolution"
    );
    Ok(Proof {
        metadata_fingerprint: fingerprint,
        registry,
    })
}

pub(super) struct Route {
    pub(super) label: String,
    pub(super) table: String,
    pub(super) schema: TableChange,
    pub(super) service_key: [u8; 16],
    pub(super) service: Vec<u8>,
    pub(super) original_service: Option<Vec<u8>>,
    pub(super) relocate: bool,
}

pub(super) fn route(
    changes: &[Change],
    old: &[Object],
    new: &[Object],
    changed: &BTreeSet<String>,
    state: &ExtensionRestructureState,
    extension_id: [u8; 16],
    publication: Option<&IdentityMap>,
    active_names: &DbNames,
    proposed_names: &DbNames,
    extension_schema: &DbSchema,
    proof: &Proof,
) -> Result<Vec<Route>> {
    let registry = Uuid::parse_str(&extension_namespace_prefix(extension_id))?;
    let active_identity = identity_service_row(state, extension_id)?
        .map(IdentityMap::parse)
        .transpose()?;
    let records = state
        .services
        .iter()
        .filter(|(_, _, value, kind)| *value == 0 && *kind == 0)
        .map(|(_, data, _, _)| data.as_slice());
    let catalogue_context = changes
        .iter()
        .any(|change| !change.is_document())
        .then(|| {
            if changes
                .iter()
                .any(|change| !change.is_document() && change.adds_adoption())
            {
                ObjectDeltaContext::from_shared_catalogue_services(registry, records.clone())
            } else {
                ObjectDeltaContext::from_catalogue_services(registry, records.clone())
            }
        })
        .transpose()?;
    let document_context = changes
        .iter()
        .any(Change::is_document)
        .then(|| ObjectDeltaContext::from_document_field_services(registry, records))
        .transpose()?;
    let main_names = DbNames::parse_row(&param(state, "DBNames")?.data)?;
    let main_schema = DbSchema::parse(
        &state
            .schemas
            .iter()
            .find(|row| row.id == 0)
            .context("main schema is absent")?
            .current,
    )?;
    let mut routes = Vec::new();
    for change in changes {
        let context = if change.is_document() {
            document_context.as_ref()
        } else {
            catalogue_context.as_ref()
        }
        .context("adopted field has no measured service context")?;
        let mapping = if change.adds_adoption() {
            publication
        } else {
            active_identity.as_ref()
        };
        anyhow::ensure!(
            mapping.is_some_and(|identity| identity.contains_adoption(change.adopted, change.base)),
            "{} has no authoritative extension identity map",
            change.label
        );
        let service_key = change.base.to_bytes_le();
        let kind = if change.is_document() {
            "Document"
        } else {
            "Reference"
        };
        let number = allocated_base_table(&main_names, change.base, kind, &change.label)?;
        let table = format!("{kind}{number}");
        let main = &main_schema.tables()[main_schema
            .position(&table)
            .context("adopted object has no active main schema entry")?];
        let indexed_date = matches!(change.field_type, FieldType::IndexedDate);
        let records: Vec<_> = state
            .services
            .iter()
            .filter(|(key, ..)| key.as_slice() == service_key)
            .collect();
        let (before, original_service) =
            match (extension_schema.position(&table), records.as_slice()) {
                (None, []) if !change.is_document() => (main.clone(), None),
                (Some(position), [(_, service, 0, 0)]) if indexed_date => {
                    let active = &extension_schema.tables()[position];
                    anyhow::ensure!(
                        TableView::new(main)?
                            .fields()?
                            .iter()
                            .map(|field| &field.name)
                            .eq(TableView::new(active)?
                                .fields()?
                                .iter()
                                .map(|field| &field.name)),
                        "{} shared catalogue already has additional fields",
                        change.label
                    );
                    (active.clone(), Some(service.clone()))
                }
                (Some(position), [(_, service, 0, 0)]) if change.is_document() => {
                    let active = &extension_schema.tables()[position];
                    let shared = TableView::new(active)?;
                    let original = TableView::new(main)?;
                    let base_fields = original.fields()?;
                    let active_fields = shared.fields()?;
                    anyhow::ensure!(
                        shared.kind() == "N"
                            && shared.owner_name().is_empty()
                            && shared.separators_a()?.is_empty()
                            && shared.separators_b()?.is_empty()
                            && active_fields.len() >= base_fields.len()
                            && active_fields
                                .iter()
                                .zip(&base_fields)
                                .all(|(current, base)| current.name == base.name)
                            && active_fields[base_fields.len()..]
                                .iter()
                                .map(|field| &field.name)
                                .eq(document_field_order(service)?.iter())
                            && original.indexes()? == shared.indexes()?,
                        "{} is outside the measured shared document schema",
                        change.label
                    );
                    (active.clone(), Some(service.clone()))
                }
                _ => bail!(
                    "{} has an unmeasured object service or active schema",
                    change.label
                ),
            };
        let field_number = proposed_names
            .number_of(&change.field.to_string(), "Fld")
            .context("adopted field has no allocated DBNames entry")?;
        let synonyms = change
            .synonyms
            .iter()
            .map(|(language, caption)| (language.as_str(), caption.as_str()))
            .collect::<Vec<_>>();
        let (entry_type, nullable, service) = match &change.field_type {
            FieldType::Boolean => (
                TypeEntry::new("L", 0, 0, "", 0),
                true,
                context.catalogue_boolean_field(
                    change.field,
                    field_number,
                    &change.name,
                    &synonyms,
                )?,
            ),
            FieldType::IndexedDate => (
                TypeEntry::new("T", 0, 0, "", 0),
                false,
                context.catalogue_indexed_date_field(
                    change.field,
                    field_number,
                    &change.name,
                    &synonyms,
                )?,
            ),
            FieldType::DocumentString(length) => (
                TypeEntry::new("S", 0x8000_0000 | u64::from(*length), 0, "", 0),
                false,
                context.document_string_field(
                    change.field,
                    field_number,
                    *length,
                    &change.name,
                    &synonyms,
                )?,
            ),
            FieldType::Enumeration(name) => {
                let [enumeration] = new
                    .iter()
                    .filter(|object| object.kind == "Enum" && &object.name == name)
                    .collect::<Vec<_>>()[..]
                else {
                    bail!(
                        "{} does not reference an owned enumeration of the extension",
                        change.label
                    );
                };
                anyhow::ensure!(
                    !enumeration.adopted()?,
                    "borrowed enumeration storage has no measured catalogue field route"
                );
                let enum_number = proposed_names
                    .number_of(&enumeration.uuid, "Enum")
                    .context("enumeration has no allocated DBNames entry")?;
                let enum_table = format!("Enum{enum_number}");
                if old.iter().any(|before| before.uuid == enumeration.uuid) {
                    anyhow::ensure!(
                        active_names.number_of(&enumeration.uuid, "Enum") == Some(enum_number),
                        "existing enumeration has a different allocation"
                    );
                    extension_schema.named(&enum_table)?;
                } else {
                    anyhow::ensure!(
                        changed.contains(&enumeration.uuid),
                        "new enumeration has no storage creation plan"
                    );
                }
                let service = context.catalogue_enum_field(&AdoptedCatalogEnumField {
                    id: change.field,
                    field_number,
                    enum_number,
                    name: &change.name,
                    synonyms: &synonyms,
                })?;
                (TypeEntry::new("R", 0, 0, &enum_table, 3), false, service)
            }
        };
        let service = if let Some(existing) = &original_service {
            let rank = |owner| {
                proof
                    .registry
                    .get(&owner)
                    .map(|entry| (entry.order, entry.purpose))
            };
            if change.is_document() {
                merge_document_contributor(existing, &service, rank)?
            } else {
                merge_catalogue_contributor(existing, &service, rank)?
            }
        } else {
            service
        };
        let field_name = format!("Fld{field_number}");
        let mut after = before.clone();
        let at = if change.is_document() {
            let extended_order = document_field_order(&service)?;
            let offset = extended_order
                .iter()
                .position(|field| field == &field_name)
                .context("new document field is missing from contributor order")?;
            TableView::new(main)?.fields()?.len() + offset
        } else {
            TableView::new(&before)?.fields()?.len()
        };
        insert_field(
            &mut after,
            at,
            &FieldEntry::new(&field_name, nullable, vec![entry_type]),
        )?;
        if indexed_date {
            add_adopted_catalogue_date_indexes(&mut after, &field_name)?;
        }
        routes.push(Route {
            label: change.label.clone(),
            table,
            schema: TableChange {
                before: Some(before),
                after,
            },
            service_key,
            service,
            relocate: original_service.is_none(),
            original_service,
        });
    }
    Ok(routes)
}
