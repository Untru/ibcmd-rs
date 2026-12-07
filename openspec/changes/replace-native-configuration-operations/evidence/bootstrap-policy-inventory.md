# Bootstrap policy inventory — #866 / #817

The base's complete policy inventory is preserved, including obsolete prior
entries. Four production files are registered. `bootstrap.rs`, `seeds.rs`
and `physical.rs` introduce no scanner occurrence. The new occurrences are
exactly the five previously documented in historical `d092445b7`:

- `portable.rs`: `a13589300c918f5f3a5b1d87f34b5d4e3ac8312497bc4609c3d380fef1c1d9b8`
  checks the native removal-list protocol's empty payload `0`.
- `metadata_model/root.rs`: `6949418c019717d780f96fcb66ecde2c74ac2357745c0809c06b66e481306042`
  and `f91d2526d5c7f2740f6d2fd77103bd8fa2776d06d212319b0a7c2b2ee1167a9f`
  route XML dialects to the existing platform compatibility/feature registry.
- `caches/xdto_types.rs`: `879d7b24724c7db185d336237347c635ca15bd094c8892afaa5df5d1b53b80d3`
  factors the existing value-type serializer into `reference_line`;
  `c4ae00d8af66c4c82a7c54b9cf3ec5474741e96f43d43b692a5f06407efcedcc`
  locates the package closing marker to insert the complete initial model.

All counts are one. The shared native protocol and serializer facts are
tested on initial single-family and mixed-family cases using independently
measured complete cache hashes. They are not named-object exceptions.
The inventory update compared scanned additions to this exact list and
retained every baseline record and count; no global refresh of allowances
was used.
