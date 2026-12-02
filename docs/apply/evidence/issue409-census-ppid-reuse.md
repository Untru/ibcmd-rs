# Reused Windows parent PID in the managed census

The F8 ONLINE trial on Windows reached the administration mutation challenge
before the controller reported “census observer is not a separate complete
original collector”. The original lifetime remains resident. No publication
was requested. SQL Server 16.0.1000.6 still showed 11 Config rows, four
ConfigSave rows and zero dynamic aliases in the private trial database.

A separate control on the same host started 32 short-lived parents, each with
one longer-lived child. After closing the original parent handles, the
controller allocated suspended cmd.exe processes one at a time. The 31st
allocation reused PID 36992. One fresh Win32_Process snapshot showed the
following identities at the same time.

| Image | PID | Reported PPID | CIM creation time as FILETIME |
| --- | ---: | ---: | ---: |
| PING.EXE | 35372 | 36992 | 134406802069392090 |
| New cmd.exe | 36992 | 6604 | 134406802140011160 |

The new process was born 70,619,061 ticks after the end of the child's
ten-tick CIM creation interval. Both records belong to the separate
controlled experiment. All its process handles were released after
termination. The original managed runtime and its exclusive journal were
left in place. The control demonstrates that the observer can inherit a
numeric PID still stored as the parent of an unrelated older process.
The exact predicate that caused the earlier retained trial remains unknown.

The guard now rejects an opaque foreign row with the observer's PPID unless
the entire known child birth interval precedes the observer's earliest birth.
Unknown, zero, overflowing, overlapping and later times, a duplicate PID, an
owned ancestry edge and a selected observer listener still refuse the census.

## Reuse of the managed agent PID

The public 8.3.27.2342 ONLINE drift control on `b3ca5617` stopped at
`agent_spawn_intent` on 2026-12-02. CIM reported `ragent.exe` PID 25680
created at 17:52:16 Moscow time. Two unrelated service processes still
recorded 25680 as their parent and had been created at 15:48:17 and
15:48:20 on 2026-12-01. The independent before/after SQL snapshots matched
all five tables and found no rollback witness.

The Rust ancestry verifier now follows the same creation-time ordering
as the collector. A foreign record can retain a reused numeric PPID
when its entire creation interval predates the new parent. Incomplete
and overlapping intervals still refuse, and an older record claimed as
an owned descendant cannot acquire authority through that PPID.
