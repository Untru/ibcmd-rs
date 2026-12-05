# Design

The typed metadata registry identifies the role and owner of each physical body.
For nested forms and templates, admission checks the active parent's collection,
the child's descriptor, and the active and staged body codecs. The same rules
apply to any pending aliases retained for an old generation.

Use the shared staging and publication budget for all three main-configuration
modes. Measure a real stage above the original row limit before admitting it.
Keep the byte, row-size, and graph limits independent because the row count alone
cannot bound the cost of loading or decoding metadata.

Source and staging evidence comes from disposable copies of the same native
baseline. Compare old and new client observations, the staged and published row
sets, and the exported source. A property change, a structural change, an
ambiguous owner, an unknown layout, or a stale preimage fails before publication.

WORKER shares the alias and marker transaction used by ONLINE. The ordinary
bodies remain available to already-connected clients while the new generation
becomes available to fresh clients. The authenticated worker handoff and
owned shutdown continue to operate on the original lifetime. Observe the
retained cohort through the handoff and overlap it with a fresh cohort
before shutdown.

Direct staged ONLINE, LIVE, and WORKER publication uses the same typed
admission as dynamic apply. It reads through the built-in SQL client and
binds the staged and active rows, retained aliases, and owner dependencies
to the publishing transaction. A removal list or a Params service overlay
needs the separate native-parity apply path.

The measured native graphical-scheme update changes the grid increments.
The active and staged item records must remain byte-identical.
