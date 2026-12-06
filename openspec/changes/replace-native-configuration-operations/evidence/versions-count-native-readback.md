# Native versions-count readback — #817

The retained native 27 owned-form collision snapshot stores
`{1,16,"",generation,...}` with **sixteen** complete file/version pairs.
Both apply readers reject it because the declared count also includes the
empty-named generation entry. A different count convention was considered
as a hypothesis; independent native readback disproves that interpretation.
No production grammar, writer default or stored bytes are normalized here.

## Independent controls

Windows native ibcmd **8.3.27.2214**, binary SHA-256
`11c77778927faef858fa4ab544ed627b9b6824a623ee7e5d6e6d5a0cf732d02b`,
ran `infobase config export` against fresh disposable copies. Every case
used its own new work cache and output directory, with identical locale.
The original snapshots stayed immutable. These are oracle measurements,
not candidate operations or evidence of a native fallback.

The original anomalous snapshot and a normal native snapshot were first
read independently. For decisive same-source controls, the anomaly was
copied twice and only its logical `versions` counter was changed to 17 or
99 through the existing own File writer. All other CONFIG rows, their
headers and every other table's logical rows were checked equal. Neither
control changed the generation, UUIDs, entry order or payload pairs.

| Same-source counter | Native export | Files | Full CDI result |
|---:|---|---:|---|
| 16 | Exit 0 | 23 | Fifteen version entries; the final catalog entry is missing |
| 17 | Exit 0 | 23 | All sixteen version entries, matching the stored map |
| 99 | Exit -1 | 0 | No ConfigDumpInfo.xml; data-read error |

The native export changed **no byte of any copied database**, including
the original anomaly: it neither fixes the counter nor rewrites versions.
The decoded anomalous versions SHA-256 is
`7b9cee1f07dd566be962e926570f8c001d61d3112ca9d31cd0adbd7023ca2875`.

## Complete-tree and version comparison

The count-16 and same-source count-17 exports contain the identical set of
23 files. **Every file except ConfigDumpInfo.xml is byte-identical.**
In particular, the catalog XML itself is fully exported and byte-identical
in both trees, yet its metadata identity has no node anywhere in the
count-16 CDI. It is an actual exported descriptor, not a virtual service
entry or a filtered comparison.

All fifteen retained CDI versions in count-16 and all sixteen in count-17
match their stored UUID versions under the native CDI representation:
UUID little-endian bytes followed by four zero bytes. Comparing a GUID's
display string directly to the CDI hex value would be an encoding error.
The full CDI tree was traversed, with no exclusions or normalization.

The complete commands, immutable input/output hashes, whole-tree inventory,
isolated mutation proofs and CDI identity/version comparison are retained
in the private `versions-count-readback-manifest.json` and its referenced
receipts. Native source trees and database payloads are not committed.

## Result and regression

The count is semantically used by the native reader. A too-small count can
silently truncate version inventory even when native export reports
success; a too-large count fails to read. This is not evidence for a safe
`FilesOnly` dialect, and native exit 0 alone cannot justify admitting it.

Generated, non-native unit rows reproduce sixteen file pairs with counters
16, 17 and 99 in both `ConfigurationVersions` and the ordinary
`mssql_config_apply::VersionsRow` reader. The complete 17 form retains every
entry (and stored order in the ordinary model); both inconsistent counts
remain errors. UUID, duplicate-name and complete physical-inventory guards
remain unchanged.

The owned-form result therefore stays **22 native 27 full matches,
22 native 85 full matches and one explicit service-grammar refusal**.
No corrupt metadata is repaired automatically, whitelisted by object or
artifact name, or published as a guessed valid configuration.
