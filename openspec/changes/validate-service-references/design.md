# Design
A row retains identifiers through binary encoding. XML and EDT projections
translate names at the boundary. Resolving names during the first pass would
require another parse for forward references. Batch diagnostics use the
original row and field order. Filter before reporting so a broken unrelated
dependency cannot block a partial export. System pictures use existing rules.
