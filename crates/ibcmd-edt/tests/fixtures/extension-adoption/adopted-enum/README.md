# Adopted enumeration values

Synthetic metadata captures the rules observed when converting BER710 from EDT
to source XML on 8.3.27.2214. All names, IDs, text, and code are made for this
test. The fixtures for this unit test model the enum object element only.

- `ProbeEnum.mdo` has a borrowed enumeration with a controlled manager module
  and synonym, one inherited value with only a checked binding, one value with
  a checked binding and a synonym in two languages, and one ordinary new value.
- `ordinary.xml` represents the ordinary codec's enum value envelope at the
  point where the adapter restores adoption controls.
- `expected.xml` records the sparse projection for adopted values and the
  ordinary projection for the new value. The empty `InternalInfo` and the field
  order follow the native adopted-enumeration shape.
- `ManagerModule.bsl` is a synthetic sidecar for testing the parent enum together
  with its managed module.
