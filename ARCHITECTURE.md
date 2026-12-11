# Архитектура ibcmd-rs

Это точка входа в архитектуру проекта: слои, версионные оси и правила, по
которым добавляется поддержка новой версии платформы или EDT. Целевая
архитектура зафиксирована в эпике
[#953](https://github.com/Untru/ibcmd-rs/issues/953); этот документ переносит её
в репозиторий и добавляет измерение, которого в эпике не было, — **поколения
EDT**.

Нормативный контракт standalone-конверсии (оси, capability levels, loss policy)
живёт в [`docs/architecture/standalone-core.md`](docs/architecture/standalone-core.md);
при расхождении приоритет у него.

## 1. Слои и потоки данных

```text
CF / 1CD / SQL (brace-строки)  ◀──┐
                                  │  BraceCodec(ProfileId)
Designer XML 2.20 / 2.21 / 2.22 ◀─┼──▶ Canonical IR ──▶ Restructure / .si / SQL DDL
                                  │  XmlCodec(ProfileId)      ▲
EDT .mdo / .form / сайдкары     ◀─┘  EdtCodec(ProfileId, EdtToolVersion)
        ▲                                                     ▼
        │                                    Migrate(from_profile → to_profile)
        └── декларативный реестр схем: ibcmd-format-schema
```

| Слой | Крейты | Ответственность |
| --- | --- | --- |
| Декларативные схемы | `ibcmd-format-schema` | `ProfileId` (`V8_3_27` → `V8_5_1` → `V8_5_4`), `ProfileDelta`, `FieldSpec` с `brace`/`xml`/`edt`/`si`-проекциями, `ResolvedSchema::validate_completeness` |
| Каноническая модель и кодеки | `ibcmd-ir` | `ir` (IrObject/IrValue/FormIr), `brace_codec`, `xml_codec`, `edt_codec`, `migrate`, `si_project` |
| Метаданные CF ↔ XML | `ibcmd-metadata-model`, `ibcmd-xml` | единый движок чтения/записи дескрипторов и XML |
| Управляемые формы | `ibcmd-form-*` (вытесняются), `ibcmd-ir` | ревизии форм, элементы, события, команды |
| EDT-адаптер | `ibcmd-edt` + `vendor/morph1c` | чтение/запись EDT-проекта; часть модулей уже через `ibcmd-ir::edt_codec`, `vendor/morph1c` постепенно вытесняется |
| Применение/БД/CLI | `src/`, `ibcmd-config-apply`, `ibcmd-mssql-live`, `ibcmd-restructure-engine` | команды, применение, SQL, live |

Правила зависимостей: `ibcmd-format-schema` не знает про адаптеры;
`ibcmd-ir` зависит только от схем; адаптеры (XML/CF/EDT/DB) зависят от IR, но не
друг от друга. Рантайм не вызывает `ibcmd`, `1cv8`, Designer, EDT или JVM —
это доказано контрактом [`standalone-core.md`](docs/architecture/standalone-core.md).

## 2. Версии — независимые оси

**Нижняя граница поддержки (политика проекта):** `ibcmd-rs` развивается только
начиная с платформы **1С:Предприятие `8.3.27`** (Designer XML `>= 2.20`) и
**1C:EDT `2025.1`** (`2025.1`, `2025.2`, `2026.1`, `2026.2`, …). Более ранние
платформы (`< 8.3.27`, XML `< 2.20`) и версии EDT (`< 2025.1`) не развиваются и
не принимаются в новые профили (остаются fail-closed).

Профиль конверсии — это кортеж независимых координат; ни одна не выводится из
другой:

- `PlatformBuild` — конкретная сборка платформы или диапазон, давший evidence;
- `XmlDialect` — диалект Designer XML (`2.17`, `2.20`, `2.21`, `2.22`, …);
- `CompatibilityMode` — режим совместимости конфигурации (не платформа и не
  диалект);
- `StorageProfile` — логическая раскладка нативного хранилища;
- `ContainerRevision` — физический CF-контейнер (Format15/Format16);
- **`EdtToolVersion`** — серия (`MAJOR.MINOR`: `2025.1`, `2025.2`, `2026.1`,
  `2026.2`) или конкретная сборка (`2025.2.3`, `2025.2.3+30`, `2026.2.2`, …)
  поколения EDT, давшего evidence;
- **`EdtProjectFormat`** — формат EDT-проекта (`mdo`);
- **`EdtRuntimeVersion`** — runtime-версия, под которую EDT-проект собран
  (`8.3.27`, `8.5.1`, …).

Правила:

- профиль обязан объявить все поддерживаемые оси и непустой список evidence;
- detection возвращает `exact`, `ambiguous` или `unknown`; чтение «как есть»
  допустимо, но **запись** требует одного однозначного target-профиля;
- неизвестные/неполные координаты, `latest`, префиксы версий и «ближайшие»
  профили отклоняются fail-closed до чтения входа;
- переименование чужого профиля (relabel) запрещено: новый диалект получает
  новый профиль с собственными evidence;
- незаявленная потеря данных при межуровневой конверсии — ошибка (loss policy
  `error` по умолчанию), а не молчаливый выброс.

## 3. Ось поколений EDT

Поколение EDT — это **отдельное измерение**, а не синоним платформенной версии и
не синоним целевого XML-диалекта. Один и тот же runtime (`8.3.27`) может
поддерживаться разными поколениями EDT, а одно поколение EDT может
экспортироваться в разные Designer-диалекты:

| Профиль | `edt.tool-version` | `edt.runtime-version` | `edt.project-format` | целевой XML | статус |
| --- | --- | --- | --- | --- | --- |
| `edt-2025.1-xml-2.20` | `2025.1` | `8.3.27` | `mdo` | `2.20` | experimental, серия `2025.1.*` |
| `edt-2025.2-xml-2.20` | `2025.2` | `8.3.27` | `mdo` | `2.20` | experimental, серия `2025.2.*` |
| `edt-2025.2-xml-2.21` | `2025.2` | `8.5.1` | `mdo` | `2.21` | experimental, серия `2025.2.*` |
| `edt-2026.1-xml-2.20` | `2026.1` | `8.3.27` | `mdo` | `2.20` | experimental, серия `2026.1.*` |
| `edt-2026.1-xml-2.21` | `2026.1` | `8.5.1` | `mdo` | `2.21` | experimental, серия `2026.1.*` |
| `edt-2026.2-xml-2.20` | `2026.2` | `8.3.27` | `mdo` | `2.20` | experimental, серия `2026.2.*` |
| `edt-2026.2-xml-2.21` | `2026.2` | `8.5.1` | `mdo` | `2.21` | experimental, серия `2026.2.*` |
| `edt-2025.2.3-xml-2.20` / `2.21`, `edt-2026.2.2-xml-2.20` | `2025.2.3` / `2026.2.2` | `8.3.27` / `8.5.1` | `mdo` | `2.20` / `2.21` | experimental, legacy patch-pinned профили |

Поколение EDT меняет:

- модель и **порядок/набор** тегов `.mdo`/`.form`, неявные дефолты, которые
  писатель опускает (sparse writer) и читатель восстанавливает;
- модель `extInfo` контролов формы (новые поля и события в новых поколениях);
- форматы сайдкаров и их framing (например, `Chart.chart`,
  `GanttChart.chart`, `PlannerSettings.pnrs`, `.dcssca`, `.scheme`,
  `.schedule`, `.hpwa`, help-страницы);
- поведение кодировщика при экспорте (BOM, CRLF/LF, порядок элементов).

Типизированное ядро оси живёт в [`crates/ibcmd-format-schema/src/edt.rs`](crates/ibcmd-format-schema/src/edt.rs):
`EdtToolVersion` (каноническая грамматика `N.N` / `N.N.N` / `N.N.N+B`, `Display`,
упорядоченность), `EdtModelGeneration` (`V2025_1`, `V2025_2`, `V2026_1`,
`V2026_2` по паре `(major, minor)`), `EdtProjectFormat` и `EdtProfileAxes`
для констант профиля. Единственный admission-список —
`EdtToolVersion::WITNESSED` (`2025.1`, `2025.2`, `2026.1`, `2026.2`); его
используют admission в `ibcmd-edt` и проверка профильных констант. Патч-версии
внутри подтверждённой серии (например `2025.1.5`, `2025.2.6`, `2026.1.3`,
`2026.2.2`) разделяют модель серии и допускаются без создания профиля на каждый
патч, а неизвестные серии (`2024.2`, `2027.1`) отклоняются fail-closed.
Декларативные `EdtProfileDelta` и версионный `EdtBinding` пока не выделены и
остаются follow-up Strangler Fig.

Правила оси EDT:

1. `edt.tool-version` — каноническая серия `N.N` либо сборка `N.N.N`/`N.N.N+B`
   из подтверждённого списка `EdtToolVersion::WITNESSED`; `latest`, один год
   (`2026`), маски (`2026.2.x`), `x.y.z.w`, неизвестные серии и пустая строка
   отклоняются (admission в `crates/ibcmd-edt/src/codec.rs`).
2. Профили EDT лежат в [`profiles/edt/`](profiles/edt) и встроены в реестр
   `BUNDLED_PROFILES`; загрузка профиля ничего не выбирает автоматически.
3. Для каждого поколения нужен **собственный evidence**: созданный этим
   поколением эталон (дерево/снапшот), проверенные формы/сайдкары и тесты
   паритета. Пустой evidence-список — отказ (`edt-profile-evidence-missing`).
4. Более новая исполняемая EDT **не доказывает** поддержку более новой модели:
   «запустить старый writer в новом executable» или совпадение имён классов не
   является evidence (см.
   [`docs/edt/current-model-inventory.md`](docs/edt/current-model-inventory.md)).
5. Различия поколений должны выражаться декларативно: в `FieldSpec.edt`
   (`EdtBinding`: тег, неявный дефолт, режим списка) и в профильных дельтах
   модели/форм. Неизвестная ячейка/тег/значение — ошибка, не «ближайший
   аналог». Часть текущих EDT-различий ещё живёт в `ibcmd-edt`/`vendor/morph1c`
   и вытесняется по мере фаз Strangler Fig.
6. Старые профили не переименовываются и не «обновляются на месте».

### Как добавить новое поколение EDT

1. Создать `profiles/edt/<tool-version>-xml-<dialect>.json` с `id`,
   `status: experimental`, `xml_dialect`, константами
   `edt.tool-version`/`edt.runtime-version`/`edt.project-format` и непустым
   `evidence`.
2. Внести профиль в `BUNDLED_PROFILES` и обновить тест состава реестра.
3. Добавить точное поколение в `EdtToolVersion::WITNESSED`
   (`ibcmd-format-schema::edt`) — единый admission-список, который используют
   кодек и профильная валидация; добавить негативные тесты (`latest`, префикс,
   неизвестное поколение).
4. Снять эталон установленной EDT нужного поколения (инвентаризация модели,
   экспорт проекта) и положить evidence-отчёт в `openspec/changes/`.
5. Закрыть обнаруженные дельты модели/форм/сайдкаров: сначала детерминированные
   typed-правила + фикстуры; недоказанное — fail-closed.
6. Прогнать `cargo test -p ibcmd-edt`, CLI e2e (`edt_conversion_cli::`),
   OpenSpec strict и зафиксировать замер/точность в evidence.
7. Только после этого переводить профиль из `experimental` в поддерживаемый;
   существующие профили при этом не меняются.

## 4. Платформенные профили

| `ProfileId` | Designer XML | CF-ревизии (базово) | Как расширяется |
| --- | --- | --- | --- |
| `V8_3_27` | `2.20` | Configuration 68, Form 50, Table 55 | базовый профиль |
| `V8_5_1` | `2.21` | Configuration 76, Form 59, Table 73 | `ProfileDelta` поверх `V8_3_27` |
| `V8_5_4` | `2.22` | дельта поверх `V8_5_1` | `ProfileDelta`, кодеков не добавляет |

Новый платформенный профиль — это `ProfileDelta` (revision override, added/
override fields с якорями порядка, compatibility rules), а не копия кодека;
полнота слотов проверяется `ResolvedSchema::validate_completeness()`.
Межверсионные семантические проекции живут в `ibcmd-ir::migrate`, а не в
ветках `if` внутри ридеров.

## 5. Принципы целевой архитектуры

1. **Одна семантическая модель в памяти** (Canonical IR) и **раздельные
   версионные профили форматов**: 95%+ семантики не дублируется между версиями,
   конверсия `vA ↔ vB` линейна.
2. **Одно декларативное описание свойства** (`FieldSpec`): добавление поля —
   одна запись, автоматически работающая для brace/XML/EDT/`.si` и loss-check.
3. **Один прямой проход на кодек**: без цепочек даунконверта
   `2.22 → 2.21 → 2.20 → rev 50 → rev 59` и без строкового патчинга чужого XML.
4. **Fail-closed и loss report**: любая недоказанная ячейка/значение — ошибка до
   публикации выхода; молчаливых потерь нет.
5. **Evidence-first**: эталоны, SHA-256-снапшоты, паритетные тесты; README и
   статусы меняются только по завершённому неизменяемому evidence.

## 6. Текущее состояние и миграция

Целевая архитектура внедряется по Strangler Fig (фазы 0–5 эпика #953):
`ibcmd-format-schema` и `ibcmd-ir` уже в `master`, метаданные CF ↔ XML сведены
в `ibcmd-metadata-model`, формы — на `ibcmd-format-schema` + `FormIr`,
`V8_5_4` (`2.22`) подключается дельтой. В `ibcmd-edt` работает мост
`ir_pipeline`; часть модулей уже не использует `vendor/morph1c` напрямую.
Оставшиеся дубликаты вытесняются маленькими PR с `Diff=0` на корпусе
`1c-fixtures`; вытесненный код удаляется в том же PR.

## 7. Где что читать

| Документ | Что внутри |
| --- | --- |
| [`docs/architecture/standalone-core.md`](docs/architecture/standalone-core.md) | нормативный контракт standalone-конверсии, осей, capability levels и loss policy |
| [`docs/architecture-edt-derived-schema.md`](docs/architecture-edt-derived-schema.md) | как из EDT получены схемы/инвентаризация и что из этого доказано |
| [`docs/edt/current-model-inventory.md`](docs/edt/current-model-inventory.md) | политика current-EDT evidence и запрет relabel |
| [`docs/edt/morph1c-adoption.md`](docs/edt/morph1c-adoption.md) | как устроен вендорный `morph1c` и его границы |
| [`docs/morph1c-local-adaptations.md`](docs/morph1c-local-adaptations.md) | реестр локальных адаптаций `vendor/morph1c` |
| [`profiles/README.md`](profiles/README.md) | формат профилей, реестр и ограничения |
| [`openspec/changes/introduce-canonical-ir-format-schema/design.md`](openspec/changes/introduce-canonical-ir-format-schema/design.md) | дизайн Canonical IR и декларативных версионных схем |
| [`docs/parity-protocol.md`](docs/parity-protocol.md) | как измеряется паритет с нативной платформой |
| [`docs/testing.md`](docs/testing.md), [`docs/release-criteria.md`](docs/release-criteria.md) | границы тестов и гейты мержа/релиза |
| [#953](https://github.com/Untru/ibcmd-rs/issues/953) | исходный эпик целевой архитектуры и поэтапный план |

## 8. Чеклист «добавить версию»

- [ ] новая платформа → `ProfileId` + `ProfileDelta` + ревизии + compatibility
      rules + фикстуры `1c-fixtures` (`Diff=0`);
- [ ] новое поколение EDT → профиль `profiles/edt/*.json` + admission +
      evidence эталона + дельты `EdtBinding`/сайдкаров + паритетные тесты;
- [ ] новый диалект XML → профиль `profiles/xml/*.json` + fingerprint/feature
      deltas, без переименования старых;
- [ ] любая запись проверяет loss report и представимость в target-профиле;
- [ ] обновлены `ARCHITECTURE.md` (если менялись оси), `profiles/README.md`
      либо `docs/COMMANDS.md` и evidence в `openspec/changes/`;
- [ ] `cargo xtask check`/`ci`, OpenSpec strict и замер паритета приложены к PR.
