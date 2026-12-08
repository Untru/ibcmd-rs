# File en_US physical locale

Explicit File `--locale=en_US` writes `Params.locale.inf` as en_US.
The creator currently uses a physical en_US_POSIX seed for this request,
whose collation encodes different primary weights. See #817.

Use the retained clean-room physical en_US seed from
[1f035bfd0](https://github.com/Untru/ibcmd-rs/commit/1f035bfd0).
The independently created 8.3.27.2214 and 8.5.1.1529 empty stores have
the same 70 table definitions and page size. The same fixture serves both
profiles; service rows are initialized according to the requested profile.

Keep a separate en_US collation identity. Its measured Latin characters
and punctuation share the existing Russian-style primary weights and
the common secondary run encoding. An unrepresented character fails
before publication. The SQL creator keeps its existing collation choices.
