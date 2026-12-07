# File configuration-index common secondary runs

The existing public native `extensions-8327` applied/staged/mixed fixtures
contain FILES names of 56/60/62 characters and namespaced CAS names of 48/74/76
characters. The former 43-character sampling limit refused a write session
before extension-adoption facts could be read. The permanent complete-index
test was observed red at that exact refusal.

Raw native index observations give secondary weights `3c`, `40`, `42` for
56/60/62, and `450e`/`4510` for 74/76. The continuation follows the ICU 4.6
[common-secondary compression rule](https://github.com/unicode-org/icu/blob/icu-release-4-6/source/i18n/ucol.cpp#L5180)
and its [constants](https://github.com/unicode-org/icu/blob/icu-release-4-6/source/i18n/ucol_imp.h#L638):
consume runs of 64 with continuation byte 0x45, then encode the remainder
from common weight 0x05. No ICU or platform runtime dependency is added.

The writer now uses the actual FILENAME NVC(128) capacity rather than the
sampling limit, and refuses a key that exceeds its physical 392-byte field.
It never truncates a generated key. Existing character/collation admission
is unchanged; this does not claim complete Unicode collation support.

All 69 package tests pass: 37 unit, nine general-record, 16 native-file and
seven Windows snapshot tests, plus all-target clippy. For each of the three
native snapshots the new test compares every complete key in all six
configuration-family indexes, including parts, with the native index.
It then rewrites FILES or CONFIGCASSAVE through the public writer, verifies
every stored row and every key in all six tables, and checks that the backup
equals the complete pre-write file. Temporary files have a Drop guard.

The boundary test covers both admitted collations, the continuation boundary,
the filename field capacity, unsupported characters and physical key overflow.
Full Unicode collation and unrepresented physical layouts remain open work;
this storage correction does not implement extension apply or close #817.

Integrated independent review of #903 with the existing ordinary-table
writer (#860) found that its composite case-insensitive string component
had assumed a fixed single secondary byte. A direct raw-key regression
failed at POSIX 65 characters (the terminating zero was lost before the
following binary component). Reuse the full shared collation segment,
including every continuation and its terminator, in both writers. The
general composite regression passes for 64/65/66/128 characters in both
measured collations, with independent expected weights and following
component; the CONFIG width/continuation regression also passes. Existing
declared physical key capacity remains enforced. No new character admission.
