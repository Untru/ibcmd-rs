# Read-only declarative separator inventory

## Contract and evidence

The [1C 8.3.20 release notes](https://dl03.1c.ru/content/Platform/8_3_20_1549/1cv8upd_8_3_20_1549.htm)
define `infobase config data-separation list` as a list of common attribute
names. The [8.3.27 Administrator Guide](https://1c-dn.com/library/tutorials/1c_enterprise_administrator_guide_file_mode_8_3_27/),
§4.10.4.8.11.2, confirms the parameterless leaf. The
[8.3.27 Developer Guide](https://1c-dn.com/library/tutorials/1c_enterprise_developer_guide_8_3_27/),
§5.5.5, defines a separator as a common attribute whose Data separation
property is Separate, not Do not use. The admin guide §3.34.5.4 associates
separator sequence with metadata sequence. Frozen help for 8.3.27.2214 and
8.5.1.1529 agrees with this command grammar. Four compact native descriptor
and physical reference controls cover independent and simultaneous
separators on both builds (manifest SHA-256
`284d0bfd2fb71b7944bbf00e4abc7c2282157e374693c647acd2e96631387a53`).

The own local command therefore emits the declared separating common
attribute names in root collection order, UTF-8, one name per line (empty
inventory emits nothing). This is a documented own serialization; exact
native stdout formatting and prepared/remote/application-authenticated
variants were not observed, and remain separate acceptance work.

## Design

Admit only a local authorized direct File or SQL target and an ordinary
settled active main metadata generation. Reuse the local main read CLI
admission; never interpret application-auth/user/session/remote or extension
flags as a local administrator. No user, tenant, partition value, session,
application row, credentials, security profile or license is enumerated.
Do not change access policies, authenticate as a different principal or
query filtered configuration tables. PostgreSQL and MSSQL reuse the checked
generation readers and hold ordinary, unfiltered, authorized configuration
reads through one transaction, and File through one read-only locked
descriptor. File and PostgreSQL capture their immutable active configuration
rows using the shared snapshot provider; the descriptor decoder consumes
only the root, service rows and declared common attributes. The MSSQL reader
checks the physical census and fetches only those selected payloads. Refuse unclassified pending
stages, physical names/parts and incomplete metadata before printing any
names. Bind root pointer, versions inventory and each declared common
attribute to the same snapshot and use the existing typed family decoder
and closed separation enum. A truly empty main has no separators; missing
root/versions in a nonempty main is not empty. No export, native program,
scratch DB or cache is needed. If a backend cannot safely fetch the
selected descriptor payload, refuse rather than widening its privileges.

## Acceptance

Falling-first tests cover the public route, strict metadata identity/order
and closed enum, both platform profiles, physically empty and ordinary
nonseparating controls, independent/simultaneous positives, malformed or
ambiguous inventories and pending preparations. Protected backend tests
prove authorization/refusal, read-only same-generation behavior, exact
selected rows and zero mutations; no native stdout parity is claimed.
