# Exact File en_US physical storage and native key evidence

The prior own `create --locale=en_US` selected `empty.1CD.gz`, whose root
is physically `en_US_POSIX`, while writing `Params.locale.inf` as en_US.
The new public empty fixture is a native en_US 8.5.1.1529 database. Both
native 27/85 en_US empty stores have 70 identical table definitions, 8192
byte pages and no application/user rows. Only empty configuration service
storage exists. The new seed is selected solely for en_US, leaving POSIX,
Russian and SQL locale selection unchanged.

Independent native-only create, CF load, apply and repeat succeeded for the
complete pinned public Coverage configuration on both 8.3.27.2214 and
8.5.1.1529, yielding eight immutable storage observations. The complete
20,486 raw CONFIG/CONFIGSAVE/PARAMS/FILES key entries agree with the native
non-POSIX Latin weight algorithm, including `-._/{}` and secondary runs.
The native full-reference manifest SHA-256 is
`1fdebd8e9fd85b4b6901da034c5c03a82b0e6bfcea974ca131f33ba55f6c7869`;
the raw index replay receipt SHA-256 is
`a8cf334f5c9f88cf6677746c1adf4bd65cbcfc0237fb1d1b5c547c2a4bdb80b1`.

The shared supported alphabet was checked separately on **actual native
restructured indexes**, not assumed from the service names. Two owned copies
of the full public en_US native Coverage had 68 synthetic unique records
per profile prepared by the own writer, with every A-Z/a-z/0-9/-._/{} member
present in both Code and Description values. Native import/apply widened the
Code from 9 to 14 and Description from 25 to 30, independently recreating
their physical index widths. The post-native File reader verified both full
value sets, the distinct physical widths and all four indexes (272 raw
record/key entries per profile, 544 total) plus all configuration/service
indexes. No input oracle was modified. Preparation SHA-256
`ed5f9b87295f80f38845733de8c039dc74c18c98ed559ce590931f613c3200b2`;
native result SHA-256
`b307a3b84070ff7f10f8c9c0a9316d622b00ca8021cce591b94ac19210acfcce`.
The seeding step is ordinary synthetic fixture preparation, not native
candidate acceptance or evidence that a self-generated index is native.

| Evidence | Result | SHA-256 |
| --- | --- | --- |
| Native empty fixture compressed, gzip -9 -n | New 20,752 byte public seed | `0cc1cc9d04e9302d390b9357f6001874b75d0af8ace2a625c20c954f868e457c` |
| Permanent `native_files_read_and_every_index_matches_its_records` (previous implementation) | RED: the measured English root was refused | `52e2ef297dc384110dd11fd7ad26689197dc127abbe86761c4787967c7e11aa6` |
| `cargo test --locked -j1 -p ibcmd-filedb` on corrected code | 75 passed | `8a994f9d90f035cc48dd70bc9619e9aa7d88abe3f9deb4a65e84f4035b2144e8` |

Root library compile (`cargo check --locked -j1 -p ibcmd-rs --lib
--no-default-features`) passed, with existing warnings outside the changed
source, log SHA-256
`836ab49b0f1394bda49b66531393a6afcbb0fcd7ab161b8d5c5bd0910bcca3d0`.
FileDB all-target clippy with `-D warnings` passed (SHA-256
`7af46643dceb72ec2ee589bdabde33640d9c4fe574a64ab0df519f8caf416c4b`).
The tracked EDT corpus guard, physical-adapter policy and strict OpenSpec
all passed; the existing policy baseline is unchanged.

The complete measured ASCII range is implemented under the distinct English
locale identity. Broader application Unicode keys and other locales still
need measured codec support; no invented weights or arbitrary caps are added.
The root creator's new two-profile behavioral test and fully labelled public
CLI cycle still need execution in the integrated build, together with the
remaining #817 components; task 7a remains open until then.
