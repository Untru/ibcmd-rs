# Заимствование в расширениях EDT

Синтетический проект `edt/` и эталон `designer/` воспроизводят исправления #839 и #848 без исходников прикладной конфигурации.

| Фикстура | Что проверяется |
| --- | --- |
| `Русский` | Явная привязка языка к UUID базы |
| `English` | Заимствование языка без UUID базы при снятом флаге привязки |
| `ProbeModule` | Привязка общего модуля, явное состояние Module Extended и сохранение BSL |
| `ImplicitModule` | Состояние Module Extended при наличии BSL без явного флага, состояние Synonym Extended, проверяемые false и ReturnValuesReuse |
| `EmptyModule` | Явное состояние Module Extended при отсутствующем теле |
| `SparseModule` | Явные false в обычном общем модуле |
| `README.md`, `docs/`, `.settings/` | Файлы рабочей среды учитываются при чтении проекта и отсутствуют в XML |
| `invalid/ModuleWithExtendedServer.mdo` | Недопустимое состояние Extended для булева свойства Server |
| `invalid/LanguageWithCheckedMissingBinding.xml` | Флаг Checked без соответствующего базового UUID |
| `invalid/LegacyModuleLF.bsl` | Упаковка отклоняется при несовпадении LF и нативного CRLF в строгой обратной выгрузке |

Для автоматической проверки обоих путей прогона EDT → XML выполните `cargo test --locked -p ibcmd-edt --test directory edt_extension_adoption`.

Эталон получен полным циклом на профиле 8.5.1.1150. Для повтора создайте пустой каталог `scratch` и запустите команды из каталога этой фикстуры.

```text
ibcmd-rs convert --source-format edt --target-format xml --source-profile edt-2025.2.3-xml-2.21 --target-profile xml-2.21 edt scratch/xml
ibcmd-rs cf bootstrap scratch/xml scratch/fixture.cfe --platform 8.5.1.1150 --target-profile platform-8.5.1.1150
ibcmd-rs cf export scratch/fixture.cfe scratch/readback --platform 8.5.1.1150 --fail-on-opaque
```

Девять файлов в `scratch/xml` и `scratch/readback` совпадают побайтно с `designer/`. Для отдельного повтора ошибки LF скопируйте `invalid/LegacyModuleLF.bsl` поверх `CommonModules/ProbeModule/Ext/Module.bsl` в одноразовой копии XML. `cf bootstrap` возвращает код 2 с расхождением этого файла. Удалите каталог `scratch` после проверки.
