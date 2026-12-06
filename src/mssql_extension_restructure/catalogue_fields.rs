//! First persistent field on an already adopted catalogue on the measured SQL profile.

use super::*;
use ibcmd_restructure::extension_routing::AdoptedCatalogEnumField;
use ibcmd_restructure::schema::{TypeEntry, insert_field};

pub(super) struct Change {
    adopted: Uuid,
    base: Uuid,
    label: String,
    field: Uuid,
    enumeration: String,
    name: String,
    synonyms: Vec<(String, String)>,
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
        let properties = added
            .child("Properties")
            .context("catalogue field lacks properties")?;
        anyhow::ensure!(
            added.name == "Attribute"
                && matches!(properties.child_text("ObjectBelonging"), None | Some("Own")),
            "{label} does not add an owned catalogue attribute"
        );

        let requires = [
            ("FillFromFillingValue", "false"),
            ("FillChecking", "DontCheck"),
            ("Use", "ForItem"),
            ("Indexing", "DontIndex"),
            ("FullTextSearch", "Use"),
            ("DataHistory", "Use"),
        ];
        anyhow::ensure!(
            requires
                .iter()
                .all(|(key, expected)| properties.child_text(key) == Some(expected))
                && properties
                    .child("FillValue")
                    .is_some_and(
                        |node| node.attr("nil") == Some("true") && node.children.is_empty()
                    ),
            "{label} attribute defaults or indexing differ from the measured catalogue field"
        );
        let enumeration = properties
            .child("Type")
            .and_then(|node| match node.children.as_slice() {
                [ty] if ty.name == "Type" => ty.text.trim().strip_prefix("cfg:EnumRef."),
                _ => None,
            })
            .filter(|name| !name.is_empty())
            .context("adopted catalogue attribute must reference one existing enumeration")?;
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
            enumeration: enumeration.to_owned(),
            name: properties
                .child_text("Name")
                .context("catalogue field lacks a name")?
                .to_owned(),
            synonyms,
        })
    }

    pub(super) fn allocate(&self) -> NameStep {
        NameStep::Allocate(NameRequest {
            uuid: self.field.to_string(),
            kind: "Fld".into(),
        })
    }
}

pub(super) fn prove(
    changes: &[Change],
    sql: &SqlExec,
    database: &str,
    version: crate::cli::InfobaseConfigSourceVersion,
) -> Result<Vec<u8>> {
    let fingerprint = main_metadata_fingerprint(sql, database)?;
    let index = crate::mssql_dump::extension::base_index_provider(sql, database, version)()
        .context("cannot read the active base catalogue descriptors")?;
    for change in changes {
        anyhow::ensure!(
            index.object_refs.get(&change.base.to_string()) == Some(&change.label),
            "{} does not match the active base catalogue identity {}",
            change.label,
            change.base
        );
    }
    anyhow::ensure!(
        main_metadata_fingerprint(sql, database)? == fingerprint,
        "main metadata changed during catalogue field resolution"
    );
    Ok(fingerprint)
}

pub(super) struct Route {
    pub(super) label: String,
    pub(super) table: String,
    pub(super) schema: TableChange,
    pub(super) service_key: [u8; 16],
    pub(super) service: Vec<u8>,
}

pub(super) fn route(
    changes: &[Change],
    old: &[Object],
    state: &ExtensionRestructureState,
    extension_id: [u8; 16],
    active_names: &DbNames,
    proposed_names: &DbNames,
    extension_schema: &DbSchema,
) -> Result<Vec<Route>> {
    let registry = Uuid::parse_str(&extension_namespace_prefix(extension_id))?;
    let identity_key = registry.to_bytes_le();
    let [(_, identity, 0, 0)] = state
        .services
        .iter()
        .filter(|(key, ..)| key.as_slice() == identity_key)
        .collect::<Vec<_>>()[..]
    else {
        bail!("catalogue field update requires one active extension identity map");
    };
    let identity = IdentityMap::parse(identity)?;
    let context = ObjectDeltaContext::from_catalogue_services(
        registry,
        state
            .services
            .iter()
            .filter(|(_, _, value, kind)| *value == 0 && *kind == 0)
            .map(|(_, data, _, _)| data.as_slice()),
    )?;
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
        anyhow::ensure!(
            identity.contains_adoption(change.adopted, change.base),
            "{} is not routed by the active extension identity map",
            change.label
        );
        let service_key = change.base.to_bytes_le();
        anyhow::ensure!(
            state
                .services
                .iter()
                .all(|(key, ..)| key.as_slice() != service_key),
            "{} already has an object service record",
            change.label
        );
        let table = format!(
            "Reference{}",
            main_names
                .number_of(&change.base.to_string(), "Reference")
                .context("adopted catalogue has no base DBNames entry")?
        );
        let [enumeration] = old
            .iter()
            .filter(|object| object.kind == "Enum" && object.name == change.enumeration)
            .collect::<Vec<_>>()[..]
        else {
            bail!(
                "{} does not reference an existing enumeration of the extension",
                change.label
            );
        };
        anyhow::ensure!(
            !enumeration.adopted()?,
            "adopted enumeration storage has no measured catalogue field route"
        );
        let enum_number = active_names
            .number_of(&enumeration.uuid, "Enum")
            .context("enumeration has no active DBNames entry")?;
        let enum_table = format!("Enum{enum_number}");
        extension_schema.named(&enum_table)?;
        let field_number = proposed_names
            .number_of(&change.field.to_string(), "Fld")
            .context("catalogue field has no allocated DBNames entry")?;
        let before = main_schema.tables()[main_schema
            .position(&table)
            .context("catalogue has no active main schema entry")?]
        .clone();
        let mut after = before.clone();
        let at = TableView::new(&before)?.fields()?.len();
        insert_field(
            &mut after,
            at,
            &FieldEntry::new(
                &format!("Fld{field_number}"),
                false,
                vec![TypeEntry::new("R", 0, 0, &enum_table, 3)],
            ),
        )?;
        let synonyms = change
            .synonyms
            .iter()
            .map(|(language, caption)| (language.as_str(), caption.as_str()))
            .collect::<Vec<_>>();
        let service = context.catalogue_enum_field(&AdoptedCatalogEnumField {
            id: change.field,
            field_number,
            enum_number,
            name: &change.name,
            synonyms: &synonyms,
        })?;
        routes.push(Route {
            label: change.label.clone(),
            table,
            schema: TableChange {
                before: Some(before),
                after,
            },
            service_key,
            service,
        });
    }
    Ok(routes)
}
