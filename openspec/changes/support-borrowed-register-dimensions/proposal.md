# Adopt information registers with checked dimensions in SQL extensions

## Why

In #1116 an EDT extension borrows an existing information register and its
dimension. Compilation restores missing generated types, but the SQL planner
has no classification for the new register.

## What changes

Recognize an adoption with unchanged borrowed dimensions. Check the owner,
dimensions and controlled values against the active main configuration before
planning publication. Preserve the existing safeguards for physical changes.
