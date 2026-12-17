## ADDED Requirements

### Requirement: Explicit configuration XML intake budgets

Ordinary configuration XML bootstrap SHALL honor explicit file and total byte budgets and file and directory counts within the existing hard inventory limits. Omitted values SHALL keep their existing defaults.

#### Scenario: An admitted tree crosses a default byte limit

- **WHEN** a supported tree exceeds a default byte limit but fits all selected budgets
- **THEN** bootstrap validates the tree and compiles it with unchanged storage limits

#### Scenario: A file exceeds a selected byte limit

- **WHEN** an input file crosses the selected individual or cumulative byte limit
- **THEN** bootstrap identifies the relative path, observed byte count and effective limit without publishing a file

#### Scenario: Unsupported route or invalid budget

- **WHEN** overrides are supplied outside ordinary configuration XML bootstrap or exceed a hard limit
- **THEN** the command refuses the request before publication
