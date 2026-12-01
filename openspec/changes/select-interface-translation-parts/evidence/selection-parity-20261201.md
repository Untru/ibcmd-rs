# Приёмка выбора частей перевода по языкам (#819)

Проверено 1 декабря 2026 года на коде
`fb77cfcbb575597477a27e06d4be158eb4d835b6`. Установленный EDT импортировал
пару проектов в формате для 1С 8.5.1. Платформа 1С:Предприятие 8.5.1.1529
проверяла отдельно собранные архивы на одноразовых файловых базах.

## EDT и XML Конфигуратора

```sh
cargo test --locked -p ibcmd-rs --test integration translation_profile:: --no-default-features
```

Оба интеграционных теста прошли. Синтетическая конфигурация из
`tests/translation_profile.rs` использует один набор словарей для обоих
форматов. Профиль локализации для каждого формата задаёт
`interface-parts = { ru = ["captions", "nstr"], ro = ["nstr"] }`, а отдельный
профиль модели задаёт `mode = "model"` и языки RU→EN. В тесте `PATH` пуст,
`JAVA_HOME` удалён, оба профиля прочитаны через `IBCMD_RS_CONFIG`.

Строгий предпросмотр и запись дают одинаковые три выбранные позиции.
Русский синоним меняется на «Заказ», прежний румынский синоним остаётся
«Etichetă veche», в `НСтр/NStr` появляются «Заказ %1» и «Comandă %1».
Исходное `Order %1` и аргумент подстановки `123` сохраняются. Запуск
только для RO оставляет файлы метаданных побайтово прежними. Строгий
запуск без выбора частей останавливается на конфликтующих румынских
синонимах. Вне заданной области проверена побайтовая сохранность
метаданных и модуля `Consumer`.

Сборка сначала использует профиль интерфейса для исходного дерева, затем
профиль модели для уже локализованной копии.

```sh
ibcmd-rs translate --translation-profile locale-xml --strict --output localized-xml --json
ibcmd-rs translate --translation-profile model-xml --platform 8.5.1.1529 --build model-xml.cf --json
ibcmd-rs cf export model-xml.cf reexported-xml --platform 8.5.1.1529
```

Повторите с суффиксом `edt`. В обеих выгрузках сохранились переводы и
подстановки, модель стала английской, исходный модуль получил имя
`OrderApi`, метод — `OrderCaption`, вызов стал
`OrderApi.OrderCaption()`. Сравнение обеих офлайн-выгрузок обнаружило
различия только в служебных `configVersion` из `ConfigDumpInfo.xml`.

Оба модельных CF загружены и применены штатным
`ibcmd infobase create --create-database --load=<CF> --apply --force`.
`ibcmd infobase config check` и `ibcmd infobase config export` подтвердили
тот же результат в двух новых базах. Конфигуратор в обеих базах выполнил
`/CheckConfig -ThinClient -Server -IncorrectReferences -ExtendedModulesCheck`
с кодом 0 и сообщением «Ошибок не обнаружено».

Бинарный файл интеграционных тестов имел SHA-256
`0ed5710346134fdba2c75b183aefe4b1efcd424cb29c02da0cd66672c92420b`.

## Связанное расширение

Использован синтетический сценарий #793 с MXL, СКД и заимствованным RU.
В той же базе зарегистрирован RO. В расширение добавлен собственный модуль
`TranslationProbe_Labels` с синонимами EN `Order` и RO `Etichetă extensie`
и функцией `Заголовок` с `СтрШаблон(НСтр("en='Order %1'"), "123")`.
Для модуля предложены русский синоним и оба перевода `НСтр`, а
румынский словарь синонимов содержит две конфликтующие записи. [Приёмка #793](https://github.com/Untru/ibcmd-rs/pull/811)

Каноническая XML-пара получена штатным импортом, сохранением и выгрузкой.
Та же исходная пара импортирована в установленный EDT с привязкой
`--base-project-name ExtensionAcceptanceBase`. У профилей `cfe-xml` и
`cfe-edt` общие словари и выбор частей
`interface-parts = { ru = ["captions", "nstr"], ro = ["nstr"] }`.
`base-root` указывает на базу в соответствующем формате, `scopes`
включает табличный макет, СКД и собственный модуль.

```sh
ibcmd-rs translate --translation-profile cfe-xml --strict --platform 8.5.1.1529 --build localized-xml.cfe --json
ibcmd-rs translate --translation-profile cfe-edt --strict --platform 8.5.1.1529 --build localized-edt.cfe --json
ibcmd-rs cf export localized-xml.cfe offline-reexport-xml --platform 8.5.1.1529
```

Каждый план содержит восемь правок. Пять подписей MXL и СКД получили RU и
сохранили EN. Синоним модуля получил RU, прежний RO остался на месте.
Обе строки `НСтр` добавились с сохранением EN и подстановки. Конфликт
для отключённого RO-синонима не попал в строгий план. Попарные SHA-256
файлов исходников, базы и словаря до и после трансляции совпали.

Оба CFE побайтово совпали, SHA-256
`d4b4d4ec3d22e06ccd32bc700730af419f4a88722e4ec7ee85fb97fc18a252cc`.
Сборка выполнялась с пустыми `PATH` и `JAVA_HOME`, бинарный файл имел
SHA-256 `a45019827087f4be8878ff8011fabea885ea8c6991ea30ed060af4dca8804f99`.

На отдельных базах штатный `ibcmd` загрузил оба файла через
`infobase config load --extension=TranslationProbe`, применил через
`infobase config apply --extension=TranslationProbe --force` и проверил
через `infobase config check --extension=TranslationProbe`. Выгрузки
`config export --file=<CFE>` сохранили обе группы переводов, выражения и
ссылки СКД, версию расширения 1.0.0.1 и ссылку на UUID заимствованного RU.
Код RO зарегистрирован в базе и в выгрузке расширения отсутствует отдельный
объект языка RO.

## Повторная сборка после ревью

Бинарный файл на `62c94a8` воспроизвёл оба CFE с тем же SHA-256 и восемью
правками в каждом отчёте. SHA-256 бинарного файла
`aee390d2001bf9983d3fee52ade7897861276b4baf55bf40413c62e0d813bdaf`.
В Windows прошли 10 интеграционных тестов CLI и 14 протокольных тестов
редактора. SQL-сценарий редактора требует отдельной нативной базы.
