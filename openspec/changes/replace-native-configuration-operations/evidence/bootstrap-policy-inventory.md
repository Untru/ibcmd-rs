# Bootstrap policy inventory — #817

The baseline is extended narrowly; no pre-existing occurrence is removed or
changed, including stale entries retained from earlier extractions.

- `bootstrap/physical.rs` has zero production occurrences.
- The portable planner adds one `name-special-case` occurrence,
  `a13589300c918f5f3a5b1d87f34b5d4e3ac8312497bc4609c3d380fef1c1d9b8`.
  It checks the native removal-list protocol's exact empty payload `0`;
  no application object name or parser slot is introduced.
- The metadata root reader adds two dialect routing occurrences:
  `6949418c019717d780f96fcb66ecde2c74ac2357745c0809c06b66e481306042`
  and `f91d2526d5c7f2740f6d2fd77103bd8fa2776d06d212319b0a7c2b2ee1167a9f`.
  XML dialects 2.20 and 2.21 map to existing platform registry variants,
  which own compatibility and feature admission; unknown dialects refuse.
- The XDTO writer adds `879d7b24724c7db185d336237347c635ca15bd094c8892afaa5df5d1b53b80d3`
  for the existing value-type serializer factored into `reference_line`.
  Its former baseline entry remains preserved.
- XDTO occurrence `c4ae00d8af66c4c82a7c54b9cf3ec5474741e96f43d43b692a5f06407efcedcc`
  is the package closing marker used to insert the initial complete model.
  The model comes from the existing shared empty native XDTO document;
  the serializer writes all reference types before all object blocks.
  Native measurements on both profiles, single-family and mixed-object
  cases compare the complete inflated XDTO cache, not a selected substring.

All five new occurrences have count one. These are shared format/writer
facts reviewed with their code and the bootstrap evidence, not exceptions
for names of application objects. No global baseline refresh was used.

The managed CommonForm increment adds empty inventories for
`ibcmd-form-body/src/strict.rs` and
`ibcmd-restructure-engine/src/restructure/bootstrap/forms.rs`.
The envelope roles are schema-owned and cover the existing source-writer
seven-field and native ten-field layouts. No production occurrence is added
to existing files. The earlier stale `form_body.rs` XML-policy allowance
`85ad75431dfc798a5bbe172fc71d11332adfb29fe923a584ab62c75c312e96ab`
remains unchanged; it was already absent from the unchanged preceding source.
