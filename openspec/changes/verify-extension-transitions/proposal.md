# Verify extension transitions against pinned inputs

## Why
#1064 and #1067 exposed differences between rebuilding an image and updating an installed extension. A fixture can exercise a property without covering its alternative values or SQL effects.

## What changes
- Exercise generated before/after pairs against both XML editions on the required offline lane.
- Compare the pinned EDT/Designer property inventory with the public XML corpus. Keep missing cases visible and guard against lost examples.
- Keep physical schema evidence distinct from source observations and converter round trips.
