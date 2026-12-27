# Design

Generate transitions from the pinned combined trees in disposable directories.
Keeping one recipe per transition avoids storing copies of CFs. Edit bytes in
place in each copy to preserve line endings, IDs and unrelated properties.
For a saved CF, verify its digest and start edits from its own export.

Separate the input comparison from the source of truth. A successful export
that differs from an omitted input tag may represent legitimate expansion.
Only a matching independent reference can establish the corresponding rule.
Do not freeze the old release's refusals or infer defaults from the tool.

Each existing File case starts in a fresh database. Re-export after refusal
to detect any change, including a change outside the target object. This checks
the exported configuration, not physical storage or subsequent application.
