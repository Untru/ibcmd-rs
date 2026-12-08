# Direct existing Catalog reference on File

## Context

The File Catalog writer admits the measured bounded string addition. The
common schema builder already knows the format of a direct configuration
reference. Archived #821 changes `10ea581714a` and `b0137971e` verify the
retained and added metadata, physical reference columns, zero defaults,
repeats and backup behavior.

## Design

Start with one self or cross-reference to another retained ordinary Catalog
and one added attribute. Bind the declared reference type and target to
held NamesTables, configuration descriptors before and after the stage,
DBNames and the physical inventory. Use the common typed schema plan and
XDTO generator once that binding agrees. Preserve the exact File allocation
profile and use the existing held File replacement with a binary reference
field and its empty value.
