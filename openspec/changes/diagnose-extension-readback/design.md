# Readback failures

Only a failed comparison triggers diagnostics. Walk the two XML event
streams in order, skipping indentation and normalizing empty elements.
Expose element names and occurrence indices, difference class and zero-based
source byte positions. Never interpolate scalar values, attribute values, raw
snippets or parser errors. Use byte positions for non-XML or lexical changes
and name missing files explicitly. An XML offset identifies the opening tag of
the source element or containing parent, including any UTF-8 BOM. A diagnostic cannot admit
a rejected file or publish a partial plan.

## Evidence

On 2026-12-12 the initial diagnostics on the complete source trees
reported 51 of 51 refused files on 8.3.27.2214 and 34 of 34 on
8.5.1.1150. Both CAS table counts and checksums were unchanged.
The original 59-file case is covered for enumeration by a regression
test. The live input and compiler are not pinned to the original report.
