## Decisions

Carry the empty collection proof from the parsed, digest-bound configuration descriptor. Require byte-identical module descriptor data and the existing five-row checks. Check physical absence using a privileged SQL identity and repeat the catalog checks in the publication transaction. A partial schema, hidden metadata or a module-only import without its descriptor must not authorize this path.

## Limits

The additional route requires sysadmin visibility. It does not repair registration data or generate missing UI caches. Use isolated synthetic configurations and measure overlapping client sessions.
