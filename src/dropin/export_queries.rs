//! Native query stdout/file protocols, measured on 8.5.1.1592.
use super::{
    EXIT_FAILED, EXIT_UNSUPPORTED, export_args,
    parse::{ExportQueryKind, ExportQueryRequest},
};
use crate::infobase::{UnsupportedExportQuery, export_commands};
use anyhow::Result;
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};

pub(super) fn run(mut request: ExportQueryRequest) -> i32 {
    let kind = request.kind;
    let command = match kind {
        ExportQueryKind::Info => "infobase config export info",
        ExportQueryKind::Status => "infobase config export status",
        ExportQueryKind::Objects => "infobase config export objects",
    };
    let title = match kind {
        ExportQueryKind::Info => {
            "Получение информации о состоянии конфигурации информационной базы"
        }
        ExportQueryKind::Status => {
            "Вычисление изменений конфигурации информационной базы относительно ранее сохраненного состояния"
        }
        ExportQueryKind::Objects => "Экспорт объектов конфигурации в XML",
    };
    let logged = request.out.is_some() || kind == ExportQueryKind::Objects;
    if logged {
        println!("[INFO] {title}...");
    }
    // Admit the report before opening the database. A failed preflight must
    // not itself write a failure report into the rejected destination.
    let locks = crate::mssql_dump::ExportLocks::default();
    let mut report = super::OutputReport::None;
    let result = (|| -> Result<()> {
        // stdout has no output path, but status still reads the previous dump.
        report = super::OutputReport::for_paths(
            request
                .out
                .as_deref()
                .into_iter()
                .chain(request.export.base.as_deref()),
            request.export.common.report.as_deref(),
            request.export.extension.is_some(),
        )?;
        super::read_requested_password(&mut request.export.common).map_err(anyhow::Error::msg)?;
        if let Some(threads) = request.export.threads {
            crate::parallel::request_workers(threads);
        }
        crate::mssql_dump::model_export::set_quiet_summaries(true);
        let mut args = export_args(&request.export);
        if kind == ExportQueryKind::Objects {
            let export = |args: &crate::cli::InfobaseConfigExportArgs| {
                export_commands::objects_with_locks(
                    args,
                    &request.objects,
                    request.recursive,
                    &locks,
                )
            };
            if request.export.archive {
                let dest = super::xml_archive::validate_archive_destination(
                    request.out.as_deref().expect("parser requires --out"),
                )?;
                let staging = super::xml_archive::PrivateTempDir::new("export-objects-archive")?;
                args.output_dir = staging.path().to_path_buf();
                export(&args)?;
                super::xml_archive::pack_directory_to_zip(staging.path(), &dest)?;
                return Ok(());
            }
            return export(&args);
        }
        let current = export_commands::info(&args)?;
        let bytes = if kind == ExportQueryKind::Info {
            current
        } else {
            let base = fs::read(
                request
                    .export
                    .base
                    .as_ref()
                    .expect("parser requires --base"),
            )?;
            let text = export_commands::status(&current, &base, request.short)?;
            let mut bytes = if request.out.is_some() {
                vec![0xef, 0xbb, 0xbf]
            } else {
                Vec::new()
            };
            if cfg!(windows) && request.out.is_some() {
                bytes.extend_from_slice(text.replace('\n', "\r\n").as_bytes());
            } else {
                bytes.extend_from_slice(text.as_bytes());
            }
            bytes
        };
        if let Some(out) = &request.out {
            if kind == ExportQueryKind::Info {
                anyhow::ensure!(
                    out.is_dir(),
                    "output directory does not exist: {}",
                    out.display()
                );
                let path = query_output_path(&out.join("ConfigDumpInfo.xml"))?;
                export_commands::guarded_write(&path, &bytes)?;
            } else {
                let path = query_output_path(out)?;
                export_commands::guarded_write(&path, &bytes).map_err(|error| {
                    if error.downcast_ref::<std::io::Error>().is_some() && path.is_dir() {
                        anyhow::anyhow!("Операция невозможна, при вычислении изменений конфигурации информационной базы относительно ранее сохраненного состояния обнаружены ошибки: Ошибка приемника потока")
                    } else {
                        error
                    }
                })?;
            }
        } else {
            let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
            write_stdout_payload(bytes)?;
        }
        Ok(())
    })();
    let report = report.with_warnings(locks.warnings());
    match result {
        Ok(()) => {
            if let Err(error) = report.write(&serde_json::json!({"operation":command,"ok":true})) {
                let message = format!("{error:#}");
                eprintln!("[ERROR] {message}");
                crate::error_report::record_error(Some(command), &message);
                return EXIT_FAILED;
            }
            if logged {
                let ended = if kind != ExportQueryKind::Objects {
                    "завершено."
                } else {
                    "завершен"
                };
                println!("[INFO] {title} успешно {ended}");
            }
            0
        }
        Err(error) => {
            let exit_code = if error.downcast_ref::<UnsupportedExportQuery>().is_some()
                || error
                    .downcast_ref::<crate::file_extension_export::MissingExtension>()
                    .is_some()
            {
                EXIT_UNSUPPORTED
            } else {
                EXIT_FAILED
            };
            let message = if let Some(unknown) =
                error.downcast_ref::<crate::stored_objects::UnknownObject>()
            {
                format!(
                    "Операция невозможна, при выполнении экспорта объектов конфигурации в XML обнаружены ошибки: Объект метаданных {} не существует в конфигурации.",
                    unknown.0
                )
            } else {
                format!("{error:#}")
            };
            eprintln!("[ERROR] {message}");
            crate::error_report::record_error(Some(command), &message);
            let failure = super::FailureReport {
                operation: command,
                ok: false,
                error: message,
            };
            if let Err(report_error) = report.write(&failure) {
                eprintln!("[ERROR] {report_error:#}");
            }
            exit_code
        }
    }
}

#[cfg(not(windows))]
fn write_stdout_payload(bytes: &[u8]) -> Result<()> {
    std::io::stdout().lock().write_all(bytes)?;
    Ok(())
}

#[cfg(windows)]
fn write_stdout_payload(bytes: &[u8]) -> Result<()> {
    use std::io::IsTerminal;
    use windows_sys::Win32::{Globalization::CP_UTF8, System::Console::GetConsoleOutputCP};

    // Native writes through a Windows text stream. This includes the CRLF
    // already embedded in the info XML, producing CRCRLF on redirected stdout.
    let text = std::str::from_utf8(bytes)?.replace('\n', "\r\n");
    let mut stdout = std::io::stdout().lock();
    // Rust writes UTF-8 directly to a console using its Unicode API. Only a
    // redirected byte stream needs conversion to the attached console's page.
    let code_page = unsafe { GetConsoleOutputCP() };
    if stdout.is_terminal() || code_page == 0 || code_page == CP_UTF8 || text.is_empty() {
        stdout.write_all(text.as_bytes())?;
    } else {
        stdout.write_all(&encode_code_page(&text, code_page)?)?;
    }
    Ok(())
}

#[cfg(windows)]
fn encode_code_page(text: &str, code_page: u32) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Globalization::WideCharToMultiByte;

    let utf16: Vec<u16> = text.encode_utf16().collect();
    let input_len = i32::try_from(utf16.len())?;
    let convert = |output, output_len| unsafe {
        WideCharToMultiByte(
            code_page,
            0,
            utf16.as_ptr(),
            input_len,
            output,
            output_len,
            null(),
            null_mut(),
        )
    };
    let required = convert(null_mut(), 0);
    if required == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let mut bytes = vec![0; usize::try_from(required)?];
    if convert(bytes.as_mut_ptr(), required) == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(bytes)
}

#[cfg(all(test, windows))]
#[test]
fn cyrillic_query_payload_uses_the_console_code_page() {
    let bytes = encode_code_page("Файловая\r\n", 866).unwrap();
    assert_eq!(bytes, b"\x94\xa0\xa9\xab\xae\xa2\xa0\xef\r\n");
}

/// A query destination is explicitly selected by the caller. Resolve directory
/// aliases (including macOS /tmp) but never follow the final file entry. Objects
/// retain their separate, strict root-containment checks.
fn query_output_path(path: &Path) -> Result<PathBuf> {
    anyhow::ensure!(
        !path
            .components()
            .any(|part| matches!(part, Component::ParentDir)),
        "parent traversal in output path is not allowed"
    );
    let spelling = path.as_os_str().as_encoded_bytes();
    anyhow::ensure!(
        spelling != b"."
            && !spelling.ends_with(b"/.")
            && !(cfg!(windows) && spelling.ends_with(b"\\.")),
        "output file path ends with a directory component"
    );
    let last = spelling.last().copied();
    anyhow::ensure!(
        last != Some(b'/') && !(cfg!(windows) && last == Some(b'\\')),
        "output file path ends with a directory separator"
    );
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir()?.join(path)
    };
    let leaf = absolute
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("output file has no name"))?;
    let mut parent = absolute
        .parent()
        .ok_or_else(|| anyhow::anyhow!("output file has no parent"))?;
    let mut missing = Vec::new();
    loop {
        match fs::symlink_metadata(parent) {
            Ok(_) => break,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                missing.push(
                    parent
                        .file_name()
                        .ok_or_else(|| anyhow::anyhow!("output parent has no name"))?,
                );
                parent = parent
                    .parent()
                    .ok_or_else(|| anyhow::anyhow!("output parent has no ancestor"))?;
            }
            Err(error) => return Err(error.into()),
        }
    }
    let mut resolved = fs::canonicalize(parent)?;
    for part in missing.into_iter().rev() {
        resolved.push(part);
    }
    ibcmd_xml::source_tree::check_overwrite(&resolved)?;
    resolved.push(leaf);
    Ok(resolved)
}
