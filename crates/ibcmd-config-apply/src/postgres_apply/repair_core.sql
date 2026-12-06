-- A normalized, data-free census of retained core physical definitions.
-- OIDs, owners, ACLs and relfilenodes are bound separately in the live
-- transaction; they are not portable between independently created databases.
SELECT c.relname::text, jsonb_build_object(
    'kind', c.relkind, 'persistence', c.relpersistence, 'access', am.amname,
    'tablespace', (SELECT spcname FROM pg_tablespace WHERE oid=c.reltablespace),
    'options', c.reloptions, 'replica_identity', c.relreplident,
    'row_security', c.relrowsecurity, 'force_row_security', c.relforcerowsecurity,
    'partition', c.relispartition, 'typed_table', c.reloftype<>0,
    'columns', (SELECT coalesce(jsonb_agg(jsonb_build_object(
        'number', a.attnum, 'name', a.attname, 'dropped', a.attisdropped,
        'type_schema', tn.nspname, 'type', t.typname, 'modifier', a.atttypmod,
        'dimensions',a.attndims,'not_null',a.attnotnull,
        'default',pg_get_expr(d.adbin,d.adrelid), 'storage',a.attstorage,
        'compression',a.attcompression,'identity',a.attidentity,'generated',a.attgenerated,
        'collation_schema', cn.nspname, 'collation', co.collname,
        'statistics',a.attstattarget,'options',a.attoptions,'fdw_options',a.attfdwoptions,
        'missing',a.atthasmissing,'local',a.attislocal,'inheritance',a.attinhcount
    ) ORDER BY a.attnum),'[]'::jsonb) FROM pg_attribute a
    LEFT JOIN pg_type t ON t.oid=a.atttypid LEFT JOIN pg_namespace tn ON tn.oid=t.typnamespace
    LEFT JOIN pg_collation co ON co.oid=a.attcollation LEFT JOIN pg_namespace cn ON cn.oid=co.collnamespace
    LEFT JOIN pg_attrdef d ON d.adrelid=a.attrelid AND d.adnum=a.attnum
    WHERE a.attrelid=c.oid AND a.attnum>0),
    'indexes', (SELECT coalesce(jsonb_agg(jsonb_build_object(
        'name',i.relname,'definition',pg_get_indexdef(i.oid),'access',ia.amname,
        'persistence',i.relpersistence,'options',i.reloptions,
        'tablespace',(SELECT spcname FROM pg_tablespace WHERE oid=i.reltablespace),
        'valid',ix.indisvalid,'ready',ix.indisready,'live',ix.indislive,
        'primary',ix.indisprimary,'unique',ix.indisunique,'clustered',ix.indisclustered,
        'exclusion',ix.indisexclusion,'immediate',ix.indimmediate,
        'replica_identity',ix.indisreplident,'typed',i.reltype<>0,
        'columns',(SELECT coalesce(jsonb_agg(jsonb_build_object(
            'number',a.attnum,'name',a.attname,'type_schema',tn.nspname,
            'type',t.typname,'modifier',a.atttypmod,'storage',a.attstorage,
            'compression',a.attcompression,'options',a.attoptions
        ) ORDER BY a.attnum),'[]'::jsonb) FROM pg_attribute a
        LEFT JOIN pg_type t ON t.oid=a.atttypid LEFT JOIN pg_namespace tn ON tn.oid=t.typnamespace
        WHERE a.attrelid=i.oid AND a.attnum>0)
    ) ORDER BY i.relname),'[]'::jsonb) FROM pg_index ix JOIN pg_class i ON i.oid=ix.indexrelid
    JOIN pg_am ia ON ia.oid=i.relam WHERE ix.indrelid=c.oid),
    'constraints',(SELECT coalesce(jsonb_agg(jsonb_build_object(
        'name',k.conname,'kind',k.contype,'definition',pg_get_constraintdef(k.oid),
        'validated',k.convalidated,'deferred',k.condeferred,'deferrable',k.condeferrable,
        'local',k.conislocal,'inheritance',k.coninhcount,'noinherit',k.connoinherit
    ) ORDER BY k.conname),'[]'::jsonb) FROM pg_constraint k WHERE k.conrelid=c.oid),
    'incoming_foreign_keys',(SELECT count(*) FROM pg_constraint k WHERE k.confrelid=c.oid),
    'triggers',(SELECT count(*) FROM pg_trigger t WHERE t.tgrelid=c.oid),
    'rules',(SELECT count(*) FROM pg_rewrite r WHERE r.ev_class=c.oid),
    'policies',(SELECT count(*) FROM pg_policy p WHERE p.polrelid=c.oid),
    'inheritance',(SELECT count(*) FROM pg_inherits i WHERE i.inhrelid=c.oid OR i.inhparent=c.oid),
    'publications',(SELECT count(*) FROM pg_publication_rel p WHERE p.prrelid=c.oid),
    'statistics',(SELECT count(*) FROM pg_statistic_ext s WHERE s.stxrelid=c.oid),
    'toast_options',(SELECT t.reloptions FROM pg_class t WHERE t.oid=c.reltoastrelid)
)::text
FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace JOIN pg_am am ON am.oid=c.relam
WHERE n.nspname='public' AND c.relkind='r'
ORDER BY c.relname::text COLLATE "C"
