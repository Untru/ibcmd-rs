# Integrated common-resource publication and File locale observations

## Reviewed resource and index components

The integrated source `3d380eca879e1b60a653390cdb4503a44ad4f9ec` includes
the independently approved complete ordinary text index component and the
initial CommonPicture/text/binary CommonTemplate component, including the
corrected strict registry identity admission. The previous 378 policy file
records were preserved; only the two reviewed resource records were added.
The independent index report SHA-256 is
`436761333df622cb2e85fa0846012683b9ce2c340407a82e37730f84f4389b07`;
independent correction review SHA-256 is
`d3fba778da3a12acf2ee971712bf821209ae7e46cd8202348b8cba0014ae8adb`.
The latter closes the original malformed-name and language-domain findings.

`cargo xtask check` passed 24 steps on this exact integrated source,
including the root integration suite and affected crate tests. Its clean
DEV candidate has embedded commit `3d380eca8`, SHA-256
`54498d859a8576d62a07d2fefb5264b8dbeac408b0f8b1b33fd0b8d58cc1b826`,
built with no default features and no platform-oracle feature. This is
an affected-check checkpoint, not the final CI gate.

The same candidate applied independent saved native mixed resource stages
on 8.3.27.2214 and 8.5.1.1150. Both exactly match native promoted CONFIG,
full raw DBSchema, DBNames and all sixteen inflated SI records (32/32).
The original File snapshot and the exact preimage backup are preserved.
The 27 repeat also left the file and backup unchanged. Candidate PATH was
empty; the retained-lifetime observer for the first run observed no native
or Java processes. Polling is limited to observed process lifetimes.

**The complete resource cycle is not yet accepted.** The XML export on
each profile has no missing or extra files but three unequal form files:
the form's empty default `AutoCommandBar` is absent in the own export.
The independently generated native root records contain no explicitly
stored command bar; native XML supplies the empty default. The 27 run also
reproduced a separate initial-create refusal for `en_US_POSIX`. Retained
27 candidate receipt SHA-256
`202499a620f01f76ed3a863cf28e559ee6c2ec30314cc4c3c1cf405cd4c32d6f`;
85 saved-stage receipt SHA-256
`23ff7162d4dca5cfac2614535da3b6af13d5b729d8114222af1421e8115c0a1f`.
The empty-form mismatch must enter Coverage before decoder changes are
accepted; no baseline has been refreshed to hide it.

## File POSIX locale

Actual own 27/85 `create --db-path=... --locale=en_US_POSIX` on new,
disposable File targets refused before creating anything, although native
POSIX bases are a measured supported File index profile. The existing
English physical seed has root locale `en_US_POSIX`. The explicit POSIX
option now selects that seed and produces a matching `Params.locale.inf`.
It is not mapped to a SQL locale whose storage has not been measured.

The permanent new test was red on the previous implementation for the real
locale refusal (log SHA-256
`98de5777eb33ea7635ce667f0ba01bfb856a0a78cdd228ec9319a8de48dc9bdd`).
On the corrected source all four `infobase_create::tests::` passed,
including both profile POSIX File creations, matching physical/service
locale, native index readback, existing Russian creation and the unchanged
SQL selection/refusal boundary (log SHA-256
`45b7fe9fd7476e3886b3125aae180fbc918693efdc05433afa3c09fa8918f1e5`).
An integrated labelled candidate cycle is still required.

An additional discrepancy is **open**, not considered parity: existing
File `create --locale=en_US` writes an `en_US` service record onto a seed
whose physical root locale is really `en_US_POSIX`, on both profiles.
Independent native `en_US` File creation actually uses physical `en_US`.
The complete initial PARAMS/FILES key bytes of the native English bases
match the measured Russian Latin/ASCII weights for this initial cohort,
and do not match the current POSIX seed. The immutable locale census
SHA-256 is `08bbf00ed64c5164078811b55b5b7a25e7fbe2d617d63a10236dc4ec74c181a4`,
and raw physical readback SHA-256
`991fe71e40a0449d970a5fedf16cb7b20f615a131e06a20428efacada04cc6cf`.
Do not infer complete English/Unicode collation or relabel the POSIX
seed. Exact physical English initialization and its index codec require
measured implementation and candidate tests.
