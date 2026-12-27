1. [x] Resolve and check the direct owner inventory and static classifications (#1472). The names resolve to 163 fields in 28 classes on each build. The underlying 146 historical rows were unavailable during that initial measurement.
2. [x] Measure reads and report operation gaps by profile and pilot membership (#1472). The pilot mode measured 14,450 reads, 15 explicit updates and 15 omissions on the three builds.
3. [x] Test loss, duplicates, zero substitution and reproducibility (#1472). Thirteen property-map tests passed and two pilot-mode reports were byte-identical.
4. [x] Verify the historical identities (#1472). All 146 keys and static annotations reproduce the recovered TSV digest at 672790045.
5. [x] Measure replacements and omissions (#1472). The three builds yielded 13,367 verified reads and 876 transition outcomes, including three exact Task replacements and three refused Task omissions after #1507. See docs/property-map.md.
