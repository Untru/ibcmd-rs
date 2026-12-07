# Prepared File separator inventory refusal — #882

The earlier actual populated File positives remain documented in
`live-file-separator-inventory-20261206.md`. This is a complementary
negative control on the current master (`16b1fdeebbb026742bbf2de1cb6ca5bfefa877f7`),
not another positive matrix or physical separator publication.

Built own `ibcmd-rs 0.9.0` from that exact clean commit with
`cargo build --locked -p ibcmd-rs --bin ibcmd-rs --no-default-features`.
Executable SHA-256 `bf48ccd81b5a89f88177f86d08c9107010797ac2f7e7557a934dd0701c36a160`.
The historical manifest SHA-256 is
`284d0bfd2fb71b7944bbf00e4abc7c2282157e374693c647acd2e96631387a53`.
Use each original frozen prepared 1CD through an explicitly read-only
locked File descriptor, with the exact `--platform`, `--db-path`, empty
PATH and isolated empty configuration. No source tree, copy, backup,
native executable, session or tenant value is required. Run
`infobase config data-separation list`.

| Profile | Declared mode | Prepared 1CD SHA-256 | Result |
|---|---|---|---|
| 8.3.27.2214 | Independent | `60afab85976c13cf6db7f237f9a2c0540a938865cb6b83d41c9d004efa7a8d41` | REFUSED |
| 8.3.27.2214 | Simultaneous | `2182e2c6417bffbcf8b109c6266c1ce0ee5f81aa56bb002cb5128a17743b083e` | REFUSED |
| 8.5.1.1529 | Independent | `e2b569a7d0a8945665a392b240dd069f6448191507f7cac09b379e08181b3445` | REFUSED |
| 8.5.1.1529 | Simultaneous | `7ae59c541a1ed098781b2219e47e2ff03afba0563bcfcc028777bb49e7763f87` | REFUSED |

All four commands exit -1 (Windows), empty stdout, with
`prepared main configuration is not admitted for separator inventory`.
Each original hash remains identical. No additional database was created;
each zero-byte isolated configuration file was deleted immediately in
`finally` and verified absent. The owned test temporary directory has zero
children after every cell. F free space is 261,130,805,248 bytes before and
after each case. The existing owned build cache is retained only for the
immediately following targeted work. No positive SQL separator witness was
established; #882 and #910 still retain their documented open acceptance.
