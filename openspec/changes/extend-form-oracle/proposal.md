# Extend the managed form oracle

## Why

The first matrix for #1622 leaves gaps in class and interface coverage.
A single control cannot establish where a shared property works.

## What changes

Add an independent Python planner, native measurement runner, evidence
builder and replay check. Keep the published matrix immutable.
