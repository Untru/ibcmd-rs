1. [x] Resolve and check the direct owner inventory and static classifications (#1472). The names resolve to 163 fields in 28 classes on each build. The underlying 146 historical rows are unavailable.
2. [x] Measure reads and report operation gaps by profile and pilot membership (#1472). The pilot mode measured 14,450 reads, 15 explicit updates and 15 omissions on the three builds.
3. [x] Test loss, duplicates, zero substitution and reproducibility (#1472). Thirteen property-map tests passed and two pilot-mode reports were byte-identical.
4. [ ] Verify the identities of the historical 146 rows against the source inventory when available (#1472).
