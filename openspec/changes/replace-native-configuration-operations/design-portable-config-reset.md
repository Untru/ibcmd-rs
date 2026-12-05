# Local main configuration reset

Native File controls on the two supported profiles (applied with a later
stage, first stage with an empty CONFIG, and already empty CONFIGSAVE)
discard CONFIGSAVE only. Complete retained service rows and application
inventory are unchanged, including on a repeat; native rewrites some file
bookkeeping pages even with no stage. The own executor can avoid that
unnecessary replacement. This route neither publishes metadata nor repairs
an interrupted application.

Reuse the File writer's descriptor-bound verified table replacement; it
proves exclusive page ownership before renaming the verified copy and
keeps a preimage backup. Use the PostgreSQL transaction and SQL Server's
dedicated precommit transaction observation: lock Config and ConfigSave,
validate the stage inventory with the existing complete versions codec, and
verify zero staged rows before committing. Refuse unexpected SQL relation
side effects (triggers/cascading references), unfinished operations and
unsupported routes. No source compilation, native runtime, CF conversion,
schema restructuring, Params or Files updates are involved.
