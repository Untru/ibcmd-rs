//! Compatibility and shared command / external data source helpers.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use anyhow::{Context, Result, anyhow, bail};

use super::{line_number_marker, standard_markers};
use crate::metadata_model::brace::Brace;
use crate::metadata_model::xml::{Element, MetadataXml};
use crate::metadata_model::{DescriptorContext, ObjectXml, localized, md_base, native_text};
use ibcmd_restructure::brace_list;

pub(crate) fn num(value: i64) -> Brace {
    Brace::num(value)
}

pub(crate) fn nil() -> Brace {
    Brace::nil_uuid()
}

/// `{<class uuid>,<count>,<item>...}`.
pub(crate) fn collection(class: &str, items: Vec<Brace>) -> Brace {
    let mut list = Vec::with_capacity(items.len() + 2);
    list.push(Brace::uuid(class));
    list.push(num(items.len() as i64));
    list.extend(items);
    Brace::List(list)
}

// Platform type uuids of the typed values the rows hold.
const CHARACTERISTIC: &str = "fe839d42-d094-40ba-b903-75bccc21ba30";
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

pub(crate) use ibcmd_restructure::descriptor::CommandWrapper;

/// One object being compiled, with the readers every slot uses.
pub(crate) struct Obj<'a> {
    pub xml: &'a ObjectXml<'a>,
    pub cx: &'a DescriptorContext,
    pub props: &'a Element,
    /// `Catalog.Name`
    pub full: String,
}

impl<'a> Obj<'a> {
    pub fn new(xml: &'a ObjectXml<'a>, cx: &'a DescriptorContext) -> Result<Self> {
        Ok(Self {
            xml,
            cx,
            props: xml.properties()?,
            full: format!("{}.{}", xml.kind, xml.name),
        })
    }

    pub fn text(&self, name: &str) -> &'a str {
        self.props.child_text(name).unwrap_or("")
    }

    pub fn flag(&self, name: &str) -> Result<Brace> {
        flag_of(self.props, name)
    }

    pub fn code(&self, name: &str, table: &[(&str, i64)]) -> Result<Brace> {
        code_of(self.props, name, table)
    }

    pub fn loc(&self, name: &str) -> Brace {
        localized(self.props.child(name))
    }

    pub fn header(&self) -> Brace {
        md_base(&self.xml.uuid, self.props)
    }

    /// `{0,<header>}`.
    pub fn wrapped_header(&self) -> Brace {
        brace_list![num(0), self.header()]
    }

    /// TypeId and ValueId of the object's generated type of a category.
    pub fn generated(&self, category: &str) -> Result<[Brace; 2]> {
        generated_of(self.xml.element, category)
            .with_context(|| format!("{} {}", self.xml.kind, self.xml.name))
    }

    /// uuid of a metadata object or child object by full name.
    pub fn resolve(&self, reference: &str) -> Result<String> {
        if let Ok(uuid) = uuid::Uuid::parse_str(
            reference
                .trim()
                .strip_prefix("0:")
                .unwrap_or(reference.trim()),
        ) {
            return Ok(uuid.hyphenated().to_string());
        }
        self.cx
            .index
            .uuid_of(reference.trim())
            .map(str::to_string)
            .ok_or_else(|| anyhow!("unresolved reference {reference}"))
    }
    /// A field of this object or of another one, as characteristics and
    /// field lists name it: `{-N}` for a standard attribute, `{0,<uuid>}`
    /// for an attribute, dimension, resource...
    pub fn field_ref(&self, path: &str) -> Result<Brace> {
        let path = path.trim();
        if let Some((owner, name)) = path.rsplit_once(".StandardAttribute.") {
            let kind = owner.split('.').next().unwrap_or_default();
            let marker = if owner.contains(".TabularSection.") && name == "LineNumber" {
                line_number_marker(kind)
            } else {
                standard_markers(kind)
                    .and_then(|table| lookup(table, name))
                    .ok_or_else(|| anyhow!("no standard attribute marker for {path}"))?
            };
            return Ok(brace_list![num(marker)]);
        }
        Ok(brace_list![num(0), Brace::uuid(&self.resolve(path)?)])
    }

    /// `{0,{N,{"#",<characteristic>,{4,...}}...}}`.
    pub fn characteristics(&self) -> Result<Brace> {
        let items = self
            .props
            .child("Characteristics")
            .map(|list| list.children_named("Characteristic").collect::<Vec<_>>())
            .unwrap_or_default();
        let mut list = vec![num(items.len() as i64)];
        for item in items {
            let types = item
                .child("CharacteristicTypes")
                .ok_or_else(|| anyhow!("Characteristic has no CharacteristicTypes"))?;
            let values = item
                .child("CharacteristicValues")
                .ok_or_else(|| anyhow!("Characteristic has no CharacteristicValues"))?;
            let source = |element: &Element| -> Result<Brace> {
                let from = element.attr("from").unwrap_or_default();
                // A characteristic can name no source; it stores the nil uuid
                // (the БСП 8.5 extension catalog `_ДемоСегментыПартнеровРасширение`).
                if from.trim().is_empty() {
                    return Ok(brace_list![num(1), nil()]);
                }
                Ok(brace_list![num(1), Brace::uuid(&self.resolve(from)?)])
            };
            let body = brace_list![
                num(4),
                source(types)?,
                source(values)?,
                self.characteristic_field(values.child_text("ObjectField"), values)?,
                self.characteristic_field(values.child_text("TypeField"), values)?,
                self.characteristic_field(values.child_text("ValueField"), values)?,
                self.characteristic_field(types.child_text("TypesFilterField"), types)?,
                crate::metadata_model::types::typed_value(
                    types.child("TypesFilterValue"),
                    self.cx
                )?,
                self.characteristic_field(types.child_text("KeyField"), types)?,
                self.characteristic_field(types.child_text("DataPathField"), types)?,
                self.characteristic_field(types.child_text("MultipleValuesUseField"), types)?,
                self.characteristic_field(values.child_text("MultipleValuesKeyField"), values)?,
                self.characteristic_field(values.child_text("MultipleValuesOrderField"), values)?,
            ];
            list.push(brace_list![
                Brace::str("#"),
                Brace::uuid(CHARACTERISTIC),
                body
            ]);
        }
        Ok(brace_list![num(0), Brace::List(list)])
    }

    /// `{1,<field>,0}`, `-1` for none.
    fn characteristic_field(&self, text: Option<&str>, source: &Element) -> Result<Brace> {
        let raw_text = text.unwrap_or("-1");
        let text = raw_text.trim();
        let field = match text {
            "" | "-1" => brace_list![num(-1)],
            "0" => brace_list![num(0)],
            _ if ibcmd_schema::characteristics::orphan_standard_attribute_marker(text)
                .is_some() =>
            {
                if raw_text != text
                    || source
                        .attr(ibcmd_schema::characteristics::SOURCE_ATTRIBUTE)
                        .is_none_or(|from| !from.is_empty())
                {
                    bail!(
                        "an unresolved characteristic standard attribute requires its exact marker and an empty source"
                    );
                }
                brace_list![num(i64::from(
                    ibcmd_schema::characteristics::orphan_standard_attribute_marker(text).unwrap()
                ))]
            }
            _ if text.starts_with("0:") => {
                let uuid = ibcmd_core::identity::ObjectUuid::parse(&text[2..])
                    .map_err(|error| anyhow!("invalid unresolved characteristic field: {error}"))?;
                brace_list![num(0), Brace::uuid(&uuid.to_string())]
            }
            _ => self.field_ref(text)?,
        };
        Ok(brace_list![num(1), field, num(0)])
    }

    /// Direct `ChildObjects` elements with this tag, in document order.
    pub fn children(&self, tag: &str) -> Vec<&'a Element> {
        self.xml
            .child_objects()
            .map(|children| {
                children
                    .children
                    .iter()
                    .filter(|child| child.name == tag)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Owned commands, each `{{0,<command>},0}` or `{{0,{0,0,0,<command>}},0}`.
    pub fn commands(&self, wrapper: CommandWrapper) -> Result<Vec<Brace>> {
        self.children("Command")
            .into_iter()
            .map(|command| {
                let body = self.command(command)?;
                let inner = match wrapper {
                    CommandWrapper::Owner => brace_list![num(0), num(0), num(0), body],
                    CommandWrapper::Bare => body,
                };
                Ok(brace_list![brace_list![num(0), inner], num(0)])
            })
            .collect()
    }

    /// `{1,{2,<uuid>,<command value>},{9,...}}`.
    fn command(&self, element: &Element) -> Result<Brace> {
        let properties = child_properties(element)?;
        let uuid = element_uuid(element)?;
        let group = properties
            .child_text("Group")
            .map(str::trim)
            .unwrap_or_default();
        let group = match builtin_command_group(group) {
            Some(uuid) => uuid.to_string(),
            None => self
                .resolve(group)
                .with_context(|| format!("command group of {}", self.full))?,
        };
        let record = brace_list![
            num(9),
            self.picture(properties.child("Picture"))?,
            code_of(
                properties,
                "Representation",
                &[
                    ("Text", 0),
                    ("Picture", 1),
                    ("PictureAndText", 2),
                    ("Auto", 3)
                ],
            )?,
            localized(properties.child("ToolTip")),
            num(1),
            shortcut(properties.child_text("Shortcut").unwrap_or_default())?,
            num(0),
            brace_list![num(1), Brace::uuid(&group)],
            crate::metadata_model::types::type_pattern(
                properties.child("CommandParameterType"),
                self.cx
            )?,
            md_base(&uuid, properties),
            flag_of(properties, "ModifiesData")?,
            code_of(
                properties,
                "ParameterUseMode",
                &[("Single", 0), ("Multiple", 1)]
            )?,
            code_of(
                properties,
                "OnMainServerUnavalableBehavior",
                crate::metadata_model::common::MAIN_SERVER_UNAVAILABLE_BEHAVIORS,
            )?,
        ];
        Ok(brace_list![
            num(1),
            brace_list![num(2), Brace::uuid(&uuid), Brace::uuid(COMMAND_VALUE)],
            record,
        ])
    }

    /// `{4,<present>,<value>,"",<x>,<y>,<load transparent>,0,""}` -> `<Picture>`
    /// through the shared picture codec.
    pub fn picture(&self, element: Option<&Element>) -> Result<Brace> {
        let picture = crate::metadata_model::projection::picture_from_xml(element)?;
        crate::metadata_model::projection::picture_brace_for_context(&picture, self.cx)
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

fn lookup(table: &[(&str, i64)], name: &str) -> Option<i64> {
    table
        .iter()
        .find_map(|(candidate, value)| (*candidate == name).then_some(*value))
}

fn child_properties(element: &Element) -> Result<&Element> {
    element
        .child("Properties")
        .ok_or_else(|| anyhow!("<{}> has no <Properties>", element.name))
}

fn element_uuid(element: &Element) -> Result<String> {
    element
        .attr("uuid")
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| anyhow!("<{}> has no uuid", element.name))
}

fn flag_of(properties: &Element, name: &str) -> Result<Brace> {
    if crate::metadata_model::absent_on_adopted(properties, name) {
        return Ok(num(0));
    }
    let text = properties
        .child_text(name)
        .ok_or_else(|| anyhow!("no <{name}>"))?;
    match text.trim() {
        "true" => Ok(num(1)),
        "false" => Ok(num(0)),
        other => bail!("<{name}> is {other:?}, not a boolean"),
    }
}

fn code_of(properties: &Element, name: &str, table: &[(&str, i64)]) -> Result<Brace> {
    if crate::metadata_model::absent_on_adopted(properties, name) {
        return table
            .first()
            .map(|(_, v)| num(*v))
            .ok_or_else(|| anyhow!("empty code table for {name}"));
    }
    let text = properties
        .child_text(name)
        .ok_or_else(|| anyhow!("no <{name}>"))?
        .trim();
    lookup(table, text)
        .map(num)
        .ok_or_else(|| anyhow!("<{name}> value {text:?} is not mapped"))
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

/// The platform's command groups, by the names the XML writes.
fn builtin_command_group(name: &str) -> Option<&'static str> {
    ibcmd_format_schema::form_commands::common_command_group_uuid(name)
}

/// The platform pictures a reference stores as a bare negative code.
/// `{0,<virtual-key code>,<modifiers>}` of a `<Shortcut>`, Shift 4, Ctrl 8,
/// Alt 16; `{0,0,0}` when empty.
fn shortcut(text: &str) -> Result<Brace> {
    let (code, mask) = ibcmd_format_schema::form::parse_shortcut_tuple(
        text,
        true,
        ibcmd_format_schema::form::ShortcutKeySet::Extended,
    )
    .map_err(|err| anyhow!("{err}"))?;
    Ok(brace_list![
        num(0),
        num(i64::from(code)),
        num(i64::from(mask))
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata_model::brace::serialize;
    use ibcmd_restructure::descriptor::TsWrapper;

    fn text(node: &Brace) -> String {
        serialize(node).replace("\r\n", "")
    }

    #[test]
    fn shortcuts_are_virtual_key_and_modifier_mask() {
        assert_eq!(text(&shortcut("").unwrap()), "{0,0,0}");
        assert_eq!(text(&shortcut("F3").unwrap()), "{0,114,0}");
        assert_eq!(text(&shortcut("Ctrl+Alt+F").unwrap()), "{0,70,24}");
        assert_eq!(text(&shortcut("Ctrl+Shift+Num +").unwrap()), "{0,107,12}");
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
