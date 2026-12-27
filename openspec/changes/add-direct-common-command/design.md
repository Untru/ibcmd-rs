# CommonCommand storage and projection

The brace boundary retains group identity, picture source and parameter type
IDs. Name lookup during parsing would require a complete index and would bind
a cached name to a mutable target. XML and EDT need names, so they translate
references on input and resolve them at projection. Service cache projection
can consume the group identity as stored.

The model prepares the command before indexing, then renders it at a single
post-index boundary. A failed projection cannot publish partial XML. Separate
semantic checks across descriptors belong to #1474. Other deferred codecs
keep their existing paths. Combined inventory and byte comparisons cover
risks to the existing wire format on both supported profiles.
