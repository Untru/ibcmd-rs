# Design

The server build determines the platform protocol and available operations.
The minimum platform stays at 8.3.27. The number inside configinfo describes
the extension. It must round-trip even when absent from the platform profiles.
A numeric mode cannot establish support for a new header or platform build.

The 216/217 codecs already preserve the number independently of the feature
list. Reuse them and keep the check against silent compatibility changes
during restructuring. Use explicit XML profiles when available.
