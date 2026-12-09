//! READ: байты тела формы → [`FormBody`] (§1.0 тотальность: каждый узел claim'ится или
//! ошибка). Мирроринг `write.rs`; обе формы (EDT/Designer) через [`FormDialect`].

// Shared imports live here in `read/mod.rs`; submodules pull them in via `use super::*`
// (a child glob-import sees the parent module's private `use` aliases too).
use super::fields::{Region, read_fields_designer, read_fields_edt};
use super::projection::read_form_attrs;
use super::tables;
use super::{
    CORE_NS_URI, FORM_COMMAND_BAR_NAME, FORM_NS_URI, FormDialect, FormError, SCHEMA_NS_URI,
    SETTINGS_NS_URI, XSI_NS_URI, designer_envelope, detect_form_profile, edt_envelope,
    witnessed_form_versions,
};
use crate::descriptor::Element;
use crate::value_codec::{self, ValueDialect};
use crate::{EolStyle, parse, type_codec};
use morph1c_core::ir::value::{PropertyValue, Token};
use morph1c_core::ir::{
    AdditionalColumns, AutoCommandBar, ContextMenuBody, DcsAvailableValue, DcsCalculatedField,
    DcsChoiceParameter, DcsCorValue, DcsField, DcsInputParameter, DcsItem, DcsListSettings,
    DcsOrderExpression, DcsParamValue,
    DcsParameter, DcsPresentation, DcsRightValue, DcsSettingsGroup, DcsSettingsParameterValue,
    DcsUseRestriction, DecoratorBody, DecoratorRef, DocumentFormInfo, DynamicListAttrExt,
    DynamicListExt, FontRef, FormBody, FormCiItem, FormCommand, FormControlKind, FormDataAttribute,
    FormEvent, FormItem, FormParameter, FormRootExtInfo, REPORT_FORM_AUTO, ReportFormInfo,
    TooltipBody, TypeSpec,
};
// `MxlSpreadsheetSettings` — по полному пути модуля (не через re-export `ir::mod`, вне границ лейна).
use morph1c_core::ir::form::{
    MxlLanguageInfo, MxlLanguageSettings, MxlNode, MxlSpreadsheetSettings,
};
use morph1c_core::spec::forms::command as fc;
use morph1c_core::spec::forms::controls::label_decoration as ld;
use morph1c_core::spec::forms::controls::table as tb;

mod common;
mod dcs_settings;
mod designer;
mod designer_controls;
mod designer_dcs;
mod edt;
mod edt_controls;
mod edt_dcs;
mod font;
mod mxl;
#[cfg(any())]
mod tests;

pub(crate) use common::*;
pub(crate) use dcs_settings::*;
pub(crate) use designer::*;
pub(crate) use designer_controls::*;
pub(crate) use designer_dcs::*;
pub(crate) use edt::*;
pub(crate) use edt_controls::*;
pub(crate) use edt_dcs::*;
pub(crate) use font::*;
pub(crate) use mxl::*;

/// Прочитать байты тела формы в [`FormBody`] (byte-exact-обратимо).
pub fn read_form(dialect: FormDialect, bytes: &[u8]) -> Result<FormBody, FormError> {
    // EDT bodies have no version attribute. The standalone API uses the same
    // SSL default as its writer; whole-project callers retain their explicit
    // source version. Native bodies still derive their version from the root.
    if dialect == FormDialect::Edt && morph1c_core::version::current_source_version().is_none() {
        return morph1c_core::version::with_source_version(Some(morph1c_core::version::SSL), || {
            read_form_current(dialect, bytes)
        });
    }
    read_form_current(dialect, bytes)
}

fn read_form_current(dialect: FormDialect, bytes: &[u8]) -> Result<FormBody, FormError> {
    // The declaration separator binds structural framing independently of text.
    let edt_lf = dialect == FormDialect::Edt
        && bytes
            .strip_prefix(edt_envelope().decl.as_bytes())
            .is_some_and(|rest| rest.starts_with(b"\n"));
    // LF-framed current EDT sources do not expand authored text LF into CRLF.
    // Preserve explicit CR characters in their typed values; keep legacy CRLF
    // decoding on its existing normalization policy.
    let descriptor = if edt_lf {
        crate::read::with_verbatim_in_text_eol(|| parse(bytes))
    } else {
        parse(bytes)
    }?;
    let env = descriptor.bytes_env;
    let want = match dialect {
        FormDialect::Edt => edt_envelope(),
        FormDialect::Designer => designer_envelope(),
    };
    if env.bom != want.bom {
        return Err(FormError::Envelope(format!(
            "BOM mismatch: found {}",
            env.bom
        )));
    }

    if env.eol != EolStyle::Crlf && !edt_lf {
        return Err(FormError::Envelope(format!(
            "must be CRLF, found {:?}",
            env.eol
        )));
    }
    match descriptor.decl.as_deref() {
        Some(d) if d == want.decl => {}
        other => return Err(FormError::Envelope(format!("unexpected decl: {other:?}"))),
    }
    let root = descriptor.root;
    validate_qname_bindings(&root, &std::collections::BTreeMap::new())?;
    capture_namespace_scopes(&root)?;
    let mut body = match dialect {
        FormDialect::Edt => read_edt(&root),
        FormDialect::Designer => {
            let mut presence = std::collections::BTreeMap::new();
            if root
                .attr("version")
                .is_some_and(|attribute| attribute.value == "2.20")
            {
                collect_xml220_checkbox_presence(&root, &mut presence)?;
            }
            let mut body = read_designer(&root)?;
            body.designer_checkbox_auto_presence = presence;
            body.designer_path_spelling = true;
            Ok(body)
        }
    }?;
    body.source_edt_lf = edt_lf;
    // Both readers have already rejected every unclaimed node/attribute.
    body.source_xml221_default_presence = super::wire_order::capture_xml221_default_presence(dialect, &root)?;
    body.source_wire_order = Some(super::wire_order::capture(dialect, &root, &body)?);
    if dialect == FormDialect::Designer {
        let profile = root.attr("version").and_then(|v| detect_form_profile(&v.value))
            .ok_or_else(|| FormError::Frame("native availability requires a validated profile".into()))?;
        body.availability_source_form_dependency = Some(super::availability::source_form_dependency_sha256(&body, profile.format)?);
    }
    Ok(body)
}

fn collect_xml220_checkbox_presence(
    element: &Element,
    out: &mut std::collections::BTreeMap<i64, bool>,
) -> Result<(), FormError> {
    if element.prefix.is_empty() && element.local == "CheckBoxField" {
        let ty = element
            .children
            .iter()
            .find(|child| child.prefix.is_empty() && child.local == "CheckBoxType");
        if ty.is_none_or(|ty| ty.text == "Auto") {
            let id = element
                .attr("id")
                .ok_or_else(|| FormError::Frame("checkbox has no id".into()))?
                .value
                .parse::<i64>()
                .map_err(|_| FormError::Frame("checkbox id is not an integer".into()))?;
            if out.insert(id, ty.is_some()).is_some() {
                return Err(FormError::Frame(
                    "duplicate checkbox id in spelling facet".into(),
                ));
            }
        }
    }
    for child in &element.children {
        collect_xml220_checkbox_presence(child, out)?;
    }
    Ok(())
}

fn validate_qname_bindings(
    element: &Element,
    inherited: &std::collections::BTreeMap<String, String>,
) -> Result<(), FormError> {
    let mut namespaces = inherited.clone();
    for attribute in &element.attrs {
        if let Some(prefix) = attribute.name.strip_prefix("xmlns:") {
            namespaces.insert(prefix.into(), attribute.value.clone());
        }
    }
    if let Some(attribute) = element.attr("xsi:type") {
        if namespaces.get("xsi").map(String::as_str) != Some(XSI_NS_URI) {
            return Err(FormError::Envelope(
                "xsi:type requires the XML Schema instance namespace".into(),
            ));
        }
        if let Some((prefix, local)) = attribute.value.split_once(':') {
            // `core` — ДИАЛЕКТ-ФИКСИРОВАННЫЙ префикс EDT-модели (`http://g5.1c.ru/v8/dt/mcore`;
            // ридеры сопоставляют литералы `core:…` без QName-резолва). Current-EDT 2026.2
            // writer ОПУСКАЕТ `xmlns:core` в форме, где core-prefix появляется только на
            // `picture` команды (`StdPicture.MarkToDelete`; ZUP-witness
            // ВК_РегистрацияСтороннихЛиц.ФормаДокумента) — принимаем необъявленный `core`
            // как well-known mcore-namespace, прочие unbound-префиксы по-прежнему §1.0-отказ.
            let bound = namespaces.get(prefix).is_some_and(|uri| !uri.is_empty())
                || prefix == "core";
            if local.is_empty() || !bound {
                return Err(FormError::Envelope("xsi:type uses an unbound QName".into()));
            }
        }
    }
    for child in &element.children {
        validate_qname_bindings(child, &namespaces)?;
    }
    Ok(())
}

fn capture_namespace_scopes(root: &Element) -> Result<(), FormError> {
    use std::collections::BTreeMap;
    use std::sync::Arc;
    let initial = Arc::new(BTreeMap::from([
        (String::new(), String::new()),
        ("xml".into(), "http://www.w3.org/XML/1998/namespace".into()),
    ]));
    let mut pending = vec![(root, initial)];
    while let Some((element, inherited)) = pending.pop() {
        let scope = if element.attrs.iter().any(|a| a.name == "xmlns" || a.name.starts_with("xmlns:")) {
            let mut scope = (*inherited).clone();
            mxl::bind_mxl_namespaces(element, &mut scope)?;
            Arc::new(scope)
        } else { inherited };
        *element.resolved_namespace_scope.borrow_mut() = Some(scope.clone());
        for child in element.children.iter().rev() { pending.push((child, scope.clone())); }
    }
    Ok(())
}

/// Claim корневые ns-атрибуты + сверка. Возвращает ошибку при несоответствии.
pub(super) fn claim_root_ns(root: &Element, want: &[(&str, &str)]) -> Result<(), FormError> {
    for (name, uri) in want {
        let a = root
            .attr(name)
            .ok_or_else(|| FormError::Envelope(format!("missing root {name}")))?;
        if a.value != *uri {
            return Err(FormError::Envelope(format!(
                "root {name}={:?} want {uri:?}",
                a.value
            )));
        }
        a.claimed.set(true);
    }
    Ok(())
}

/// Диагностика §1.0: пути невостребованных узлов дерева (`родитель>ребёнок`, `@attr`,
/// `#text`). Форм-локальный обход (`descriptor.rs` — вне границ этого среза), чтобы
/// сообщение об ошибке тотальности называло КОНКРЕТНЫЙ незакрытый узел, а не только число.
pub(super) fn unclaimed_labels(root: &Element) -> Vec<String> {
    fn tag(el: &Element) -> String {
        if el.prefix.is_empty() {
            el.local.clone()
        } else {
            format!("{}:{}", el.prefix, el.local)
        }
    }
    fn walk(el: &Element, path: &str, out: &mut Vec<String>) {
        if !el.claimed.get() {
            out.push(path.to_string());
        }
        if !el.text.is_empty() && !el.text_claimed.get() {
            out.push(format!("{path}#text"));
        }
        for a in &el.attrs {
            if !a.claimed.get() {
                out.push(format!("{path}@{}", a.name));
            }
        }
        for c in &el.children {
            walk(c, &format!("{path}>{}", tag(c)), out);
        }
    }
    let mut out = Vec::new();
    walk(root, &tag(root), &mut out);
    out
}
