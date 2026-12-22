//! Actual Configuration mobile flags, before compact metadata loses namespaces.

use super::MetadataDecodeError;
use super::common::{MD_NAMESPACE, V8_NAMESPACE, resolve_namespaces, typed, uri_of};
use crate::{AttributeKind, XmlDocument, XmlElement, XmlNode};
use ibcmd_schema::configuration_mobile::{XML_221_OMITTED_SPEECH_IDS, source_functionalities};

const PROPERTY: &str = "UsedMobileApplicationFunctionalities";
const APP_NAMESPACE: &str = "http://v8.1c.ru/8.2/managed-application/core";

fn invalid(reason: &'static str) -> MetadataDecodeError {
    MetadataDecodeError::InvalidEnvelope(reason)
}

fn elements(element: &XmlElement) -> Result<Vec<&XmlElement>, MetadataDecodeError> {
    let mut children = Vec::new();
    for node in element.children() {
        match node {
            XmlNode::Element(child) => children.push(child),
            XmlNode::Text(text) if text.value().trim().is_empty() => {}
            XmlNode::Comment(_) => {}
            _ => {
                return Err(invalid(
                    "mobile functionality container has unexpected content",
                ));
            }
        }
    }
    Ok(children)
}

fn no_value_attributes(element: &XmlElement) -> Result<(), MetadataDecodeError> {
    if element
        .attributes()
        .iter()
        .any(|attribute| matches!(attribute.kind(), AttributeKind::Ordinary(_)))
    {
        return Err(invalid(
            "mobile functionality value has unexpected attributes",
        ));
    }
    Ok(())
}

fn leaf_text(element: &XmlElement) -> Result<String, MetadataDecodeError> {
    no_value_attributes(element)?;
    let mut value = String::new();
    for node in element.children() {
        match node {
            XmlNode::Text(text) => value.push_str(text.value()),
            XmlNode::CData(text) => value.push_str(text.value()),
            XmlNode::Comment(_) => {}
            _ => return Err(invalid("mobile functionality leaf is not a simple value")),
        }
    }
    Ok(value)
}

fn text(element: &XmlElement) -> Result<String, MetadataDecodeError> {
    Ok(leaf_text(element)?.trim().to_owned())
}

/// Returns the IDs whose *own XML* use flag is true. Absence of the whole
/// property retains the existing minimal Configuration contract. In addition
/// to complete ordered rosters, XML 2.21 allows an empty block or one or two
/// enabled flags in schema order without permission messages. Prefix spelling
/// is irrelevant, but every expanded entry/leaf name must have the same APP URI.
/// Wholly unqualified legacy metadata also admits wholly unqualified values.
pub fn parse_configuration_mobile_settings(
    document: &XmlDocument,
) -> Result<Option<ConfigurationMobileSettings>, MetadataDecodeError> {
    let root = document.root();
    let uris = resolve_namespaces(root)?;
    let md = uri_of(root, &uris);
    if !matches!(md, None | Some(MD_NAMESPACE)) || root.name().local() != "MetaDataObject" {
        return Err(invalid("mobile functionality metadata envelope namespace"));
    }
    let roots = elements(root)?;
    if roots.len() != 1 || !typed(roots[0], "Configuration", md, &uris) {
        return Err(invalid(
            "mobile functionality owner is not one Configuration",
        ));
    }
    let mut properties = None;
    for child in elements(roots[0])? {
        if child.name().local() == "Properties" {
            if !typed(child, "Properties", md, &uris) {
                return Err(invalid("mobile functionality Properties namespace"));
            }
            if properties.replace(child).is_some() {
                return Err(MetadataDecodeError::Duplicate("Configuration Properties"));
            }
        }
    }
    let properties = properties.ok_or(MetadataDecodeError::Missing("Configuration Properties"))?;
    let mut block = None;
    for child in elements(properties)? {
        if child.name().local() == PROPERTY {
            if !typed(child, PROPERTY, md, &uris) {
                return Err(invalid("mobile functionality property namespace"));
            }
            if block.replace(child).is_some() {
                return Err(MetadataDecodeError::Duplicate(PROPERTY));
            }
        }
    }
    let Some(block) = block else { return Ok(None) };
    no_value_attributes(block)?;
    let version = root.attributes().iter().find_map(|attribute| {
        matches!(attribute.kind(), AttributeKind::Ordinary(name) if name.raw() == "version")
            .then_some(attribute.value())
    });
    let roster = source_functionalities(version)
        .ok_or_else(|| invalid("mobile functionality source dialect is not measured"))?;
    let entries = elements(block)?;
    if version == Some("2.21") && entries.is_empty() {
        return Ok(Some(ConfigurationMobileSettings::default()));
    }
    // Permission messages follow the flags and do not determine the roster.
    let flag_count = entries
        .iter()
        .take_while(|entry| entry.name().local() == "functionality")
        .count();
    let omit_speech =
        version == Some("2.21") && flag_count == roster.len() - XML_221_OMITTED_SPEECH_IDS.len();
    let enabled_only =
        version == Some("2.21") && matches!(flag_count, 1 | 2) && flag_count == entries.len();
    if !omit_speech && !enabled_only && flag_count != roster.len() {
        return Err(invalid(
            "mobile functionality block does not match a known dialect layout",
        ));
    }
    let app = uri_of(entries[0], &uris);
    if app != Some(APP_NAMESPACE) && !(md.is_none() && app.is_none()) {
        return Err(invalid("mobile functionality application namespace"));
    }
    let mut enabled = Vec::new();
    let mut expected = roster
        .iter()
        .filter(|(id, _)| !omit_speech || !XML_221_OMITTED_SPEECH_IDS.contains(id));
    for entry in &entries[..flag_count] {
        if !typed(entry, "functionality", app, &uris) {
            return Err(invalid("mobile functionality entry expanded name"));
        }
        no_value_attributes(entry)?;
        let leaves = elements(entry)?;
        if leaves.len() != 2
            || !typed(leaves[0], "functionality", app, &uris)
            || !typed(leaves[1], "use", app, &uris)
        {
            return Err(invalid(
                "mobile functionality entry requires one name then one use",
            ));
        }
        let name = text(leaves[0])?;
        // Consume matches in schema order. For a complete roster the counts
        // are equal, so skipping even one name prevents a complete match.
        let Some((id, _)) = expected.find(|(_, candidate)| *candidate == name) else {
            return Err(invalid(
                "mobile functionality name is unknown, duplicated or out of order",
            ));
        };
        match text(leaves[1])?.as_str() {
            "true" => enabled.push(*id),
            "false" if enabled_only => {
                return Err(invalid(
                    "mobile functionality selection contains a disabled flag",
                ));
            }
            "false" => {}
            _ => return Err(invalid("mobile functionality use is not true or false")),
        }
    }
    let mut messages = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for entry in entries.iter().skip(flag_count) {
        if !typed(entry, "permissionMessage", app, &uris) {
            return Err(invalid("mobile permission message expanded name"));
        }
        no_value_attributes(entry)?;
        let leaves = elements(entry)?;
        if leaves.len() != 2
            || !typed(leaves[0], "permission", app, &uris)
            || !typed(leaves[1], "description", app, &uris)
        {
            return Err(invalid("mobile permission requires name then description"));
        }
        let name = text(leaves[0])?;
        let id = ibcmd_schema::configuration_mobile::PERMISSIONS
            .iter()
            .find_map(|(id, candidate)| (*candidate == name).then_some(*id))
            .ok_or_else(|| invalid("mobile permission is unknown"))?;
        if !seen.insert(id) {
            return Err(MetadataDecodeError::Duplicate("mobile permission"));
        }
        no_value_attributes(leaves[1])?;
        let core = if md.is_none() && app.is_none() {
            None
        } else {
            Some(V8_NAMESPACE)
        };
        let mut description = Vec::new();
        let mut languages = std::collections::BTreeSet::new();
        for item in elements(leaves[1])? {
            if !typed(item, "item", core, &uris) {
                return Err(invalid("mobile description item namespace"));
            }
            no_value_attributes(item)?;
            let pair = elements(item)?;
            if pair.len() != 2
                || !typed(pair[0], "lang", core, &uris)
                || !typed(pair[1], "content", core, &uris)
            {
                return Err(invalid("mobile description requires language then content"));
            }
            let lang = leaf_text(pair[0])?;
            if lang.is_empty() || lang != lang.trim() || !languages.insert(lang.clone()) {
                return Err(invalid("mobile description language empty or duplicated"));
            }
            let content = leaf_text(pair[1])?;
            description.push((lang, content));
        }
        messages.push(ConfigurationMobilePermissionMessage {
            permission: id,
            description,
        });
    }
    Ok(Some(ConfigurationMobileSettings { enabled, messages }))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfigurationMobileSettings {
    pub enabled: Vec<u32>,
    pub messages: Vec<ConfigurationMobilePermissionMessage>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurationMobilePermissionMessage {
    pub permission: u32,
    pub description: Vec<(String, String)>,
}

/// Existing readers can ask for flags after validation of the complete block.
pub fn parse_configuration_mobile_functionalities(
    document: &XmlDocument,
) -> Result<Option<Vec<u32>>, MetadataDecodeError> {
    Ok(parse_configuration_mobile_settings(document)?.map(|settings| settings.enabled))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::XmlReader;

    fn entry(name: &str, flag: &str) -> String {
        format!(
            "<a:functionality><a:functionality>{name}</a:functionality><a:use>{flag}</a:use></a:functionality>"
        )
    }
    fn entries(version: &str, enabled: &[u32]) -> String {
        ibcmd_schema::configuration_mobile::source_functionalities(Some(version))
            .unwrap()
            .iter()
            .map(|(id, name)| {
                entry(
                    name,
                    if enabled.contains(id) {
                        "true"
                    } else {
                        "false"
                    },
                )
            })
            .collect()
    }
    fn document(version: &str, entries: &str) -> String {
        format!(
            r#"<m:MetaDataObject xmlns:m="{MD_NAMESPACE}" xmlns:a="{APP_NAMESPACE}" version="{version}"><m:Configuration><m:Properties><m:UsedMobileApplicationFunctionalities>{entries}</m:UsedMobileApplicationFunctionalities></m:Properties></m:Configuration></m:MetaDataObject>"#
        )
    }
    fn parse(xml: &str) -> Result<Option<Vec<u32>>, MetadataDecodeError> {
        parse_configuration_mobile_functionalities(&XmlReader::from_slice(xml.as_bytes()).unwrap())
    }
    #[test]
    fn permission_descriptions_preserve_values_and_reject_unclassified_content() {
        let message = "<a:permissionMessage><a:permission>Camera</a:permission><a:description xmlns:c=\"http://v8.1c.ru/8.1/data/core\"><c:item><c:lang>ru</c:lang><c:content> leading &amp; trailing </c:content></c:item></a:description></a:permissionMessage>";
        let source = document("2.20", &(entries("2.20", &[0, 25]) + message));
        let parse_settings = |xml: &str| {
            parse_configuration_mobile_settings(&XmlReader::from_slice(xml.as_bytes()).unwrap())
        };
        assert_eq!(
            parse_settings(&source).unwrap(),
            Some(ConfigurationMobileSettings {
                enabled: vec![0, 25],
                messages: vec![ConfigurationMobilePermissionMessage {
                    permission: 12,
                    description: vec![("ru".into(), " leading & trailing ".into())],
                }],
            })
        );
        for bad in [
            source.replace("Camera", "FuturePermission"),
            source.replace("<a:permissionMessage>", "<a:permissionMessage extra=\"lost\">"),
            source.replace("<a:description xmlns:c=", "<a:description extra=\"lost\" xmlns:c="),
            source.replace("<c:item>", "<c:item extra=\"lost\">"),
            source.replace("<c:content>", "<c:content extra=\"lost\">"),
            source.replace("http://v8.1c.ru/8.1/data/core", "urn:wrong"),
            source.replace("<c:lang>ru</c:lang>", "<c:lang> ru </c:lang>"),
            source.replace("<c:lang>ru</c:lang>", "<c:lang/>"),
            source.replace("</c:item>", "<c:extra/></c:item>"),
            source.replace("</a:description>", "<c:item><c:lang>ru</c:lang><c:content>duplicate</c:content></c:item></a:description>"),
            source.replace("</a:description>", "unclassified</a:description>"),
            source.replace("</m:UsedMobileApplicationFunctionalities>", &(message.to_owned() + "</m:UsedMobileApplicationFunctionalities>")),
        ] {
            assert!(parse_settings(&bad).is_err(), "accepted malformed message: {bad}");
        }
    }

    #[test]
    fn public_permission_messages_keep_their_functionality_flags() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage");
        for build in ["8.3.27.2214", "8.5.1.1150"] {
            let bytes = std::fs::read(
                root.join(build)
                    .join("corpus-mobile-permission-messages/native/Configuration.xml"),
            )
            .unwrap();
            let document = XmlReader::from_slice(&bytes).unwrap();
            assert_eq!(
                parse_configuration_mobile_functionalities(&document).unwrap(),
                Some(vec![0, 25])
            );
        }
    }

    #[test]
    fn own_flags_and_older_roster_project_without_factory_substitution() {
        for version in ["2.17", "2.20", "2.21", "2.22"] {
            let all = ibcmd_schema::configuration_mobile::source_functionalities(Some(version))
                .unwrap()
                .iter()
                .map(|(id, _)| *id)
                .collect::<Vec<_>>();
            for enabled in [vec![], vec![1, 18, 35], all] {
                assert_eq!(
                    parse(&document(version, &entries(version, &enabled))).unwrap(),
                    Some(enabled)
                );
            }
        }
        assert_eq!(
            parse("<MetaDataObject><Configuration><Properties/></Configuration></MetaDataObject>")
                .unwrap(),
            None
        );
    }

    fn entries_8_5_1_189(enabled: &[u32]) -> String {
        entries("2.21", enabled)
            .replace(&entry("SpeechToText", "false"), "")
            .replace(&entry("TextToSpeech", "false"), "")
    }

    #[test]
    fn xml_221_short_roster_preserves_ids_and_trailing_permission_messages() {
        let enabled = vec![18, 19, 36, 38, 39, 40];
        let mut body = entries_8_5_1_189(&enabled);
        assert_eq!(
            parse(&document("2.21", &body)).unwrap(),
            Some(enabled.clone())
        );

        // 36 flags plus two messages must not be mistaken for 38 flags.
        for name in ["Camera", "Microphone"] {
            body.push_str(&format!(
                "<a:permissionMessage><a:permission>{name}</a:permission><a:description/></a:permissionMessage>"
            ));
        }
        let xml = document("2.21", &body);
        let doc = XmlReader::from_slice(xml.as_bytes()).unwrap();
        let settings = parse_configuration_mobile_settings(&doc).unwrap().unwrap();
        assert_eq!(settings.enabled, enabled);
        assert_eq!(
            settings
                .messages
                .iter()
                .map(|m| m.permission)
                .collect::<Vec<_>>(),
            [12, 13]
        );
    }

    #[test]
    fn xml_221_enabled_only_values_preserve_the_generator_selection() {
        let first = entry("Biometrics", "true");
        let second = entry("Location", "true");
        let both = format!("{first}{second}");
        assert_eq!(parse(&document("2.21", &first)).unwrap(), Some(vec![0]));
        assert_eq!(parse(&document("2.21", &both)).unwrap(), Some(vec![0, 1]));
        let sparse = format!("{second}{}", entry("Geofences", "true"));
        assert_eq!(
            parse(&document("2.21", &sparse)).unwrap(),
            Some(vec![1, 38])
        );

        for version in ["2.20", "2.22"] {
            assert!(parse(&document(version, &first)).is_err());
        }
        for bad in [
            entry("Future", "true"),
            entry("Biometrics", "false"),
            first.replace("<a:use>", "<a:use xmlns:a=\"urn:foreign\">"),
            format!("{first}{first}"),
            format!("{second}{first}"),
            format!("{both}{}", entry("BackgroundLocation", "true")),
            format!("{first}{}", entry("Location", "false")),
            format!(
                "{first}<a:permissionMessage><a:permission>Camera</a:permission><a:description/></a:permissionMessage>"
            ),
        ] {
            assert!(parse(&document("2.21", &bad)).is_err());
        }

        // A complete roster with one lost flag must still fail, even if all flags were on.
        let all = entries("2.21", &[]).replace(">false<", ">true<");
        let early = entries_8_5_1_189(&[]).replace(">false<", ">true<");
        for roster in [all, early] {
            let incomplete = roster.replace(&entry("Camera", "true"), "");
            assert!(parse(&document("2.21", &incomplete)).is_err());
        }
    }

    #[test]
    fn xml_221_empty_property_explicitly_disables_all_flags() {
        let xml = document("2.21", "").replace(
            "<m:UsedMobileApplicationFunctionalities></m:UsedMobileApplicationFunctionalities>",
            "<m:UsedMobileApplicationFunctionalities/>",
        );
        assert_eq!(parse(&xml).unwrap(), Some(vec![]));
    }

    #[test]
    fn xml_221_short_roster_requires_exact_names_flags_and_dialect() {
        let short = entries_8_5_1_189(&[38]);
        for version in ["2.20", "2.22"] {
            assert!(parse(&document(version, &short)).is_err());
            assert!(parse(&document(version, "")).is_err());
        }
        let geofences = entry("Geofences", "true");
        let incoming = entry("IncomingShareRequests", "false");
        for bad in [
            short.replace("Geofences", "SpeechToText"),
            short.replace("Geofences", "Future"),
            short.replace(&geofences, ""),
            short.replace(&format!("{geofences}{incoming}"), &format!("{incoming}{geofences}")),
            short.replacen("<a:use>", "<a:use xmlns:a=\"urn:foreign\">", 1),
            short.replace("<a:use>true</a:use>", "<a:use>1</a:use>"),
            short + &entry("TextToSpeech", "false"),
            "<a:permissionMessage><a:permission>Camera</a:permission><a:description/></a:permissionMessage>".to_owned(),
        ] {
            assert!(parse(&document("2.21", &bad)).is_err());
        }
    }

    #[test]
    fn namespace_aliases_local_declarations_and_legacy_unqualified_values() {
        let xml = document("2.20", &entries("2.20", &[1, 41]));
        let alias = xml
            .replace("a:", "alternate:")
            .replace("xmlns:a=", "xmlns:alternate=");
        assert_eq!(parse(&alias).unwrap(), Some(vec![1, 41]));
        let local = xml
            .replace(&format!(r#" xmlns:a="{APP_NAMESPACE}""#), "")
            .replace(
                "<a:functionality>",
                &format!(r#"<a:functionality xmlns:a="{APP_NAMESPACE}">"#),
            );
        assert_eq!(parse(&local).unwrap(), Some(vec![1, 41]));
        let legacy = xml
            .replace("m:", "")
            .replace("a:", "")
            .replace(&format!(r#" xmlns:m="{MD_NAMESPACE}""#), "")
            .replace(&format!(r#" xmlns:a="{APP_NAMESPACE}""#), "");
        assert_eq!(parse(&legacy).unwrap(), Some(vec![1, 41]));
    }
    #[test]
    fn malformed_present_values_are_never_dropped_or_defaulted() {
        let body = entries("2.20", &[1, 41]);
        let first = entry("Biometrics", "false");
        let second = entry("Location", "true");
        let xml = document("2.20", &body);
        let mutations = [
            document("2.20", &body.replacen(&first, "", 1)),
            document("2.20", &body.replacen(&second, &first, 1)),
            document("2.20", &body.replacen(&(first.clone() + &second), &(second + &first), 1)),
            xml.replacen("Biometrics", "Future", 1),
            xml.replacen("<a:use>false</a:use>", "<a:use>1</a:use>", 1),
            xml.replacen("<a:use>false</a:use>", "<a:use/>", 1),
            xml.replacen("<a:use>false</a:use>", "<a:use><a:value>false</a:value></a:use>", 1),
            xml.replacen("<a:use>false</a:use>", "<a:use>false</a:use><a:use>false</a:use>", 1),
            xml.replacen("<a:use>", "<a:use unexpected=\"yes\">", 1),
            xml.replacen("<a:functionality>", "<a:functionality>not whitespace", 1),
            xml.replacen("<a:use>", "<a:use xmlns:a=\"urn:foreign\">", 1),
            xml.replace(APP_NAMESPACE, "urn:foreign"),
            xml.replacen("<m:UsedMobileApplicationFunctionalities>", "<m:UsedMobileApplicationFunctionalities xmlns:m=\"urn:foreign\">", 1),
            xml.replace("</m:Properties>", &format!("<m:UsedMobileApplicationFunctionalities>{body}</m:UsedMobileApplicationFunctionalities></m:Properties>")),
            xml.replace("</m:UsedMobileApplicationFunctionalities>", "<a:permissionMessage/></m:UsedMobileApplicationFunctionalities>"),
            document("2.17", &body),
            document("2.21", &entries("2.17", &[1])),
            document("2.18", &body),
        ];
        for mutated in mutations {
            assert!(
                parse(&mutated).is_err(),
                "admitted malformed mobile block: {mutated}"
            );
        }
    }
}
