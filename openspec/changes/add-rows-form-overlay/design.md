# Design

Use the managed form patcher shared with CF overlay. Compare inflated bytes
before publication so an unchanged body retains its original DEFLATE encoding.
A rebuild from XML cannot preserve unrepresented service fields. Creating an
intermediate container would require unrelated configuration records.

Accept one UUID-based form body and a single packed part. A multi-part input,
unsupported stream or invalid source must fail before publication. Require a
fresh directory to prevent mixing a replacement with stale parts. A replacement
is a delta, not a complete Config snapshot. Updating versions and applying it
to a database are outside the command.
