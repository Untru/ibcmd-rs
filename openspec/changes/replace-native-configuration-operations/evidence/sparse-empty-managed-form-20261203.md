# Sparse empty managed-form native writer (2026-12-03)

The generated accumulation-register control contains three independent form
owners: a catalog, a document and a common form. Each was authored with an
empty managed `Form.xml` root, no module and no item assets. The native
platform accepted and applied them; its frozen native configuration exports
each body as `<Form ...><Attributes/></Form>`. All three complete inflated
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
for both compact and canonical source spellings. A nonempty source module
is not discarded, and unknown properties, attributes, child nodes or
different editions remain distinct in strict verification. Unused
namespace declarations can differ only when the complete expected and
actual form shapes are these exact sparse forms, and the actual root
contains the native canonical Attributes container.

All affected portable crate unit suites pass (49 form-native, 69
form-writer, 368 XML; two previously ignored tests). The physical-adapter
policy guard passes without modification to its baseline.
