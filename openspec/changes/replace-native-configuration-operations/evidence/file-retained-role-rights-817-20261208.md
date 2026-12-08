# Existing File Role Rights with assigned users

The sealed test candidate was `0707fea0c9fe202586419e3fac71f52b3889d968`,
tree `b72f4bcaf6de89e09b39e9ebafc733add77d654b`. Windows executable
SHA-256 `23849dc1313c58800b6a418399e62f2bfc7aa37bff749606b0c080b59369e940`.

## Failing controls

Both exact File profiles accepted the canonical Rights stage using the
previous master tree at `6e60093c421a`. Apply refused the unclassified Rights
body and preserved both staged files byte for byte. Live refusal manifest
SHA-256 `070c2e4912410ee5918b08f3cccac4647d03a47f287c1acc924429a552b9617f`.

On both profiles the import advanced the selected Role Rights version and
the ordinary `root`, `version` and `versions` service entries. The two
version maps held the same 13 entries and storage attributes. The read-only
diagnosis checked the complete staged file SHA-256 before and after reading.
Version diagnosis SHA-256
`868f4bb32f6df359efa07eb7d0ec0a3223b1fc906586d4a22127a025310a4beb`.

The synthetic test specifically reproduced acceptance of a changed Role
default policy before the reviewed fix. The strict decoder separately
refused a payload with a trailing compressed byte.

## Live File verification

The verified own historical candidate `541148c9fcd47` prepared fresh
synthetic File configurations at `en_US_POSIX`. The replay used canonical
Rights XML, where the default-denied Catalog rights are omitted. The source
round-trip guard refused the earlier authored spelling with explicit
`false` values. The tested candidate performed every retained configuration
import, apply, export and repeat. The exact Enterprise runtime provisioned
new test users and observed the normally authenticated reader's effective
Read and View permissions. See the [historical fixture recipe](https://github.com/Untru/ibcmd-rs/blob/fd49c5e52d9129ba4a6c0b253a7a786ac7bd2387/tools/own-role-runtime-permissions-file.py).

| Exact runtime | Initially allowed | Initially denied |
| --- | --- | --- |
| 8.3.27.2214 | Allow → deny → allow | Deny → allow → deny |
| 8.5.1.1529 | Allow → deny → allow | Deny → allow → deny |

All eight directed publications preserved the same ten ConfigDumpInfo
identities, with only the selected Rights generation changed. Each
publication matched the canonical Rights XML and every unrelated source
byte. Its recovery copy matched the exact staged file and the following
empty-stage apply left the file byte-identical. The historical counts-only
preservation comparator checked all 67 non-service relations, six records,
25 index entries and four security relations, including the three user
records, on every publication. The originals retained their hashes.

The four scratch trees contained 73,307,686 logical bytes. Each was
removed and verified absent immediately after its case. Live matrix
manifest SHA-256
`78266a285e528128bac094520756c69c2ff3c3ce2efc5dfb6431e6f3b271a92f`.

`cargo test --locked -p ibcmd-config-apply --test file_snapshot` passed
23/23, including unchanged-file refusals for missing security relations,
malformed and trailing-byte Rights, changed defaults and unrelated
version stamps. Test log SHA-256
`b437988a8231c7934af6010317c0df37a01b0fda619e8109fd07cba1504a93c6`.
The strict OpenSpec 1.6.0 validation and the physical-adapter policy guard
passed on the production source.
