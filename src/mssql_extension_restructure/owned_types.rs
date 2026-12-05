//! Add catalogue types to retained extension aliases whose storage is already wide enough.

use super::*;
use crate::mssql_dump::extension::ResolvedIndexes;
use crate::restructure::schema::TypeEntry;

const CURRENT_CONFIG: &str = "http://v8.1c.ru/8.1/data/enterprise/current-config";
const XML_SCHEMA: &str = "http://www.w3.org/2001/XMLSchema";

#[derive(Clone, Debug, PartialEq, Eq)]
enum Member {
    Named(String),
    External(Uuid),
}

impl Member {
    fn from_element(element: &Element) -> Result<Self> {
        anyhow::ensure!(
            element.children.is_empty() && element.attrs.is_empty(),
            "unsupported member of an extension-owned defined type"
        );
        let value = element.text.trim();
        match element.name.as_str() {
            "Type" if element.type_name_namespace.as_deref() == Some(CURRENT_CONFIG) => {
                let (_, name) = value.split_once(':').context("unqualified type member")?;
                Ok(Self::Named(format!("cfg:{name}")))
            }
            "TypeId" => {
                let id = Uuid::parse_str(value).context("invalid external type member")?;
                anyhow::ensure!(!id.is_nil(), "external type member is nil");
                Ok(Self::External(id))
            }
            _ => bail!("expected a configuration type member"),
        }
    }

    fn name<'a>(&'a self, indexes: &'a ResolvedIndexes) -> Option<&'a str> {
        match self {
            Self::Named(name) => Some(name),
            Self::External(id) => indexes.type_index.get(&id.to_string()).map(String::as_str),
        }
    }
}

fn same_member(left: &Element, right: &Element) -> bool {
    left.type_name_namespace == right.type_name_namespace && equal(left, right)
}

pub(super) struct Change {
    owner: Uuid,
    generated: Uuid,
    name: String,
    added: Member,
    retained: Vec<Member>,
    date_qualified: bool,
    plain_members: bool,
    pub(super) path: String,
}

pub(super) fn classify(before: &Element, after: &Element, path: &str) -> Result<Change> {
    let props = |element: &Element| {
        element
            .child("Properties")
            .map(|props| without(props, &["Type"]))
    };
    let before_props = props(before).context("defined type has no properties")?;
    let after_props = props(after).context("defined type has no properties")?;
    anyhow::ensure!(
        before.name == "DefinedType"
            && after.name == before.name
            && ![&before_props, &after_props].iter().any(|p| {
                p.child_text("ObjectBelonging")
                    .is_some_and(|value| value != "Own")
                    || p.child("ExtendedConfigurationObject").is_some()
            })
            && equal(
                &without(before, &["Properties"]),
                &without(after, &["Properties"])
            )
            && equal(&before_props, &after_props),
        "retained extension-owned defined type changes its identity or non-type properties"
    );
    let owner = Uuid::parse_str(&id(before)?)?;
    let (_, generated) = defined_type_generated_descriptor(before)?;
    anyhow::ensure!(!owner.is_nil(), "defined type owner is nil");
    let before = before
        .path(&["Properties", "Type"])
        .context("old type is missing")?;
    let after = after
        .path(&["Properties", "Type"])
        .context("new type is missing")?;
    anyhow::ensure!(
        before.attrs.is_empty()
            && equal(
                &without(before, &["Type", "TypeId"]),
                &without(after, &["Type", "TypeId"])
            )
            && after.children.len() == before.children.len() + 1,
        "defined-type update must add one member and retain its qualifiers"
    );
    let position = before
        .children
        .iter()
        .zip(&after.children)
        .position(|(old, new)| !same_member(old, new))
        .unwrap_or(before.children.len());
    let added = Member::from_element(&after.children[position])?;
    anyhow::ensure!(
        before.children[position..]
            .iter()
            .zip(&after.children[position + 1..])
            .all(|(old, new)| same_member(old, new)),
        "defined-type update changes the order or identity of a retained member"
    );
    let retained = before
        .children
        .iter()
        .filter(|member| {
            member.name == "TypeId" || member.type_name_namespace.as_deref() == Some(CURRENT_CONFIG)
        })
        .map(Member::from_element)
        .collect::<Result<Vec<_>>>()?;
    anyhow::ensure!(!retained.contains(&added), "defined type repeats a member");
    let date_qualified = before.children.iter().any(|member| {
        member.name == "Type"
            && member.type_name_namespace.as_deref() == Some(XML_SCHEMA)
            && member.text.trim().ends_with(":dateTime")
    }) && before
        .path(&["DateQualifiers", "DateFractions"])
        .is_some_and(|leaf| leaf.text.trim() == "Date");
    let plain_members = before.children.len() == retained.len();
    let name = before_props
        .child_text("Name")
        .context("defined type has no name")?
        .to_owned();
    Ok(Change {
        owner,
        generated,
        name,
        added,
        retained,
        date_qualified,
        plain_members,
        path: path.to_owned(),
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Role {
    StoredReference,
    EventObject,
}

fn resolve(change: &Change, indexes: &ResolvedIndexes) -> Result<(Uuid, Role)> {
    anyhow::ensure!(
        !indexes.object_refs.contains_key(&change.owner.to_string())
            && !indexes
                .type_index
                .contains_key(&change.generated.to_string()),
        "extension-owned defined type collides with the main configuration"
    );
    let member = change
        .added
        .name(indexes)
        .context("external type ID was not resolved in the main configuration")?;
    let (catalogue, role) = if let Some(name) = member.strip_prefix("cfg:CatalogRef.") {
        (name, Role::StoredReference)
    } else if let Some(name) = member.strip_prefix("cfg:CatalogObject.") {
        (name, Role::EventObject)
    } else {
        bail!("only base catalogue reference or object types can extend a retained owned type");
    };
    anyhow::ensure!(
        indexes
            .type_index
            .values()
            .filter(|name| name.as_str() == member)
            .count()
            == 1,
        "expected one generated identity for base catalogue member {member}"
    );
    anyhow::ensure!(
        !change
            .retained
            .iter()
            .any(|old| old.name(indexes) == Some(member)),
        "added type duplicates a retained catalogue member"
    );
    let qualified = format!("Catalog.{catalogue}");
    let mut ids = indexes
        .object_refs
        .iter()
        .filter(|(_, name)| name.as_str() == qualified);
    let (id, _) = ids.next().context("base catalogue identity is absent")?;
    anyhow::ensure!(ids.next().is_none(), "base catalogue identity is ambiguous");
    let id = Uuid::parse_str(id)?;
    anyhow::ensure!(!id.is_nil(), "base catalogue identity is nil");
    Ok((id, role))
}

fn exact_alias(node: &Element, alias: &str) -> bool {
    let [member] = node.children.as_slice() else {
        return false;
    };
    node.attrs.is_empty()
        && node.text.trim().is_empty()
        && member.name == "TypeSet"
        && member.children.is_empty()
        && member.attrs.is_empty()
        && member.type_name_namespace.as_deref() == Some(CURRENT_CONFIG)
        && member
            .text
            .trim()
            .split_once(':')
            .is_some_and(|(_, name)| name == alias)
}

fn storage_field(schema: &DbSchema, table: &str, field: &str) -> Result<()> {
    let table = schema.named(table)?;
    let fields = table.fields()?;
    let mut matches = fields.iter().filter(|candidate| candidate.name == field);
    let declaration = matches
        .next()
        .context("dependent dimension is absent from extension schema")?;
    anyhow::ensure!(
        matches.next().is_none()
            && !declaration.nullable
            && declaration.types
                == [
                    TypeEntry::new("E", 0, 0, "", 0),
                    TypeEntry::new("T", 0, 0, "", 0),
                    TypeEntry::new("R", 0, 0, "", 4)
                ]
            && table
                .indexes()?
                .iter()
                .any(|index| index.unique && index.fields.iter().any(|name| name == field)),
        "{}/{field} is outside the measured date-and-untyped-reference dimension layout",
        table.name()
    );
    Ok(())
}

fn live_check(sql: &mut String, table: u64, field: u64) {
    let object = format!("dbo._InfoRg{table}X1");
    let name = format!("_Fld{field}");
    writeln!(sql, "IF (SELECT COUNT(*) FROM sys.columns c JOIN sys.types t ON t.user_type_id=c.user_type_id \
        WHERE c.object_id=OBJECT_ID(N'{object}',N'U') AND c.is_nullable=0 AND c.is_computed=0 AND ((t.name=N'binary' AND \
        ((c.name=N'{name}_TYPE' AND c.max_length=1) OR (c.name=N'{name}_RTRef' AND c.max_length=4) OR (c.name=N'{name}_RRRef' AND c.max_length=16))) OR \
        (c.name=N'{name}_T' AND t.name=N'datetime2' AND c.scale=0)))<>4 THROW 57504,N'Unexpected physical owned-type dimension {object}.{name}',1;").unwrap();
}

pub(super) struct Proof {
    pub(super) metadata_fingerprint: Vec<u8>,
    pub(super) other_extensions: Vec<ExtensionRegistrySnapshot>,
    pub(super) preflight: String,
}

pub(super) struct ProofInput<'a> {
    pub(super) changes: &'a [Change],
    pub(super) source: &'a Path,
    pub(super) proposed_source: &'a Path,
    pub(super) active: &'a StorageImage,
    pub(super) proposed: &'a StorageImage,
    pub(super) objects: &'a [Object],
    pub(super) state: &'a ExtensionRestructureState,
    pub(super) extension_id: [u8; 16],
    pub(super) version: crate::cli::InfobaseConfigSourceVersion,
}

pub(super) fn read_proof(sql: &SqlExec, database: &str, input: ProofInput<'_>) -> Result<Proof> {
    let metadata_fingerprint = main_metadata_fingerprint(sql, database)?;
    let index = crate::mssql_dump::extension::base_index_provider(sql, database, input.version)()
        .context("cannot resolve the main configuration of an extension-owned type")?;
    let base_names = DbNames::parse_row(&param(input.state, "DBNames")?.data)?;
    let target_names = format!(
        "DBNames-Ext-{}",
        extension_namespace_prefix(input.extension_id)
    );
    let names = DbNames::parse_row(&param(input.state, &target_names)?.data)?;
    let schema = |id| -> Result<DbSchema> {
        DbSchema::parse(
            &input
                .state
                .schemas
                .iter()
                .find(|schema| schema.id == id)
                .context("active schema row is absent")?
                .current,
        )
    };
    let base_schema = schema(0)?;
    let extension_schema = schema(1)?;
    let mut preflight = String::new();
    let mut references = Vec::new();
    let mut identities = BTreeSet::new();

    for change in input.changes {
        let (catalogue, role) = resolve(change, &index)?;
        let table = base_names
            .number_of(&catalogue.to_string(), "Reference")
            .context("base catalogue storage mapping is absent")?;
        anyhow::ensure!(
            base_schema.position(&format!("Reference{table}")).is_some(),
            "base catalogue storage is not in the active schema"
        );
        writeln!(preflight, "IF OBJECT_ID(N'dbo._Reference{table}',N'U') IS NULL THROW 57504,N'Missing base catalogue table for owned type',1;").unwrap();
        anyhow::ensure!(
            identities.insert(change.owner) && identities.insert(change.generated),
            "edited aliases repeat a descriptor or generated type identity"
        );
        let alias = format!("DefinedType.{}", change.name);
        let dependencies = match role {
            Role::StoredReference => stored_dependencies(
                change,
                &alias,
                &input,
                &names,
                &extension_schema,
                &mut preflight,
            )?,
            Role::EventObject => {
                anyhow::ensure!(
                    change.plain_members
                        && !change.retained.is_empty()
                        && change
                            .retained
                            .iter()
                            .all(|member| member.name(&index).is_some_and(|name| {
                                name.starts_with("cfg:CatalogObject.")
                                    || name.starts_with("cfg:DocumentObject.")
                            })),
                    "retained subscription type contains an unmodeled member"
                );
                event_dependencies(input.source, &alias)?
            }
        };
        anyhow::ensure!(
            !dependencies.is_empty(),
            "the owned type has no modeled retained dependencies"
        );
        let scoped_ids = std::iter::once(change.owner)
            .chain(std::iter::once(change.generated))
            .chain(dependencies.iter().copied())
            .map(|id| id.to_bytes_le())
            .collect::<Vec<_>>();
        anyhow::ensure!(
            input
                .state
                .services
                .iter()
                .all(|(key, ..)| { scoped_ids.iter().all(|id| key.as_slice() != id) }),
            "the owned type or its dependencies already have extension service routing"
        );
        let listed = subsystem_memberships(input.source, &alias)?;
        let root = configuration_membership(input.source, &change.name)?;
        anyhow::ensure!(
            root == configuration_membership(input.proposed_source, &change.name)?,
            "owned defined type changed its configuration membership"
        );
        check_dependencies(
            change,
            &dependencies,
            &listed,
            root,
            input.active,
            input.proposed,
        )?;
        references.extend([change.owner.to_string(), change.generated.to_string()]);
    }

    let other_extensions =
        check_other_extensions_for(sql, database, input.extension_id, &references)?;
    anyhow::ensure!(
        main_metadata_fingerprint(sql, database)? == metadata_fingerprint,
        "main metadata changed while proving the owned-type update"
    );
    Ok(Proof {
        metadata_fingerprint,
        other_extensions,
        preflight,
    })
}

fn stored_dependencies(
    change: &Change,
    alias: &str,
    input: &ProofInput<'_>,
    names: &DbNames,
    extension_schema: &DbSchema,
    preflight: &mut String,
) -> Result<BTreeSet<Uuid>> {
    anyhow::ensure!(
        change.date_qualified,
        "stored type has no retained date value"
    );
    let mut dependencies = BTreeSet::new();
    for object in input
        .objects
        .iter()
        .filter(|object| object.kind == "InformationRegister")
    {
        let fields = object.fields();
        let matched = fields
            .iter()
            .filter(|field| {
                field
                    .path(&["Properties", "Type"])
                    .is_some_and(|node| exact_alias(node, alias))
            })
            .collect::<Vec<_>>();
        let dimension = match matched.as_slice() {
            [] => continue,
            [dimension] if dimension.name == "Dimension" && !object.adopted()? => *dimension,
            _ => bail!("the owned type must be the sole type of one owned dimension per register"),
        };
        let table = names
            .number_of(&object.uuid, "InfoRg")
            .context("dependent register has no extension table")?;
        let field = names
            .number_of(&id(dimension)?, "Fld")
            .context("dependent dimension has no extension field")?;
        storage_field(
            extension_schema,
            &format!("InfoRg{table}"),
            &format!("Fld{field}"),
        )?;
        live_check(preflight, table, field);
        anyhow::ensure!(
            dependencies.insert(Uuid::parse_str(&object.uuid)?),
            "duplicate dependent register identity"
        );
    }
    Ok(dependencies)
}

fn event_dependencies(root: &Path, alias: &str) -> Result<BTreeSet<Uuid>> {
    let doc = MetadataXml::parse(&std::fs::read(root.join("Configuration.xml"))?)?;
    let children = doc
        .object()?
        .child("ChildObjects")
        .context("missing configuration children")?;
    let mut dependencies = BTreeSet::new();
    for name in children.children_named("EventSubscription") {
        let path = root
            .join("EventSubscriptions")
            .join(format!("{}.xml", name.text.trim()));
        let doc = MetadataXml::parse(&std::fs::read(path)?)?;
        let owner = doc.object()?;
        let props = owner
            .child("Properties")
            .context("event subscription has no properties")?;
        if !props
            .child("Source")
            .is_some_and(|node| exact_alias(node, alias))
        {
            continue;
        }
        anyhow::ensure!(
            props.child_text("Event") == Some("OnWrite")
                && props
                    .child_text("Handler")
                    .is_some_and(|handler| handler.starts_with("CommonModule.")),
            "unmodeled event subscription for an extension-owned type"
        );
        anyhow::ensure!(
            dependencies.insert(Uuid::parse_str(&id(owner)?)?),
            "duplicate dependent subscription identity"
        );
    }
    Ok(dependencies)
}

fn subsystem_memberships(root: &Path, alias: &str) -> Result<BTreeSet<Uuid>> {
    let mut memberships = BTreeSet::new();
    for path in crate::load::relative_files(root)?
        .into_iter()
        .filter(|path| {
            path.starts_with("Subsystems/") && path.ends_with(".xml") && !path.contains("/Ext/")
        })
    {
        let doc = MetadataXml::parse(&std::fs::read(root.join(path))?)?;
        let owner = doc.object()?;
        if owner.name != "Subsystem" {
            continue;
        }
        let Some(content) = owner.path(&["Properties", "Content"]) else {
            continue;
        };
        let items: Vec<_> = content
            .children
            .iter()
            .filter(|item| item.text.trim() == alias)
            .collect();
        if items.is_empty() {
            continue;
        }
        anyhow::ensure!(
            matches!(items.as_slice(), [item] if item.name == "Item"
            && item.children.is_empty() && item.attr("type") == Some("xr:MDObjectRef")),
            "unmodeled structural reference to an owned type in a subsystem"
        );
        anyhow::ensure!(
            memberships.insert(Uuid::parse_str(&id(owner)?)?),
            "duplicate subsystem identity"
        );
    }
    Ok(memberships)
}

fn configuration_membership(root: &Path, name: &str) -> Result<Uuid> {
    let doc = MetadataXml::parse(&std::fs::read(root.join("Configuration.xml"))?)?;
    let configuration = doc.object()?;
    let children = configuration
        .child("ChildObjects")
        .context("missing configuration children")?;
    anyhow::ensure!(
        configuration.name == "Configuration"
            && children
                .children_named("DefinedType")
                .filter(|item| item.text.trim() == name)
                .count()
                == 1,
        "owned type lacks an unambiguous configuration membership"
    );
    Ok(Uuid::parse_str(&id(configuration)?)?)
}

fn check_dependencies(
    change: &Change,
    dependencies: &BTreeSet<Uuid>,
    subsystem_ids: &BTreeSet<Uuid>,
    configuration: Uuid,
    active: &StorageImage,
    proposed: &StorageImage,
) -> Result<()> {
    let owner = change.owner.to_string();
    let generated = change.generated.to_string();
    let active = bytes(active);
    let proposed = bytes(proposed);
    let uses = dependencies
        .iter()
        .map(|id| (*id, &generated, &owner))
        .chain(subsystem_ids.iter().map(|id| (*id, &owner, &generated)))
        .chain(std::iter::once((configuration, &owner, &generated)));
    for (dependency, seen, forbidden) in uses {
        let key = dependency.to_string();
        let before = active
            .get(&key)
            .context("dependent active descriptor is missing")?;
        let after = proposed
            .get(&key)
            .context("dependent proposed descriptor is missing")?;
        // The configuration root may also carry the version update that the root gate validates.
        anyhow::ensure!(
            dependency == configuration || after == before,
            "dependent descriptor {key} changed during type expansion"
        );
        for descriptor in [before, after] {
            let contents = String::from_utf8(inflate(descriptor)?)?.to_ascii_lowercase();
            anyhow::ensure!(
                contents.matches(seen).count() == 1 && !contents.contains(forbidden),
                "dependent descriptor {key} has unexpected uses of the owned type"
            );
        }
    }
    let exempt = std::iter::once(change.owner)
        .chain(std::iter::once(configuration))
        .chain(dependencies.iter().copied())
        .chain(subsystem_ids.iter().copied())
        .collect::<Vec<_>>();
    let references = [owner, generated];
    for (label, image) in [
        ("active selected extension", &active),
        ("proposed selected extension", &proposed),
    ] {
        reject_unmodeled_type_uses(
            label,
            image
                .iter()
                .map(|(name, data)| (name.as_str(), data.as_slice())),
            &references,
            &exempt,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_symbol_and_external_id_to_the_same_base_catalogue() {
        let catalogue = Uuid::from_u128(1);
        let member = Uuid::from_u128(2);
        let mut index = ResolvedIndexes {
            type_index: BTreeMap::from([(member.to_string(), "cfg:CatalogRef.Purpose".into())]),
            object_refs: BTreeMap::from([(catalogue.to_string(), "Catalog.Purpose".into())]),
            ..Default::default()
        };
        let mut change = Change {
            owner: Uuid::from_u128(3),
            generated: Uuid::from_u128(4),
            name: "StoredValue".into(),
            added: Member::External(member),
            retained: vec![],
            date_qualified: true,
            plain_members: false,
            path: "DefinedTypes/StoredValue.xml".into(),
        };
        assert_eq!(
            resolve(&change, &index).unwrap(),
            (catalogue, Role::StoredReference)
        );
        change.added = Member::Named("cfg:CatalogRef.Purpose".into());
        assert_eq!(
            resolve(&change, &index).unwrap(),
            (catalogue, Role::StoredReference)
        );
        change.retained.push(Member::External(member));
        assert!(resolve(&change, &index).is_err());
        change.retained.clear();
        index.type_index.insert(
            Uuid::from_u128(5).to_string(),
            "cfg:CatalogRef.Purpose".into(),
        );
        assert!(resolve(&change, &index).is_err());
    }

    #[test]
    fn only_an_untyped_reference_dimension_reuses_the_existing_table() {
        let table = r#"{"InfoRg7","N",7,"",{1,{"Fld3",0,{3,{"E",0,0,"",0},{"T",0,0,"",0},{"R",0,0,"",4}},"",0}},{0},{1,{"ByDims",1,{1,"Fld3"},1,0,0,{0},0,0}},1,"S",{0},{0},"",0,0}"#;
        let schema = |text: &str| DbSchema::from_tables(vec![parse_row(text.as_bytes()).unwrap()]);
        storage_field(&schema(table), "InfoRg7", "Fld3").unwrap();
        for invalid in [
            table.replace(r#"{"R",0,0,"",4}"#, r#"{"R",0,0,"Reference11",3}"#),
            table.replace(r#"{"ByDims",1"#, r#"{"ByDims",0"#),
            table.replace(r#"{"Fld3",0"#, r#"{"Fld3",1"#),
        ] {
            assert!(storage_field(&schema(&invalid), "InfoRg7", "Fld3").is_err());
        }
    }

    #[test]
    fn lists_only_explicit_subsystem_references_to_an_owned_type() {
        let scratch = Scratch::new().unwrap();
        let id = Uuid::from_u128(6);
        let root = scratch.0.join("Subsystems");
        std::fs::create_dir(&root).unwrap();
        let path = root.join("Main.xml");
        let subsystem = |kind: &str| {
            format!(
                r#"<MetaDataObject xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable"><Subsystem uuid="{id}"><Properties><Content><xr:Item xsi:type="xr:{kind}">DefinedType.StoredValue</xr:Item></Content></Properties></Subsystem></MetaDataObject>"#
            )
        };
        std::fs::write(&path, subsystem("MDObjectRef")).unwrap();
        assert_eq!(
            subsystem_memberships(&scratch.0, "DefinedType.StoredValue").unwrap(),
            BTreeSet::from([id])
        );
        assert!(
            subsystem_memberships(&scratch.0, "DefinedType.Other")
                .unwrap()
                .is_empty()
        );
        std::fs::write(path, subsystem("Other")).unwrap();
        assert!(subsystem_memberships(&scratch.0, "DefinedType.StoredValue").is_err());
    }
}
