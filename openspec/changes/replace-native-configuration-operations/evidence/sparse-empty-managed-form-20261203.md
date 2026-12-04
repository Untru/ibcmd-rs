# Sparse empty managed-form native writer (2026-12-03)

The generated accumulation-register control contains three independent form
owners: a catalog, a document and a common form. Each was authored with an
empty managed `Form.xml` root, no module and no item assets. The native
platform accepted and applied them; all three complete inflated
body rows agree on each selected platform:

| Build | Body framing | Bytes including BOM | SHA-256 |
| --- | --- | ---: | --- |
| 8.3.27.2214 | Root 50 | 1025 | `16c2cf8e36723eb661dbf402a170f4d7f1c569b1595a53667b542350e2e1e1fd` |
| 8.5.1.1529 | Root 59 | 1158 | `e91a966a2ef7e0cf026a089373b1a23b51493bda98b1efb5231ef0da3e3b199f` |

The respective native manifests have SHA-256 `cd7ab109e7fd6efe6a7d95695aa4a0672e4ba643043973c174b719a0f33e01c4`
and `36bd59dcdbf7886a35851aab63b2a7d714364d32cc01d18f61d9616a8f1d4917`;
their complete applied row observations have SHA-256
`5f0a72b9feb1d7911595587deac0590b14223306f3195590c1f28205a95bc574` and
`12950dba0ec2277e3e514c8c54bf5c68c80a92fad7ba0313946d955340b3012c`.

The previous writer rejected these bodies (`a form with no auto command
bar is not measured`). Its legacy fallback wrote the default-shaped root
instead, and strict staged roundtrip correctly refused because that result
emitted several properties that did not exist in the native canonical source.

The new writer reuses the typed native root default head and tail, the
absent command-bar flag and the empty typed trailing sections. It reuses the
existing empty Settings payload, 64-character Base64 line framing with
CR/CR/LF measured on each build, and the ordinary 8.5 root migration with
its measured default group facts. No raw fixture body is copied into the
writer. The permanent regression compares complete inflated body hashes
for both compact and Attributes-only source spellings. A nonempty source module
is not discarded, and unknown properties, attributes, child nodes or
different editions remain distinct in strict verification. Unused
namespace declarations can differ only when the complete expected and
actual form shapes are these exact sparse forms, and the actual root
contains the native canonical Attributes container.

All affected portable crate unit suites pass (49 form-native, 69
form-writer, 368 XML; two previously ignored tests). The physical-adapter
policy guard passes without modification to its baseline.

## Canonical native export correction (2026-12-04)

The later independently preserved registry cohort has real native export
trees bound to its manifest (`1e7885aca063e88f99a46a7dc48a8656e387c81aa3e0350b2fd241dbf5d3867b`).
The earlier manifests above capture create/import/apply/readback, but do not
contain a native export hash or tree; they establish the exact body, not
its native XML spelling. The canonical native export on both exact builds
includes `<AutoCommandBar name="" id="-1"/>` before `<Attributes/>`, here
for all three independent sparse owners. The own export is missing that
node even though the common-form body SHA-256 is exactly the earlier
writer witness listed above (1025 and 1158 bytes respectively). The sealed
own cohort receipt `d092c014c67499a347a85c6adf9ca9c0a50cf4776a9825f8d088a9e0382404e8`
contains all four before-source difference reports; the six logical native
paths differ only by this node, not by any metadata family transition.
The writer proof remains valid for its authored compact source and stored
bytes; the statement that Attributes-only is the native canonical export
is superseded. No matching named-empty-bar case was found in the current
two-profile fixture XML corpus. A native-proven generated Coverage variant
and corresponding reader/writer parity correction remain open; do not
normalise the node away in the strict native comparison.

## Reader/writer correction and regressions (2026-12-04)

The frozen CommonForm presentation control read with sealed ibcmd-rs
`680ff80d8dc207132bb9bf96aed7b5deb753a986` independently reproduced the
same issue. The read-only comparator reported 49/52 equal files, no extra
or missing files, and exactly nine absent XML nodes/attributes (the
unnamed AutoCommandBar element and its two attributes on each of three
forms). Inventory hashes for the saved native and current own trees:
`51b43e763e0d493ba57de7814fd58480185a2c64f3a1364e0d0a0bc2c9f3e6fb`
and `69b61d3ccd6f487d73b6bedeef5a145538bbb9d5efda1153c04f48f63f5827d`.
The native fixture files themselves were never modified.

Two regressions were seen RED before the implementation:

- `sparse_root_absent_command_bar_exports_native_empty_bar`: the typed
  sparse root returned no command bar.
- `sparse_native_empty_form_rebuild_matches_oracle`: recompiling the actual
  native XML spelling on 2.20 created a different inflated body (`15ad1c17…`
  instead of the independently observed `16c2cf8e…`).

The reader now binds the explicit absent command-bar presence to the shared
root-prefix and trailer grammars (not to a failed search for a record). An
unknown claimed-present record is not treated as absent. The writer accepts
the exact unnamed default element followed by the empty Attributes container
as the measured sparse form; it does not manufacture a physical bar. Strict
canonical input comparison still refuses a different edition, named or
nonempty controls, wrong identity, order, extra or foreign properties.

The affected form-body, form-writer and XML suites passed. The final
targeted tests (including the stored layout re-read after modern 8.5
down-conversion and both exact measured body digests) passed **3/3**;
the physical-adapter guard passed unchanged. The immutable reference is
already a generated clean-room fixture. New native source I/O is disabled;
the checked-in combined Coverage case still needs an independently verified
fixture/corpus update, not a newly asserted native result from our own bytes.
