## Why

Ordinary CF bootstrap rejects complete XML trees above 1 GiB or individual binary resources above 32 MiB before compilation. A tree with 132,494 files also exceeds the default inventory count.

## What Changes

- Allow explicit byte and count budgets for ordinary configuration XML intake.
- Identify the path, observed bytes and active byte limit on refusal.
- Release the validated tree before starting compilation.

## Impact

Only ordinary configuration bootstrap accepts these options. Existing limits remain the defaults. Compilation, storage and publication limits remain independent.
