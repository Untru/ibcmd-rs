# First File publication of an empty ExchangePlan

Recover the smallest File case from archive commit `4226a38d7` and its
descriptor framing guards `dfee0f019`, `0082e9713` and `7d439c203`. The
`one-empty` controls on 8.3.27.2214 and 8.5.1.1529 contain one ordinary
ExchangePlan with no owned fields, sections or registered objects. The
first publication allocates one Node relation, with four indexes and
one current-node record. The controls also contain styles and other
unrelated metadata. The repeatable exercise projects the same Language
and ExchangePlan XML before staging it with `ibcmd-rs`. It compares the
owner's schema, row and service records to the unmodified archive.

Use the existing typed bootstrap, generated name allocation, publication
transaction and preimage backup. Tie the row's fresh reference to the
publication generation and declared ThisNode identity. Use the File
record generation and local publication clock for the rowversion and
LastUpdate fields. Confirm exact descriptor ownership, content framing,
service rows and the measured physical definition before publication.
The measured field shape has a variable 9-character code and a
25-character description.

The SQL Server and PostgreSQL archive replays cover separate controls
with owned fields and registration content. SQL Server allocates a
server rowversion and PostgreSQL binds generation and clock to its typed
postimage. Exercise their current own staging and publication paths on
each profile before transferring those routes. Interrupted first
generation repair and post-commit recovery have separate acceptance
criteria.
