# CF-014: автономный XML/source overlay поверх base CF

Дата исходной проверки: 2026-07-23.

## Результат

Команда `cf overlay` принимает base CF, новый output path и повторяемые явно
типизированные пары `STORAGE_KEY=FILE`. Поддержаны BSL-модули, raw assets,
обычный metadata XML, CommonModule XML, CommandInterface XML и полные
управляемые формы (`--form-xml` для CF и CFE). Команда читает,
компилирует и записывает архив только кодом проекта; она не ищет и не запускает
1С, `ibcmd`, Designer, EDT, Java/JVM, SQL-клиент или другой subprocess.

```powershell
cargo run -- cf overlay base.cf result.cf `
  --module 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.0=Ext/Module.bsl' `
  --raw-asset 'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb.0=Ext/Picture.bin' `
  --source-version 2.20
```

CF revision, XML dialect, storage profile и payload compression задаются или
читаются как независимые оси. Storage key всегда указан вызывающей стороной и
не выводится из пути, имени объекта или dotted suffix.

Семейство `--raw-asset` сжимает переданные байты ровно один раз. Для тел,
которые компилятор уже выдал как одиночный raw-deflate-поток (например, тела
шаблонов СКД от offline-компилятора), предназначено семейство
`--compiled-asset`: байты файла проходят fail-closed проверку строгим
декодером payload-слоя `ibcmd-cf` (обязательный `StreamEnd` и полное
потребление входа) и записываются как финальный физический payload дословно,
без повторного сжатия. Простой (несжатый) вход отклоняется диагностикой
`invalid_compiled_asset` с подсказкой использовать `--raw-asset`; это
закрывает ловушку двухслойной компрессии, при которой платформа принимает
запись, но её экспорт падает с «Stream format error»
(см. `docs/evidence/dcs-style-link-probes-2214-20260814.md`).

## Граница слоёв

`crates/ibcmd-cf/src/overlay.rs` зависит только от `ibcmd-core` и CF/V8 слоя.
Он принимает нейтральный `StoragePatch` и base `StorageImage`. Legacy XML
packers не перенесены в CF crate и подключаются корневым адаптером через
`OverlayCodec`:

- `Compiled` содержит готовый packed payload и заменяет точный key/part;
- `NeedsBase` получает именно объявленную base entry и вызывает подходящий
  base-capable Rust codec;
- `Unsupported` попадает в полный preflight blocker set и запрещает операцию
  до любого codec call или создания временного файла;
- `update_versions` получает исходную/уже наложенную запись `versions` и
  отсортированный уникальный список изменённых logical keys.

Такое направление зависимостей оставляет core/CF слой независимым от XML,
SQL, CLI и legacy реализации и позволяет позже заменить семейный codec без
изменения физического overlay assembler.

## Lossless и atomic свойства

До сборки команда проверяет ключи и номера частей, наличие и однозначность
нужных записей, а также ошибки `Unsupported`. Помимо запрошенных записей
она обновляет служебную запись `versions` в CF или `configinfo` в CFE.

При сравнении `Form.xml` с исходной и повторной выгрузкой команда считает
LF и CRLF равнозначными. Ссылка `&#13;` сохраняет отдельное значение.
Если изменились только переводы строк, команда сохраняет сжатые байты
формы. При других правках сборщик получает исходный XML. Он запрашивает
описания объектов по мере необходимости и видит замены из того же вызова.

При сжатии `raw-deflate` и наличии `--form-xml` команда распаковывает
служебные записи, описания объектов и строки, нужные для замен.
Остальные строки она копирует в сжатом виде. После записи и синхронизации
временного файла команда открывает его заново. Она сверяет структуру архива,
число строк, их имена и порядок, исходные заголовки и сжатые байты каждой
строки. Если у строки не было данных, проверяется и это. Счётчик
`publication.entries_validated` включает скопированные строки. Повреждение
внутри сжатого потока такой строки может остаться незамеченным.

При ошибке проверки команда удаляет временный файл. Готовый архив
публикуется в том же каталоге без перезаписи существующего файла.

## Machine-readable report

На верхнем уровне JSON поле `schema_version` равно 1. Версия раздела
`overlay` зависит от способа записи.

| Режим | `overlay.schema_version` | Поле SHA-256 в разделе `overlay` |
|---|---|---|
| `--form-xml` и `raw-deflate`, включая смешанный вызов | 2 | `output_archive_sha256` для выходного файла |
| Остальные вызовы | 1 | `output_image_sha256` для полного образа |

В каждом режиме присутствует только указанное в таблице поле результата.
Обе версии сообщают SHA-256 патча, число запрошенных и сохранённых записей
и признаки обновления `versions` и `configinfo`. Для каждой замены в
`changes` указаны ключ, номер части, источник (`compiled`, `needs_base`,
`versions` или `configinfo`) и SHA-256 данных строки до и после замены.
Повторная передача неизменённой формы учитывается в `requested_entries`.
Сама форма и неизменённые служебные записи в `changes` не попадают.

CLI-ошибки используют общий CF JSON envelope на stderr и ненулевой exit code.

## Переносимые проверки

- `cargo test --locked -p ibcmd-cf overlay::tests`
  - compiled и NeedsBase entries заменяются на исходных позициях;
  - required base bytes действительно передаются adapter codec;
  - unknown entry остаётся точной, `versions` обновляется;
  - `Unsupported` блокирует до первого codec call.
- `cargo test --locked --test cf_overlay`
  - бинарная CLI-команда с пустым `PATH` накладывает BSL module, raw asset и
    base-dependent CommandInterface XML;
  - только три targets и `versions` меняются, unknown packed bytes и порядок
    остаются точными;
  - output повторно декодируется, module/raw/XML semantics проверяются;
  - unsupported preflight не создаёт destination или temporary file.
- `cargo test --locked --test cf_roundtrip`
  - общий atomic writer и reopen validator сохраняют прежний контракт.
- `cargo clippy --locked --workspace --exclude ibcmd-rs --all-targets -- -D warnings`
  - переносимые crates проходят строгий lint gate.

Полный root `clippy -D warnings` остаётся заблокирован прежним legacy lint debt
вне CF-014; это не считается успешной проверкой новой реализации.
