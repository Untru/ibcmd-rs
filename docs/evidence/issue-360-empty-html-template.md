# Empty HTML template bodies in SQL export

Windows 8.5.1.1529 exported 34,034 files from an isolated SQL Server 2022
database loaded from ERP WE 2.5.25.61. The converter stopped on an HTML
template body that inflated to the ten-byte record `BOM + {5,0,0}`.

The public `coverage-records/empty-html.txt` already contains these same
bytes. To obtain native evidence, import the public CommonTemplate source
with one synthetic HTML page, save a CF with native ibcmd, and overlay that
template's `.0` row with the public empty record. Load the resulting CF
into a separate file infobase on each target platform. Both native export
rounds wrote the descriptor and named its `.Template` row in
`ConfigDumpInfo.xml` but wrote no body directory or sidecars.

| Windows 1C build | Full native descriptor SHA-256 |
|---|---|
| 8.3.27.2214 | `c2b120f68d5e5c838b62177abebf20e8582b713a68a381a760f80f6cae9d0528` |
| 8.5.1.1529 | `ff7ef3753a29e96ea653fd41fd7c44d85361fbd206ed8d17963c64dd383e34b0` |

The storage coverage test injects the public empty row into the public
CommonTemplate archive and checks the full native descriptor hash and
omission of every body file for both targets. The former reader refused
the 8.3.27.2214 case at export. The recognized empty template now remains
in the row inventory without producing body files.

## Full native CDI and strict storage proof (2026-12-03)

The public synthetic seed in `coverage-records/empty-html-template`
contains only the root, Russian language and the HTML template with a real
body row. Overlay that row with the existing ten-byte record, then native
load/apply/export/save/load/apply/export independently on 8.3.27.2214 and
8.5.1.1529. The three non-CDI files agree in both rounds, and both native
writers emit the identical complete target Metadata line:

```xml
<Metadata name="CommonTemplate.CovTemplateType_HTMLDocument.Template" id="e450175d-1295-5a58-ac3b-5e724ff413d2.0" configVersion="73c8d8d4d83d474b8917350b76b3437900000000"/>
```

The exact overlay input is pinned in the fixture (regenerating the overlay
would assign a fresh version UUID). The current candidate full CF export matches the native descriptor hashes
above and this exact line on both builds, with no body directory.
The target storage report is `supported`, `outputs: []`. The old master
is red on the same full overlay (`failed to extract help` for that row).
Unrelated service rows in a full native CF are not treated as supported;
the offline regression also uses a two-record all-supported projection
containing the exact native descriptor and body payloads to exercise
`--fail-on-opaque` without changing the existing service-row policy.
