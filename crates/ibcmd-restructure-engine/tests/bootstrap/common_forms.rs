use super::*;
use ibcmd_restructure::service_cache::rows;
use ibcmd_restructure_engine::restructure::caches::{help_props::HelpProps, synonyms::Synonyms};

const ORDINARY_AND_MANAGED: &[&str] = &[
    "CovExplanation_Cov",
    "CovIncludeHelpInContents_true",
    "CovLayoutTemplate",
    "CovMobilePermissionMessages",
    "CovTemplate",
    "CovUseStandardCommands_false",
    "CovFormType_Managed",
];

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native/CommonForms"
    ));
    for name in ORDINARY_AND_MANAGED {
        let file = format!("{name}.xml");
        let mut xml = std::fs::read_to_string(public.join(&file)).unwrap();
        if *name == "CovFormType_Managed" {
            xml = xml.replace("<ExtendedPresentation/>", "<ExtendedPresentation><v8:item><v8:lang>ru</v8:lang><v8:content>Managed caption</v8:content></v8:item></ExtendedPresentation>");
        }
        *configuration = String::from_utf8(configuration.clone())
            .unwrap()
            .replace(
                "</ChildObjects>",
                &format!("<CommonForm>{name}</CommonForm></ChildObjects>"),
            )
            .into_bytes();
        files.push((
            source.join("CommonForms").join(file),
            Arc::new(xml.into_bytes()),
        ));
    }
}

fn input(profile: BootstrapProfile, mixed: bool, descriptor_forms: bool) -> BootstrapInput {
    member_source_input(
        profile,
        false,
        mixed.then_some(1),
        mixed,
        MemberSource {
            common_form_descriptors: descriptor_forms,
            own_attributes: mixed,
            ..Default::default()
        },
    )
}

#[test]
fn native_bodyless_common_forms_publish_registry_and_presentation_caches() {
    use ibcmd_restructure::brace::Brace;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        for mixed in [false, true] {
            let source = input(profile, mixed, true);
            let base = plan(&input(profile, mixed, false), &opts).unwrap();
            let actual =
                plan(&source, &opts).expect("native admits bodyless ordinary and managed forms");
            assert_eq!(actual.names.to_text(), base.names.to_text());
            assert_eq!(actual.schema.to_text(), base.schema.to_text());
            assert_eq!(actual.created_tables, base.created_tables);
            let registry = ibcmd_restructure_engine::si::parse(
                &inflate(
                    &actual
                        .params
                        .iter()
                        .find(|row| row.name == rows::REGISTRY)
                        .unwrap()
                        .bytes,
                )
                .unwrap(),
            )
            .unwrap();
            let help = HelpProps::parse(
                &inflate(
                    &actual
                        .params
                        .iter()
                        .find(|row| row.name == rows::HELP_PROPS)
                        .unwrap()
                        .bytes,
                )
                .unwrap(),
            )
            .unwrap();
            let forms = descriptor_names(&source, "CommonForm");
            assert_eq!(forms.len(), 7);
            let mut explanation = None;
            let mut caption = None;
            for id in forms {
                assert!(!source.staged_rows.contains_key(&format!("{id}.0")));
                let record = registry.records.iter().find(|r| r.uuid == id).unwrap();
                let form_type = i64::from(record.name == "CovFormType_Managed");
                let prop = help.entries.iter().find(|r| r.key == id).unwrap();
                assert_eq!(
                    prop.props,
                    vec![(
                        "15".into(),
                        Brace::List(vec![Brace::str("N"), Brace::num(form_type)])
                    )]
                );
                if record.name == "CovExplanation_Cov" {
                    explanation = Some(id.clone());
                }
                if record.name == "CovFormType_Managed" {
                    caption = Some(id);
                }
            }
            let syn = Synonyms::parse(
                &inflate(
                    &actual
                        .params
                        .iter()
                        .find(|row| row.name == rows::SYNONYMS)
                        .unwrap()
                        .bytes,
                )
                .unwrap(),
            )
            .unwrap();
            assert!(syn.sections[0].entries.contains(&(
                caption.unwrap(),
                Synonyms::value(&[("ru".into(), "Managed caption".into())])
            )));
            assert!(syn.sections[7].entries.contains(&(
                explanation.unwrap(),
                Synonyms::value(&[("ru".into(), "Cov".into())])
            )));
        }
    }
}

#[test]
fn retained_common_form_membership_matches_the_complete_registry() {
    use ibcmd_restructure_engine::restructure::bootstrap::{
        BootstrapPlan, ExistingRootRegistryInput, RootLeafService, project_existing_root_registry,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let owned = |common_form_descriptors| {
            member_source_input(
                profile,
                false,
                Some(1),
                true,
                MemberSource {
                    common_form_descriptors,
                    own_attributes: true,
                    owned_forms: true,
                    ..Default::default()
                },
            )
        };
        let typed = |common_form_descriptors| {
            member_source_input(
                profile,
                false,
                None,
                false,
                MemberSource {
                    common_form_descriptors,
                    physical_help_dependencies: true,
                    ..Default::default()
                },
            )
        };
        for (cohort, old, new) in [
            (
                "plain",
                input(profile, false, false),
                input(profile, false, true),
            ),
            (
                "mixed",
                input(profile, true, false),
                input(profile, true, true),
            ),
            ("owned forms", owned(false), owned(true)),
            ("type dependencies", typed(false), typed(true)),
        ] {
            let before = plan(&old, &opts).unwrap();
            let after = plan(&new, &opts).unwrap();
            let registry = |plan: &BootstrapPlan| {
                plan.params
                    .iter()
                    .find(|row| row.name == rows::REGISTRY)
                    .unwrap()
                    .bytes
                    .clone()
            };
            assert_eq!(before.names.to_text(), after.names.to_text());
            assert_eq!(before.schema.to_text(), after.schema.to_text());
            let old_registry = registry(&before);
            let new_registry = registry(&after);
            let forward = project_existing_root_registry(&ExistingRootRegistryInput {
                before: &old.staged_rows,
                effective: &new.staged_rows,
                registry: &old_registry,
                profile,
            })
            .unwrap();
            let forms = descriptor_names(&new, "CommonForm");
            assert_eq!(forms.len(), 7);
            assert_eq!(forward.added.len(), forms.len());
            assert!(forward.removed.is_empty());
            assert!(forward.modified.is_empty());
            for member in &forward.added {
                assert_eq!(member.kind, "CommonForm");
                assert!(forms.contains(&member.uuid));
                let RootLeafService::CommonFormResource { has_body, facts } = &member.service
                else {
                    panic!("Form membership must carry its service facts");
                };
                assert!(!has_body);
                assert_eq!(facts.header.uuid, member.uuid);
                assert_eq!(facts.is_managed, facts.header.name == "CovFormType_Managed");
            }
            assert_eq!(
                inflate(&forward.registry.bytes).unwrap(),
                inflate(&new_registry).unwrap()
            );
            let reverse = project_existing_root_registry(&ExistingRootRegistryInput {
                before: &new.staged_rows,
                effective: &old.staged_rows,
                registry: &new_registry,
                profile,
            })
            .unwrap();
            assert_eq!(reverse.removed, forward.added);
            assert!(reverse.added.is_empty());
            assert!(reverse.modified.is_empty());
            assert_eq!(
                inflate(&reverse.registry.bytes).unwrap(),
                inflate(&old_registry).unwrap()
            );
            let packed = |plan: &BootstrapPlan, key: &str| {
                plan.params
                    .iter()
                    .find(|row| row.name == key)
                    .unwrap()
                    .bytes
                    .clone()
            };
            for (proof, prior, expected) in
                [(&forward, &before, &after), (&reverse, &after, &before)]
            {
                let caches = proof
                    .plan_common_form_caches(
                        &packed(prior, rows::HELP_PROPS),
                        &packed(prior, rows::SYNONYMS),
                    )
                    .unwrap();
                assert_eq!(caches.len(), 2);
                for cache in caches {
                    assert_eq!(
                        inflate(&cache.bytes).unwrap(),
                        inflate(&packed(expected, &cache.name)).unwrap(),
                        "{profile:?}/{cohort}: {}",
                        cache.name
                    );
                }
            }
            let mut invalid =
                HelpProps::parse(&inflate(&packed(&after, rows::HELP_PROPS)).unwrap()).unwrap();
            let at = invalid
                .entries
                .iter()
                .position(|entry| forms.contains(&entry.key))
                .unwrap();
            let duplicate = invalid.entries[at].clone();
            invalid.entries.push(duplicate);
            assert!(
                reverse
                    .plan_common_form_caches(
                        &deflate(&invalid.render()).unwrap(),
                        &packed(&after, rows::SYNONYMS)
                    )
                    .is_err()
            );
            let mut invalid =
                Synonyms::parse(&inflate(&packed(&after, rows::SYNONYMS)).unwrap()).unwrap();
            let section = invalid
                .sections
                .iter_mut()
                .find(|section| section.entries.iter().any(|(id, _)| forms.contains(id)))
                .unwrap();
            let entry = section
                .entries
                .iter()
                .find(|(id, _)| forms.contains(id))
                .unwrap()
                .clone();
            section.entries.push(entry);
            assert!(
                reverse
                    .plan_common_form_caches(
                        &packed(&after, rows::HELP_PROPS),
                        &deflate(&invalid.render()).unwrap()
                    )
                    .is_err()
            );
            // A CommonForm never owns ObjectPresentation. A stale key for
            // either the future or the removed identity must not survive.
            use ibcmd_restructure_engine::restructure::caches::synonyms::PROPERTY_SECTIONS;
            let &(_, other_section) = PROPERTY_SECTIONS
                .iter()
                .find(|(name, _)| *name == "ObjectPresentation")
                .unwrap();
            for (proof, prior) in [(&forward, &before), (&reverse, &after)] {
                let mut stale =
                    Synonyms::parse(&inflate(&packed(prior, rows::SYNONYMS)).unwrap()).unwrap();
                stale.sections[other_section].entries.push((
                    forms.first().unwrap().clone(),
                    Synonyms::value(&[("ru".into(), "Stale".into())]),
                ));
                assert!(
                    proof
                        .plan_common_form_caches(
                            &packed(prior, rows::HELP_PROPS),
                            &deflate(&stale.render()).unwrap(),
                        )
                        .is_err(),
                    "{profile:?}/{cohort}: unbound CommonForm presentation key"
                );
            }
            let mut corrupt = new.clone();
            let member = forward.added.iter().find(|change| {
                matches!(&change.service, RootLeafService::CommonFormResource {facts, ..} if facts.is_managed)
            }).unwrap();
            let (suffix, _) = member.service.optional_body().unwrap();
            corrupt.staged_rows.insert(
                format!("{}.{suffix}", member.uuid),
                deflate(b"not a form bundle").unwrap(),
            );
            regenerate_versions(&mut corrupt);
            assert!(
                project_existing_root_registry(&ExistingRootRegistryInput {
                    before: &old.staged_rows,
                    effective: &corrupt.staged_rows,
                    registry: &old_registry,
                    profile,
                })
                .is_err()
            );
        }
    }
}

#[test]
fn retained_common_form_refuses_an_owned_form_with_wrong_registry_parent_or_class() {
    use ibcmd_restructure::descriptor::owned_forms;
    use ibcmd_restructure_engine::{
        restructure::bootstrap::{ExistingRootRegistryInput, project_existing_root_registry},
        si,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let source = |common_form_descriptors| {
            member_source_input(
                profile,
                false,
                Some(1),
                true,
                MemberSource {
                    common_form_descriptors,
                    owned_forms: true,
                    ..Default::default()
                },
            )
        };
        let old = source(false);
        let new = source(true);
        let bootstrap = plan(&old, &opts).unwrap();
        let registry = bootstrap
            .params
            .iter()
            .find(|row| row.name == rows::REGISTRY)
            .unwrap();
        let raw = inflate(&registry.bytes).unwrap();
        let parsed = si::parse(&raw).unwrap();
        let record_for = |kind: &str| {
            let owner = descriptor_names(&old, kind).remove(0);
            let descriptor = ibcmd_restructure::brace::parse_row_strict(
                &inflate(&old.staged_rows[&owner]).unwrap(),
            )
            .unwrap();
            let id = owned_forms(kind, &descriptor).unwrap().identities.remove(0);
            &parsed.records[parsed.index_of(&id).unwrap()]
        };
        let catalog = record_for("Catalog");
        let document = record_for("Document");
        assert_ne!(catalog.parent, document.parent);
        assert_ne!(catalog.kind, document.kind);
        let text = std::str::from_utf8(&raw).unwrap();
        // Keep the complete preorder and class first-use table intact while
        // swapping just the two declared identities. This is structurally
        // valid as SI, but binds both form identities to the wrong owner.
        let swapped = text
            .replace(&catalog.uuid, "FORM_PLACEHOLDER")
            .replace(&document.uuid, &catalog.uuid)
            .replace("FORM_PLACEHOLDER", &document.uuid);
        let corrupted = deflate(swapped.as_bytes()).unwrap();
        assert!(si::parse(swapped.as_bytes()).is_ok());
        assert!(
            project_existing_root_registry(&ExistingRootRegistryInput {
                before: &old.staged_rows,
                effective: &new.staged_rows,
                registry: &corrupted,
                profile,
            })
            .is_err(),
            "{profile:?}: preorder-valid swapped owned form identities"
        );
        let wrong_classes = text
            .replace(&parsed.classes[catalog.kind], "CLASS_PLACEHOLDER")
            .replace(
                &parsed.classes[document.kind],
                &parsed.classes[catalog.kind],
            )
            .replace("CLASS_PLACEHOLDER", &parsed.classes[document.kind]);
        let corrupted = deflate(wrong_classes.as_bytes()).unwrap();
        assert!(
            project_existing_root_registry(&ExistingRootRegistryInput {
                before: &old.staged_rows,
                effective: &new.staged_rows,
                registry: &corrupted,
                profile,
            })
            .is_err(),
            "{profile:?}: wrong class identity at the original class index"
        );
        let prefix = format!("{},{},{},", document.uuid, document.parent, document.kind);
        assert!(text[document.start..document.end].starts_with(&prefix));
        for (parent, class) in [
            (&catalog.parent, document.kind),
            (&document.parent, catalog.kind),
        ] {
            let invalid = text.replacen(
                &prefix,
                &format!("{},{},{class},", document.uuid, parent),
                1,
            );
            assert_ne!(text, invalid);
            let invalid = deflate(invalid.as_bytes()).unwrap();
            assert!(
                project_existing_root_registry(&ExistingRootRegistryInput {
                    before: &old.staged_rows,
                    effective: &new.staged_rows,
                    registry: &invalid,
                    profile,
                })
                .is_err(),
                "{profile:?}: owned form registry parent/class was not bound"
            );
        }
    }
}

#[test]
fn present_common_form_bodies_and_descriptor_envelopes_are_not_guessed() {
    use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let source = input(profile, false, true);
        let ids = descriptor_names(&source, "CommonForm");
        let owner = |name: &str| {
            ids.iter()
                .find(|id| {
                    String::from_utf8_lossy(&inflate(&source.staged_rows[*id]).unwrap())
                        .contains(&format!("\"{name}\""))
                })
                .unwrap()
                .clone()
        };
        let ordinary = owner("CovTemplate");
        let managed = owner("CovFormType_Managed");
        for (id, expected) in [
            (&ordinary, "ordinary CommonForm body validation"),
            (&managed, "invalid form bundle"),
        ] {
            let mut invalid = source.clone();
            invalid
                .staged_rows
                .insert(format!("{id}.0"), deflate(b"not a form bundle").unwrap());
            regenerate_versions(&mut invalid);
            let error = plan(&invalid, &opts).unwrap_err();
            assert!(format!("{error:#}").contains(expected), "{error:#}");
        }
        let mut invalid = source.clone();
        let mut tree =
            parse_row_strict(&inflate(&invalid.staged_rows[&ordinary]).unwrap()).unwrap();
        let Brace::List(fields) = &mut tree else {
            panic!("metadata descriptor is not a list")
        };
        fields.push(Brace::num(123));
        invalid
            .staged_rows
            .insert(ordinary, deflate(&serialize_row(&tree)).unwrap());
        assert!(plan(&invalid, &opts).is_err());
    }
}

#[test]
fn geographical_schema_field_preserves_the_native_managed_form_bundle() {
    use ibcmd_form_body::{
        DcsTypeIndex, FormBodyContainer, InformationRegisterMasterDimensionIndex,
        form_body::{FormParseContext, extract_form_body_xml_from_body_timed},
        layout_8_5_1::down_convert_form_body_8_5_1,
        parse_form_body_plain,
    };
    use ibcmd_form_writer::form::xml_2_21_writer::apply_form_facts_8_5_1;

    let xml = std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
        "../../tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native/\
         CommonForms/CovHybridGeographicalSchema/Ext/Form.xml",
    ))
    .unwrap();
    // The same native field participates in any managed-form descriptor.
    let mut source = input(BootstrapProfile::Platform85, false, true);
    let opts = BootstrapOptions {
        profile: BootstrapProfile::Platform85,
        ..options()
    };
    let baseline = plan(&source, &opts).unwrap();
    let bodyless = source.staged_rows.clone();
    let owner = descriptor_names(&source, "CommonForm")
        .into_iter()
        .find(|id| {
            String::from_utf8_lossy(&inflate(&source.staged_rows[id]).unwrap())
                .contains("\"CovFormType_Managed\"")
        })
        .unwrap();
    let name = format!("{owner}.0");
    let packed =
        ibcmd_form_writer::pack_native_form_body_blob_through(&xml, None, None, None).unwrap();
    let written_body = inflate(&packed.blob).unwrap();
    let written_text = std::str::from_utf8(&written_body).unwrap();
    // Native Coverage stores the omitted embedded services as anonymous
    // identities and the generated action panel with the English suffix.
    // Reconstruct these three measured wire differences in test data only:
    // no actual native body is kept in the repository. The frozen digest
    // below independently proves the reconstruction is the exact native row.
    let native_text = written_text
        .replace(
            "{2,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,8,\"ProbeContextMenu\"",
            "{0},0,0,0,8,\"ProbeContextMenu\"",
        )
        .replace(
            "{3,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,0,\"ProbeExtendedTooltip\"",
            "{0},0,0,0,0,\"ProbeExtendedTooltip\"",
        )
        .replace(
            "ProbeПанельДействийВыделенныхСтрок",
            "ProbeSelectedRowsActionsPanel",
        );
    assert_eq!(
        format!("{:x}", Sha256::digest(native_text.as_bytes())),
        "163511d363472b6a1d216e8331015a07c02ad6076a34a924cf729e29e7414c67"
    );

    fn geographical_item(document: &str) -> Vec<&str> {
        let start = document
            .find("<GeographicalSchemaField name=\"Probe\" id=\"1\">")
            .unwrap();
        let closing = "</GeographicalSchemaField>";
        let end = document[start..].find(closing).unwrap() + start + closing.len();
        document[start..end].lines().map(str::trim).collect()
    }
    let expected_item = geographical_item(std::str::from_utf8(&xml).unwrap());
    let refs = BTreeMap::new();
    for (body, text) in [
        (packed.blob, written_text),
        (
            deflate(native_text.as_bytes()).unwrap(),
            native_text.as_str(),
        ),
    ] {
        source.staged_rows.insert(name.clone(), body);
        regenerate_versions(&mut source);
        let staged = source.staged_rows.clone();
        let result = plan(&source, &opts).expect("native geographical field must be admitted");
        assert!(result.asset_rows.contains(&name));
        assert_eq!(source.staged_rows, staged);
        assert_eq!(result.schema, baseline.schema);
        assert_eq!(result.names, baseline.names);
        let registry = &baseline
            .params
            .iter()
            .find(|row| row.name == rows::REGISTRY)
            .unwrap()
            .bytes;
        use ibcmd_restructure_engine::restructure::bootstrap::{
            ExistingRootRegistryInput, RootLeafService, project_existing_root_registry,
        };
        for (before, effective, had_body) in [
            (&bodyless, &source.staged_rows, false),
            (&source.staged_rows, &bodyless, true),
        ] {
            let proof = project_existing_root_registry(&ExistingRootRegistryInput {
                before,
                effective,
                registry,
                profile: BootstrapProfile::Platform85,
            })
            .unwrap();
            assert!(proof.added.is_empty() && proof.removed.is_empty());
            assert_eq!(proof.modified.len(), 1);
            let change = &proof.modified[0];
            assert_eq!(change.before.uuid, owner);
            assert!(
                change.body_changed
                    && !change.descriptor_changed
                    && !change.registry_header_changed
            );
            assert!(
                matches!(change.before.service, RootLeafService::CommonFormResource { has_body, .. } if has_body == had_body)
            );
            assert!(
                matches!(change.after.service, RootLeafService::CommonFormResource { has_body, .. } if has_body != had_body)
            );
            assert_eq!(proof.registry.bytes, *registry);
        }
        for row in result.params.iter().filter(|row| row.name.ends_with(".si")) {
            let old = baseline
                .params
                .iter()
                .find(|old| old.name == row.name)
                .unwrap();
            assert_eq!(inflate(&row.bytes).unwrap(), inflate(&old.bytes).unwrap());
        }
        let parsed = parse_form_body_plain(text).unwrap();
        let (classic, facts) = down_convert_form_body_8_5_1(&parsed).unwrap();
        let classic_xml = extract_form_body_xml_from_body_timed(
            &classic,
            &FormParseContext::new(
                &refs,
                &std::collections::BTreeSet::new(),
                &DcsTypeIndex::new(),
                &refs,
                &Arc::new(BTreeMap::new()),
                &BTreeMap::new(),
                &Arc::new(InformationRegisterMasterDimensionIndex::new()),
                None,
                None,
            ),
            None,
        )
        .unwrap();
        let (written, assets) =
            apply_form_facts_8_5_1(classic_xml, &facts, &refs, None, false).unwrap();
        assert!(assets.is_empty());
        assert_eq!(
            geographical_item(&written),
            expected_item,
            "default field values and generated XML service identities must match native"
        );

        // An unexplained non-default option is not admitted just because the
        // form record has a known class and bag revision.
        let wrong = text.replace("{2,50,10,1,1,0,", "{2,51,10,1,1,0,");
        assert_ne!(wrong, text);
        assert!(FormBodyContainer::parse_complete(&wrong, &refs).is_err());
    }
}
