# Design

Join the EDT catalogue and the first matrix by declaring classifier and
feature. Count each key once, independently of the number of concrete hosts.
Use stored evidence to determine applicability. The platform silently
accepts unknown elements. A spelling in the repository establishes a probe
shape only.

Compare pairs of synthetic configurations with matching identifiers and
dependencies. Preserve reference changes and report uncertain alignments.
Use isolated replay to detect interference between forms. Keep raw material
in temporary storage and checkpoint observations for offline assembly.

## Operating the collector

Run Python 3.10+ from the checkout root. Use a short, dedicated local
directory on Windows and one writer per directory.

```text
python tools/form_oracle_rest.py plan
python tools/form_oracle_rest.py pilot --platforms BUILD:XML --ibcmd-root ROOT --work PILOT --max-calls 150
python tools/form_oracle_rest.py run --platforms BUILD:XML [BUILD:XML ...] --ibcmd-root ROOT --work WORK --min-free-gb 5 --timeout 60 [--isolation-from LOG]
python tools/form_oracle_rest.py build --work WORK [WORK ...] [--out OUT]
python tools/form_oracle_rest.py verify --ibcmd-root ROOT --work WORK
```

ROOT contains one directory per full build number, each with bin/ibcmd.exe.
For enum declarations, supply the supported EDT installation's plugins
directory with --edt-plugins-dir on plan, pilot and run. Without EDT the plan
uses previously exercised literals and synthetic candidates. Treat external
domains as open. Only native results establish how a literal is handled.

Use a separate empty directory for the pilot. It selects two values per
declaring classifier and model type, with a default batch size of 300.
Timings are mean seconds per native invocation in the corresponding batch.
Smaller batches and retries can exhaust the budget. Inspect the table even
when the command succeeds. The exit code flags incomplete coverage if the
budget runs out. Each invocation creates a separate pilot-* directory
with input XML, decoded bodies, exports, a report and unfiltered process
output. Keep it private. Native messages can contain local paths and names.
Check the report for individual outcomes when the table combines two values.

The initial collection directory must be empty. Resume collection with the
same arguments. Each batch uses separate control and variant configurations.
Each successful configuration takes three calls. Failed imports add retries
and may split batches. The space threshold is a reserve checked before each
call. Allow extra space for a scratch database, a single export, checkpoints
and the assembled report. A hard interruption can leave scratch data. Use
--retry-errors on run or verify to repeat batches containing native failures.
A rerun that would write another base index for a build whose supplementary
event collection records the current one is refused before it writes anything,
because the collection index checks that hash; move the events directory of that
build away, run again, then collect the events again. Without --retry-errors a
rerun reuses recorded host checks, calibration and checkpoints, failed or not,
so it writes the same bytes and keeps working; with --retry-errors only a run
that would repeat a native error is refused. Failed health checks stop
collection before the batch checkpoint. Candidate
values stay together even when a domain exceeds the target batch size. A
different export or a storage change on an omitted property can establish the
representation for a domain. A refused literal remains visible alongside valid
ones.

Build needs no installation. Supply existing marked work directories.
Only run and pilot initialize a work root. Build creates a missing OUT
without a marker after reading the inputs. It refuses an output marked as another
collection. For multiple work roots, supply a separate unmarked OUT. The full
form-oracle-rest-BUILD.json is local and needed by verify. The slim-BUILD.json
retains the inventory, counts, provenance, coordinates and value summaries
without controls, calibration or probe histories. Its source block names the
native tool, build and method. Relative source files in native diagnostics use
forward slashes, and each native message stays one entry, a lone diagnostic as
well as a list of them. Copy the marked directory
intact for offline analysis. Each platform has a name index, per-attempt input
and output references, numbered process logs and a completed pair index. Keep
this directory private. The objects directory stores gzip streams keyed by the
SHA-256 of their uncompressed content. A new reader can recompute measurements
without regenerating cases or trusting checkpoint conclusions. With a separate
output directory, manifest.json records the collector sources and builder
sources. In place, build-manifest.json preserves the original run manifest.

## Published measurements

Build 8.3.27.2214, 8.5.1.1621 and 8.5.4.2145 together so each report
uses both other builds for omission evidence. Copy only slim-BUILD.json
to crates/ibcmd-schema/data/form-oracle-rest-BUILD.json. The full report
of the same name in OUT stays local. The committed files cover 919
catalogue features, including unmeasured features.

The offline test compares slots for the same feature and host within
each release line. The phase 0 matrix uses 8.3.27.2214, 8.5.1.1150 and
8.5.4.2072. Of 337, 353 and 352 shared measurements respectively, 30,
34 and 35 use a measured container covering the earlier coordinates.
All other shared slot sets agree. This comparison replays saved evidence
offline. The verify command requires a separate native run.

## Host and event collection

Before calibration, check RepresentableDocumentField, RowActionsPanel and
SelectedItemsActionsPanel once per build. A control missing from both the
body and the export produces one host_not_stored record. Only surviving
hosts proceed to feature trials. The plan lists the conditional cost separately.
A refusal or timeout produces one hostCheck record with control_refused
or native_error and its diagnostic. Other hosts continue after recovery.
An explicit retry can admit a previously stalled host. Separate checkpoints
for conditional hosts keep the other batches reusable.

The planner combines HOST_EVENTS, FORM_EVENT_UUIDS and field OnChange.
For each name, compare an empty host with one binding using EntryA, then
compare HandleA with HandleB on that binding. The name and collection
features share the presence trial. The two comparisons separate list growth
from the scalar handler change. Two bindings can be reordered or partly
dropped, and one host can have several independent lists.

On a writable copy of a completed collection run the following commands.
The first counts missing pairs offline. The second checks the recorded
executable digest and checkpoints only the missing event pairs. The last
assembles the supplemented collection.

```text
python tools/form_oracle_rest.py events --work WORK --plan-only
python tools/form_oracle_rest.py events --work WORK --ibcmd-root ROOT
python tools/form_oracle_rest.py build --work WORK --out OUT
```

The final event counts distinguish native errors, skips and explicit
refusals. Add --retry-errors to either events command to include native
errors, timeouts and skipped pairs. Keep explicit refusals and successful
pairs, including those in a partially failed batch. Each retry of a
completed index uses separate checkpoints bound to that index. Resume an
interruption with the same inputs, sources and options. A completed index
remains readable when the builder changes.

The event index reuses original non-event observations and exact matches
of both XML inputs. Its names and pairs must have identical keys and cover
every scheduled input. Reused pairs can be absent from the schedule.
Keep the original index and the supplementary collector
hashes. A partial extension blocks assembly until the same command resumes
and completes the event index. Old collections remain readable. For archived mixed bindings compare
(name, handler) pairs independently of export order. Retain a handler change
when the changed binding survives intact and a sibling disappears on both
sides. Report the layout actually observed, including multi-binding slots.
Each entry in events has a status. A stored binding carries listPath and
wire. handlerSlot and handlerWires require an observed handler change.
handlerContext identifies the names in older mixed trials. An ignored
binding has no event wire. For an ignored Table event the probe lacks a
data source, for an ignored Form event it lacks a main attribute. Both cases
carry needsContext. Some Form names dropped here are stored by UUID.
Raw edits can include the empty list on either side of a comparison.
Without independent storage or omission evidence a failed trial gives the
name refused or native_error. A failed sibling leaves a measured handler
slot intact and appears in incomplete.

After calibration the collector tests one representative per host group for
each property that embeds a form element. Each control and its first variant
run separately. Reuse archived first attempts in ordinary batches where the
full domain determines the XML representation. A timeout records the case,
hungSide (control or variant), stage and message before reset. The original
probe keeps native_error. A guard excludes further trials of that feature in
the group. The plan includes six calls per successful screening pair.
Isolation decisions are saved before the next health check and restored on
resume. With --retry-errors clear the timeout guards and affected screening
results, screen again and recollect batches with native errors or hang guard
exclusions. One exhausted 60 second cleanup wait reduces subsequent scratch
cleanup waits in the run to one second. Indirect diagnostic matches require a
separate trial.

LOG can be another work directory, a build subdirectory or an isolation.json
file. The first run records the source digests and the feature and group
pairs in the manifest. These pairs get priority in screening, including
additional trials for properties outside the structural set. Resume uses
the recorded schedule even if the source log has grown. Each build maintains
its own guards and acceptance history.

If a batch times out, the collector tests features without a successful
variant first. Recovery allows ten seconds for the child to exit and the
scratch database to be removed. The collector stops if either step fails.
Progress counts skipped probes across checkpoints and reports calls and
timeouts for this invocation. ETA uses the duration and count of calls
that returned before the deadline.

Read the inventory once per catalogue key and
the records once per hostKind and xmlTag within each build. Nested trials
qualify the tag by the member under test, e.g. Events/Event/@name. The
feature and modelType fields identify the owner when available. Replay
uses trialFeature when present and feature otherwise. Use features for attribution.
An owner is the host declaration or applicable shared interface. An alias
shares the trial and cannot establish ownership. A tag may have only aliases.
GeographicalSchemaField uses the GeographicalMapFieldExtInfo declaration.
For fields, groups, additions and decorations, the element name encodes the
type. Their type features require no property probe. Paths are relative
to the matched record, with zero-based half-open ranges for list edits.
Each build has its own JSON report. Look up controlSha256 in the controls
dictionary for the complete XML used in a pair. The probe XML fragment replaces or
adds the target property. The wire maps use probe labels as in phase 0.
Inspect refused literals alongside successful ones. An omitted tag alone
cannot establish a default.

Verify isolates all values for thirty distinct features (or all if fewer are
available). Other batches contain at most one probe per host and per feature.
Replays use the selected shape, including for omitted defaults. The calls.json
counters charge each launch and persist across restarts. At the limit,
verification reports completed comparisons and lists outstanding probes under
skipped for both samples. Incomplete coverage returns a failure. Repeat the
same command to reuse completed samples for an unchanged report. Include the
first reference build in the collection to also check the phase 0 sample.
Inspect verify.json for each difference. Verification returns a failing exit
code on differences.

## Evidence boundaries

Keep the matched record's coordinate system for consumers. Record other
changes from the envelope root. Edit distance can align a counter with an
inserted value, so keep the complete changed interval and its possible
placements. Only a unique probe token that moves with a second value can
identify an entry within it. Contradictory probes invalidate that inference.

In report version 5 pathBase identifies the minimal control layout.
insertionPoints covers the root level only. It lists edits by host, feature, start,
controlLength and probeLength. countMember identifies the changing count
when witnessed. afterInsertion warns that a later coordinate can shift.
nestedShift flags coordinates inside a list whose length changes in another
trial on this host. Features can edit the same region. Do not sum their lengths independently.
A measured_slot summary is reserved for scalar results.
Structural edits expose any internal paths as regionPaths. Only scalar
measurements publish slotPaths with confirmed wires. A change from an atom
to a list also requires a stable container. Calibration can exclude volatile
siblings, but any overlap with the candidate value blocks that inference.

slotRoles distinguishes primary, mirror, compound, child_identity and
unclassified. Child ids and names retain wire evidence outside slotPaths.
Identity-only records have status child_identity. Both measured and multi_slot
require at least one property path.
Equal repeated exports have a repetitionCount. A changed or dropped xsi:type
appears under typeChanges. A different resolved type counts as a rewrite.
In compact reports each typeChanges path starts at the first indexed
element, without the leading slash used in the full report. A dot after
the index separates nested elements. Namespace URIs retain their slashes.
AutoEditMode=true together with EditMode=EnterOnInput preserves Auto in
enumMap and distinguishes its primary wire from the compatibility mirror.

Writer-supplied facets appear in exportAdditions. A storage change without a
corresponding tag sets exportOmitted and noRoundTrip ("no round trip"). Check
incomplete for failed labels when at least two accepted values survive a
native failure. A measured_container summary identifies the nearest stable
parent member in containerSlot. Read its complete values from containerControl
and containerValues. For region and normalized records the compact report
groups edits by probe label in regions. A measured or multi_slot record keeps
the edits of a rewritten probe there as well, apart from the confirmed wires;
a region record keeps only structural edits. Structural edits include the record
or envelope base, path, start, both lengths and both wire values. Rewritten
scalar edits retain their path and both values. The full report retains
the original edits under probes. outsideRecord groups envelope edits by
probe label. Exports that rewrite a literal appear
under normalized and do not contribute to wire maps. The full report maps
supplied to exported values. The compact report lists supplied and exported
pairs. Scalars remain strings. XML elements retain expanded tag and attribute
names, text, ordered children and any tail text so the element can be rebuilt.
observedDefaults can hold several omitted values. Dropped event names never
establish defaults. Control
calibration is indexed by host and by the hash of each additional control in
byControl.

A pilot groups representative inputs to limit process launches. Charge
every attempt, including retries, to the same budget. A pilot can run out
of calls when many inputs fail. Report unfinished checks explicitly and
keep pilot results separate from the collection. Calibrate volatile paths
with identical inputs across databases and names before measuring changes.

An export failure without a form name triggers a separate trial of matching
hosts and properties. After a confirmed failure the collector separates that
feature from unrelated work. An import diagnostic can describe a value error
even when it mentions the property. A successful sibling with the same XML
structure distinguishes those cases.

An unchanged, omitted property is not_applicable_to_host when only other
hosts store the feature and tag across the supplied builds. Storage on this
host in another supplied build gives absent_in_build. Check every attempted
shape, including an element tried before a fallback attribute. Event validity requires
evidence for the name on the same host across these builds. The rest remain
shape_unproven, including possible build differences in a single-build file.
The probes retain individual attempts. Compact records count attempts by
outcome in attemptCounts and by refusal class in refusalClasses. An omitted
value with unchanged storage counts as ignored. Each attempted shape counts
once per input, including discarded alternatives. A domain whose only storage changes
are rewrites has status normalized. Refusal of all enum literals yields
not_probed with message and reasonClass. No domain with observed edits can
have status no_storage_change.
