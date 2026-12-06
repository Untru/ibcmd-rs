# Design

Use the main configuration's indexed generated types and object UUIDs as a separate reference lookup, not as an additional roster of extension descriptors. Extension-owned and adopted identifiers take precedence. The CFE's descriptor type pattern retains its stored UUID form where native export does; only reference values can use the whole-configuration symbol. A matching base is chosen by the operator, not inferred from nearby directories. Reject the option for non-extension images and for incremental/indexed exports until their index also identifies the base context.

The compiler never invents UUIDs for absent symbolic references. Export uses the same base-reference interface as SQL extension export. The source parser resolves QName-valued `Type` and `TypeSet` elements using the nearest namespace declaration while preserving the source spelling.
