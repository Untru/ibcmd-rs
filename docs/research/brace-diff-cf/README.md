# Сравнение скобочных строк двух CF-образцов

Исследование: что меняется в скобочных строках метаданных между двумя
платформенными образцами — старым (заголовки `MdObject` ревизии V1) и новым
(заголовки V3). Сравниваются именно распакованные payload-строки CF, а не
экспортированный XML.

Рядом со скриптами лежат пять образцов `.cf`: `8_2_19.cf`, `8_3_12.cf`,
`8_3_15.cf`, `8_3_17.cf`, `8_3_20.cf`. Скрипты принимают пути к любым двум
архивам CF и не содержат зашитых путей и UUID.

## Воспроизведение

Собрать бинарник:

```powershell
cargo build --locked --profile iter
```

Извлечь строки из двух CF во временные каталоги вне репозитория:

```powershell
python docs/research/brace-diff-cf/extract_cf_rows.py `
  --ibcmd target/iter/ibcmd-rs.exe `
  --cf docs/research/brace-diff-cf/8_2_19.cf --out <temp>/cf-a --overwrite

python docs/research/brace-diff-cf/extract_cf_rows.py `
  --ibcmd target/iter/ibcmd-rs.exe `
  --cf docs/research/brace-diff-cf/8_3_20.cf --out <temp>/cf-b --overwrite
```

Сравнить:

```powershell
python docs/research/brace-diff-cf/compare_cf_rows.py `
  --a <temp>/cf-a --b <temp>/cf-b --json <temp>/brace-diff.json
```

`extract_cf_rows.py` использует `ibcmd cf inspect` и `ibcmd cf extract` для
получения сырых payload-строк. `ibcmd cf export` запускается только во
временный каталог ради `ConfigDumpInfo.xml` — по нему storage-UUID строк
сопоставляется с логическим именем объекта; экспортированный XML удаляется.
В каталоге результата остаются только `rows/NNN.bin` и `manifest.json`.

`compare_cf_rows.py` парсит скобочный формат, заменяет `MdObject`-заголовок на
`<HEADER:name>` и все UUID на `<UUID>`, после чего сравнивает деревья
позиционно: ревизии записей, арность, флаги, числа, вложенные коллекции и
блоки описания типов. Заголовки и UUID в отчёт не попадают.

После проверки временные каталоги с извлечёнными строками нужно удалить.

## Результаты сравнения образцов

Заголовки изменились со старого V1 на V3; UUID всех объектов и ссылок
отличаются. Если их исключить, скобочные изменения такие.

### `CommonModule`

`CommonModule` не изменился:

```text
старый: {1,{12,<HEADER>,0,1,0,0,0,0,0,0},0}
новый:  {1,{12,<HEADER>,0,1,0,0,0,0,0,0},0}
```

То есть для `CommonModule` между образцами отличаются только заголовок
(`MdObject`) и UUID.

### Ревизии записей

| Вид / запись | Старый | Новый | Что изменилось кроме header/UUID |
|---|---:|---:|---|
| `CommonPicture` | 3 | 4 | `{4,<HEADER>,0,0}` — добавлены два `0` |
| `CommonForm` descriptor | 12 | 13 | внутренняя запись формы |
| `CommonForm` body | 3 | 4 | корень body `3` → `4`; вложенный элемент `11` → `12` (+1 поле) |
| `CommonCommand` (внутренний блок) | 7 | 9 | 12 → 13 полей, добавлен `0` |
| `Subsystem` | 20 | 21 | только тег |
| `Sequence` | 5 | 6 | только тег |
| `Constant` | 14 | 16 | 12 → 17 полей: добавлены `0,<UUID>,<UUID>,0,0` |
| `Catalog` | 54 | 56 | payload 59 → 61 поле |
| `Document` | 38 | 40 | payload 51 → 53 поля |
| `ExchangePlan` | 33 | 35 | payload 46 → 49 полей |
| `ChartOfAccounts` | 31 | 32 | payload 55 → 57 полей |
| `ChartOfCalculationTypes` | 33 | 35 | payload 60 → 63 поля |
| `ChartOfCharacteristicTypes` | 33 | 34 | payload 57 → 59 полей |
| `AccumulationRegister` | 26 | 28 | только тег, арность та же |
| `BusinessProcess` | 29 | 30 | payload 47 → 49 полей |
| `InformationRegister` | 30 | 33 | payload 37 → 39 полей |
| `Task` | 32 | 33 | payload 50 → 52 поля |
| `DocumentJournal` | 25 | 26 | только тег |
| `DataProcessor` | 16 | 17 | только тег |
| `CalculationRegister.Recalculation` | 3 | 4 | только тег |
| `Configuration` | 52 | 63 | payload 46 → 56 полей, корневая оболочка 6 → 7 секций, версия `80312` → `80320` |

### Общие изменения в описаниях типов

- В описаниях типов реквизитов, ресурсов, измерений, полей и констант пара
  `{5004,0}` заменена на `{5006,0}`.
- `CommonAttribute`: дополнительно `{2,0}` → `{3,0}` (вместе с заменой
  `{5004,0}` → `{5006,0}`).
- `Role` / права: ревизия блока прав (`10`) не изменилась, но список прав
  вырос с 39 до 53 элементов, и три значения `-1` стали `1`.
- `Configuration`: помимо ревизии `52 → 63` изменился блок состояний свойств
  `{13,...}` → `{28,...}`, флаги нескольких секций и их состав; появилась новая
  корневая секция.

### Наблюдение для `CommonModule`

Старый и новый образцы подтверждают, что для `CommonModule` меняется только
заголовок (`{1,...}` → `{3,...}` с каноническим V3-хвостом) и UUID; тело
записи `{12, ...}` и его 10 слотов остаются неизменными. Это совпадает с
`COMMON_MODULE`/`BASE` в `crates/ibcmd-format-schema/src/common_module.rs` и
общим `MdObjectHeader` в `crates/ibcmd-ir/src/md_header.rs`.

## Последовательное сравнение: 1 → 12 → 15 → 17 → 20

Порядок образцов по версиям платформы:
`8_2_19.cf` → `8_3_12.cf` → `8_3_15.cf` → `8_3_17.cf` → `8_3_20.cf`.
Заголовки меняются так:

| Образец | Ревизия заголовка `MdObject` | Примечание |
|---|---|---|
| `8_2_19.cf` | V0 (`0`) | все 85 заголовков по 5 полей; хвоста нет |
| 12 | V1 (`1`) | обычные заголовки 7 полей; у Configuration и XDTOPackage по 2 legacy-пары состояний (11 полей), у Subsystem/Form/Template/Role — 9 |
| 15 | V2 (`2`) | обычные 8 полей; Configuration/XDTOPackage с 2 парами — 12 |
| 17 | V2 (`2`) | заголовки такие же, как в 15 |
| 20 | V3 (`3`) | все заголовки 9 полей; legacy-пары исчезли |

Для `8_2_19.cf` `cf export` не пишет `ConfigDumpInfo.xml` (старый формат и
opaque-строки), поэтому `extract_cf_rows.py` сохраняет storage-UUID как имя, а
`compare_cf_rows.py` сопоставляет строки по имени первого brace-заголовка. Две
служебные строки без заголовков (`Form body` и `Role.Rights`) остаются в
`unmatched`; их изменения описаны ниже вручную.

### 1 → 12

Кроме смены заголовков V0 → V1 и UUID, изменились ревизии записей:

- `AccountingRegister` 20 → 21 (payload 29 → 30), поле `[24]` 1 → 2 элемента
- `BusinessProcess` 25 → 29 (payload 42 → 47)
- `Catalog` 47 → 54 (payload 53 → 59)
- `ChartOfAccounts` 25 → 31 (payload 49 → 55)
- `ChartOfCalculationTypes` 28 → 33 (payload 55 → 60)
- `ChartOfCharacteristicTypes` 27 → 33 (payload 51 → 57)
- `CommandGroup` внутренний блок 3 → 4 (8 → 9 полей)
- `CommonAttribute` 3 → 5 (payload 13 → 15)
- `CommonCommand`: внутренний блок 3 → 4, признак `0 → 1`
- `CommonForm` descriptor 9 → 12 (payload 4 → 5)
- `CommonForm.Form` body: корень `2 → 3`, payload 28 → 48, внутренняя
  запись 28 → 49, вложенные блоки 22 → 29 и 17 → 22, добавлены поля
- `Configuration` 36 → 52 (payload 33 → 46), изменились секции и блоки
- `Document` 34 → 38 (payload 46 → 51)
- `DocumentJournal` 24 → 25
- `Enum` 19 → 20 (payload 20 → 21)
- `ExchangePlan` 28 → 33 (payload 41 → 46)
- `ExternalDataSource`: оболочка 4 → 6 элементов, внутренний тег `0 → 2`,
  число `1 → 3`, вложенный список 3 → 2
- `ExternalDataSource.Table` 6 → 11 (payload 38 → 52)
- `InformationRegister` 27 → 30 (payload 34 → 37), поле `[23]` `1 → 0`
- `Task` 28 → 32 (payload 45 → 50)
- `WebService` 3 → 4 (payload 6 → 8)
- `Role.Rights` (без заголовка): корневой тег `8 → 10`, список прав 33 → 39,
  два значения `1 → -1` и одно `-1 → 1`
- вложенные записи описаний типов во многих видах: `{25,...}` → `{27,...}`
  (payload 21 → 23 элемента), местами признаки `0 → 1`

Контейнер/версия: `{216,0}` → `{216,0,{80214,0}}` (у `version`-записи
появился третий элемент).

Тела `CommonModule`, `CommonPicture`, `CommonTemplate`, обоих `Language` и
ряда простых видов не изменились. У `CommonModule` во всех пяти образцах
неизменно `{12,<HEADER>,0,1,0,0,0,0,0,0}` — меняются только заголовок и UUID.

### 12 → 15

Кроме смены заголовков V1 → V2 и UUID, изменились ревизии записей:

- `AccumulationRegister` 26 → 28 (арность та же)
- `BusinessProcess` 29 → 30 (payload 47 → 49)
- `CalculationRegister.Recalculation` 3 → 4
- `Catalog` 54 → 56 (payload 59 → 61)
- `ChartOfAccounts` 31 → 32 (payload 55 → 57)
- `ChartOfCalculationTypes` 33 → 35 (payload 60 → 63)
- `ChartOfCharacteristicTypes` 33 → 34 (payload 57 → 59)
- `CommonCommand` внутренний блок 7 → 8
- `CommonForm` descriptor 12 → 13
- `CommonForm.Form` body root 3 → 4
- `Constant` 14 → 16 (payload 12 → 17; добавлены `0,<UUID>,<UUID>,0,0`)
- `DataProcessor` 16 → 17
- `Document` 38 → 40 (payload 51 → 53)
- `DocumentJournal` 25 → 26
- `ExchangePlan` 33 → 35 (payload 46 → 49)
- `InformationRegister` 30 → 33 (payload 37 → 39)
- `Sequence` 5 → 6
- `Subsystem` 20 → 21
- `Task` 32 → 33 (payload 50 → 52)
- `Configuration` 52 → 56 (payload 46 → 52), версия `80312` → `80315`,
  блок состояний `{13,...}` → `{22,...}`, 5 флагов `0 → 1`

Также сдвинулись теги вложенных записей реквизитов/ресурсов/измерений
(например, `4 → 5`, `2 → 3`, `6 → 8`), а у `CommonAttribute` значение
`{2,0}` стало `{3,0}`.

### 15 → 17

Заголовки остаются V2. Основная массовая перемена — в блоках описания типов
`{5004,0}` заменено на `{5006,0}` (146 вхождений во всех видах, где есть
реквизиты/ресурсы/измерения/поля).

Кроме этого:

- `CommonPicture` 3 → 4: `{4,<HEADER>,0,0}` (payload 2 → 4)
- `CommonCommand` внутренний блок 8 → 9: 12 → 13 полей, добавлен `0`
- `CommonForm.Form` вложенный элемент 11 → 12: 33 → 34 поля, добавлен `0`
- `Configuration`: payload 52 → 53, ревизия 56 → 59, корневая оболочка
  10 → 11 элементов (6 → 7 секций), версия `80315` → `80317`,
  блок состояний `{23,...}` → `{25,...}`, дополнительный блок свойств
  24 → 26, изменился элемент `[9]`
- `Role.Rights`: список прав 39 → 51, три значения `-1` → `1`

### 17 → 20

Заголовки всех строк меняются V2 → V3. Кроме заголовков и UUID структурно
изменились только:

- `Configuration`: ревизия 59 → 63, payload 53 → 56, корневая оболочка
  26 → 27 элементов, версия `80317` → `80320`, блок состояний 25 → 29,
  блок свойств 26 → 31, изменились флаги/секции
- `Role.Rights`: список прав 51 → 53, изменения значений `-1 ↔ 1`

Остальные виды, включая `CommonModule`, между 17 и 20 (и между 12 и 20, если
не считать заголовков/UUID) структурно не меняются.
