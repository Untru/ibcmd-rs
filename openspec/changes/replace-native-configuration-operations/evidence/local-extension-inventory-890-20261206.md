# Active local extension inventory

On `a9d1b4532` the own CLI with an empty PATH failed with the documented
unsupported command before opening a path. The test/spec commit
`40cdd1382` recovers the exact historical native output.

Code commit `c04ed6ff6` passed focused root inventory and held SQL
protocol tests and all 14 `file_extension_export::` integration tests.
The File tests use retained 8.3.27 clean-room active/prepared/mixed
images and a newly own-created empty 8.5.1.1529 File. The database
preimages, active CAS digests and exact stdout are checked. Synthetic
SQL witnesses exercise measured A1/A2 unsafe flag and variable security
profile, complete relation layout, independent counts and transaction
completion, invalid or changed relation identities, wrong command tags
and rollback. The old publication decoder remains narrow.

No native IBCMD, Designer or EDT was invoked. The SQL scenarios are
synthetic, not real-server acceptance. No extension publication or
security setting was changed to obtain this inventory.

Integrated commit `4cf539115` additionally passed the modern File
nonempty-registry test: a synthetic active registry in an own-created
8.5.1 image, exact list/info output, unchanged database bytes and no
backup. This is registry-read evidence, not proof of extension install.
