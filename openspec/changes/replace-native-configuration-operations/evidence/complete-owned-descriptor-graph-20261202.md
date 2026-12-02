# Complete separately stored descriptor naming graph

The earlier full public Coverage preflight was refused on a Report's
separately stored Form name (8.3.27.2214) and a DocumentJournal's Form name
(8.5.1.1529). The permanent test reproduces the same refusal on the previous
planner using the public descriptors; red log
`99D4278F67BA2399659BA2B76AF88CC32B5C363ED55CE1EAAD813893BFBBC3BE`.

The initial planner now walks the existing strict separately owned descriptor
collection vocabulary across all root families, using exact parent scopes and
relative paths. Existing service-specific Catalog/Document forms and nested
subsystems must agree with their earlier bindings. The reconstructed closed
source compiler receives the actual owned descriptors, not fabricated names.
Missing children, duplicate/cyclic ownership and ambiguous identities fail
before publication. A named but unsupported physical/service owner still
refuses. Permanent tests cover both real scenario types, missing/duplicate
Form rows, and an Enum's named but still unimplemented owned Form (prior
missing-descriptor test is retained with the earlier precise refusal).

## Native and full Coverage evidence

Three separately created/imported/applied public native controls (Report on
27 and 85; Journal on 85) are independently retained, manifest SHA-256
`845402211BD87939AC0F9BD25C007C69215A11DC4F1B72BFA08966F9BB996ACC`.
Old and new read-only probes consume the exact immutable native pre-apply
images. No candidate or reference database is modified by the probes.

| Staged image | Before | After |
|---|---|---|
| Complete Coverage 27 | Report Form unresolved | Style family not implemented |
| Complete Coverage 85 | DocumentJournal Form unresolved | Style family not implemented |
| Report control 27 | Form unresolved | Report family not implemented |
| Report control 85 | Form unresolved | Report family not implemented |
| Journal control 85 | Form unresolved | DocumentJournal family not implemented |

Probe executable SHA-256 `2184101E1A9E6989F4769113693B3E881A398C43D106C4ADC2386EDA45991357`;
old/new preflight log SHA-256
`B1BDB35E8D736134C86C51F8F54368759F13665E6FEB6EEC50F93CA574627570`.

All 59 historical report sets byte-identical (98 exact valid planner cases /
1568 SI rows, 20 typed relations / 30 generated rows, four malformed native
count refusals unchanged). The five preflight results above are not successful
planner lifecycle controls and are not added to that total.

- General frozen helper `3C7D449A491B794A5BD3504D47323DC85796DD7D5FC2CA2180A9D13CFB746961`.
- Composed helper `62CAD80F432E75F09107DFC2116197E0767E803D0F7214995C205C0331B65F93`.
- Variable-count composed helper `331060C2C2100FE06E049212E1CE09A1E5F5033D9A3CAD96C58623F460D41755`.
- Historical comparison log `3CC15519DAE31B83999AC9DAA304CDA4D87AE7E13C7016BFCDF4B11BA8B07C0D`.
- 181 engine library + 88 bootstrap tests pass, one previous ignored, log
  `9B38CE7D32BF8673E9678D3E405B664B825E43213A5131B103DC073634B78575`.
- Clippy `BD7E4DF1FD97AD4247EB5DA4289F2DBEDA41565917D6DE943B1D131548FC1DAA`.
- Format, physical adapter policy guard, strict OpenSpec pass. The sole
  scope delta is a new empty-occurrence source record; no baseline relaxation.

Next measured family: Style. Independent two-profile empty/body native
controls (manifest SHA-256
`D1D44ECE2C47168901B469FA9B6D47FC3CA2C6DF67357040661BA7402A371DEB`) changed
only the registry SI row versus the matched native controls; no new DBNames.
The populated style body has a separately stored asset; both native body
layouts, typed value and reference admission and asset promotion still need
implementation. This document does not claim Style, Report, Journal or full
native-free File/PostgreSQL/MSSQL lifecycle is implemented.
