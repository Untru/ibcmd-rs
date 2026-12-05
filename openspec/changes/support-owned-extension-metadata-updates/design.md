# Plan dependency and storage changes before staging

Use descriptor identities and generated type identifiers from both metadata images. Resolve external members using the active main-configuration context. The symbolic name and external type identifier must denote one member. A type alias must retain its own generated type and value identifiers.

Trace dependent metadata by identity across the main configuration and the installed extensions. A catalogue object used as a subscription source has a different role from a catalogue reference stored in a register. Verify the subscription separately and measure the stored reference's effective type, physical layout and data routing.

For newly adopted metadata, compare the extension descriptor with the effective base descriptor. Use the base identity and existing storage mapping for inherited fields. Derive schema and service changes for fields or tables introduced by the extension. Capture separate controls for adoption alone, additional fields, and combinations with new owned objects.

Validate relevant records again inside the publication transaction. Keep a compact, reproducible report of the prior and resulting logical mapping, the physical tables, and the runtime reads and writes.
