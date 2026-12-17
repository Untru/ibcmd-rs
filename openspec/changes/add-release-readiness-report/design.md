# Decisions

Keep expected rows separate from measurements. A release owner supplies the candidate revision, fixture revision, scenario IDs and expected effects. A receipt groups results for one revision pair. These identities are operator assertions that must be checked against the linked evidence. An old build is a control only.

The existing round-trip JSON has no revision or database identifiers. Reference it from a receipt, verify its digest and accept it only for one aggregate offline row. Require complete counts for both routes. A database row always needs its own result. Never infer successful application from equivalent XML.

Count each applicable ID once. Do not pick the last retry because that would hide intermittent failures. Show contradictory outcomes as an error. Document equivalences, expected refusals and exclusions. The owner defines exclusions in the checklist, outside the measured denominator.

Use Python's standard library and Markdown on stdout, like the adjacent coverage tooling. No persistent database or automatic workflow changes. Only share sanitized inputs and evidence links.
