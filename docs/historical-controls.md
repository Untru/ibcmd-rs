# Historical property controls (#1500)

Run from the repository root with Python 3.10 or newer. Both checks work
offline without the fixture submodule, a platform installation or a build.

```sh
python3 -B tools/coverage/historical_controls.py
python3 -B -m unittest discover -s tools/coverage -p 'test_historical_controls.py'
```

The JSON lists all 18 additions and the one historical reference. The two
inventories overlap on **145 owner/property pairs**, including all five
pilot controls. Of the 141 other historical pairs, 140 are still controls.

| Inventory | Classes | Pairs | Owner scalars | Wrapper flags | References |
|---|---:|---:|---:|---:|---:|
| Historical | 26 | 146 | 144 | 1 | 1 |
| Shared | 26 | 145 | 144 | 1 | 0 |
| Current only | 2 | 18 | 18 | 0 | 0 |
| Current | 28 | 163 | 162 | 1 | 0 |

The additions are eight ExchangePlan and ten InformationRegister properties.
The [BusinessProcess schema](../crates/ibcmd-format-schema/src/business_process.rs)
declares `BusinessProcess.Task` as a reference to a Task. This explains its
absence from the scalar controls. It remains in the historical list.

## Reproducing the join

The [original issue](https://github.com/Untru/ibcmd-rs/issues/1437) supplied
aggregate counts. The separate [historical TSV](../tools/coverage/historical_controls.tsv)
records the keys recovered later from two matching 146-row lists of fields
and MetaRead observations. Each list had one row per concrete owner and XML
property. The TSV keeps those keys and public structural annotations. It
excludes observed values, object names, platform data and dictionary contents.
The [saved property map](property-map.md) retains its original source status.

1. Join by concrete owner and XML property. Count the MetaTree categories
   once per pair. There are 69 unguarded nodes, 45 conditional matches,
   25 missing names and seven missing types.
2. Check FieldId and context for each shared pair. FieldIds are annotations
   from the [public controls at the comparison revision](https://github.com/Untru/ibcmd-rs/blob/58fc7b5b4bcd9b016bca907f308701fc846c5c74/tools/coverage/property_controls.tsv)
   and the BusinessProcess schema. The historical lists supplied no FieldIds.
   Different owners can inherit the same FieldId. The dash for
   `CommonForm.UseStandardCommands` denotes `wrapper.commands`, which has
   [no separate FieldId](../crates/ibcmd-dump/examples/property_slots.rs).
3. Compare each MetaTree node with its enclosing conditions in outermost-first
   order. Commas delimit nested conditions. Vertical bars pair alternate
   nodes and conditions by position. For
   [Subsystem.IncludeHelpInContents](https://github.com/gridgt/metaread/blob/41b15a08282eb5bce00e735882f25d35279e2ebe/source/MetaTree.txt#L57907-L57952)
   the historical nodes are 57925 under 57907 and 57952 under 57933.
   The current map cites the second pair. Both refer to one XML property
   with the [owner FieldId](../crates/ibcmd-format-schema/src/subsystem.rs)
   `Subsystem.IncludeHelpInContents`.

This comparison checks inventory identity. It does not evaluate historical
guards, recover defaults, rerun the dictionary measurement or demonstrate
a successful edit. Stored values and write outcomes require separate
[per-profile measurements](property-map.md).
