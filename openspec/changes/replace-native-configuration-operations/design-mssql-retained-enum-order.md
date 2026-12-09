# Retained enumeration order on SQL Server

The measured ordinary route accepts an isolated order change of one retained enumeration on 8.3.27.2214 and 8.5.1.1529. It uses the shared Registry and XDTO projection and the ordinal model also used by PostgreSQL. Metadata comparison selects the route. The held configuration snapshot must independently prove the same permutation.

The SQL Server executor binds the existing generated table identity. Before changing ordinals, the transaction takes the table lock and checks its layout, storage behavior and complete typed row set. Each update matches the identity and previous ordinal. Afterward the executor verifies the full typed row set. It promotes the staged configuration and updates the affected service rows under the same transaction as the ordinal updates. The transaction verifies the complete configuration postimage before commit.

The recovery artifact preserves the prior ordinal rows and the changed configuration and service rows. Recovery after a committed permutation requires the caller's SQL backup. A sealed own inverse is a separate change.
