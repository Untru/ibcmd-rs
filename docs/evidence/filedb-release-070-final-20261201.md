# Итоговое измерение файлового экспорта 0.7.0

Повторный полный прогон от 01.12.2026 выполнен после включения #781.
Код продукта: `660e9e54cb31d37f2f15176c73d2de16adc77fc6`.
Все **299 771 файла** совпали со штатными выгрузками: изменённых,
пропущенных и лишних файлов **0**. `ConfigDumpInfo.xml` включён;
исключений и нормализации содержимого нет.

[Читаемая таблица и методика](filedb-release-070-20261201.md).
Ниже сохранён полный обезличенный манифест: входные CF, оба инструмента,
точная ревизия, SHA-256 бинарника, количества файлов и хеши полных деревьев.
Прикладные файлы и пути компьютера не публикуются.

[Предыдущий JSON-манифест](filedb-release-070-20261201.json) сохранён
без изменений как исторический замер бинарника `21561683`.

```json
{
  "schema_version": 1,
  "measured_on": "2026-12-01",
  "issue": 373,
  "source_commit": "660e9e54cb31d37f2f15176c73d2de16adc77fc6",
  "binary_sha256": "740a4addd5a5db1bdf2cf1b6c755f9b74ca18f0ed84973b44edf51fb8fe4d436",
  "version": "ibcmd-rs 0.7.0",
  "build_command": "cargo build --locked --profile iter",
  "commit_verification": "build log and unchanged tracked product sources; CLI reports the package version, not an embedded Git commit",
  "database_kind": "native-created and applied disposable file infobases",
  "comparison": {
    "mode": "complete bytes",
    "exclusions": [],
    "includes_ConfigDumpInfo_xml": true,
    "tree_sha256_algorithm": "SHA256 of UTF-8 SHA256(file) + TAB + relative POSIX path + LF, ordered by path"
  },
  "infobase_locale": "ru_RU",
  "product_process_LANG": "ru_RU.UTF-8",
  "native_process_LANG": "inherited Windows environment",
  "cases": [
    {
      "configuration": "БСП 3.1.11.466",
      "platform": "8.3.27.2214",
      "input_cf_sha256": "bdbeab61b6d1da71854584ead54f7c1a335b7ef2fa65e712693be0a898f8791c",
      "native_ibcmd_sha256": "11c77778927faef858fa4ab544ed627b9b6824a623ee7e5d6e6d5a0cf732d02b",
      "native_files": 9175,
      "product_files": 9175,
      "equal_files": 9175,
      "changed": 0,
      "missing": 0,
      "extra": 0,
      "native_tree_sha256": "243d0ef2b4ef3488dee9a84cbc6e506123ba12bca7ccebbe246422b608e6bc77",
      "product_tree_sha256": "243d0ef2b4ef3488dee9a84cbc6e506123ba12bca7ccebbe246422b608e6bc77"
    },
    {
      "configuration": "ERP Управление холдингом 3.3.3.3",
      "platform": "8.3.27.2214",
      "input_cf_sha256": "fad4fa596fb44840162c0f3a7f2f850e1c35bc585b62265c7b222c90eed196bb",
      "native_ibcmd_sha256": "11c77778927faef858fa4ab544ed627b9b6824a623ee7e5d6e6d5a0cf732d02b",
      "native_files": 140709,
      "product_files": 140709,
      "equal_files": 140709,
      "changed": 0,
      "missing": 0,
      "extra": 0,
      "native_tree_sha256": "8ab30d98a24c91b1de34ed78920d40e745e4a57b7a65c6abab9e0117631a0a49",
      "product_tree_sha256": "8ab30d98a24c91b1de34ed78920d40e745e4a57b7a65c6abab9e0117631a0a49"
    },
    {
      "configuration": "БСП 3.1.11.466",
      "platform": "8.5.1.1529",
      "input_cf_sha256": "bdbeab61b6d1da71854584ead54f7c1a335b7ef2fa65e712693be0a898f8791c",
      "native_ibcmd_sha256": "4dde71c1d061cc14c619255ec524b4ca8aca1f9bc38a92d1d766eb7d57721d20",
      "native_files": 9175,
      "product_files": 9175,
      "equal_files": 9175,
      "changed": 0,
      "missing": 0,
      "extra": 0,
      "native_tree_sha256": "f0532f0a0f2b7011185cc9990cb37b07c9de97270a1125531c785c663583bf94",
      "product_tree_sha256": "f0532f0a0f2b7011185cc9990cb37b07c9de97270a1125531c785c663583bf94"
    },
    {
      "configuration": "ERP Управление холдингом 3.3.3.3",
      "platform": "8.5.1.1529",
      "input_cf_sha256": "fad4fa596fb44840162c0f3a7f2f850e1c35bc585b62265c7b222c90eed196bb",
      "native_ibcmd_sha256": "4dde71c1d061cc14c619255ec524b4ca8aca1f9bc38a92d1d766eb7d57721d20",
      "native_files": 140712,
      "product_files": 140712,
      "equal_files": 140712,
      "changed": 0,
      "missing": 0,
      "extra": 0,
      "native_tree_sha256": "048d1597ff8e02ae592dd44e67eec916cb4050314e1b8b2c4932c73bc5b20bd9",
      "product_tree_sha256": "048d1597ff8e02ae592dd44e67eec916cb4050314e1b8b2c4932c73bc5b20bd9"
    }
  ]
}
```
