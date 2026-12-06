# Resolve adopted-form base context

An adopted catalogue may omit uncontrolled properties even though a borrowed form binds its standard fields. Interpreting the extension's placeholder values as actual catalogue properties can turn a valid binding into a physical marker on export. Preserve the effective declarations of the extended configuration when decoding forms, while honoring explicitly controlled extension properties and refusing ambiguous identities.

The change affects extension exports and the round-trip checks used before staging. It must not modify the main configuration or infer type identities by name.
