## ADDED Requirements

### Requirement: Catalogue inventory

The planner SHALL assign every feature a disposition independent of host count.

#### Scenario: Unmapped interface

- **GIVEN** an interface property missing from the reference matrix
- **WHEN** the offline plan is generated
- **THEN** its key occurs once with its planned hosts or a reason for exclusion

### Requirement: Differential evidence

The runner SHALL compare matched controls and variants and retain only
unambiguous measurements as wire mappings.

#### Scenario: Repeated list elements

- **GIVEN** multiple equally good alignments after insertion
- **WHEN** the evidence is assembled
- **THEN** the region retains its range of possible starts and no unconfirmed slot is published

#### Scenario: Unsafe work directory

- **GIVEN** an occupied directory without an oracle marker
- **WHEN** collection starts
- **THEN** the runner refuses before writing files or starting a native process

### Requirement: Reproducibility

The builder SHALL reproduce identical bytes for the same builder sources,
saved observations and ordered list of builds.
Verification SHALL compare isolated and grouped measurements with collected results
and matching reference data.

#### Scenario: Batch interference

- **GIVEN** a sampled value that changes in isolation
- **WHEN** verification runs
- **THEN** the difference identifies the affected feature and verification fails

### Requirement: Pilot

The pilot SHALL exercise controls and representative properties on one
build within a configurable limit of 150 native invocations by default,
counting failures and retries. It SHALL retain raw diagnostics and paired
artifacts only in the local pilot directory.

#### Scenario: Preliminary measurement

- **GIVEN** a supported build and a writable marked directory
- **WHEN** a pilot runs
- **THEN** the table reports outcomes, diagnostic details and call timing
- **AND** no pilot observation enters the full collection

#### Scenario: Multiple builds

- **GIVEN** two requested builds
- **WHEN** a pilot starts
- **THEN** argument validation fails before writing files or invoking the platform

### Requirement: Storage boundaries

Only confirmed scalar measurements SHALL be advertised to scalar consumers.
A variable-length member MAY be reported separately with complete subtree values.

#### Scenario: A stable parent

- **GIVEN** a list member grows and its siblings remain equal across probes
- **WHEN** the nearest stable parent lies within the identified record
- **THEN** the report identifies the member and preserves both sides of each edit
- **AND** the summary does not advertise a scalar slot

#### Scenario: Inconclusive evidence

- **GIVEN** an edit of the record length or changes beyond its boundary
- **WHEN** the feature is assembled
- **THEN** the report retains the edits without publishing a scalar summary

#### Scenario: Rewritten input

- **GIVEN** an export with a different literal
- **WHEN** the builder derives value maps
- **THEN** it records the rewrite separately and excludes that input from every map

### Requirement: Native failure recovery

The collector SHALL attribute diagnostics separately and test an empty configuration
after a batch of native failures or five consecutive process failures.

#### Scenario: Broken environment

- **GIVEN** the recovery check also fails
- **WHEN** a batch is being collected
- **THEN** collection stops without committing that batch

#### Scenario: Selective retry

- **GIVEN** saved successful and failed batches
- **WHEN** the operator requests a retry with identical inputs
- **THEN** the runner reuses successful batches and replaces failed ones only after completion

#### Scenario: Repeatable hang

- **GIVEN** a nested XML construction known to hang the importer
- **WHEN** scheduling probes
- **THEN** the affected pair has an explicit exclusion reason
- **AND** the pilot exercises the same property in a supported table structure

### Requirement: Matched experiments

The runner SHALL select a candidate representation per host and property,
and calibrate each distinct control in its own metadata context.

#### Scenario: Omitted default

- **GIVEN** a candidate whose export differs from the control for one value
- **WHEN** the platform omits another value in the same representation
- **THEN** the omitted value remains a probe of the selected representation

#### Scenario: Volatile probe path

- **GIVEN** a path that varies between identical controls
- **WHEN** the path also carries the probe input
- **THEN** the report flags the ambiguity and retains the noise evidence


### Requirement: Replay budget

Verification SHALL stay within the number of native launches used for collection.

#### Scenario: A complete sample

- **GIVEN** a report with at least thirty distinct measured features
- **WHEN** verification schedules the sample
- **THEN** at least thirty features have isolated replays
- **AND** other probes may share a configuration only across distinct hosts and properties

#### Scenario: Exhausted allowance

- **GIVEN** verification has used its allowance
- **WHEN** another configuration is needed
- **THEN** verification fails before launching a process or saving an incomplete batch
- **AND** the report compares completed probes and lists each outstanding probe

### Requirement: Portable observations

Collection SHALL retain compressed, content-addressed inputs, outputs and
diagnostics locally, including failed attempts. Assembly SHALL evaluate the
recorded experiments with the current reader and identify both tool versions.

#### Scenario: Offline reconstruction

- **GIVEN** a copy of a finished collection and an updated reader
- **WHEN** the operator requests assembly into a separate directory
- **THEN** the reader measures the saved pairs without generating new inputs or launching the platform
- **AND** corruption of a referenced body prevents publication of that build

#### Scenario: Isolated timeout

- **GIVEN** a single form timed out on a property
- **WHEN** another host of the same kind would exercise that property
- **THEN** the collector records the exclusion and identifies the original host

#### Scenario: Indirect diagnostic

- **GIVEN** a diagnostic identifies a value without identifying its form
- **WHEN** only one input contains that value
- **THEN** the collector tests that input separately before assigning a failure

#### Scenario: Repeated export failure

- **GIVEN** an isolated property has prevented export
- **WHEN** the collector schedules further values of that property
- **THEN** unrelated probes run in a separate configuration

#### Scenario: Omitted input

- **GIVEN** the platform accepted the inputs and omitted the property on export
- **WHEN** the builder compares the stored pairs
- **THEN** unchanged storage is reported separately from a refusal
- **AND** measurements with changed storage disclose the omission

#### Scenario: Incomplete domain

- **GIVEN** two accepted values establish a slot and another invocation times out
- **WHEN** the builder assembles the property
- **THEN** the measurement retains the two observed values and identifies the missing literal

### Requirement: Collection scheduling

The runner SHALL screen nested form elements independently for each host group
and build. Only observations from the active build SHALL supply its wires.
Other supplied builds MAY establish that an omitted representation is stored elsewhere.

#### Scenario: Isolated import

- **GIVEN** a property that embeds a form element
- **WHEN** collection starts
- **THEN** a representative control runs alone before its variant
- **AND** a timeout excludes subsequent probes of the property in that group
- **AND** ordinary import refusals leave the group eligible for collection

#### Scenario: Prior timeout

- **GIVEN** an optional isolation log from another collection
- **WHEN** a listed property succeeds in the current build
- **THEN** it remains eligible for measurement and the manifest identifies the scheduling input

#### Scenario: Batch timeout

- **GIVEN** accepted and untested features in a stalled configuration
- **WHEN** the collector splits the configuration
- **THEN** it tries the unconfirmed features first
- **AND** a database still locked ten seconds after termination stops recovery before another create
- **AND** progress reports exclusions and timeouts separately from the normal call rate

### Requirement: Measurement identity and coordinates

The planner SHALL share equivalent trials by host, XML property and value.
The builder SHALL distinguish declarations from aliases and publish both
a full local report and a compact report without probe histories.

#### Scenario: Variable layout

- **GIVEN** a measured insertion in the control record
- **WHEN** the builder publishes a later path
- **THEN** it marks the dependency and publishes the feature, start, lengths and any observed counter
- **AND** each multi-slot path has a role and child identity stays outside scalar paths

#### Scenario: Compact evidence

- **GIVEN** a region, a growing nested list or an identity-only edit
- **WHEN** the builder omits probe histories
- **THEN** each region retains path, start, lengths and both values
- **AND** root insertion points and nested shifts are distinguished
- **AND** child_identity records keep wires and measured and multi_slot records have nonempty slotPaths
- **AND** attempt counts distinguish ignored input from classified refusals
- **AND** in a measured or multi_slot record a rewritten probe beside accepted measurements keeps its edits as regions, apart from the confirmed wires
- **AND** a region record keeps only structural edits

#### Scenario: Portable XML rewrites

- **GIVEN** a changed XML type and a rewritten property
- **WHEN** the builder writes compact evidence
- **THEN** typeChanges paths omit the initial slash and normalized lists supplied and exported pairs
- **AND** each XML side reconstructs the original element without storing XML markup
- **AND** the serialized report and decoded keys and values pass the corpus path checks

#### Scenario: Published compact evidence

- **GIVEN** the three committed compact reports and the phase 0 matrix
- **WHEN** the offline test matches measured features by release line and host
- **THEN** scalar paths agree and each measured container covers the corresponding matrix paths
- **AND** each report accounts for 919 features, contains no absolute filesystem paths and is smaller than 3 MB

#### Scenario: Merged declarations

- **GIVEN** a shared trial and a concrete declaration on the same host
- **WHEN** the builder attributes the measurement
- **THEN** feature and modelType identify the owner and replay retains the original trial key

#### Scenario: Silent acceptance

- **GIVEN** a property disappears without changing storage
- **WHEN** only another host stores the feature and tag or this host stores them in another supplied build
- **THEN** the result is respectively not_applicable_to_host or absent_in_build
- **AND** without such evidence it remains shape_unproven
- **AND** a trial that did not succeed on its own, including an ambiguous one beside a refused literal, is not such evidence

#### Scenario: Unproven event

- **GIVEN** an omitted event name with no proof of validity on this host
- **WHEN** other hosts store the same tag
- **THEN** the record remains shape_unproven and lists the names tried

#### Scenario: Irreversible or rewritten value

- **GIVEN** a probe changes storage
- **WHEN** the writer drops the value or emits identical repeated elements
- **THEN** the report marks no round trip for omission or counts equivalent copies as one value
- **AND** it never reports no_storage_change for that domain

#### Scenario: Missing host

- **GIVEN** a host previously dropped by the writer
- **WHEN** a single control check finds neither target record nor exported element
- **THEN** collection reports host_not_stored and skips its feature trials

#### Scenario: Failed host check

- **GIVEN** a refused or timed-out host control and successful recovery
- **WHEN** collection continues
- **THEN** the failed host retains its diagnostic and only other eligible hosts proceed

### Requirement: Safe resumption

The collector SHALL persist isolated timeouts before recovery and distinguish
a stalled control from a stalled variant. Assembly and verification SHALL
require existing work directories.

#### Scenario: Interrupted reset

- **GIVEN** a timeout followed by failed recovery
- **WHEN** collection resumes
- **THEN** the original case retains native_error and related exclusions identify the stalled side
- **AND** an explicit retry resets affected screening and retries guarded pairs

#### Scenario: New output

- **GIVEN** validated work directories and a missing output folder
- **WHEN** assembly succeeds
- **THEN** the builder creates the output folder without a work marker

#### Scenario: Protected output

- **GIVEN** a separate output directory carrying a work marker or a missing work directory
- **WHEN** assembly is requested
- **THEN** it refuses without creating a directory or modifying its contents

### Requirement: Host event trials

The planner SHALL use host-specific names for the event, handler text
and handler collection. It SHALL try each known name individually, including
OnChange on every field and every registered event for the host. Both
reports SHALL retain per-name storage outcomes and measured coordinates.

#### Scenario: One known event

- **GIVEN** Pages has only OnCurrentPageChange
- **WHEN** the planner constructs controls and variants
- **THEN** no other event or duplicate binding is submitted

#### Scenario: Unknown event vocabulary

- **GIVEN** no event is known for the element
- **WHEN** the existing candidate names produce no evidence
- **THEN** the report lists the event names tried

#### Scenario: Two lists and an ignored binding

- **GIVEN** a host with two event lists and a name the writer silently drops
- **WHEN** the collector compares no binding to one and HandleA to HandleB for that name
- **THEN** both reports retain each stored name's list path, wires and handler slot
- **AND** the dropped name is ignored without an empty list encoding
- **AND** an ignored Table or Form binding carries needsContext

#### Scenario: Independent event failures

- **GIVEN** a working handler and a refused control for another name
- **WHEN** the builder summarizes the host
- **THEN** the working handler keeps its slot and the record lists the incomplete trial
- **AND** both reports distinguish refused names and native errors from unproven bindings

#### Scenario: Archived bindings

- **GIVEN** an earlier pair with two bindings
- **WHEN** export changes only their order
- **THEN** exportReordered records the permutation and the handler keeps its scalar slot
- **AND** a sibling dropped on both sides cannot erase the surviving handler change

#### Scenario: Incremental collection

- **GIVEN** a completed portable collection
- **WHEN** the operator extends its event coverage
- **THEN** by default only missing event pairs require collection and the count is printed per build
- **AND** a changed native executable prevents collection before any launch
- **AND** a rerun that would write another base index is refused before it writes anything or launches a process, names the build and leaves its event collection untouched

#### Scenario: Retrying failed pairs

- **GIVEN** an archive with successful pairs, native errors and guarded skips
- **WHEN** the operator runs events with --retry-errors
- **THEN** the collector retries the errors and skips while preserving successful pairs
- **AND** it prints the remaining error and skip counts per build

#### Scenario: Updated reader

- **GIVEN** a completed event index matching its base
- **WHEN** the builder sources change
- **THEN** the builder can still read the observations and records the new builder hashes

#### Scenario: Missing scheduled event

- **GIVEN** a scheduled input missing from both names and pairs in a completed event index
- **WHEN** the builder reads the index
- **THEN** it refuses before writing any report

#### Scenario: Interrupted event collection

- **GIVEN** a supplementary schedule with incomplete batches
- **WHEN** the operator requests assembly
- **THEN** assembly refuses before writing any report
- **AND** resuming the schedule reuses completed batches

#### Scenario: Shared proof

- **GIVEN** an event exported and stored on a host in one supplied build
- **WHEN** another supplied build omits it on that host without a storage change
- **THEN** the omitted feature is absent_in_build even when other hosts store it locally

#### Scenario: Coordinates after insertion

- **GIVEN** a root insertion before a later edit on the same host
- **WHEN** either report is assembled
- **THEN** afterInsertion covers every status including region and normalized
- **AND** except in region records the compact report retains rewritten edit coordinates separately from confirmed wires
