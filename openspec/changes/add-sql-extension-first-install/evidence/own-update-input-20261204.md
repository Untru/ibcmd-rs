# Reproducible intended update input (2026-12-04)

The #577 `combined-real-world` native witnesses from public `1c-fixtures`
contain 55 source files, Version 1.2.0.7, on 8.3.27.2214, 8.5.1.1150 and
8.5.1.1529. The new script `tools/coverage/prepare_sql_extension_first_install.py`
checks their CFE and complete native XML hashes against the immutable manifests,
copies the main source and active-version witness, and prepares a new Version
1.2.0.8 with a catalog, independent register and field on an existing document.
Exactly two existing XML files change (Configuration.xml and the own document);
two are added. Other files remain identical. It never issues a SQL or native
source command.

```powershell
python tools/coverage/prepare_sql_extension_first_install.py --corpus <pinned-1c-fixtures> --output <new-lab-dir>
ibcmd-rs cf bootstrap <new-lab-dir>/<build>/after-input <new-lab-dir>/next.cfe --platform <build> --base-source <new-lab-dir>/<build>/base
ibcmd-rs cf export <new-lab-dir>/next.cfe <new-lab-dir>/next-export --platform <build> --base-source <new-lab-dir>/<build>/base --fail-on-opaque
```

Measured with the #838 integrated candidate containing all eight fixes and the
inherited adopted-constant type correction (production state at `db4d9ecf1`):

| Exact build | Before files | Additions | Own expected after | Strict own export | Version read from own CFE |
|---|---:|---:|---:|---:|---|
| 8.3.27.2214 | 55 | 2 | 57 | 57/57 exact | 1.2.0.8 |
| 8.5.1.1150 | 55 | 2 | 57 | 57/57 exact | 1.2.0.8 |
| 8.5.1.1529 | 55 | 2 | 57 | 57/57 exact | 1.2.0.8 |

The public generator was independently run against the same corpus; its three
57-file outputs are byte-identical to the input of those successful own CFE
round trips. The native baseline remains immutable; the update is **intended
source input**, not a newly measured native artifact.

## SQL controls once admitted

On the separately initialized synthetic lab, install 1.2.0.7, create
`Cov_Own` catalog row with stable Code/Description, `Cov_ExistingDoc` with fixed
Number/Date/Note/Amount, and `Cov_Existing` register row with Key/Value linked
to both record IDs. Capture application values and IDs, not SQL rowversion.
Apply 1.2.0.8, verify the exact same values/IDs/references, write/read the new
`RegressionTag` field, add rows in `Cov_VerifiedAddition` and
`Cov_VerifiedRegister` (linking to the original IDs), export strictly and
compare 57 files excluding generated ConfigDumpInfo. Repeat apply and assert
no-op. Failure tests must prove no partial publication. None of these live SQL
assertions has passed yet; the existing first-install route is missing.
