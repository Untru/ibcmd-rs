# Design

The current pure source compiler checks every axis before it dispatches on the source payload. Consequently, a BSL module with otherwise supported content is rejected because its owner XML reports dialect 2.17. A BSL module and a metadata XML body do not necessarily have the same dialect-dependent storage rules; demonstrate that separately for each supported module representation and platform profile before admitting an older dialect.

Start with a clean-room 2.17 coverage variant, prove the failure on the real compiler route and include the variant in the combined configuration. Compare complete packed module bodies and extracted source against independent platform-evidenced examples, including module info, encodings and binary containers. Keep target platform, storage profile, compatibility and revision checks intact. Do not permit unknown XML dialects, unmeasured metadata bodies or command interfaces merely because module text can be compiled.

The application case also has an older-dialect command interface whose writer refuses a base-free body. Resolve that as a distinct evidenced capability; a passing module test alone does not make the complete extension buildable.
