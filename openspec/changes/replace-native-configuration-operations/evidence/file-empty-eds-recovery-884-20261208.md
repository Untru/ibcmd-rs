# Bounded File recovery of the empty external-source registry

The retained true status-200 captures on 8.3.27.2214 and 8.5.1.1529
contain one prospective EDB owner, the canonical owner vector and the
prospective mobile record. In each capture the packed owner is exactly the
18-byte empty value from #939. The 37-byte vector matches the canonical
owner and staged-generation spelling in the temporary owner name. The three
records have a single part, zero flags and equal initial File clocks. These
facts were checked using the existing read-only capture receipts. The
status-200 input image hashes are `6552248e50550e25e97a4a4e1f9b61aecc6334c33736427033bb4fb5dbf5503a`
and `9b8198b7b2b373965177a8b8895ab2d12d0cc1da0e69ecc9106e6ea03e4a2c96`.

The compact historical status-100 Catalog/Document/EDS controls are a
different cohort. Both prospective owner values are 272 packed bytes. A
bounded read already exceeded the complete 22-byte logical empty owner
value. The two independent captures and their schema/identity contracts
remain immutable. See the evidence in `784f29a01` and the #939 empty EDS
publication controls.

The new regression uses the three-file public empty EDS fixture for each
profile. It independently applies the staged configuration in a small
disposable File donor. The interrupted test image contains the exact
physical Config copies, prospective Files state and the complete empty
pending relation derived from that donor. The measured structure of the
prospective rows binds the temporary owner name to the held stage.

On base `29399bb57d406e3c00a6ea7fd4dc3d2afffc1487` the regression fails at
the existing `unrepresented pending Files service EDB_…NEW` refusal. On
the repaired implementation it verifies one guarded NG removal, unchanged
Config, ConfigSave, Files, Params and DBSchema, and the complete previous
image in the rollback backup. Repeat repair is a byte-identical no-op.
Subsequent own apply recreates the donor's schema and both registry values
with an empty indexed parameter table. A repeated apply and repair leave
the resulting bytes unchanged.

On both profiles the physical case refuses changed owner or vector bytes,
an incorrect generation, foreign or extra owners, a missing vector,
changed clocks, a case alias and actual populated parameter rows. Each
refusal preserves the complete image and existing backup. A malformed
vector in the idle projection also refuses own apply, preserving that
preimage. These are generated File transitions executed by the real
File repair and apply entry points. The large mixed and compact historical
captures remain separate controls for the bounded admission.
