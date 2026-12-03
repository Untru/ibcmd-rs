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
900-second timeout. The timeout is **not** evidence of a platform count
limit or a successful publication. Receipt SHA-256:
`7d4e4e9e5c59471614253370b00d223ba159bb30a5cb7cb4ce9cd0f890506123`.
After the process terminated, the project reader read a separate unchanged
copy of the incomplete image. Native had already emitted all 65,536 pending
EDB rows and a complete 1,114,136-byte owner vector. Its exact prefix
`4f00000100` proves tag `0x4f` and a little-endian 32-bit count. Every owner
was present once, in canonical order; each per-owner state decompresses to
the same initial payload and the vector's generation equals the staged and
`versions.new` generation. The schema was not yet fully applied. The wire
witness SHA-256 is
`00ab3dce8e6aca42875bfdc334a7f0d62961f70caf8a3e6a959b030ecf89abea`.
The native vector SHA-256 is
`c581341c2f379b4797087810fe293d2442987776c9e3558f463726d134f66fe3`.
The planner now uses the measured inline/byte/word/dword representations,
with no 65,535-owner quota. A memory-only regression checks all 65,536
entries, order, header, trailer and generation without creating large bases.
Counts not representable by the proved dword field are refused explicitly,
not truncated. Full native publication of this exceptional boundary case
has not been established.

Retained descriptor synonym edits on both builds change the main CONFIG
generation, but every per-owner Files record and the entire owner vector,
including its original tail generation, stay byte-identical. Repeat apply
is unchanged. Thus an ordinary display edit does not renew the registry.
Immutable derived receipt SHA-256:
`7b3a35e14736fb40a432725cfb571a619699663011e14451e698380153f0098e`.

These are first-publication and retained-display controls; nested source
table/cube layout variants and owner add/remove lifecycle remain separate
acceptance work. No application connection state is copied from the oracle.

Actual candidate lifecycle on sealed `bdff3959ecef34994f5d843e1bc6e8e460800e33`:
all 12 XML and saved-state CF routes across both exact builds and all three
backends match the native per-owner packed payload and owner vector except
for the newly generated identity, which exactly matches candidate CONFIG.
On repeat the complete state and registry are unchanged. All 17 SI/DBNames
and DBSchema match; 2/3 source files are byte identical, one semantically
equal XML formatting difference, and generated ConfigDumpInfo is the only
extra file. There are no missing source files or semantic differences.
Run index SHA-256 `1eaf650a5eb9ec4885af2338b86142801f3898e99e3fb08f2505d54b9e5b299e`.
The independent reviewer approved the shared first-publication registry
layout and custody; the dword wire-boundary extension is tested separately.
