# Native File en_US locale, not a relabeled POSIX seed

The explicit en_US creation option previously selected the POSIX root seed
and changed only Params.locale.inf. The physical root and its collator did
not agree with native en_US creation. The independent 8.3.27.2214 and
8.5.1.1529 oracle creates, loads, applies and repeats the complete pinned
public Coverage CF at en_US. Its manifest SHA-256 is
`1fdebd8e9fd85b4b6901da034c5c03a82b0e6bfcea974ca131f33ba55f6c7869`.
The two empty databases have the same seventy physical table definitions;
both contain no application/user records. The whole raw configuration-key
census (created, stage, applied, repeat) has 20,486 keys exactly matching
the measured non-POSIX Latin/ASCII collation; receipt SHA-256
`a8cf334f5c9f88cf6677746c1adf4bd65cbcfc0237fb1d1b5c547c2a4bdb80b1`.

Select a genuine clean-room native empty en_US physical seed. Preserve
separate locale identities and use the already measured shared Latin weights
only after verifying the complete supported alphabet on native generated
indexes. Do not add or guess Unicode collation weights. PARAMS locale.inf,
the physical root, primary and secondary native keys, service rows, original
backup and native-free File create/load/apply/export/repeat must agree.
Other locales and broader Unicode application key support remain explicit
measurement tasks; SQL locale selection is not changed by this File work.
