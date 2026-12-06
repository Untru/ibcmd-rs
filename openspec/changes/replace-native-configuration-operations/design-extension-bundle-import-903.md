# Atomic existing local extension staging — #903

Implement the measured stage-only `config import all-extensions` and named
`config load --extension NAME ...cfe` subroutes. Recover the historical bundle
preflight/physical stage evidence; compose it with the current #898 held
registry, CAS and base graph rather than a separate SQL/compiler architecture.
This first increment covers exact existing names, ordinary already exported
module text and scalar root Version edits. Existing settled local registrations
and their byte-exact envelopes, identities, active CAS, main and application
data remain unchanged. No registration creation, activation, security settings
or instance state is generated or altered.

Preflight the entire source tree (portable path census, identity, content and
dialect) before target writes, and bind complete registry, active graph, base,
empty prepared state and physical layouts under the existing storage lock.
Every changed child keeps its captured logical/opaque manifest identity. Each
source must round-trip under the same captured base reference graph, and each
named candidate may change only the measured nonstructural paths. Build one
complete ConfigCASSave postimage; do not stage member-by-member. No-op plans
create no generation or backup. Publish using the existing guarded File
mutation or one ordinary held SQL transaction with exact write/readback and
completion receipts. Recheck source and target immediately before publication.
On refusal or failed receipt preserve prior stage, active rows and backup.

Prepared/unfinished/distributed, named security-profile, unsupported profile,
structural, protected-module, other asset/adoption and first installation
remain closed. Wider source compilation and populated real SQL verification
remain explicit acceptance work. No platform tool or new dependency.
