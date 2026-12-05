//! usedMobileApplicationFunctionalities — nested список функциональностей мобильного приложения.

use super::*;
use morph1c_core::ir::value::Lang;

/// Default (ordinal 0) literal of `RequiredMobileApplicationPermissionMessages`:
/// EDT omits `<permission>` when equal to this value, while Designer writes it explicitly.
const PERMISSION_MESSAGE_DEFAULT: &str = "Biometrics";
const PERMISSION_MESSAGE_TAG: &str = "permissionMessage";

// ============================================================================
// usedMobileApplicationFunctionalities — nested список. EDT (sparse) и Designer (dense)
//   РАСХОДЯТСЯ по КОДИРОВАНИЮ одного и того же значения:
// EDT:      <usedMobileApplicationFunctionalities><functionality>[<functionality>F]
//             <use>true|false</use></functionality>…</usedMobileApplicationFunctionalities>
//           — ТОЛЬКО use=true строки; имя ОПУЩЕНО для первого литерала перечисления
//             (Biometrics — EMF-дефолт).
// Designer: <UsedMobileApplicationFunctionalities><app:functionality>[<app:functionality>F]
//             <app:use>…</app:use></app:functionality>…</UsedMobileApplicationFunctionalities>
//           — ПОЛНЫЙ dense-список ВСЕХ функциональностей платформы в фиксированном
//             порядке [MOBILE_FUNCTIONALITY_TABLE] с явными use-флагами.
// КАНОН IR = EDT-sparse: List([ List([Str(имя|""=Biometrics), Bool(true)]) ]).
// Designer-decode РЕДУЦИРУЕТ dense→sparse с §1.0-самопроверкой (re-expand обязан
// воспроизвести исходные строки — иначе незасвидетельствованная форма, громкий отказ);
// designer-emit РАЗВОРАЧИВАЕТ sparse→dense по таблице. (host claimed locate'ом.)
// ============================================================================

/// Полный dense-список функциональностей мобильного приложения в порядке Designer-дампа
/// платформы (WITNESSED: 38 имён, идентичны в coverage s1..s15 (8.3.27), SSL 8.5.1 и
/// 24 factory-пробах — порядок стабилен между версиями формата 2.21).
const MOBILE_FUNCTIONALITY_TABLE: &[&str] = &[
    "Biometrics",
    "Location",
    "BackgroundLocation",
    "BluetoothPrinters",
    "WiFiPrinters",
    "Contacts",
    "Calendars",
    "PushNotifications",
    "LocalNotifications",
    "InAppPurchases",
    "PersonalComputerFileExchange",
    "Ads",
    "NumberDialing",
    "CallProcessing",
    "CallLog",
    "AutoSendSMS",
    "ReceiveSMS",
    "SMSLog",
    "Camera",
    "Microphone",
    "MusicLibrary",
    "PictureAndVideoLibraries",
    "AudioPlaybackAndVibration",
    "BackgroundAudioPlaybackAndVibration",
    "InstallPackages",
    "OSBackup",
    "ApplicationUsageStatistics",
    "BarcodeScanning",
    "BackgroundAudioRecording",
    "AllFilesAccess",
    "Videoconferences",
    "NFC",
    "DocumentScanning",
    "SpeechToText",
    "Geofences",
    "IncomingShareRequests",
    "AllIncomingShareRequestsTypesProcessing",
    "TextToSpeech",
];

/// Имя перечисления мобильных функциональностей в EDT-метамодели — ключ since-таблицы
/// литералов (`inventory/enums.jsonl`).
const MOBILE_FUNCTIONALITY_ENUM: &str = "MobileApplicationFunctionalities";

/// Таблица функциональностей, СУЩЕСТВУЮЩИХ в версии формата `version` (§1.5).
///
/// Плотная таблица — это полный набор литералов перечисления СВОЕЙ версии, а набор растёт:
/// WITNESSED (`.fixtures/versions/probes/configuration_mobile_func/`) дамп 2.17 несёт 37
/// строк, 2.20 — 38 (добавился `TextToSpeech`, since 8.3.25). Читать дамп 2.17 таблицей
/// 2.21 нельзя: лишняя строка → отказ «dense shape mismatch».
///
/// Порядок берётся из ВИТНЕСС-таблицы (порядок Designer-дампа), а гейт — из инвентаря;
/// сверка «состав таблицы == литералы перечисления» — тест `dense_table_matches_inventory`.
fn mobile_functionality_table(version: FormatVersion) -> Vec<&'static str> {
    MOBILE_FUNCTIONALITY_TABLE
        .iter()
        .copied()
        .filter(|name| literal_available_in(MOBILE_FUNCTIONALITY_ENUM, name, version))
        .collect()
}

/// Dense-строки Designer → канонический sparse (только use=true; имя первого литерала
/// таблицы канонизируется в `""` — EDT-спеллинг EMF-дефолта).
fn reduce_mobile_functionalities(rows: &[PropertyValue]) -> Result<Vec<PropertyValue>, String> {
    let mut sparse = Vec::new();
    for row in rows {
        let cells = match row {
            PropertyValue::List(c) if c.len() == 2 => c,
            _ => return Err("mobile functionality row must be List([name, use])".into()),
        };
        let name = match &cells[0] {
            PropertyValue::Str(s) => s.as_str(),
            other => {
                return Err(format!(
                    "functionality name must be Str, got {:?}",
                    other.kind()
                ))
            }
        };
        let used = match &cells[1] {
            PropertyValue::Bool(b) => *b,
            other => {
                return Err(format!(
                    "functionality use must be Bool, got {:?}",
                    other.kind()
                ))
            }
        };
        if used {
            let canon = if name == MOBILE_FUNCTIONALITY_TABLE[0] {
                ""
            } else {
                name
            };
            sparse.push(PropertyValue::List(vec![
                PropertyValue::Str(canon.to_string()),
                PropertyValue::Bool(true),
            ]));
        }
    }
    Ok(sparse)
}

/// Канонический sparse → dense-строки Designer: ВСЯ таблица ВЕРСИИ в фиксированном
/// порядке, use=true у перечисленных. Имя вне таблицы — громкий отказ (§1.0 — не тихий
/// дроп); в т.ч. функциональность, которой в ТАРГЕТ-версии ещё НЕ СУЩЕСТВУЕТ: её нельзя
/// ни эмитить, ни молча выбросить — это потеря при downgrade (см. `--v8version`).
fn expand_mobile_functionalities(
    sparse: &[PropertyValue],
    version: FormatVersion,
) -> Result<Vec<PropertyValue>, String> {
    let table = mobile_functionality_table(version);
    let mut used: Vec<bool> = vec![false; table.len()];
    for row in sparse {
        let cells = match row {
            PropertyValue::List(c) if c.len() == 2 => c,
            _ => return Err("mobile functionality row must be List([name, use])".into()),
        };
        let name = match &cells[0] {
            PropertyValue::Str(s) => s.as_str(),
            other => {
                return Err(format!(
                    "functionality name must be Str, got {:?}",
                    other.kind()
                ))
            }
        };
        let flag = match &cells[1] {
            PropertyValue::Bool(b) => *b,
            other => {
                return Err(format!(
                    "functionality use must be Bool, got {:?}",
                    other.kind()
                ))
            }
        };
        let resolved = if name.is_empty() {
            MOBILE_FUNCTIONALITY_TABLE[0]
        } else {
            name
        };
        let idx = table.iter().position(|n| *n == resolved).ok_or_else(|| {
            if MOBILE_FUNCTIONALITY_TABLE.contains(&resolved) {
                // Литерал платформе ИЗВЕСТЕН, но введён ПОЗЖЕ таргета: тихо выбросить его
                // из плотной таблицы значило бы потерять свойство при downgrade (§1.0).
                format!(
                    "mobile functionality {resolved:?} does not exist in format {version} \
                     (introduced later) — refusing to silently drop it (§1.0)"
                )
            } else {
                format!(
                    "mobile functionality {resolved:?} is not in the witnessed platform table \
                     (§1.0 — refusing to emit a Designer dense list that silently drops it)"
                )
            }
        })?;
        used[idx] = flag;
    }
    Ok(table
        .iter()
        .zip(used)
        .map(|(name, flag)| {
            PropertyValue::List(vec![
                PropertyValue::Str((*name).to_string()),
                PropertyValue::Bool(flag),
            ])
        })
        .collect())
}

fn decode_permission_message(
    pm: &Element,
    app_ns: &str,
) -> Result<PropertyValue, String> {
    if !pm.attrs.is_empty() || !pm.text.is_empty() {
        return Err("<permissionMessage> must be attribute-less, no text".into());
    }
    pm.claim();
    let mut permission: Option<String> = None;
    let mut description: Vec<(Lang, String)> = Vec::new();
    let mut seen_description = false;
    for c in &pm.children {
        if c.prefix != app_ns {
            return Err(format!(
                "<permissionMessage> child <{}> wrong ns",
                qname(c)
            ));
        }
        match c.local.as_str() {
            "permission" => {
                if permission.is_some() || seen_description {
                    return Err(
                        "<permissionMessage>/<permission> duplicated or out of order".into(),
                    );
                }
                if !c.attrs.is_empty() || !c.children.is_empty() {
                    return Err("<permissionMessage>/<permission> must be text leaf".into());
                }
                c.claim_with_text();
                permission = Some(c.text.clone());
            }
            "description" => {
                if !c.attrs.is_empty() || !c.text.is_empty() {
                    return Err(
                        "<permissionMessage>/<description> must be attribute-less, no text".into(),
                    );
                }
                if app_ns == "app" {
                    if seen_description {
                        return Err(
                            "Designer <app:permissionMessage> has duplicate <app:description>"
                                .into(),
                        );
                    }
                    c.claim();
                    for item in &c.children {
                        if item.local != "item" || item.prefix != "v8" {
                            return Err(format!(
                                "<app:description>: expected <v8:item>, got <{}>",
                                qname(item)
                            ));
                        }
                        if !item.attrs.is_empty() || !item.text.is_empty() {
                            return Err("<v8:item> must be attribute-less, no text".into());
                        }
                        item.claim();
                        let mut it = item.children.iter();
                        let lang_el = match it.next() {
                            Some(e) if e.local == "lang" && e.prefix == "v8" => e,
                            Some(e) => {
                                return Err(format!(
                                    "<app:description>: expected <v8:lang>, got <{}>",
                                    qname(e)
                                ))
                            }
                            None => return Err("<app:description>: <v8:item> missing <v8:lang>".into()),
                        };
                        let content_el = match it.next() {
                            Some(e) if e.local == "content" && e.prefix == "v8" => e,
                            Some(e) => {
                                return Err(format!(
                                    "<app:description>: expected <v8:content>, got <{}>",
                                    qname(e)
                                ))
                            }
                            None => {
                                return Err("<app:description>: <v8:item> missing <v8:content>".into())
                            }
                        };
                        if let Some(extra) = it.next() {
                            return Err(format!(
                                "<app:description>: unexpected extra child <{}>",
                                qname(extra)
                            ));
                        }
                        lang_el.claim_with_text();
                        content_el.claim_with_text();
                        description.push((Lang::new(lang_el.text.clone()), content_el.text.clone()));
                    }
                } else {
                    // EDT: sibling <description><key>lang</key><value>text</value></description>.
                    c.claim();
                    let mut it = c.children.iter();
                    let key_el = match it.next() {
                        Some(e) if e.local == "key" && e.prefix.is_empty() => e,
                        Some(e) => {
                            return Err(format!(
                                "<description>: expected <key>, got <{}>",
                                qname(e)
                            ))
                        }
                        None => return Err("<description>: missing <key>".into()),
                    };
                    let val_el = match it.next() {
                        Some(e) if e.local == "value" && e.prefix.is_empty() => e,
                        Some(e) => {
                            return Err(format!(
                                "<description>: expected <value>, got <{}>",
                                qname(e)
                            ))
                        }
                        None => return Err("<description>: missing <value>".into()),
                    };
                    if let Some(extra) = it.next() {
                        return Err(format!(
                            "<description>: unexpected extra child <{}>",
                            qname(extra)
                        ));
                    }
                    key_el.claim_with_text();
                    val_el.claim_with_text();
                    description.push((Lang::new(key_el.text.clone()), val_el.text.clone()));
                }
                seen_description = true;
            }
            other => {
                return Err(format!(
                    "<permissionMessage>: unexpected child <{other}>"
                ))
            }
        }
    }
    let perm_canon = match permission.as_deref() {
        None | Some("") | Some(PERMISSION_MESSAGE_DEFAULT) => String::new(),
        Some(other) => other.to_string(),
    };
    Ok(PropertyValue::List(vec![
        PropertyValue::Str(PERMISSION_MESSAGE_TAG.to_string()),
        PropertyValue::Str(perm_canon),
        PropertyValue::Localized(description),
    ]))
}

/// Декодировать `<…MobileApplicationFunctionalities>` (host claimed). `app_ns` — префикс
/// внутренних тегов (`""` EDT / `"app"` Designer).
pub fn decode_mobile_functionalities(
    host: &Element,
    app_ns: &str,
    version: FormatVersion,
) -> Decoded {
    if !host.attrs.is_empty() || !host.text.is_empty() {
        return Decoded::Error(
            "MobileApplicationFunctionalities host must be attribute-less, no text".into(),
        );
    }
    let mut rows: Vec<PropertyValue> = Vec::new();
    let mut perm_rows: Vec<PropertyValue> = Vec::new();
    for f in &host.children {
        if f.prefix != app_ns {
            return Decoded::Error(format!(
                "MobileFunctionalities: unexpected child <{}>",
                qname(f)
            ));
        }
        if f.local == PERMISSION_MESSAGE_TAG {
            match decode_permission_message(f, app_ns) {
                Ok(pm) => perm_rows.push(pm),
                Err(e) => return Decoded::Error(e),
            }
            continue;
        }
        if f.local != "functionality" || !perm_rows.is_empty() {
            return Decoded::Error(format!(
                "MobileFunctionalities: expected <functionality>, got <{}>",
                qname(f)
            ));
        }
        if !f.attrs.is_empty() || !f.text.is_empty() {
            return Decoded::Error("<functionality> must be attribute-less, no text".into());
        }
        f.claim();
        let mut name = String::new();
        let mut use_val: Option<bool> = None;
        for c in &f.children {
            if c.prefix != app_ns {
                return Decoded::Error(format!("<functionality> child <{}> wrong ns", qname(c)));
            }
            match c.local.as_str() {
                "functionality" => {
                    if !c.attrs.is_empty() || !c.children.is_empty() {
                        return Decoded::Error(
                            "<functionality>/<functionality> must be text leaf".into(),
                        );
                    }
                    c.claim_with_text();
                    name = c.text.clone();
                }
                "use" => {
                    if !c.attrs.is_empty() || !c.children.is_empty() {
                        return Decoded::Error("<functionality>/<use> must be text leaf".into());
                    }
                    c.claim_with_text();
                    use_val = Some(match c.text.as_str() {
                        "true" => true,
                        "false" => false,
                        other => {
                            return Decoded::Error(format!(
                                "<use> must be true/false, got {other:?}"
                            ))
                        }
                    });
                }
                other => {
                    return Decoded::Error(format!("<functionality>: unexpected child <{other}>"))
                }
            }
        }
        let u = match use_val {
            Some(u) => u,
            None => return Decoded::Error("<functionality> missing <use> (§1.0)".into()),
        };
        rows.push(PropertyValue::List(vec![
            PropertyValue::Str(name),
            PropertyValue::Bool(u),
        ]));
    }
    // Designer (app_ns="app"): dense → канонический sparse, с §1.0-самопроверкой —
    // обратная экспансия ОБЯЗАНА воспроизвести исходные dense-строки (полная таблица в
    // фиксированном порядке, явные имена). Иное — незасвидетельствованная форма, громко.
    if app_ns == "app" && !rows.is_empty() {
        let mut sparse = match reduce_mobile_functionalities(&rows) {
            Ok(s) => s,
            Err(e) => return Decoded::Error(e),
        };
        match expand_mobile_functionalities(&sparse, version) {
            Ok(re) if re == rows => {
                sparse.extend(perm_rows);
                return Decoded::Present(PropertyValue::List(sparse));
            }
            Ok(_) => {
                return Decoded::Error(
                    "Designer mobile-functionality list does not match the witnessed dense \
                     shape (full platform table, fixed order, explicit names) — refusing a \
                     lossy sparse reduction (§1.0)"
                        .into(),
                )
            }
            Err(e) => return Decoded::Error(e),
        }
    }
    rows.extend(perm_rows);
    Decoded::Present(PropertyValue::List(rows))
}

/// Claim `<…MobileApplicationFunctionalities>` (host claimed; claim внутренности).
pub fn claim_mobile_functionalities(host: &Element, app_ns: &str, version: FormatVersion) {
    let _ = decode_mobile_functionalities(host, app_ns, version);
}

fn emit_permission_message(
    app_ns: &str,
    cells: &[PropertyValue],
) -> Result<OutElement, String> {
    let perm = match &cells[1] {
        PropertyValue::Str(s) => s.as_str(),
        other => {
            return Err(format!(
                "permissionMessage permission must be Str, got {:?}",
                other.kind()
            ))
        }
    };
    let desc = match &cells[2] {
        PropertyValue::Localized(pairs) => pairs,
        other => {
            return Err(format!(
                "permissionMessage description must be Localized, got {:?}",
                other.kind()
            ))
        }
    };
    let mut pm = OutElement::branch(app_ns, PERMISSION_MESSAGE_TAG);
    if app_ns == "app" {
        let perm_name = if perm.is_empty() {
            PERMISSION_MESSAGE_DEFAULT
        } else {
            perm
        };
        pm.push(OutElement::leaf(app_ns, "permission", perm_name.to_string()));
        if desc.is_empty() {
            pm.push(OutElement::self_closing(app_ns, "description"));
        } else {
            let mut d = OutElement::branch(app_ns, "description");
            for (lang, text) in desc {
                let mut item = OutElement::branch("v8", "item");
                item.push(OutElement::leaf("v8", "lang", lang.as_str().to_string()));
                item.push(OutElement::leaf("v8", "content", text.clone()));
                d.push(item);
            }
            pm.push(d);
        }
    } else {
        if !perm.is_empty() && perm != PERMISSION_MESSAGE_DEFAULT {
            pm.push(OutElement::leaf("", "permission", perm.to_string()));
        }
        for (lang, text) in desc {
            let mut d = OutElement::branch("", "description");
            d.push(OutElement::leaf("", "key", lang.as_str().to_string()));
            d.push(OutElement::leaf("", "value", text.clone()));
            pm.push(d);
        }
    }
    Ok(pm)
}

/// Эмитировать `<…MobileApplicationFunctionalities>` (host-тег/ns — из локуса; внутренний
/// `app_ns` — `""` EDT / `"app"` Designer). Пустой → self-closing.
pub fn emit_mobile_functionalities(
    ns: &str,
    tag: &str,
    app_ns: &str,
    value: &PropertyValue,
    version: FormatVersion,
) -> Result<OutElement, String> {
    let all_rows = match value {
        PropertyValue::List(l) => l,
        other => {
            return Err(format!(
                "MobileFunctionalities must be List, got {:?}",
                other.kind()
            ))
        }
    };
    let mut func_rows: Vec<PropertyValue> = Vec::new();
    let mut perm_rows: Vec<&[PropertyValue]> = Vec::new();
    for row in all_rows {
        let cells = match row {
            PropertyValue::List(c) => c,
            other => {
                return Err(format!(
                    "MobileFunctionalities row must be List, got {:?}",
                    other.kind()
                ))
            }
        };
        if cells.len() == 3
            && matches!(&cells[0], PropertyValue::Str(t) if t == PERMISSION_MESSAGE_TAG)
        {
            perm_rows.push(cells.as_slice());
        } else if cells.len() == 2 {
            if !perm_rows.is_empty() {
                return Err(
                    "MobileFunctionalities functionality row cannot follow permissionMessage"
                        .into(),
                );
            }
            func_rows.push(row.clone());
        } else {
            return Err(format!(
                "MobileFunctionalities row must be [name, use] or [permissionMessage, perm, desc], got {}",
                cells.len()
            ));
        }
    }
    // Designer (app_ns="app"): канонический sparse → полный dense-список по таблице
    // (обратная операция decode-редукции; см. модульный комментарий секции).
    let rows = if app_ns == "app" && !func_rows.is_empty() {
        expand_mobile_functionalities(&func_rows, version)?
    } else {
        func_rows
    };
    if rows.is_empty() && perm_rows.is_empty() {
        return Ok(OutElement::self_closing(ns, tag));
    }
    let mut host = OutElement::branch(ns, tag);
    for row in &rows {
        let cells = match row {
            PropertyValue::List(c) => c,
            _ => unreachable!("validated above"),
        };
        let name = match &cells[0] {
            PropertyValue::Str(s) => s,
            other => {
                return Err(format!(
                    "functionality name must be Str, got {:?}",
                    other.kind()
                ))
            }
        };
        let use_val = match &cells[1] {
            PropertyValue::Bool(b) => *b,
            other => {
                return Err(format!(
                    "functionality use must be Bool, got {:?}",
                    other.kind()
                ))
            }
        };
        let mut f = OutElement::branch(app_ns, "functionality");
        if !name.is_empty() {
            f.push(OutElement::leaf(app_ns, "functionality", name.clone()));
        }
        f.push(OutElement::leaf(
            app_ns,
            "use",
            if use_val { "true" } else { "false" },
        ));
        host.push(f);
    }
    for pm in perm_rows {
        host.push(emit_permission_message(app_ns, pm)?);
    }
    Ok(host)
}
