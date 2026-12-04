# Design

The planner resolves the adopted defined type against the active main configuration and all relevant extensions. It identifies each dependent stored field and resolves the complete old and new type sets before it chooses a storage plan. A reference addition is admissible only for an evidenced platform version and storage layout. Any unknown dependency, removed or changed member, unsupported data conversion, or ambiguous type identity rejects the transition.

For accepted transitions, the planner accounts for every affected schema, name mapping, type-set and derived cache, preserving existing rows and type identities. Publication remains transactional and guarded by the existing optimistic predicates. Analysis and all refusal paths precede staging and publication.

Establish behavior from existing provenance-tracked platform evidence and controlled disposable database tests. The present task forbids native platform tools for source import and export, so no such operation may be used for this validation. If existing evidence does not establish a transition, retain the refusal until sufficient permitted evidence exists.
