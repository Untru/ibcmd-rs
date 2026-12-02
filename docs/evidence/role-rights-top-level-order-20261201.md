# Top-level Catalog and InformationRegister rights order

Native 8.3.27.2214 and 8.5.1.1529 export already-selected rights in the same
relative order, independently of the serialized UUID/value-pair order. This
measurement uses only a synthetic catalog, an independent information register
and a role, generated from the public Coverage inputs.

| Family | Native sequence in this control |
| --- | --- |
| Catalog | Read, View, ReadDataHistory, UpdateDataHistoryVersionComment, ViewDataHistory |
| InformationRegister | Read, View, TotalsControl, ReadDataHistory, ViewDataHistory |

The initial role XML grants ViewDataHistory, Read and
UpdateDataHistoryVersionComment on the catalog, and ViewDataHistory,
TotalsControl and Read on the register. Native import adds dependent View and
ReadDataHistory grants. These additions belong to the native control; the
export-order fix must neither synthesize nor filter rights.

## Native witness

The ordinary `corpus-native-right-order` sets pass native XML import/export,
CF save, fresh CF load/apply and another complete export. Both source trees
match byte for byte outside ConfigDumpInfo.xml. Their canonical CF already
exports correctly on the base converter and therefore cannot reproduce the
stored-order bug by itself.

`corpus-stored-right-order` reverses only the five complete UUID/value pairs
of each of the two objects in that native role body. All flags, values,
references and other bytes stay unchanged. The recipe, original 555-byte body
and permuted body are retained under `input/`. The native platforms load and
apply this CF, export the unchanged complete expected XML, save it, and
load/apply/export it again in another empty file infobase. Both also retain
the exact permuted body on native save. The original permuted CF remains the
test input; XML reconstruction cannot silently replace it with the already
canonical control.

The altered body SHA-256 on both builds is
`00a47dc5863874a2cb726c9b97c56314dca745dc9f64b1592e557838e5081b4d`.
The permuted CF SHA-256 values are:

| Build | CF SHA-256 |
| --- | --- |
| 8.3.27.2214 | `2d68897464315cad2e506fb8cc53304a4961d858ff250970a9dccaf1456659c8` |
| 8.5.1.1529 | `e17e63e3b62af0c841229f27e89bd0efb89811044987467409c4b4e36be6bfe4` |

The complete native Rights.xml hashes are
`b946cb445dc7d7d8922a7b676e72b348045a46ed7df72aab7a70e63b5f9ad587`
(2.20) and `41ac908c1f7ec4b72c97ec9408c675fe2b3483fcba489c92fca2315281fa199f`
(2.21). Native manifests bind the executable and every expected file. No
application XML, BSL, CF, database or identifier contributes to these inputs.

## Reproduce

For each platform-specific logical set, use the public tools:

```text
python tools/coverage/generate.py coverage/<build>/corpus-native-right-order <new-tree>
python tools/coverage/native_round_trip.py --ibcmd <native-ibcmd> --platform <build> --xml-version <dialect> --set coverage/<build>/corpus-native-right-order --tree <new-tree> --work <new-native-work>
```

For the stored profile, decode that logical set's CF, then apply the exact
entry and body specified by `input/recipe.json`:

```text
ibcmd-rs cf overlay <logical.cf> <permuted.cf> --platform <build> --raw-asset <entry>=input/body.txt
```

Create a fresh file infobase with `--load=<permuted.cf> --apply --force`, export,
save CF, then load/apply/export in another fresh file infobase. Give each run
its own `--data` directory and use LANG=ru_RU.UTF-8. Compare complete paths and
bytes, excluding only ConfigDumpInfo.xml, and extract the saved role body to
verify its SHA-256 against the recipe.

The container assembler is the base converter at
`39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54`, SHA-256
`1fce0c1636dc5aaae58916252afc9fb0778fc1645c134c8a79f6d3287d341deb`.
It only extracts and assembles the controlled body. Native ibcmd supplies all
expected XML. The profile is explicitly synthetic, not attributed to a
historical platform writer.

## Failing-first verification

On the base source, ordinary CF export matched all six source files. Exporting
the permuted CF returned success but emitted both five-right sequences in
reverse. The focused formatter suite failed four order assertions, while its
other-family/nested-object preservation check passed.

The fix ranks only these measured names, after the existing right-selection
rules. Stable sorting permutes only ranked positions, retaining unknown
positions, duplicate records, false values and restrictions. Other families,
child objects and object order keep their existing behavior.

The focused five-test formatter suite passes, including all 64 partial-list
subsets across both families. All 47 role-right tests and all 135 schema tests
pass. The consumer regression compares the complete six-file native tree on
both builds and independently pins the noncanonical raw body hash; it passes.
Clippy for both changed crates and the physical-policy guard and its self-test
pass. Full aggregate CI is scheduled separately on the final combined head;
these results do not claim that gate or full SQL corpus acceptance.

## Derived public controls

Both combined sets are regenerated with the new logical role and re-proven
through two native CF load/export rounds. Existing native85-storage and stored
command-panel descendants are re-proven from their changed dependencies;
their expected XML is supplied by native platforms.

Preparing the 2.20 combined recipes for the exact 8.5.1.1150 storage producer
exposed three sidecar root headers omitted by the format promotion helper:
CommandInterface, Style and Help. A mixed 2.20/2.21 import timed out in ibcmd;
Designer reported the exact format mismatch. Two new helper assertions fail
before extending root-only promotion and pass afterward, with literal and
nested version text unchanged. A fresh native1150 database then imports the
whole prepared source successfully. The complete target2214 source trees
match across two CF rounds (2508 files). Fixture-tool tests pass 44/44.

This combined regeneration also incorporates the public ERP parity cases
already present at the fixture anchor but absent from the old derived
profiles. The native85 descendant retains every former variant and adds
13 variants, including the new role and its two public objects. Its command
panel descendant now proves 929 managed forms, retaining all former 924.
The 1529 command-panel descendant proves all 1786 managed forms. Both
descendants retain every altered form body byte for byte on native save,
keep their complete XML trees equal across CF rounds, and produce the same
XML on reconstruction while all three generated panels disappear from every
normalized body. The former converter baseline entries are preserved; the
new role joins all five combined/derived baselines.

## Union with the released fixture history

The first complete fixture snapshot is commit
`65fdb1c1a1f347fffd86c6a496558453d5e591da`, based on b22. Its full integrity
verifier and index pass covers 39612 files and 247 native-proven sets. Live
master then introduced fixture commit
`c867cbe9eff03a001968f615324a11e0986375c0`. The final candidate merges both
histories and regenerates both combined configurations and all three
descendants from their union of public inputs. It retains every variant and
source path from both parents; source manifest hashes are current.

The union combined controls prove 2514 native files on 2214 and 4296 on 1529.
The native85 descendant uses the same exact 8.5.1.1150 producer and 2214
target. Its panel descendant proves all 930 managed forms; the 1529 panel
descendant proves all 1793. Native save retains every altered body exactly,
and the unchanged complete-tree and XML-normalization guards pass. As in the
public native tools, only ConfigDumpInfo.xml is outside the source comparison.

A private batch extractor accelerates byte extraction through the same
StreamingReader, PayloadDecoder, explicit raw-deflate mode and resource
limits as `cf extract`. Before use on the union, it matched all 8145 retained
old CLI outputs across source, native-save and normalized CFs: every length,
SHA-256 and byte agrees. It does not generate expected XML or change the
native guards. Its binary SHA-256 is
`8bafa06ba27bfde2bd08279577c88656736f528e97bcce42e750bf6913760211`;
the panel manifests record extractor/runner source hashes and the parity
receipt hash. Public slow extraction remains an independent reproduction.

All 54 files in the four minimal #591 profiles remain identical to the first
snapshot, including CFs, recipes, inputs and native XML. All 141 files in the
seven incoming release/ERP profiles are identical to exact c867. Their native
proofs are reused on that measured byte identity. Changed combined CFs and
their descendants are re-proven rather than inheriting an old success label.

The union fixture commit is
`209bce26f5e6409e76d99e6ea74c3d494304de89`, with both 65fd and c867 as
parents. Full `verify_corpus.py --write-index` passes: 39842 files and 254
native-proven sets. Fixture-tool tests pass 44/44. Publication and the final
aggregate code/CI review remain separate coordinator-owned steps.
