# Retained Report and DataProcessor managed Forms (2026-12-04)

The Catalog/Document lifecycle now shares its complete owner/collection,
row/version, direct-member registry and ordered service-cache proof with
these two nonpersistent owner families. The Presentation Form envelope and
nonpersistent reference priority are selected from the exact declaring
family. Every declared default/auxiliary/settings/variant UUID binds to a
Form of that owner. Report AuxiliaryVariantForm on the measured 8.5 layout
binds to a member without manufacturing an additional search role.

The selected owner HelpProps entry is derived in full from its descriptor:
main/auxiliary Form IDs, Report composition ID, and (where present) the
ordinary type-use property derived from the same raw member-pattern and
declared DefinedType projection as first publication. A stale cached type
property is not an admissible opaque tail. All non-Form owner members and
references, generated types, application relations and DBNames remain
unchanged. Form ExtendedPresentation uses the existing ordered Synonyms
projection rather than a new cache-specific ordering guess.

## Failing-first and final verification

The new generated SQL planner test against base `4e699cfdfb7f1764759312afdb28535e630516cb`
compiled the two independently generated initial states, then failed with
`owned Form SQL proof` absent on the first membership addition. This was a
real missing route, not an initial source or schema fixture failure.

| Verification | Result |
| --- | --- |
| `cargo test --locked -p ibcmd-config-apply --lib owned_nonpersistent_managed_form` | 2 passed; 14 directed SQL binder/shared portable plan transitions on the two exact profiles, plus direct stale/malformed owner/cache/reference controls |
| `cargo test --locked -p ibcmd-rs --test integration --no-default-features file_infobase::existing_file_owned_` | 2 passed; 18 Catalog/Document and 18 Report/DataProcessor directed public File lifecycle stages on 8.3.27.2214 / 8.5.1.1529 |
| physical adapter policy | pass; no baseline change |
| strict OpenSpec validation | valid |

The SQL-plan regression compares Registry, HelpProps and Synonyms to the
independent full first-publication expected cache for each effective graph;
both owners carry independently generated DefinedType member references, so
the direct type-use property must match source exactly. It checks exact
added/removed row sets, no structural relation creation, unchanged schema and
DBNames, and refuses stale selected epoch caches, stale owner reference or
type-use fields, stale Form presentation and cross-owner (8.5 auxiliary
variant or 27 settings) references. Tests include owner-role transitions,
member addition/removal, descriptor presentation/flags and body change or
absence. The public File suite uses the same generated small owner config and
public fixture donor; exact source export (except derived ConfigDumpInfo),
empty staging, physical schema/application rows/DBNames, selected Form and
owner HelpProps, presentation and inverse cache equality are checked along
with repeat apply byte equality. PATH is empty for every public operation.

## Historical independent initial-state evidence

The following existing immutable native initial-state manifests establish
the envelope, reference and cache rules. They were captured before the
native source-I/O restriction; this change performed no native source I/O.
They are initial controls, **not** independent existing-owner SQL or native
lifecycle execution witnesses.

| Cohort | 8.3.27.2214 manifest SHA256 | 8.5.1.1529 manifest SHA256 |
| --- | --- | --- |
| owned forms | `763f5940579f97d0f32124874266e1c985d3f730eb21898847bb0b760f53c20e` | `8a7524bb4543236670e2bd6345d6729fb45d5abff830b3e89768edac94996f44` |
| Form presentation | `4e356fae6f4b99ac87b7aa245b14c471538bfa6111ff024b715332cebeca2044` | `febcaf997245fd9d9a861c7fd8ffba04e9435b3424931285c517d3522f3b535b` |
| complete roles | `82725a62dc6c79118e2ab972aa68ff893a2592dd640e20bf416441d9e6222dd4` | `8be74114ce30c231482101839adf7a3d3f119c66648369a8d1fa981c83e957c8` |
| competing roles | `42be1e9418398c1ac543a6dc2001697546a738dd1dbbd13452f384c8ac33e7b1` | `18e0b8746472597a5e610fdf5dd33e06bf3a476c553f6cfa416498b2bd1d87e9` |
| declared type member | `033f2335b8158169032301b0b1ed0012ac3ab0dec6b7fdd50330a65a9e308a16` | `62589e57d37474793a31a0953e526428e6f45796a52717e8397f12f933b323d0` |

Actual live SQL for these newly extended two owner families and arbitrary
ordinary/opaque Form layouts are separate acceptance areas. The existing
first-publication BusinessProcess, Task and DocumentJournal contracts
explicitly restrict nonnil owner Form references; those families require
their own measured retained-owner layouts (Task's direct envelope and
preserved reserved UUID slots, Journal's separately encoded Form cohort).
No unmeasured family is admitted by the new nonpersistent route.
