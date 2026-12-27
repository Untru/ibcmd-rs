//! Compatibility, command identity and external data source helpers.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use anyhow::{Context, Result, anyhow};

use crate::metadata_model::brace::Brace;
use crate::metadata_model::xml::{Element, MetadataXml};
use crate::metadata_model::{DescriptorContext, ObjectXml, native_text};

const COMMAND_VALUE: &str = "078a6af8-d22c-4248-9c33-7e90075a3d2c";

pub(super) fn is_command_value_class(value: &Brace) -> bool {
    value.as_atom() == Some(COMMAND_VALUE)
}

/// A configuration's compatibility mode, `Version8_3_24` -> `(8, 3, 24)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[doc(hidden)]
pub struct Compat(pub u32, pub u32, pub u32);

impl Compat {
    /// The Version8_1 sentinel is a configuration mode. Both measured
    /// platform families use a modern Catalog record in that mode.
    pub fn for_descriptor(self, kind: &str) -> Self {
        match self {
            Self(8, 1, 0) if kind == ibcmd_schema::metadata_kind::CATALOG_KIND => Self(8, 3, 27),
            other => other,
        }
    }

    /// Shared descriptor revision boundary used by the writer and reader.
    #[doc(hidden)]
    pub fn since_8_5_1(self) -> bool {
        self >= Self(8, 5, 1)
    }

    #[doc(hidden)]
    pub fn since_8_5_4(self) -> bool {
        self >= Self(8, 5, 4)
    }

    /// `Version8_3_24` -> `Compat(8, 3, 24)`.
    #[doc(hidden)]
    pub fn parse(text: &str) -> Option<Self> {
        let rest = text.trim().strip_prefix("Version")?;
        let parts = rest
            .split('_')
            .map(|part| part.parse::<u32>().ok())
            .collect::<Option<Vec<_>>>()?;
        match parts.as_slice() {
            [major, minor, build] => Some(Self(*major, *minor, *build)),
            [major, minor] => Some(Self(*major, *minor, 0)),
            _ => None,
        }
    }
}

/// The compatibility mode of the tree's `Configuration.xml`, read once per
/// state of the file. `DontUse` (or no file) means the platform's own: the
/// release the registry maps the XML dialect to.
#[doc(hidden)]
pub fn compatibility(context: &DescriptorContext) -> Compat {
    // A reconstruction from a closed stored graph must not consult the host
    // filesystem or the path cache, even when its shape differs from its
    // logical compatibility mode.
    if context.source.bound_form_layout().is_some() {
        let [major, minor, patch] = context.platform().release();
        return context
            .index
            .compatibility_version()
            .map_or(Compat(major, minor, patch), |(major, minor, patch)| {
                Compat(major, minor, patch)
            });
    }
    type Key = (PathBuf, Option<std::time::SystemTime>, u64);
    static CACHE: OnceLock<Mutex<HashMap<Key, Compat>>> = OnceLock::new();
    let path = context.root.join("Configuration.xml");
    let metadata = std::fs::metadata(&path).ok();
    let key: Key = (
        path.clone(),
        metadata
            .as_ref()
            .and_then(|metadata| metadata.modified().ok()),
        metadata
            .as_ref()
            .map(|metadata| metadata.len())
            .unwrap_or_default(),
    );
    let cache = CACHE.get_or_init(Default::default);
    if let Some(value) = cache.lock().ok().and_then(|map| map.get(&key).copied()) {
        return value;
    }
    let [major, minor, patch] = context.platform().release();
    let default = Compat(major, minor, patch);
    let value = std::fs::read(&path)
        .ok()
        .and_then(|bytes| MetadataXml::parse(&bytes).ok())
        .and_then(|doc| {
            doc.object()
                .ok()
                .and_then(|object| {
                    object
                        .path(&["Properties", "CompatibilityMode"])
                        .or_else(|| {
                            object.path(&["Properties", "ConfigurationExtensionCompatibilityMode"])
                        })
                })
                .and_then(|mode| Compat::parse(&mode.text))
        })
        .unwrap_or(default);
    if let Ok(mut map) = cache.lock() {
        map.insert(key, value);
    }
    value
}

/// An external data source child and its compilation context.
pub(crate) struct Obj<'a> {
    pub xml: &'a ObjectXml<'a>,
    pub cx: &'a DescriptorContext,
    pub props: &'a Element,
}

impl<'a> Obj<'a> {
    pub fn new(xml: &'a ObjectXml<'a>, cx: &'a DescriptorContext) -> Result<Self> {
        Ok(Self {
            xml,
            cx,
            props: xml.properties()?,
        })
    }

    pub fn text(&self, name: &str) -> &'a str {
        self.props.child_text(name).unwrap_or("")
    }

    /// TypeId and ValueId of the object's generated type of a category.
    pub fn generated(&self, category: &str) -> Result<[Brace; 2]> {
        generated_of(self.xml.element, category)
            .with_context(|| format!("{} {}", self.xml.kind, self.xml.name))
    }
}

/// The rows keep line breaks inside strings as CRLF; XML hands them over as
/// LF. `localized` and `md_base` already convert; every other string of the
/// tree (comments of standard attributes, masks, filter values...) gets the
/// stored spelling here.
pub(crate) fn restore_crlf(node: &mut Brace) {
    match node {
        Brace::Str(text) if text.contains('\n') => *text = native_text(text),
        Brace::List(items) => items.iter_mut().for_each(restore_crlf),
        _ => {}
    }
}

/// TypeId and ValueId of an element's generated type of a category.
fn generated_of(element: &Element, category: &str) -> Result<[Brace; 2]> {
    let generated = element
        .child("InternalInfo")
        .and_then(|info| {
            info.children_named("GeneratedType")
                .find(|generated| generated.attr("category") == Some(category))
        })
        .ok_or_else(|| anyhow!("no generated type of category {category}"))?;
    let id = |name: &str| -> Result<Brace> {
        generated
            .child_text(name)
            .map(|text| Brace::uuid(text.trim()))
            .ok_or_else(|| anyhow!("generated type {category} has no {name}"))
    };
    Ok([id("TypeId")?, id("ValueId")?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_restructure::brace_list;
    use ibcmd_restructure::descriptor::TsWrapper;

    #[test]
    fn shortcuts_are_virtual_key_and_modifier_mask() {
        use crate::metadata_model::brace::serialize;
        use ibcmd_format_schema::{ObjectKind, ProfileId, common_command as command};
        use ibcmd_ir::{IrObject, IrValue, MapResolver, si_project::project_common_command_si};
        let mut object = IrObject::new(
            ObjectKind::CommonCommand,
            "10000000-0000-4000-8000-000000000001",
        );
        object.set(
            command::F_GROUP,
            IrValue::Ref("FormCommandBarImportant".into()),
        );
        object.set(
            command::F_REPRESENTATION,
            IrValue::Enum(Some("Text".into())),
        );
        object.set(
            command::F_PARAMETER_USE_MODE,
            IrValue::Enum(Some("Single".into())),
        );
        let mut shortcut = |text: &str| {
            object.set(command::F_SHORTCUT, IrValue::Str(text.to_owned()));
            project_common_command_si(&object, ProfileId::V8_3_27, &MapResolver::default())
                .map(|parts| serialize(&parts.shortcut).replace("\r\n", ""))
        };
        assert_eq!(shortcut("").unwrap(), "{0,0,0}");
        assert_eq!(shortcut("F3").unwrap(), "{0,114,0}");
        assert_eq!(shortcut("Ctrl+Alt+F").unwrap(), "{0,70,24}");
        assert_eq!(shortcut("Ctrl+Shift+Num +").unwrap(), "{0,107,12}");
        assert!(shortcut("Ctrl+Pause").is_err());
    }

    #[test]
    fn compatibility_modes_parse_as_versions() {
        assert_eq!(Compat::parse("Version8_3_24"), Some(Compat(8, 3, 24)));
        assert_eq!(Compat::parse("Version8_5_1"), Some(Compat(8, 5, 1)));
        assert_eq!(Compat::parse("DontUse"), None);
        assert!(Compat(8, 3, 24) < Compat(8, 3, 27));
    }

    #[test]
    fn modern_borrowed_sections_store_native_precision_for_an_omitted_property() -> Result<()> {
        let fixture = |kind, controls: &str, precision| {
            let controls = if kind != "Catalog" && controls == "<Use>ForItem</Use>" {
                ""
            } else {
                controls
            };
            format!(
                r#"<MetaDataObject><{kind}><Properties><Name>Owner</Name></Properties><ChildObjects>
  <TabularSection uuid="e5000000-0000-4000-8000-000000000001">
    <InternalInfo>
      <GeneratedType category="TabularSection">
        <TypeId>e5000000-0000-4000-8000-000000000002</TypeId>
        <ValueId>e5000000-0000-4000-8000-000000000003</ValueId>
      </GeneratedType>
      <GeneratedType category="TabularSectionRow">
        <TypeId>e5000000-0000-4000-8000-000000000004</TypeId>
        <ValueId>e5000000-0000-4000-8000-000000000005</ValueId>
      </GeneratedType>
    </InternalInfo>
    <Properties><Name>Rows</Name><FillChecking>DontCheck</FillChecking>{controls}{precision}</Properties>
    <ChildObjects/>
  </TabularSection>
</ChildObjects></{kind}></MetaDataObject>"#
            )
        };
        let context = DescriptorContext::standalone("2.20");
        let compile = |kind: &str, wrapper: TsWrapper, source: String| {
            let source = MetadataXml::parse(source.as_bytes())?;
            use ibcmd_format_schema::{ObjectKind, ProfileId};
            use ibcmd_ir::{
                DbWriteCompat, MapResolver, db_object_codec::encode_tabular_section_item,
            };
            let child_kind = match kind {
                "Catalog" => ObjectKind::CatalogTabularSection,
                "Document" => ObjectKind::DocumentTabularSection,
                "ExchangePlan" => ObjectKind::ExchangePlanTabularSection,
                _ => unreachable!(),
            };
            let section = source
                .object()?
                .path(&["ChildObjects", "TabularSection"])
                .unwrap();
            let child =
                crate::metadata_model::decode_metadata_element(section, child_kind, &context)?;
            let compatibility = if matches!(wrapper, TsWrapper::Use(_)) {
                DbWriteCompat::Legacy8_3_24
            } else {
                DbWriteCompat::Modern8_3_27
            };
            Ok::<_, anyhow::Error>(vec![encode_tabular_section_item(
                &child,
                kind,
                ProfileId::V8_3_27,
                compatibility,
                &MapResolver::default(),
            )?])
        };
        let adopted = "<ObjectBelonging>Adopted</ObjectBelonging>";
        for (kind, wrapper) in [
            ("Catalog", TsWrapper::UseAndLength(2)),
            ("Document", TsWrapper::Length(2)),
            ("ExchangePlan", TsWrapper::Length(1)),
        ] {
            for (controls, precision, digits) in [
                (adopted, "", 9),
                (adopted, "<LineNumberLength>5</LineNumberLength>", 5),
                (adopted, "<LineNumberLength>9</LineNumberLength>", 9),
                ("<Use>ForItem</Use>", "", 9),
                (
                    "<Use>ForItem</Use>",
                    "<LineNumberLength>7</LineNumberLength>",
                    7,
                ),
            ] {
                let sections = compile(kind, wrapper, fixture(kind, controls, precision))?;
                let fields = sections[0].as_list().unwrap()[0].as_list().unwrap();
                let line_length = wrapper.line_number_length(fields)?;
                assert_eq!(
                    line_length.digits(),
                    digits,
                    "{kind}: {controls}{precision}"
                );
            }
            assert!(
                compile(
                    kind,
                    wrapper,
                    fixture(
                        kind,
                        "<Use>ForItem</Use>",
                        "<LineNumberLength>0</LineNumberLength>"
                    )
                )
                .is_err()
            );
            assert!(
                compile(
                    kind,
                    wrapper,
                    fixture(kind, adopted, "<LineNumberLength>0</LineNumberLength>")
                )
                .is_err()
            );
        }
        let wrapper = TsWrapper::Use(1);
        let sections = compile("Catalog", wrapper, fixture("Catalog", adopted, ""))?;
        let fields = sections[0].as_list().unwrap()[0].as_list().unwrap();
        assert_eq!(wrapper.line_number_length(fields)?.digits(), 5);
        assert_eq!(fields.len(), 3);
        Ok(())
    }

    #[test]
    fn line_breaks_get_the_stored_crlf_back() {
        let mut tree = brace_list![Brace::str("a\nb\r\nc"), brace_list![Brace::str("x\n")]];
        restore_crlf(&mut tree);
        assert_eq!(
            tree,
            brace_list![Brace::str("a\r\nb\r\nc"), brace_list![Brace::str("x\r\n")]]
        );
    }
}
