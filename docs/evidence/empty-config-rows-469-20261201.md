# Пустой Config: повторная приёмка #469

Дата: 2026-12-01. Исполняемый файл собран из
`2156168357c443ca968921b6dcb47ac2e7d59e2c`, версия `ibcmd-rs 0.7.0`, SHA-256
`d4ae22e80d4224e9047cb3b2d798a4cd4115ffb8ad26b414f0b5816cdfb0e6d4`.
Команда сборки: `cargo build --locked --profile iter`, Rust 1.95.0.

Закрыт оставшийся core-маршрут пустого `--rows-dir`: каталог без строк
теперь получает стандартную конфигурацию через тот же writer, что File/SQL.
Допуск задан отдельно от включения ConfigSave, поэтому семантика экспорта
подготовленного состояния из памяти не меняется.

| Профиль XML | Язык | Прикладных файлов | Различий после маскирования native UUID | Некорректный снимок |
| --- | --- | ---: | ---: | --- |
| 2.20 / 8.3.27 | ru | 3 | 0 | отклонён |
| 2.21 / 8.5.1 | ru | 3 | 0 | отклонён |
| 2.21 / 8.5.1 | en | 3 | 0 | отклонён |

В каждом случае сравниваются полные имена и содержимое `Configuration.xml`,
`ConfigDumpInfo.xml` и файла языка. Маскируются только значения `uuid` и
`xr:ObjectId`: native при каждом экспорте пустой базы создаёт девять новых
идентификаторов. Фиксированные class/type ID, остальные значения, namespaces
и окончания строк сравниваются полностью.

Контроль File выполняется на `tests/fixtures/file-infobase/empty.1CD.gz`.
RU-эталоны — native `empty-xml-8.3.27` (8.3.27.2214) и `empty-xml-8.5.1`
(8.5.1.1529). EN-контроль использует прежний native 8.5.1.1150 `tiny-source`
без добавленного CommonModule и пустой ConfigDumpInfo соответствующего
профиля. Это не новый запуск native на другом компьютере.

```text
IBCMD_RS_LANGUAGE=ru|en
LANG=en_US.UTF-8
LC_ALL=en_US.UTF-8
ibcmd-rs infobase config export --db-path=<empty-db> --platform=<profile> <file-output>
ibcmd-rs mssql-dump-config --rows-dir=<empty-rows> --source-version=<2.20|2.21> --extract-metadata-xml --extract-module-text --no-binary-rows -o <rows-output>
```

Исследовательская команда сохраняет также диагностический `manifest.json`:
он проверяется отдельно — одна таблица, ноль строк, полный завершённый
инвентарь. Прикладные файлы из сравнения не исключаются. Каталог с
нераспознанным файлом отклоняется до публикации стандартной конфигурации.

Регрессия: `an_empty_row_folder_exports_the_same_native_default_as_an_empty_infobase`
в `tests/file_infobase.rs`. Её команда:
`cargo test --locked -p ibcmd-rs --test integration file_infobase:: --no-default-features`.
Ручной контроль собранного бинарника прошёл все три случая и отрицательные
проверки; результат Rust-прогона фиксируется обязательным CI отдельно.

Настройки языка внешней установки (`SystemLanguage`, conf.cfg и ресурсы)
отделены от локали/данных пустой базы и сохранены в
[#777](https://github.com/Untru/ibcmd-rs/issues/777). Данное свидетельство
использует явный языковой вход и не объявляет историческое Mac-расхождение
автоматического выбора исправленным.
