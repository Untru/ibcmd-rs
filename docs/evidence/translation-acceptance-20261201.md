# Приёмка автономного перевода конфигураций

Проверка 1 декабря 2026 года использовала синтетические исходники, EDT
2026.1.2.2 с Language Tool 2.1.3 для эталона и платформу 1С:Предприятие
8.5.1.1529 для проверки уже собранных файлов. CLI на шаге сборки работал с
пустым `PATH` и без `JAVA_HOME`. Нативные команды выполнялись отдельно на
одноразовой файловой базе.

## Связанное расширение EDT

В базе `ExtensionAcceptanceBase` зарегистрированы языки EN, RU и RO.
Проект расширения `ExtensionAcceptance` заимствует язык RU, его `PROJECT.PMF`
указывает `Base-Project: ExtensionAcceptanceBase`. Версия синтетического
расширения до и после прогона `1.0.0.1`.

В исходном MXL есть значения EN и RO в ячейках `(0,0)` и `(4,3)`.
Пустые строки 1–3 записаны отдельным диапазоном. Импорт нативной выгрузки
в EDT сохранил разметку строк. Схема компоновки содержит поле набора `Rows`,
параметр `Caption` и вариант `Main`. Словарь обновляет существующие подписи
RO, сохраняя исходные значения EN.

| Ключ | Новый вариант RO |
| --- | --- |
| `Row.0.Cell.0.Content` | `Acoperire verificată` |
| `Row.4.Cell.3.Content` | `Celulă rară verificată` |
| `DataSet.Rows.Field.Name.Title.Content` | `Nume verificat` |
| `Parameter.Caption.Title.Content` | `Legendă verificată` |
| `Variant.Main.Presentation.Content` | `Variantă verificată` |

Словари `Template_ro.lstr` лежат под `src/CommonTemplates/TranslationProbe_CovModernSheetBuiltinFont`
и `src/Reports/TranslationProbe_FilterProbeReport/Templates/MainSchema`.
Для сбора эталонных ключей на парном локализованном проекте выполните
`lt:convert-languages` для Romanian с `--storage context:interface` и
`--save-interface-to-storage true`, сохранив результат во внешний проект.
Сопоставляйте значения и ключи по смыслу. Исследование эталона описано в
[PR #795](https://github.com/Untru/ibcmd-rs/pull/795).

```sh
ibcmd-rs translate ExtensionAcceptance \
  --source-format edt --source-profile edt-2025.2.3-xml-2.21 \
  --mode interface --source-language en --target-language ro \
  --dictionary-project dictionaries --owner ExtensionAcceptance \
  --base ExtensionAcceptanceBase --strict --json \
  --scope CommonTemplates/TranslationProbe_CovModernSheetBuiltinFont/Template \
  --scope Reports/TranslationProbe_FilterProbeReport/Templates/MainSchema/Template \
  --build translated.cfe --platform 8.5.1.1529
ibcmd-rs cf export translated.cfe offline-reexport --platform 8.5.1.1529
```

Интегрированный бинарный файл на коммите `011c4e1` выбрал ровно пять правок
и сохранил архив. SHA-256 сохранённого CFE
`c8cabf08e5e4e77200f198a90c14880325f1e1b96957e77ebd2bdff1bfb993fe`.
Повторная выгрузка `ibcmd-rs cf export` сохранила все десять значений EN/RO,
формулы СКД, привязки полей и UUID заимствованного языка. Контроль SHA-256
всех файлов проекта расширения, проекта базы и словарей подтвердил, что
CLI сохранил исходные входы.

Затем штатный `ibcmd` создал базу из XML `ExtensionAcceptanceBase`, загрузил
тот же CFE через `infobase config load --extension=TranslationProbe` и
применил его через `infobase config apply --extension=TranslationProbe`.
Нативный `config export --file=translated.cfe` подтвердил десять значений,
ссылку на UUID языка базы и версию расширения. Для каждой операции задайте
свои `--db-path` и `--data`.

Для парного прогона Designer/EDT удалите из копии этой выгрузки пять
исходных RO-вариантов и регистрацию RO самого MXL. Сохраните EN в пяти
подписях и регистрацию EN, RU и RO в базе. Добавьте к словарям `_ro.lstr`
файлы `_ru.lstr` с теми же ключами и русскими переводами `Проверенное
покрытие`, `Редкая ячейка`, `Проверенное имя`, `Проверенная подпись` и
`Проверенный вариант`. Импортируйте оба проекта в EDT, привязав проект
расширения к проекту базы. Используйте один каталог словарей и добавьте
к команде `--target-language ru`. Для Designer подайте выгрузки обоих
проектов, профиль `xml-2.21`, `--source-format xml` и `--owner TranslationProbe`.
Оба CFE побайтово совпали, SHA-256
`1d28b1ff1f9914bd00397e1ad3d796c12f721497e8f9d84757815682aa06acb5`.
Штатный `ibcmd` загрузил и применил оба архива в отдельных базах. Офлайн-
и нативные выгрузки сохранили пятнадцать вариантов EN/RU/RO, формулы и
ссылки СКД, UUID заимствованного языка и версию. Контрольные суммы входов
совпали до и после каждого вызова CLI.

## Клиент 1С и язык сеанса

В синтетической управляемой форме исходный заголовок задан только для EN.
Модуль приложения в `Procedure OnStart()` открывает форму и вызывает
`Message(StrTemplate(NStr("en='Order %1'"), "123"))`. В словаре формы
`Form_ro.lstr` и `Form_ru.lstr` заполнен ключ `Title`. Для модуля используйте
`src/Configuration/ManagedApplicationModule_ro.lstr` и `_ru.lstr` с ключом
`Method.OnStart.NStr.Order\ %1.Lines`.

Для двух анонимных сеансов задайте `DefaultLanguage` соответственно RO и
RU в копиях одной полной Designer-выгрузки. Сохраните определения обоих
языков и исходные EN-варианты. Для каждой копии передайте общей команде
`translate` `--source-format xml --source-profile xml-2.21 --mode interface
--source-language en --target-language ru --target-language ro` и одинаковый
набор словарей. Ограничьте область ресурсами
`Configuration/ManagedApplicationModule` и `CommonForms/ДополнительноеОписание/Form`.
Соберите CF через `--build --platform 8.5.1.1529`, загрузите его через
штатный `infobase config load` и примените через `infobase config apply`
в новой файловой базе.

Тонкий клиент 8.5.1.1529 в двух изолированных сеансах вернул через
TestPilot такие тексты активного окна и сообщения:

| Язык сеанса | Заголовок формы | Сообщение |
| --- | --- | --- |
| RO | `Fișă de comandă` | `Comandă 123` |
| RU | `Карточка заказа` | `Заказ 123` |

## Перевод модели основной конфигурации

Синтетическая конфигурация содержит общие модули `OrderLabels` и
`ShipmentLabels`, каждый с методом `Заголовок`. Во втором модуле есть вызов
`OrderLabels.Заголовок()`. Подготовьте полную Designer-выгрузку 2.21 с обоими
языками и импортируйте её в EDT как проект `ModelAcceptance`. Передайте
обоим запускам один внешний проект словарей. В `src/CommonModules` создайте
для каждого модуля `<имя_модуля>_en.trans` с ключом `Name` и
`Module_en.trans` с ключом `Method.Заголовок.Name`. Используйте имена
`OrderMessages` и `ShipmentMessages` для модулей, `OrderCaption` и
`ShipmentCaption` для их методов.

Соберите оба проекта через `translate --mode model --source-language ru
--target-language en --dictionary-project dictionaries --build model.cf
--platform 8.5.1.1529 --json`, выбрав профиль `xml-2.21` для `xml` и
`edt-2025.2.3-xml-2.21` для `edt`. В обоих нативных повторных выгрузках
сохранились `ScriptVariant=English`, `DefaultLanguage=Language.English`,
объявление `Function OrderCaption() Export` и вызов
`Return OrderMessages.OrderCaption();`. Проверка различимых целевых
имён методов подтверждает, что вызов остался привязан к нужному модулю.

Платформа 8.5.1.1529 загрузила и применила оба CF в новых файловых базах,
и `infobase config check` выполнил проверку метаданных. Конфигуратор
проверил синтаксис и ссылки через `/CheckConfig -ThinClient -Server
-IncorrectReferences -ExtendedModulesCheck`. В обоих случаях код возврата
равен нулю, журнал содержит `Ошибок не обнаружено`.

Связанное расширение `TranslationProbe` заимствует RU и EN из заранее
переведённой базы. Для проверки CFE используйте полную нативную выгрузку
2.21 с собственным модулем `TranslationProbe_Labels` и методом
`Заголовок`. В словаре задайте имена `TranslationProbe_ProductLabels`
и `ProductCaption`.

Если для перевода требуется изменить исходники базы, CLI возвращает
`model translation needs to modify --base, which is read-only`. Сначала
переведите базу отдельным запуском. Наличие `English` только в базе тоже
блокирует публикацию, с диагностикой `Configuration <DefaultLanguage>:
Language.English is not in the tree`. Добавьте язык в расширение или
явно заимствуйте его из базы. В обоих случаях CLI завершился с ошибкой
и не создал запрошенный архив.

```sh
ibcmd-rs translate extension --source-format xml --source-profile xml-2.21 \
  --mode model --source-language ru --target-language en \
  --dictionary-project model-dictionary --base english-base \
  --scope CommonModules/TranslationProbe_Labels --strict \
  --build designer-model.cfe --platform 8.5.1.1529 --json
ibcmd-rs translate ModelExtension \
  --source-format edt --source-profile edt-2025.2.3-xml-2.21 \
  --mode model --source-language ru --target-language en \
  --dictionary-project model-dictionary --base ModelExtensionBase \
  --scope CommonModules/TranslationProbe_Labels --strict \
  --build edt-model.cfe --platform 8.5.1.1529 --json
```

Обе сборки с исправлением `e006298` дали побайтово одинаковый CFE, SHA-256
`83d8c8f46b77361be5ba542ef80548c3f5d4580a17afa3460c02237da939abb8`.
Платформа загрузила и применила оба архива и выполнила проверку метаданных
через `infobase config check --extension=TranslationProbe`. Конфигуратор
проверил синтаксис и ссылки с `-Extension TranslationProbe`, в обоих отчётах
`Ошибок не обнаружено`. В повторных офлайн- и нативных выгрузках сохранились
`Function ProductCaption() Export`, `ScriptVariant=English`,
`DefaultLanguage=Language.English`, версия `1.0.0.1` и привязки обоих языков
к исходным UUID базы.

## Офлайн-проверки

```sh
cargo test --locked -p ibcmd-rs --test integration translation_acceptance:: --no-default-features
```

Тесты используют синтетические пары исходников и один словарь на режим.
Экспорт архива проверяет подписи, `NStr` с подстановкой и семантику
переименованного вызова. Отрицательные сценарии проверяют отчёт и отсутствие
частичного выхода при пропущенной записи, несовпавшем плейсхолдере и
неподдерживаемом в строгом режиме HTML-ресурсе. Тест
`strict_and_conflicting_plans_leave_no_partial_tree_or_archive` дополнительно
проверяет конфликтующие переводы. [Ветка CLI, PR #806](https://github.com/Untru/ibcmd-rs/pull/806).
