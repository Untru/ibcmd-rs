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
| `Configuration` | Состояния трёх модулей корня, совместимость, пустой список ролей, тела модулей с кодом и без кода |
| `root-controls/default-roles.*.xml` | Порядок двух непустых ссылок на роли и оформление `xr:MDObjectRef` |
| `AdoptedGroup` | Сохранение проверяемой категории группы команд |
| `AdoptedPicture` | Привязка заимствованной общей картинки без собственного файла изображения |
| `AdoptedColor`, `AdoptedFont` | Проверяемый тип с неявным `Color` и явным `Font`. Унаследованное значение отсутствует в XML |
| `functional-options/` | Проверяемое место хранения или расширенный список объектов функциональной опции. Проверяется отказ при пустой ссылке в списке |
| `adopted-common-form/` | Текущая форма и отдельный снимок `BaseForm/Form.form` с разным выравниванием. Проверяются обработчик `Before`, неявное значение стандартных команд и отказ при изменении регистра имени каталога снимка |
| `adopted-defined-type/` | Пустое описание, ссылочный тип, длина строки и точность числа из проверяемых полей `typeExtension`. Проверяется порядок `DefinedType` перед `CommandGroup` для обратной выгрузки |
| `adopted-descriptor-assets/` | Права роли, отчёт без собственного модуля и с одним или двумя модулями, подписка с `Source Notify`. Проверяются точные боковые файлы и отказ при отсутствии заявленных прав. Общий реквизит с проверяемым типом, константы с формой и модулями, план видов характеристик с пустым проверяемым типом, общая команда с проверяемой группой и пустым типом параметра |
| `adopted-descriptor-assets/Subsystems/` | Вложенная подсистема, заимствование без базового UUID, содержимое и пустой маркер командного интерфейса. Ошибочные ссылки и неподдержанный непустой интерфейс отклоняются |
| `adopted-compound/` | Заимствованные справочник, документ, журнал документов, обработка, план обмена, регистры сведений и накопления. Проверяются checked-типы, реквизиты табличной части, команды, пустые модули, ThisNode, предопределённая папка с состоянием AdoptedCheck и дочерним Native-элементом, управляемые формы с BaseForm и без него |
| `explicit-field-visibility.form` | Сокращённый вход для проверки явного `userVisible/common=false` у поля. Ролевой вариант остаётся отдельным |
| `catalog-event-owner.form` | Общий `OnCreateAtServer` в ExtInfo формы справочника переносится в общие события. `OnWriteAtServer` остаётся событием формы справочника |
| `typed-common-event.form` | Вариант текущего тела общей формы с типизированным перехватчиком. Обе записи обработчика `Before` дают одинаковый XML |
| `checkbox-interceptors.form` | Два переключателя используют один обработчик `ChangeAndValidate` и разные обработчики `After`. Связь сохраняется по идентификаторам элементов |
| `role-rights-no-final-newline.rights` | Файл прав без CRLF после закрывающего тега даёт тот же XML, что и файл с завершающим CRLF |
| `role-rights-compact-object.rights` | Однострочная запись объекта и булевых прав даёт тот же XML, что и многострочная |
| `role-rights-compact-document.rights` | Однострочный документ с пространством имён прав и без `xsi:type` даёт тот же XML для простых булевых прав |
| `ProbeDocument.suppress` | Настройка проверки кода относится к EDT. Проверяется точный `fqn` и закрытый формат `<suppressions>`, XML метаданных не меняется |
| `sparse-form-defaults.form` | Явные значения по умолчанию у видимости поля, группы и таблицы, представления кнопки, заголовка и длины строки сверяются с разреженным XML |
| `form-quoted-label.form` | Кавычки в тексте EDT совпадают с XML-экранированием `&quot;`. Литеральная последовательность `&quot;` после декодирования остаётся отличием |
| `ordinary-form-defaults.form` | Комментарий в прологе, явный `autoFill=false` и правила доступа по умолчанию у колонки `ValueTable`. При ограничениях у родительского реквизита пропуски прав не заполняются |
| `adopted-enum/` | Расширенный синоним и модуль менеджера перечисления, сохранение нового и заимствованных значений, многоязычный синоним значения и отсутствие неявных `UseStandardCommands` в обратном XML |
| `README.md`, `docs/`, `.settings/` | Файлы рабочей среды учитываются при чтении проекта и отсутствуют в XML |
| `invalid/ModuleWithExtendedServer.mdo` | Недопустимое состояние Extended для булева свойства Server |
| `invalid/LanguageWithCheckedMissingBinding.xml` | Регрессия #1185: флаг `Checked` без базового UUID принимается как непривязанный заимствованный язык; противоречие `(base UUID, None)` остаётся отклоняемым |
| `invalid/ConfigurationWithExtendedDefaultLanguage.xml` | Состояние Extended для проверяемого значения языка по умолчанию |
| `invalid/ConfigurationWithUnknownCheckedProperty.xml` | Неизвестное свойство корня даже при состоянии Checked |
| `invalid/DefinedTypeUnsupportedMemberState.xml` | Состояние Extended у члена типа, для которого подтверждён Checked |
| `invalid/CommandGroupWithoutCategory.mdo` | Проверяемая категория группы команд без исходного значения |
| `invalid/CommandGroupWithUnknownCategory.xml` | Значение категории, которого нет в перечислении платформы |
| `invalid/LegacyModuleLF.bsl` | Регрессия прежнего отказа на LF. После упаковки и обратной выгрузки модуль совпадает с эталоном с BOM и CRLF |

Для автоматической проверки обоих путей прогона EDT → XML выполните `cargo test --locked -p ibcmd-edt --test directory edt_extension_adoption`.

## Модуль менеджера заимствованного ПВХ

Тесты `chart_manager_module` используют `InheritedChart.mdo` и корень расширения с профилем EDT 2025.2 → XML 2.20. В EDT 2025.2.3+30 по `MdClass.xcore` и `MdClassExtension.xcore` план наследует от `BasicDbObject` внешнюю ссылку на модуль и от `BasicDbObjectExtension` отдельное состояние свойства. Для 8.3.27 `MdPropertyTypeProviderDelegate_v8_3_27` разрешает для `BASIC_DB_OBJECT__MANAGER_MODULE` только `EXTENSIBLE`.

При синхронизации `BslPropertyStateResourceSynchronizationListener.resourceSynchronized` переводит состояние из `None` в `Extended` по наличию BSL у заимствованного владельца, включая пустой файл. Явное состояние хранится независимо от файла. Его записывает `MdObjectExtensionDataWriter.write` и восстанавливает `AdoptedPropertyStatePostXmlReader.read` через `MdAdoptedPropertyAccess.setPropertyState`. Тесты различают отсутствие файла и пустое тело, проверяют повторное чтение полученного XML и отказ при недопустимых состояниях. Обратное преобразование всего расширения XML → EDT остаётся неподдержанным.

Команда `cargo test --locked -p ibcmd-rs --test integration --no-default-features edt_conversion_cli::adopted_chart_manager_with_lf_survives_extension_bootstrap -- --exact` проверяет цикл EDT → XML → CFE → XML на 8.3.27.2214. В первом XML модуль сохраняет LF, после выгрузки из CFE получает CRLF. Тест сравнивает все байты и проверяет заимствование, оба UUID и состояние модуля.

## Полный цикл для основной фикстуры

Эталон получен полным циклом на профиле 8.5.1.1150. Для повтора создайте пустой каталог `scratch` и запустите команды из каталога этой фикстуры.

```text
ibcmd-rs convert --source-format edt --target-format xml --source-profile edt-2025.2.3-xml-2.21 --target-profile xml-2.21 edt scratch/xml
ibcmd-rs cf bootstrap scratch/xml scratch/fixture.cfe --platform 8.5.1.1150 --target-profile platform-8.5.1.1150
ibcmd-rs cf export scratch/fixture.cfe scratch/readback --platform 8.5.1.1150 --fail-on-opaque
```

Сравните содержимое `scratch/xml` и `scratch/readback` с `designer/` побайтно. Для проверки LF скопируйте `invalid/LegacyModuleLF.bsl` поверх `CommonModules/ProbeModule/Ext/Module.bsl` в одноразовой копии XML. Повторите `cf bootstrap` и `cf export` с новыми путями вывода. Исходный файл с LF остаётся без изменений (41 байт). Обратная выгрузка должна совпасть с `designer/CommonModules/ProbeModule/Ext/Module.bsl` (43 байта, BOM и CRLF). Удалите каталог `scratch` после проверки.

Для проверки на 8.3.27.2214 в одноразовой копии установите Runtime-Version 8.3.27 в DT-INF/PROJECT.PMF и configurationExtensionCompatibilityMode 8.3.27 в Configuration.mdo. Используйте XML 2.20 в обоих профилях конвертации и platform-8.3.27.2214 для cf bootstrap. Сравните исходные файлы после обратной выгрузки. Дамп-манифест ConfigDumpInfo.xml относится только к входной выгрузке.

Фикстура adopted-compound использует тот же корень EDT. Тесты edt_extension_adoption_retains_compound_register_children и edt_extension_adoption_rejects_inconsistent_compound_controls добавляют к нему синтетические объекты, сверяют оба маршрута и проверяют отказ при недопустимом перечислении, пропущенном ThisNode, неизвестном состоянии предопределённого элемента и повторной привязке формы к одному базовому UUID.

В двух формах одного события касаются пары перехватчиков `Before` / `After` и `ChangeAndValidate` / `After`. Проверяются порядок и отказ при пустом имени второго обработчика. Тесты `ibcmd-form-writer` проверяют физические коды вызовов у формы без `BaseForm`.

У формы `InheritedModule` задано `form=Extended` и приложен только BSL. Конвертация сохраняет модуль в XML. Для `DescriptorOnly` и `OrphanModule` конвертация сохраняет только дескриптор. У `OrphanModule` рядом лежит BSL, который EDT не включает в экспорт при отсутствии модели формы.

В `sparse-register/ProbeSparseHistory.mdo` у заимствованного регистра есть проверяемый тип измерения, а блок `producedTypes` отсутствует. Тест проверяет, что EDT → XML сохраняет привязку и тип измерения без генерации новых UUID. Для отдельного прогона положите файл в `edt/src/InformationRegisters/ProbeSparseHistory/` одноразовой копии и добавьте `InformationRegister.ProbeSparseHistory` в `informationRegisters` корня. Компилятор CFE требует собственный `GeneratedType` категории `Record`. `designer-sparse.xml` и `designer-reference.xml` проверяют восстановление точных UUID этого же расширения без замены других свойств исходного регистра.
