use super::*;
use ibcmd_restructure::service_cache::rows;
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan;

pub(super) struct Service {
    kind: &'static str,
    properties: &'static str,
}

const STATIC: &[Service] = &[
    Service {
        kind: "HTTPService",
        properties: "<RootURL>api</RootURL><ReuseSessions>AutoUse</ReuseSessions><SessionMaxAge>20</SessionMaxAge>",
    },
    Service {
        kind: "WebService",
        properties: "<Namespace>urn:example:service</Namespace><XDTOPackages/><DescriptorFileName>service.1cws</DescriptorFileName><ReuseSessions>AutoUse</ReuseSessions><SessionMaxAge>20</SessionMaxAge>",
    },
    Service {
        kind: "SessionParameter",
        properties: "<Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type>",
    },
    Service {
        kind: "XDTOPackage",
        properties: "<Namespace>urn:example:package</Namespace>",
    },
];

pub(super) fn append(
    services: &[Service],
    source: &std::path::Path,
    version: &str,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let mut children = String::new();
    for (ordinal, service) in services.iter().enumerate() {
        let kind = service.kind;
        let folder = ibcmd_metadata_model::metadata_model::index::ROOT_COLLECTIONS
            .iter()
            .find_map(|(folder, name)| (*name == kind).then_some(*folder))
            .unwrap();
        let name = format!("Example{ordinal}");
        let owner = Uuid::from_u128(0x83cc30fe_acfb_4d56_b7ee_73b4c5452600 + ordinal as u128);
        let properties = service.properties;
        let xml = format!(
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="{version}">
            <{kind} uuid="{owner}">
                <Properties><Name>{name}</Name><Synonym/><Comment/>{properties}</Properties>
                <ChildObjects/>
            </{kind}>
        </MetaDataObject>"#
        );
        children.push_str(&format!("<{kind}>{name}</{kind}>"));
        files.push((
            source.join(folder).join(format!("{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
    *configuration = String::from_utf8(std::mem::take(configuration))
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

fn source(profile: BootstrapProfile, services: &'static [Service]) -> BootstrapInput {
    source_with_additions(
        profile,
        false,
        None,
        false,
        None,
        SourceAdditions {
            services,
            ..Default::default()
        },
    )
    .0
}

fn cache(plan: &BootstrapPlan, key: &str) -> Vec<u8> {
    inflate(&plan.params.iter().find(|r| r.name == key).unwrap().bytes).unwrap()
}

#[test]
fn closed_services_change_only_the_registry() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let input = source(profile, STATIC);
        let before = plan(&profile_input(profile), &opts).unwrap();
        let after = plan(&input, &opts).unwrap();
        assert_eq!(before.names.to_text(), after.names.to_text());
        assert_eq!(before.schema.to_text(), after.schema.to_text());
        assert_eq!(before.initial_rows, after.initial_rows);
        assert_eq!(before.created_tables, after.created_tables);
        let other_caches = |plan: &BootstrapPlan| {
            plan.params
                .iter()
                .filter(|r| r.name.ends_with(".si") && r.name != rows::REGISTRY)
                .map(|r| (r.name.clone(), inflate(&r.bytes).unwrap()))
                .collect::<BTreeMap<_, _>>()
        };
        assert_eq!(other_caches(&before), other_caches(&after));
        let registry = ibcmd_restructure_engine::si::parse(&cache(&after, rows::REGISTRY)).unwrap();
        for (ordinal, service) in STATIC.iter().enumerate() {
            let owner = descriptor_names(&input, service.kind).pop().unwrap();
            let record = registry.records.iter().find(|r| r.uuid == owner).unwrap();
            assert_eq!(record.name, format!("Example{ordinal}"));
            let mut extra = source(profile, STATIC);
            extra
                .staged_rows
                .insert(format!("{owner}.0"), deflate(b"unexpected body").unwrap());
            regenerate_versions(&mut extra);
            let error = plan(&extra, &opts).expect_err("unverified body was accepted");
            assert!(
                format!("{error:#}").contains("unmeasured auxiliary asset"),
                "{error:#}"
            );
        }
    }
}
