# Присутствие свойств расширения · #1479

Исторический контроль на Windows, [ibcmd-rs v0.0.14-alpha](https://github.com/Untru/ibcmd-rs/releases/tag/v0.0.14-alpha),
SHA-256 EXE `116e579d6b849571230fb0e2ddcc48b371ab4908ccba7abc1cddfc3e55371b94`.
Проверялись конвертер и файлы CFE. Номера сборок относятся к эталонам CFE.
Профиль конвертера задаёт линию платформы. Установленную EDT не запускали.

| Профиль EDT | XML | Линия | Сборки CFE |
|---|---|---|---|
| edt-2025.2-xml-2.20 | xml-2.20 | 8.3.27 | 8.3.27.2214 |
| edt-2025.2.3-xml-2.21 | xml-2.21 | 8.5.1 | 8.5.1.1150, 8.5.1.1529 |

## Вход EDT и привязки для #1466

В [синтетическом проекте](https://github.com/Untru/ibcmd-rs/tree/28c07aae64cad3238357579008d870f6955e135f/crates/ibcmd-edt/tests/fixtures/extension-adoption)
меняйте свойство внутри `extension` и одноимённое значение самого объекта
независимо. В `DT-INF/PROJECT.PMF` и `src/Configuration/Configuration.mdo`
задайте одну линию платформы. Для справочника использован сокращённый
`adopted-compound/Catalogs/ProbeCatalog/ProbeCatalog.mdo` с именем CovBase и
парой UUID из CFE. Для модулей дополнительно проверен полный каталог `edt`.

| Объект | UUID расширения | ExtendedConfigurationObject |
|---|---|---|
| Catalog.CovBase | `47735296-34a3-5246-a45b-69f19c61b48a` | `193974b9-daaa-5b64-9d7e-cf3491c0991d` |
| Catalog.Cov_Own | `5cc05c17-3d84-5275-a6f2-39139fd5fbd0` | собственный, без ссылки |
| CommonModule.ImplicitModule | `55555555-5555-4555-8555-555555555555` | `66666666-6666-4666-8666-666666666666` |
| CommonModule.SparseModule | `33333333-3333-4333-8333-333333333333` | собственный, без ссылки |

| Вход заимствованного объекта на обоих профилях | Catalog.CodeLength | CommonModule.ClientOrdinaryApplication |
|---|---|---|
| Нет контроля и значения | тег отсутствует | тег отсутствует |
| Checked без значения | 0 | false |
| Checked и явное значение | 9 или 0 сохранены | true или false сохранены |
| Значение без контроля | отказ для 0 | отказ для false |
| Checked и пустой элемент | отказ | отказ |

При трёх состояниях ImplicitModule собственный SparseModule сохранял
`false` без ссылки на основу. В полном проекте совпали 6/6 случаев.
Три других поля справочника проверялись по одному на CovBase —
`CheckUnique=false`, `Autonumbering=false`, `LevelCount=2`. При Checked
получено 6/6 отказов EDT с `unsupported adopted Catalog control`.
При добавлении свойства в XML заимствованного объекта получено 9/9 отказов
сборки CFE с `no evidenced extension property identifier`. Выход не создан.

Отдельный тест `own_catalog_resets_code_length_to_the_edt_default` использует
собственный ProbeCatalog в профиле EDT 2025.2.3, XML 2.20, runtime 8.3.27.
В памяти и при чтении каталога сохраняется UUID, ссылка на основной
объект отсутствует. Длина 8 остаётся 8, ноль и пропуск дают 0.
У собственного Cov_Own в следующем опыте другой источник и другое значение.

## Сброс CodeLength в CFE

Возьмите [CovCombined](https://github.com/Untru/1c-fixtures/tree/e8f9acadd3e3525812bcaa44693cd25e71905404/coverage)
из `<BUILD>/extensions/combined-real-world`. В отдельном каталоге декодируйте
файл варианта из manifest.json в `native.cfe`, сверьте `decoded_sha256`.
Скопируйте `input/base` в A и B. Только в B замените у CovBase 9 на 11.
Скопируйте `native/CovCombined` в `nine` и `reset`. В `reset/Catalogs/CovBase.xml`
удалите строку CodeLength целиком. Задайте IBCMD_RS полным путём к проверенному
EXE, BUILD, EDT и XML по таблице. Каждый опыт начинайте с новых выходных путей.

~~~sh
"$IBCMD_RS" --telemetry --version
"$IBCMD_RS" --telemetry convert edt xml --source-format edt --target-format xml --source-profile "$EDT" --target-profile "$XML"
"$IBCMD_RS" --telemetry cf bootstrap reset reset.cfe --platform "$BUILD" --base-source A --no-prompt --source-cfe native.cfe
for pair in A1 B1 A2; do
  "$IBCMD_RS" --telemetry cf export reset.cfe "$pair" --platform "$BUILD" --base-source "${pair%?}" --no-prompt --fail-on-opaque
done
"$IBCMD_RS" --telemetry cf bootstrap nine restore.cfe --platform "$BUILD" --base-source B --no-prompt --source-cfe reset.cfe
"$IBCMD_RS" --telemetry cf extract reset.cfe 47735296-34a3-5246-a45b-69f19c61b48a descriptor-reset
~~~

Для сравнения извлеките тот же дескриптор из native.cfe и restore.cfe
в отдельные каталоги `descriptor-native` и `descriptor-restore`.
Сравните `unpacked.bin` из каждого из трёх каталогов. У GUID CodeLength `37f2fa9d-b276-11d4-9435-004095e12fc7`
состояния `2 → отсутствует → 2`, число контролей `7 → 6 → 7`. Физическое
значение каждый раз 9. На всех трёх сборках повторный экспорт одного reset.cfe
на A → B → A дал 9/9 совпадений по 55 файлов. У CovBase тег отсутствует,
у собственного Cov_Own остаётся 9. Явная 9 сохраняется на обеих основах.
Пустой CodeLength отклонён на 3/3 без CFE. После опыта удалите временные копии.

Ожидаемая эффективная длина после снятия контроля — 9 → 11 → 9, при явной
девятке — 9 → 9 → 9. Для подтверждения нужны активация и чтение в базе.
Перенос всего проекта EDT в CFE не проверен. Обратный путь XML расширения
в EDT завершился отказом без публикации в 9/9 случаях.
