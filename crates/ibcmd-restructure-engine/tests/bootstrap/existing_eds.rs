use super::*;
use ibcmd_restructure::service_cache::{DB_NAMES, rows};
use ibcmd_restructure_engine::restructure::bootstrap::{
    ExistingEdsCacheInput, project_existing_eds_fields,
};
use ibcmd_restructure_engine::restructure::caches::xdto_types::XdtoModel;
use ibcmd_restructure_engine::restructure::names::DbNames;
use ibcmd_restructure_engine::si;
use std::collections::BTreeSet;

const OWNER: &str = "35f0f3eb-6bc6-455e-8200-2a8c1664122b";
const TABLE: &str = "87f7ae12-3120-4257-92a1-11beacd7b790";
const FIELD: &str = "deed0000-0000-4000-8000-000000000001";

fn source(profile: BootstrapProfile, extra: bool) -> BootstrapInput {
    member_source_input(
        profile,
        false,
        None,
        false,
        MemberSource {
            generated_type_standalone: Some(if extra {
                "ExternalDataSourceNestedExtraField"
            } else {
                "ExternalDataSourceNested"
            }),
            ..Default::default()
        },
    )
}

#[test]
fn existing_eds_trailing_field_removal_restores_initial_service_projection() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let initial = source(profile, false);
        let expanded = source(profile, true);
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        // Both expected states come from the independent initial compiler,
        // not a round-trip through the existing-field transition under test.
        let original = plan(&initial, &options).unwrap();
        let published = plan(&expanded, &options).unwrap();
        let params = published
            .params
            .into_iter()
            .map(|r| (r.name, r.bytes))
            .collect::<BTreeMap<_, _>>();
        let files = published
            .files
            .into_iter()
            .map(|r| (r.name, r.bytes))
            .collect::<BTreeMap<_, _>>();
        let owners = BTreeSet::from([OWNER.to_owned()]);
        let input = ExistingEdsCacheInput {
            before: &expanded.staged_rows,
            effective: &initial.staged_rows,
            params: &params,
            files: &files,
            owners: &owners,
            profile,
        };
        let result = project_existing_eds_fields(&input).unwrap();
        assert!(result.added_fields.is_empty());
        assert_eq!(
            result.removed_fields,
            BTreeMap::from([(TABLE.to_owned(), vec![FIELD.to_owned()])])
        );
        let original_params = original
            .params
            .into_iter()
            .map(|r| (r.name, r.bytes))
            .collect::<BTreeMap<_, _>>();
        let updates = result
            .params
            .into_iter()
            .map(|r| (r.name, r.bytes))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            updates.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            BTreeSet::from([rows::REGISTRY, rows::XDTO])
        );
        for name in [rows::REGISTRY, rows::XDTO] {
            assert_eq!(
                inflate(&updates[name]).unwrap(),
                inflate(&original_params[name]).unwrap(),
                "{profile:?}: {name}"
            );
        }
        let original_owner = original
            .files
            .into_iter()
            .find(|r| r.name.contains(OWNER))
            .unwrap();
        assert_eq!(
            result.owner_states[OWNER].after,
            inflate(&original_owner.bytes).unwrap()
        );
        // An otherwise valid expanded source with a stale retained reference
        // to the removed identity cannot receive the inverse projection.
        let mut referenced = initial.staged_rows.clone();
        referenced.insert(
            "deed0000-0000-4000-8000-000000000099".into(),
            deflate(format!("{{\"{FIELD}\"}}").as_bytes()).unwrap(),
        );
        let error = project_existing_eds_fields(&ExistingEdsCacheInput {
            effective: &referenced,
            ..input
        })
        .unwrap_err();
        assert!(
            error.to_string().contains("references removed EDS Field"),
            "{error:#}"
        );
    }
}

#[test]
fn existing_eds_table_field_transition_is_source_bound() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let before = source(profile, false);
        let after = source(profile, true);
        let original = plan(
            &before,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let params = original
            .params
            .into_iter()
            .map(|r| (r.name, r.bytes))
            .collect::<BTreeMap<_, _>>();
        let files = original
            .files
            .into_iter()
            .map(|r| (r.name, r.bytes))
            .collect::<BTreeMap<_, _>>();
        let owners = BTreeSet::from([OWNER.to_owned()]);
        let input = ExistingEdsCacheInput {
            before: &before.staged_rows,
            effective: &after.staged_rows,
            params: &params,
            files: &files,
            owners: &owners,
            profile,
        };
        let result = project_existing_eds_fields(&input).unwrap();
        assert_eq!(
            result.added_fields,
            BTreeMap::from([(TABLE.to_owned(), vec![FIELD.to_owned()])])
        );
        let updates = result
            .params
            .into_iter()
            .map(|r| (r.name, inflate(&r.bytes).unwrap()))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            updates.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            BTreeSet::from([rows::REGISTRY, rows::XDTO])
        );
        let old_registry = inflate(&params[rows::REGISTRY]).unwrap();
        let old = si::parse(&old_registry).unwrap();
        let now = si::parse(&updates[rows::REGISTRY]).unwrap();
        assert_eq!(now.classes, old.classes);
        assert_eq!(now.records.len(), old.records.len() + 1);
        let idx = now.index_of(FIELD).unwrap();
        assert_eq!(now.records[idx].parent, TABLE);
        assert_eq!(now.records[idx].name, "ДополнительноеПоле");
        assert_eq!(
            now.records[idx - 1].uuid,
            "63ec6041-a6b3-40b5-88d9-ba4a95747bbb"
        );
        let old_xdto = XdtoModel::parse(&inflate(&params[rows::XDTO]).unwrap()).unwrap();
        let new_xdto = XdtoModel::parse(&updates[rows::XDTO]).unwrap();
        let needle = "\t\t\t<property name=\"Поле1\" nillable=\"true\"/>\r\n";
        let at = old_xdto.xml.find(needle).unwrap() + needle.len();
        let mut expected = old_xdto.xml.clone();
        expected.insert_str(
            at,
            "\t\t\t<property name=\"ДополнительноеПоле\" nillable=\"true\"/>\r\n",
        );
        assert_eq!(new_xdto.xml, expected);
        let state = &result.owner_states[OWNER];
        assert_eq!(
            state.before,
            inflate(
                files
                    .iter()
                    .find(|(name, _)| name.contains(OWNER))
                    .unwrap()
                    .1
            )
            .unwrap()
        );
        let owner_text = std::str::from_utf8(&state.after).unwrap();
        assert!(owner_text.contains("_ДополнительноеПоле"));
        assert!(owner_text.contains("ExtraSource"));
        assert_ne!(state.before, state.after);
        // Hidden DimensionTable identities can be reissued with no service
        // impact. A separately compiled equivalent source is not an append.
        let recompiled = source(profile, false);
        let noop = project_existing_eds_fields(&ExistingEdsCacheInput {
            effective: &recompiled.staged_rows,
            ..input
        })
        .unwrap();
        assert!(noop.params.is_empty() && noop.added_fields.is_empty());
        assert_eq!(
            noop.owner_states[OWNER].before,
            noop.owner_states[OWNER].after
        );
        // Oracle preimages and unrelated allocations may not be silently republished.
        for name in [rows::REGISTRY, rows::XDTO, DB_NAMES] {
            let mut broken = params.clone();
            broken.remove(name);
            assert!(
                project_existing_eds_fields(&ExistingEdsCacheInput {
                    params: &broken,
                    ..input
                })
                .is_err(),
                "{name}"
            );
        }
        let mut stale_files = files.clone();
        let owner = stale_files
            .iter_mut()
            .find(|(name, _)| name.contains(OWNER))
            .unwrap();
        *owner.1 = deflate(b"{0}").unwrap();
        assert!(
            project_existing_eds_fields(&ExistingEdsCacheInput {
                files: &stale_files,
                ..input
            })
            .is_err()
        );
        // Malformed but parseable caches are more dangerous than missing
        // rows: never overwrite a drifted prior projection.
        let mut drift = params.clone();
        let stale_registry =
            String::from_utf8(old_registry)
                .unwrap()
                .replacen("\"Поле1\"", "\"DriftField\"", 1);
        drift.insert(
            rows::REGISTRY.into(),
            deflate(stale_registry.as_bytes()).unwrap(),
        );
        let error = project_existing_eds_fields(&ExistingEdsCacheInput {
            params: &drift,
            ..input
        })
        .unwrap_err();
        assert!(
            error.to_string().contains("registry owner record differs"),
            "{error:#}"
        );
        let mut drift = params.clone();
        let mut stale = old_xdto.clone();
        stale.xml = stale.xml.replacen(
            needle,
            "\t\t\t<property name=\"DriftField\" nillable=\"true\"/>\r\n",
            1,
        );
        drift.insert(rows::XDTO.into(), deflate(&stale.render()).unwrap());
        let error = project_existing_eds_fields(&ExistingEdsCacheInput {
            params: &drift,
            ..input
        })
        .unwrap_err();
        assert!(
            error.to_string().contains("XDTO table group differs"),
            "{error:#}"
        );
        let mut drift = params.clone();
        let mut allocated = DbNames::parse_row(&params[DB_NAMES]).unwrap();
        let mut duplicated = allocated
            .entries
            .iter()
            .find(|e| e.uuid == TABLE)
            .unwrap()
            .clone();
        duplicated.uuid = "deed0000-0000-4000-8000-000000000002".into();
        allocated.entries.push(duplicated);
        drift.insert(DB_NAMES.into(), allocated.to_row().unwrap());
        let error = project_existing_eds_fields(&ExistingEdsCacheInput {
            params: &drift,
            ..input
        })
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("ambiguous EDS virtual relation allocation")
        );
        let mut colliding = after.staged_rows.clone();
        let plain = String::from_utf8(inflate(&colliding[TABLE]).unwrap()).unwrap();
        let hidden=ibcmd_metadata_model::metadata_model::external_data_source_children::dimension_table_builtin_field_ids(
            &String::from_utf8(inflate(&before.staged_rows["79581bb0-b72d-43bb-b988-8f45c602139a"]).unwrap()).unwrap()
        ).unwrap();
        colliding.insert(
            TABLE.into(),
            deflate(plain.replace(FIELD, &hidden[0]).as_bytes()).unwrap(),
        );
        assert!(
            project_existing_eds_fields(&ExistingEdsCacheInput {
                effective: &colliding,
                ..input
            })
            .is_err()
        );
        assert!(
            project_existing_eds_fields(&ExistingEdsCacheInput {
                before: &after.staged_rows,
                effective: &before.staged_rows,
                ..input
            })
            .is_err()
        );
    }
}
