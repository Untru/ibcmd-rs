# Decisions

Limit the extension to ordinary configuration XML bootstrap. Admit only an
`Ext/Template.bin` belonging to a BinaryData or AddIn template. Preserve the
32 MiB per-file default and the 256 MiB ceiling for other inputs. Bound the
override by the existing 32 GiB inventory ceiling and charge each file once
to the selected total.

Keep large bodies out of the in-memory source tree and storage image. Retain
the usual path, owner and UUID checks. Bind each body to its descriptor and
include its row in `versions`. Encode the existing native Base64 framing in
chunks and use the length-delimited CF writers and atomic publication checks.
Verify the reopened packed bytes and complete DEFLATE stream.

## Alternatives and risks

Raising the shared reader ceiling alone would let the reader, compiler and
archive verifier each allocate a buffer proportional to the template size.
Reject changed lengths and budget overruns before publication. Compression,
container address and storage limits remain independent of input budgets.
Vendor support files require separate owner validation and are outside this
template change.
