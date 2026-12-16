# Design

The platform build and the compatibility value in configinfo have separate roles.
The native SQL profile identifies the registry and publication procedure. The
manifest carries compatibility and selects header 216 or 217 via its features.
Reuse the existing codec and its root, descriptor, row and digest checks.
Do not rewrite a compatibility value to the current server version. Accepting
arbitrary integers would also authorize unknown future layouts.
