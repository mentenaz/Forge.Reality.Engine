-- Writes a PostgreSQL database's tables, columns and foreign keys as the schema
-- JSON the viewers read. It reads only the catalogue: no rows of your data.
--
--   psql -d yourdatabase -At -f examples/schemas/export_postgres.sql -o ../my.schema.json
--
-- Keep the result outside this repository, which is public.
WITH t AS (
  SELECT c.oid,
         CASE WHEN n.nspname = 'public' THEN c.relname::text
              ELSE n.nspname || '.' || c.relname END AS name
  FROM pg_class c
  JOIN pg_namespace n ON n.oid = c.relnamespace
  WHERE c.relkind IN ('r', 'p')
    AND NOT c.relispartition
    AND n.nspname <> 'information_schema'
    AND n.nspname NOT LIKE 'pg\_%'
)
SELECT json_build_object(
  'tables', (
    SELECT coalesce(json_agg(json_build_object(
      'name', t.name,
      'columns', (
        SELECT coalesce(json_agg(json_build_object(
          'name', a.attname,
          'type', format_type(a.atttypid, a.atttypmod)) ORDER BY a.attnum), '[]'::json)
        FROM pg_attribute a
        WHERE a.attrelid = t.oid AND a.attnum > 0 AND NOT a.attisdropped)
    ) ORDER BY t.name), '[]'::json)
    FROM t),
  'relations', (
    -- A key of several columns is shown by its first.
    SELECT coalesce(json_agg(json_build_object(
      'from_table', parent.name, 'from_column', pa.attname,
      'to_table', child.name, 'to_column', ca.attname)
      ORDER BY child.name, ca.attname), '[]'::json)
    FROM pg_constraint k
    JOIN t child ON child.oid = k.conrelid
    JOIN t parent ON parent.oid = k.confrelid
    JOIN pg_attribute ca ON ca.attrelid = k.conrelid AND ca.attnum = k.conkey[1]
    JOIN pg_attribute pa ON pa.attrelid = k.confrelid AND pa.attnum = k.confkey[1]
    WHERE k.contype = 'f')
);
