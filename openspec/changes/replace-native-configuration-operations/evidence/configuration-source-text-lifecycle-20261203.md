# Configuration text Source and existing-state lifecycle — #817

Three distinct refusals were observed before changing their respective
owners, with generated source/test scratch only:

1. `d72986514` component RED: ordinary Source root compiler rejected
   `Properties/Comment has 1048593 UTF-8 bytes, exceeding 1048576`.
2. After the component fix, the actual first File import/apply/export
   succeeded, but the next canonical edit refused strict export verification
   for `Configuration.xml`. The synthetic difference was at the intended
   text suffix: authored `source-root-second-revision`, readback still
   `source-root-first-revision`. The root patch updated only its header and
   Version; the rejection was not a whitespace normalization or a size error.
3. After the root patch was corrected, that second stage succeeded, but
   apply refused `S1: the conservative gate refuses descriptors, the
   restructuring check names no change in them`. The check classified the
   properties as harmless, but the raw shared copy proof allowed only header
   synonyms/comments.

## Native coordinates and scope

The existing independent native reader/writer place DetailedInformation
in field 4 and BriefInformation in field 5; Copyright, VendorInformationAddress,
and ConfigurationInformationAddress follow in 6–8. The existing native
S1 p6 probes classify all five as nonstructural. The schema owner now names
those fields and the exact measured 67/60, 68/61 and 76/77 tuples. The root
body builder uses the same physical detailed/brief order instead of the
historical inversion. The ordinary root patch validates the root class and
tuple shape, the old counted list, and the complete explicit new source
language/content structure; a missing property retains its previous slot.
The new raw apply comparator follows exactly the root tuple path, checks
the changed lists and every other field, and retains the existing footer,
header, lifecycle, registry and service checks. No arbitrary harmless verdict
authorizes copying an unmeasured field.

The Source compiler no longer applies the 1 MiB compatibility quota to
scalar and localized text. The same renderer emits directly into the
checked text sink, including role lists and mobile messages. Explicitly
bounded calls retain their old quota and diagnostic. No language identifier,
native representability, unknown-schema or reference check was disabled;
the platform's own property length acceptance remains a separate question.

## Verification

```text
cargo test --locked -p ibcmd-compiler --lib compiler::root::tests
cargo test --locked -p ibcmd-config-apply --lib portable::display::tests
cargo test --locked -p ibcmd-rs --test integration --no-default-features file_infobase::own_file_configuration_localized_text_crosses_legacy_scalar_quota
```

- 12/12 root tests, including large comment and localized content, counted
  mobile permission description at both physical slots, quote/Unicode/line
  break bytes, bounded refusals, duplicate language refusal and ordinary
  Bounded/Source byte equality with roles and mobile messages.
- 2/2 display tests: only the five bound descriptive slots may vary; wrong
  tag/arity, other slot and malformed count remain refused.
- Public File CLI regression: 1/1 test covering 8.3.27.2214 and 8.5.1.1529,
  each first publishes a generated >1 MiB localized root property, then
  edits the already-published value and all four other properties. The exact
  staged root records are promoted, unrelated active payloads and all other
  table data/definitions remain equal, all sixteen SI payloads and unrelated
  Params remain exact with a fresh ordinary epoch, ConfigSave clears, and
  the complete canonical source tree matches excluding ConfigDumpInfo.
  Repeated apply preserves the settled database bytes. A duplicate language
  source is refused without changing the database or previous backup.
- Physical adapter guard passed without modifying its baseline. Format
  and OpenSpec strict checks retained.

These runs used disposable test scratch with an empty PATH; no native
executable, live SQL or new laboratory caches were invoked. The native
coordinates are already evidenced; no claim is made that these unusually
long generated root property values were accepted by a native runtime, or
that all other Configuration properties or live SQL lifecycle are complete.

The first broad `cargo xtask check` at `cdf813747` passed format, workspace
clippy, root compilation and the first four library suites, then failed
`compiler::tests::public_compiler_boundary_has_no_io_or_adapter_types`:
the new internal tuple formatter used an `impl FnOnce` parameter. Replace
that callback with direct access to the next separated field's same text
sink, without changing the compiler-boundary guard. The exact formerly
failing test subsequently passed (1/1), and all 12 root compiler tests
passed again. A full post-correction gate is required.
