# First publication of base scheduled jobs

Port the typed scheduled-job allocation and generation from archive commit
7ad531160. Keep one planner across all three backends and use the existing
publication and recovery interfaces. Use schema-owned job table definitions
and the established V8 container writer to represent the exact default
activation stream. The first-generation record identity derives from the
sealed publication identity and the job metadata identity.

Use the held small standalone fixtures on both 8.3.27.2214 and 8.5.1.1529
to prove that the job descriptor, table name and normalised activation
bytes agree with the archive. The job planner supplies the expected values
to each backend's existing first-publication checks.

Post-commit inversion and Status 200 repair require separate ownership
and recovery checks for job rows. Track that work under #884 and keep it
open until the current recovery routes verify the exact stage and seeds.
