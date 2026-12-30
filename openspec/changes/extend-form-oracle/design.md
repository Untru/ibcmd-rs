# Design

Join the EDT catalogue and the first matrix by declaring classifier and
feature. Count each key once, independently of the number of concrete hosts.
Use native import outcomes to determine applicability. An inferred class
hierarchy could hide valid hosts.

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
python tools/form_oracle_rest.py build --work WORK [--out OUT]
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

The initial collection directory must be empty. Resume collection with the same
arguments. Each batch uses separate control and variant configurations.
Each successful configuration takes three calls. Failed imports add retries
and may split batches. The space threshold is a reserve checked before each
call. Allow extra space for a scratch database, a single export, checkpoints
and the assembled report. A hard interruption can leave scratch data.
Use --retry-errors on run or verify to repeat batches containing native
failures. Failed health checks stop collection before the batch checkpoint.
Candidate values stay together even when a domain exceeds the target batch
size. A different export or a storage change on an omitted property can
establish the representation for a domain. A refused literal remains visible alongside valid ones.

Build needs no installation. Copy the marked directory intact for offline
analysis. Each platform has a name index, per-attempt input and output
references, numbered process logs and a completed pair index. Keep this
directory private. The objects directory stores gzip streams keyed by the
SHA-256 of their uncompressed content. A new reader can recompute measurements
without regenerating cases or trusting checkpoint conclusions. With a separate
output directory, manifest.json records the collector sources and builder
sources. In place, build-manifest.json preserves the original run manifest.

After calibration the collector tests one representative per host group
for each property that embeds a form element. Each control and its first
variant run separately. Successful trials and XML refusals leave all values
eligible for the ordinary batches, where the full domain determines the XML
representation. A timeout preserves the failed observation and excludes
further trials of that feature in the group. The plan includes six calls
per successful screening pair. Isolation decisions are saved before the next
health check and restored on resume. Indirect diagnostic matches require a separate trial.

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
the records once per feature and host within each build. Paths are relative
to the matched record, with zero-based half-open ranges for list edits.
Each build has its own JSON report. Look up controlSha256 in the controls
dictionary for the complete XML used in a pair. The probe XML fragment replaces or
adds the target property. The wire maps use probe labels as in phase 0.
Inspect refused literals alongside successful ones. An omitted tag alone
cannot establish a default.

Verify isolates all values for thirty distinct features (or all if fewer
are available). Other batches contain at most one probe per host and per
feature. Replays use the selected shape, including for omitted defaults.
The calls.json counters charge each launch and persist across restarts.
At the limit, verification reports completed comparisons and lists outstanding
probes under skipped for both samples. Incomplete coverage returns a failure.
Repeat the same command to reuse completed samples for an unchanged report. Include the first reference
build in the collection to also check the phase 0 sample. Inspect verify.json
for each difference. Verification returns a failing exit code on differences.

## Evidence boundaries

Keep the matched record's coordinate system for consumers. Record other
changes from the envelope root. Edit distance can align a counter with an
inserted value, so keep the complete changed interval and its possible
placements. Only a unique probe token that moves with a second value can
identify an entry within it. Contradictory probes invalidate that inference.

In report version 4 a measured_slot summary is reserved for scalar results.
Structural edits expose any internal paths as regionPaths. Only scalar
measurements publish slotPaths with confirmed wires. A change from an atom
to a list also requires a stable container. Calibration can exclude volatile
siblings, but any overlap with the candidate value blocks that inference.

Writer-supplied facets appear in exportAdditions. A storage change without
a corresponding tag sets exportOmitted. Check incomplete for failed labels
when at least two accepted values survive a native failure.
A measured_container summary identifies the nearest stable parent member in
containerSlot. Read its complete values from containerControl and
containerValues. The original region remains under probes. outsideRecord
groups envelope edits by probe label. Exports that rewrite a literal appear
under normalized and do not contribute to wire maps. observedDefaults can
hold several omitted values. Control calibration is indexed by host and by
the hash of each additional control in byControl.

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

When all accepted inputs are omitted and storage is unchanged, inspect
accepted_not_exported and shapesTried. The probes retain individual attempts.
A domain with only rewritten literals has status normalized. Refused enum
inputs without any positive representation leave the shape unconfirmed.
