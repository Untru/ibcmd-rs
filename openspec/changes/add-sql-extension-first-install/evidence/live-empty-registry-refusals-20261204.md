# Live first-install baseline and refusal controls

Measurement date: 2026-12-04. All targets were isolated synthetic SQL labs.
Only ibcmd-rs read or wrote configuration source. Two blank physical databases
were created and registered through the matching platform's administrative RAS.
No native source import/export was invoked.

The #577 candidate `0d4adbdaec08656d74b442bc34cf663f8e0b8884` staged the
synthetic eight-file main source with strict import verification on 8.3.27.2214
and 8.5.1.1529. Its own first main apply was refused. The separate #817
candidate `14ec97e87394a20fd545fdf5003f2234add7f53e` (clean build, executable
SHA-256 `af411188f435f7dc4badb91675de6d1645648f6fcda312247ef55b13c267d521`)
successfully applied both main stages with an empty PATH. A prepared
8.5.1.1150 lab already had the same active synthetic main configuration.

After reading all three empty extension registries, attempting the existing
ibcmd-rs `config import --extension=CovCombined` route gave:

| Exact build | Outcome | Config | ConfigSave | ConfigCAS | ConfigCASSave | Registry |
|---|---|---:|---:|---:|---:|---:|
| 8.3.27.2214 | Extension not found | 11 | 0 | 0 | 0 | 0 |
| 8.5.1.1150 | Extension not found | 11 | 0 | 0 | 0 | 0 |
| 8.5.1.1529 | Exact SQL write layout unadmitted | 11 | 0 | 0 | 0 | 0 |

These are live refusal controls, not successful publication or data-retention
tests. The candidate's own read-back of the main configuration on each lab
had all eight source files, six byte-identical; the differences were the
grouped ChildObjects order and one file's line endings. There was no active
CovCombined on any target, so its planned data seeding and subsequent
restructuring could not run. The separate 1.2.0.7 → 1.2.0.8 input evidence
provides the acceptance scenario once the first registry/service lifecycle
and exact mutation profiles are proven. No experimental registry writes,
opaque descriptor fabrication, profile aliasing or permission changes were
performed.

## Read-only diagnostic measurements

The #840 candidate exposes `mssql-extension-first-install-check` with an
optional main-configuration reference context. Nine offline invocations
returned strict source proof: original 1.2.0.7 source, proposed 1.2.0.8
source, and retained original CFE paired with its XML, for each exact build.
The original package has 54 complete packed graph rows and the update has 56.
No publication capability is asserted.

An additional live run on each of the three synthetic targets verified the
exact RAS build, independently observed SQL schema fingerprint, a visible registry
census of zero rows and no visible conflict with the proposed identity; all returned exit 0.
The read-only observation is neither proof of complete visibility nor an
exclusive preimage; the command does not establish physical database binding
or idle generation. Independent
administrative registration readback was consistent with all three target SQL
names. 1529's measured read fingerprint must not admit its writer.

All three builds report `publication_supported=false`; the two earlier
measured writer profiles admit the package's storage dialect, while the exact
1529 writer remains unadmitted. These checks preserve, rather than replace,
the outstanding first-publication and live additive data-retention criteria.

## Independent runtime applicability observation (attempted)

All three 1.2.0.7 source trees were compiled by the own CFE bootstrap with
their main reference context (55 source files, 54 packed entries each). A
separate read-only runtime check was investigated through the platform's
documented ConfigurationExtension.CheckCanApply method; it would inspect an
in-memory object, never call Write or install an extension. Vendor syntax help
for 8.5.4.2072 describes the method as available since 8.3.9, but this is not
proof of behavior on the requested exact builds.

The installed exact 8.3.27.2214 COM connector could not establish a session
with the isolated laboratory cluster: the server reported that no valid
server license was available. No CFE was given to the runtime, and neither
CheckCanApply nor Write was reached. ConfigCAS, ConfigCASSave, and the
extension registry still contained zero rows after the attempted connection.
This is an environment blocker for runtime applicability and data-seeding
evidence, separate from the still-unproven initial SQL publication contract.
No licensing state was created, modified, or bypassed.

## Licensed runtime applicability (successful repeat)

The previously inaccessible runtime environment was repaired by provisioning a
dedicated SQL login with access to only the three disposable synthetic user
databases. All three existing exact-build clusters registered their matching
lab database using normal SQL authentication. A direct connection as the new
login verified access to three user databases and none unrelated; it has no
server role membership. No platform license or authentication behavior was
altered.

Exact installed COM clients connected to all three matching licensed servers.
For each build, the documented runtime constructed a transient object from
the retained 1.2.0.7 CFE, the own 1.2.0.7 CFE, and the own 1.2.0.8 update CFE.
With explicit whole-infobase scope on the non-separated test base, every
`CheckCanApply` returned zero issues and the expected name/version:

| Exact client/server | Retained 1.2.0.7 | Own 1.2.0.7 | Own 1.2.0.8 |
|---|---:|---:|---:|
| 8.3.27.2214 | 0 | 0 | 0 |
| 8.5.1.1150 | 0 | 0 | 0 |
| 8.5.1.1529 | 0 | 0 | 0 |

The own original CFE SHA-256 is `3f460a4cf3e9b5e7a6d2d0f17b52d785aa3f3276aafb168b67685d2af1d1fece`
for 27 and `cbfd8584b2a5de3943dacb7ac5e8e780181395c08ddceb2d343f7760b274648e`
for the two 8.5 builds. The own update CFE SHA-256 is
`1da0d70b3e71d8ed368875d5ea6559d22a7a6c411345f319abe404924ca69aa3`
for 27 and `5cf850baca95accf6e92210a013e73cf0baebca81e4587b8b7df6d3d09a573e5`
for 8.5. Scope was set only on the transient object; no Write call or native
source load occurred. ConfigCAS, ConfigCASSave, and the extension registry
each remained empty on all three databases. This confirms parser and
applicability acceptance of the own artifacts, not persistent installation,
activation, schema publication, a locked registry preimage or data retention.

## Preexisting main-configuration data controls

Before any extension installation, ordinary licensed 1C application data
operations created one synthetic `CovBase` catalog item on each exact SQL
target (code `840000001`, description `BASE840-KEEP`). A separate read-only
session on each platform then found the same reference UUID, code and
description without recreating or modifying the record (3/3). The per-target
reference IDs and immutable comparison inputs are retained in the lab.
This prepares a first-install preservation control for preexisting main data;
the extension-owned catalog/document/register controls still require a first
installed extension. No extension registry or configuration rows were written.
