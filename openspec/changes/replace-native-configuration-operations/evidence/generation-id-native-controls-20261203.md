# Generation identity: native File controls (#817)

Exact 8.3.27.2214 and 8.5.1.1529 native controls use the generated standalone
external-source descriptor (no external connection). The empty created
databases return forty zero digits; a first staged configuration and its
applied state return the same nonzero identity. A later selected synonym edit
proves the command returns the effective staged configuration generation,
not the previous stored `Config` generation. After publication the effective
value is unchanged.

Six retained-generation observations (before, staged, applied on both builds)
have raw stdout, stderr, source image hashes and independently decoded
generation identities in the receipt with SHA-256
`faaea5f748fe269ce5a8b2b961da3af33dc0e28589cbaa4f709438e3b6cb35a0`.
All read-only queries retain the exact source-file SHA-256. Windows native
stdout consists of 40 lowercase ASCII hexadecimal characters (the
little-endian UUID bytes, then eight zero digits) followed by LF/CRLF;
stderr is empty. No user database or external service is involved.

Earlier candidate `e7416a697` refuses the command (exit 1). The implementation
reuses the effective published configuration reader, parses the complete
versions record and never creates a temporary CF/XML tree. The generated
File regression cross-checks its output against the actual stored versions
and asserts unchanged database bytes. Scope is the main local configuration;
extension and remote/user-authenticated variants remain separate acceptance
work. Live SQL and integrated candidate evidence must be recorded separately.
