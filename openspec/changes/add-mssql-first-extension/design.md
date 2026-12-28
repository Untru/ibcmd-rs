# Design

Separate candidate admission from activation. A complete, verified source
image and a settled empty registry are necessary before staging. Reject
unclassified identity descriptors, competing registrations, partial images
and unsupported schema transitions before modifying the registry. Keep the
existing extension update path separate. A preflight success does not imply
that a new session has observed an active extension.
