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
work.

On sealed integrated candidate
`bdff3959ecef34994f5d843e1bc6e8e460800e33` (debug build, dirty=false, binary
SHA-256 `5eadbaf16559f641772271e3446b666543228fae064cfa047304f7b3717db0ca`),
all twelve compact external-source cycles (two exact profiles, three
backends, XML and own save/load CF) completed. Each independently decoded
the generation from raw stored rows at creation, staging, application and
repeat, and compared the actual candidate CLI stdout byte-for-byte against
the native wire contract. All 48 queries passed, with a nil created generation,
staged identity matching apply and repeat, and unchanged repeat state.
All disposable SQL databases were dropped. Immutable run index SHA-256:
`1eaf650a5eb9ec4885af2338b86142801f3898e99e3fb08f2505d54b9e5b299e`.

Independent review found a negative case: a syntactically valid versions
record listed a non-nil row that did not physically exist. The permanent
regression observed the prior command incorrectly returning a generation;
the corrected read validates the full effective physical inventory before
reporting the identity. Incomplete non-effective stages follow the ordinary
export fallback; an inconsistent selected inventory is not accepted.

The corrected effective-inventory and remote-selector guards are also
included in sealed integrated candidate `6d4d7fec4b20448bf06827f5ac5c33b13cee7075`;
the twelve compact routes and all 48 exact generation wire checks pass again.
Run index SHA-256 `c510501af96a77563cc44150a431d1c4f7e1ce7273ecb00f1cc72710bc572bde`.
