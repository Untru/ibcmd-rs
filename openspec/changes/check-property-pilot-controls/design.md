# Design

Use the existing pilot runner and its comparison of complete file trees.
Identify each case by the existing Case fields. A count of successful calls
cannot distinguish a missing transition from a repeat of another transition.
Compare the case inventory and per-profile counts before crediting a group.
Keep the comment transition outside the historical 90 rows per build.

After an exact explicit change on a saved CF, restore just that field on
the fresh export and load it onto the CF produced by the forward change.
Compare the second export with the original tree. This checks the same
owner across both writes. Count reversals separately to preserve the
original denominators.

Check the saved CF against the XML of the pinned fixture revision. Only
the explicit controls compare a requested edit against its own readback.
A rejected or changed control fails that check even if the database was
preserved. Omitted tags, empty elements and unchanged controls remain
observations with their own evidence rules.

The opt-in command retains the report of completed measurements when a
control differs. Existing failures of reference or safety checks still abort
the experiment. It never overwrites a prior report.
