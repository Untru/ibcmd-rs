# Standard import transport boundary (#572)

The first-pass review of `846c5d0624508c5f007fc118027f44062a1ab426` found that
the external sqlcmd/bcp route retained a certificate flag in its SQL handle
without enforcing the complete transport contract in its command builders.
Standard direct XML import now requires the built-in encrypted TDS client.
An external backend refuses locally before the engine probe, process launch or
any database request, for both certificate-validation and explicit-trust modes.

`import_client` performs that check at the start of preparation and again before
reading initial results. Its accepted branch retains the existing typed client
serialization, engine admission and certificate policy. No external query
fallback remains in this import adapter. The physical snapshot/publication
crate, staging callers and global external-tool helpers are unchanged.

The new tests were run before the production correction. Both Tools cases
failed because the old adapter attempted to invoke a deliberately nonexistent
absolute sqlcmd path. No external SQL process started and no network or database
was used. After the correction, all four import-adapter controls pass:

- Built-in supported-engine reads retain both certificate policies, use no
  server JSON and issue no writes.
- Built-in old/unknown engines refuse after the plain version probe, before
  snapshot or writes.
- Tools refuse locally with certificate validation enabled.
- Explicit certificate trust also refuses Tools; it does not waive encryption.

The separate original initial-query regression remains present and passes.
The local check and strict OpenSpec results are recorded in the companion
[delta evidence](sql2019-tools-transport-boundary-20261201.json).
Aggregate local/GitHub CI and fresh exact-head review remain required.

The [native measurements](sql2019-2214-20261201.md) remain historical evidence
for source `846c5d0624508c5f007fc118027f44062a1ab426`, product binary SHA256
`ac40d8e4d5771529a884a5cc3d048a35912f22ff4e6ff052332d3077ddc8c356`, SQL Server
`15.0.2210.4` and native `8.3.27.2214`. No new SQL/native operation or new iter
binary measurement was performed for this transport-only delta. Those earlier
receipts are not rebound to the new source hash. Their independent exact three
policy-comparison approval also remains distinct from final code/merge review.
