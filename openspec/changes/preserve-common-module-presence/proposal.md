# Preserve CommonModule.ClientOrdinaryApplication input presence

## Why

In #1471 Designer XML can distinguish a missing flag from an explicit reset
to false. Reading EDT currently loses that distinction before a consumer can
inspect it. A saved CF contains the effective bit, without the input history.

## What changes

Keep the ordinary module flag sparse at the EDT read boundary, as in XML.
Exercise creation, replacement and selected imports with both Server values.
Keep the existing storage and output policies pending independent evidence
for each operation. Refs #1437.
