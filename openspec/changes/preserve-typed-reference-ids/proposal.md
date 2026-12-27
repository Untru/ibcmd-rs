# Preserve typed reference identities

## Why
#1481 found that a constant choice parameter can publish a raw UUID pair for a value of another enum.

## What changes
Keep the stored type and value IDs through decoding. Resolve names when projecting XML and EDT and reject unbound or incompatible local references before publication.