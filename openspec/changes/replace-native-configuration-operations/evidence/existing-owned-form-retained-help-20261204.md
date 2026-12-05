# Retained owned Form Help composition (#817), 2026-12-04

Historical read-only FileDb inspection of the previously frozen BSP 27 and
85 native postimages (receipt and database hashes in
`historical-specialty-form-role-census-20261204.md`) joined every owned Form
Help body to its actual service entry. All 280 on 8.3.27.2214 and all 292 on
8.5.1.1529 had valid Russian default-language pages and the exact canonical
property-0 URL for their declared Form identity. The property census was
179/188 Help-only entries (`0`), and 101/104 Help plus role entries
(`0,1,16`) respectively. No application names/UUIDs or raw body were
emitted, and no platform source operation was invoked.

Failing-first: `owned_retained_form_role_composes_with_exact_help_asset`
refused `owned Form physical/version census differs or has an unmeasured
auxiliary asset`. The retained planner now resolves the physical Help name
from the declared Form asset route, validates the closed language descriptor
and full default-language page, binds its complete physical/version census,
requires unchanged packed bytes and nonnil version, and matches the exact
prior HelpProps property-0 preceding any owned Form role. Role removal
retains a Help-only entry; unrelated owner/asset scope remains unchanged.

The targeted shared projector passes six directed role transitions on both
profiles (Load→Save, remove role, restore role), and 16 individual negative
cases: missing/foreign property-0, changed body, changed version, discarded
or newly inserted Help, wrong default language, and malformed body. The
broader `owned_` suite passes 37 tests (one separately gated live case
ignored). Physical-adapter guard and strict OpenSpec pass.

The public File regression `existing_file_owned_form_roles_preserve_exact_retained_help_on_both_profiles`
uses a compact own-generated SettingsStorage managed Form, with its packed
Help and property preimage installed by the test FileDb writer (this is a
retained-asset test, not an initial Help creation claim). Four own-only
import/apply/export transitions per exact profile, eight total, pass with
PATH empty: role switch, descriptor flag edit, unassign and restore.
Each checks complete canonical XML, exact Help identity, packed content,
part, size, attributes and version, canonical property-0 and assigned role,
all unrelated HelpProps and physical table definitions/rows, empty stage and
byte-identical repeat. The ordinary full-stage promotion reissues the Help
row Creation/Modified timestamps in all eight cases; the invariant is the
unchanged Help content/version and cache, not byte-identical row clocks.

This does not admit new/deleted/changed Help assets, non-default-only
Help entries or an unmeasured opaque Form asset, and is not a new live SQL
or native-source run claim.
