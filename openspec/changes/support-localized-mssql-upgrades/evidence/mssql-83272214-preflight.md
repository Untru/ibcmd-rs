# MSSQL 8.3.27.2214 preflight

## Extension root

The Windows release of ibcmd-rs 0.9.0 refused a small extension with the generic Configuration identity, envelope or ChildObjects diagnostic. A comparison of its active XML and EDT XML isolated one layout difference. The same scalar ObjectBelonging was placed first by the native export and immediately after ConfigurationExtensionPurpose by EDT. The two roots had the same identity and purpose. The upgrade changed the version and added 11 common modules.

A clean-room XML unit test reproduced the refusal before the fix. With the fix, the same test admits the two layouts and rejects a changed owner, purpose or UUID. A separate read-only invocation of the revised comparator on the control pair recognized exactly the version change and the 11 common-module additions. No deployment result follows from this comparison.

## Remaining gaps

- The main configuration adds independent information registers. The current S1 planner classifies them as unsupported new stored objects.
- The larger extension's active image contains 144 failed records and five opaque records. Most failures are adopted metadata whose property IDs are absent from the current projector. Some adopted forms also lack a readable base form in the export context. These groups need separate native evidence.
