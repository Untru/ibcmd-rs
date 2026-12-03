# Main metadata check: native controls

Two exact builds: 8.3.27.2214 and 8.5.1.1529. Small clean-room File databases,
around 3.4 MiB. Native `ibcmd infobase config check --force` on disposable
copies, with isolated native work directories. For every control, the before
and after whole `.1CD` hash was identical. The four ordinary cases for each
build are empty, complete prepared, applied and prepared with syntactically
invalid BSL. All succeed; the native operation checks metadata, not BSL syntax.

| Control | Number | Native result |
| --- | ---: | --- |
| Empty, prepared, applied, malformed BSL | 8 | success |
| Missing declared CommonModule descriptor (Config/ConfigSave) | 4 | integrity failure |
| Malformed delete list, still-present row, flags 42/-1 | 10 | integrity failure |
| Absent or duplicate absent row (flags 0/1) | 6 | success |
| Inline function or field identity (flags 0/1) | 6 | success |
| Orphan alias, valid empty/unlisted history, complete stage alias/marker | 10 | success |
| Malformed active history | 2 | integrity failure |

The ten deletion-list failures include both flags 0 and 1 for a still-present
descriptor, the malformed count and the two unsupported flags on each build.
Even a complete `versions` inventory does not make a contradictory deletion
list valid. These measured distinctions prevent both a false success and a
non-native refusal of harmless retained history. The root service uses its own
empty-signature envelope; strict descriptor parsing succeeds for all 1510 and
2402 actual UUID-bearing descriptors of the existing combined Coverage controls.

Immutable native index SHA-256:

- ordinary controls: `915d6f49922ba44411fecd07f002c2599e3f96b89b5b8fd097261d02e3791c93`;
- missing descriptor: `b5246fba2c029fcd74ada9cd6657d0bf7e027e8160365f6a693c29b336285f7b`;
- deletion list: `7843ffa7875a68b1702c94a3e841f9085a132ce9269b1fb79d2f36947b1b78f7`;
- additional flags: `84c7bf96630200809845b7fa541a451dfc19c2318e3f3616ba39e318639c411d`;
- inline identities: `234d495088c2f7d472e4c807725aaa5d8ab621bf57a25a05339389c8f4d5ac4f`;
- historical aliases: `ae95843de0c4ce9c7ee4d10fd2e6237020bd2a891aa3bf3ed2dbf3eb90ce9ff9`.

Failing-first: `058beb7715d6fca18a9bf0551fca69e01e31eefb` refused the command
on a valid applied control (exit 1, unchanged). The first implementation also
incorrectly accepted a malformed, count-mismatched `deleted` list; the native
comparison above requires failure. Permanent CLI regression checks valid/empty/
prepared, missing active or staged descriptor, absent and contradictory
deletions, exact success messages, no export and byte-exact nonmutation.
Library tests verify complete multipart census and refusal of nonempty
incomplete preparation. The independent cross-backend candidate matrix is
recorded separately from the native controls.
