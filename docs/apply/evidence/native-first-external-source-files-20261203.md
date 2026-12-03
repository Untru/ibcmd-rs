# External-source Files state, first publication (#817)

Both exact platforms write one `EDB_<owner>_<nil extension owner>` row per
declared ExternalDataSource and a common Files owner vector. The initial
per-owner payload is the same empty configuration-independent raw-DEFLATE
record on both builds. The vector sorts owner UUIDs in canonical order,
encodes each as native little-endian UUID bytes and ends with the applied
configuration versions generation. There is no connection to an external
data source. Empty owner collections produce no registry files.

Sixteen generated native count controls on 8.3.27.2214 and 8.5.1.1529 prove
the same layout at counts 2, 9, 10, 11, 127, 128, 255 and 256; previous
standalone and mixed controls prove 1, 12 and 13. The count transitions
from inline to byte at 10 and from byte to little-endian word at 256;
the immutable count index SHA-256 is
`211863427a3099e3b8f0833f4f84d65ba9b77a21ddc4d265256eac20b14643da`.
The end-of-vector generation equals the native CONFIG `versions` identity,
not MobileVersions or a copied instance identity. The failing-first
generated Bootstrap test detects the missing EDB row; the fixed test binds
the full vector and exact 18-byte packed state on both profiles.

A separate 65,536-owner boundary experiment generated descriptors without
external connections; native 27 imported all of them in 62.214 seconds.
Native apply remained CPU-active and was stopped by the experiment's
900-second timeout. There is no completed native readback for the larger
count width, and the timeout is **not** evidence of a platform count limit.
Receipt SHA-256:
`7d4e4e9e5c59471614253370b00d223ba159bb30a5cb7cb4ce9cd0f890506123`.
The implementation refuses an unmeasured wire width rather than silently
truncating or presenting guessed bytes as native-compatible. This remains
an open format case, not a user-policy quota.

Retained descriptor synonym edits on both builds change the main CONFIG
generation, but every per-owner Files record and the entire owner vector,
including its original tail generation, stay byte-identical. Repeat apply
is unchanged. Thus an ordinary display edit does not renew the registry.
Immutable derived receipt SHA-256:
`7b3a35e14736fb40a432725cfb571a619699663011e14451e698380153f0098e`.

These are first-publication and retained-display controls; nested source
table/cube layout variants and owner add/remove lifecycle remain separate
acceptance work. No application connection state is copied from the oracle.
