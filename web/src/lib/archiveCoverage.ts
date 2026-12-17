import { sql, type SQLWrapper } from "drizzle-orm";
import { KILO_CLIENT_IDS } from "@/lib/clientAliases";

// Scan ingestion can synthesize a message count for a row with no token usage.
const usageFields = ["tokens", "cost", "input", "output", "cacheRead", "cacheWrite", "reasoning"];
const zeroUsage = JSON.stringify(Object.fromEntries(usageFields.map(field => [field, 0])));
const nonzero = usageFields.map(field => `(@.${field}.type() == "number" && @.${field} != 0)`).join(" || ");
const nonzeroUsage = `lax $ ? (${nonzero})`;
const canonicalClient = sql`CASE WHEN client.id = ${KILO_CLIENT_IDS[1]} THEN ${KILO_CLIENT_IDS[0]} ELSE client.id END`;
const nonzeroModelUsage = `lax $.models.* ? (${nonzero})`;

/** A client's stored JSON is zero only when every usage counter is explicitly zero. */
export function archiveCoverageClients(
  source: SQLWrapper,
  dayHasUsage: SQLWrapper,
  { scan = false } = {},
) {
  const isZero = sql`client.id <> 'unknown'
    AND client.usage @> ${zeroUsage}::jsonb
    AND jsonb_typeof(client.usage->'models') = 'object'
    AND NOT EXISTS (
      SELECT 1 FROM jsonb_each(
        CASE WHEN jsonb_typeof(client.usage->'models') = 'object'
          THEN client.usage->'models' ELSE '{}'::jsonb END
      ) AS model(id, usage)
      WHERE NOT (model.usage @> ${zeroUsage}::jsonb)
    )`;
  // Rounded day cost can be zero even when a client has priced usage.
  const hasUsage = scan ? sql`
    coalesce(bool_or(client.id = 'unknown'
      OR (client.usage @> '{"tokens":0,"cost":0}'::jsonb) IS NOT TRUE
      OR jsonb_path_exists(client.usage, ${nonzeroUsage}::jsonpath)
      OR jsonb_path_exists(client.usage, ${nonzeroModelUsage}::jsonpath)), false)
    OR ${dayHasUsage}` : sql`true`;
  return sql<string[]>`(
    SELECT CASE
      WHEN NOT (${hasUsage}) THEN ARRAY[]::text[]
      ELSE coalesce(
        array_agg(DISTINCT ${canonicalClient}) FILTER (WHERE (${isZero}) IS NOT TRUE),
        CASE WHEN ${dayHasUsage} OR count(*) = 0 THEN ARRAY['unknown'] ELSE ARRAY[]::text[] END
      )
    END
    FROM jsonb_each(CASE WHEN jsonb_typeof(${source}) = 'object'
      THEN ${source} ELSE '{}'::jsonb END) AS client(id, usage)
  )`;
}

const zeroCache = JSON.stringify({ cacheRead: 0, cacheWrite: 0 });

function objectEntries(value: SQLWrapper) {
  return sql`jsonb_each(CASE WHEN jsonb_typeof(${value}) = 'object' THEN ${value} ELSE '{}'::jsonb END)`;
}

/** Missing cache fields are possible coverage. Explicit zero cache is disjoint. */
export function archiveCacheDayClients(source: SQLWrapper, dayHasUsage: SQLWrapper) {
  return sql<string[]>`(
    SELECT coalesce(array_agg(DISTINCT ${canonicalClient}) FILTER (WHERE
      client.id = 'unknown'
      OR (client.usage @> ${zeroCache}::jsonb) IS NOT TRUE
      OR jsonb_typeof(client.usage->'models') IS DISTINCT FROM 'object'
      OR EXISTS (
        SELECT 1 FROM ${objectEntries(sql`client.usage->'models'`)} AS model(id, usage)
        WHERE (model.usage @> ${zeroCache}::jsonb) IS NOT TRUE
      )
    ), CASE WHEN count(*) = 0 AND ${dayHasUsage} THEN ARRAY['unknown'] ELSE ARRAY[]::text[] END)
    FROM ${objectEntries(source)} AS client(id, usage)
  )`;
}

export function archiveWindowClients(totals: SQLWrapper) {
  return sql<string[]>`ARRAY(
    SELECT DISTINCT ${canonicalClient} FROM ${objectEntries(totals)} AS client(id, models)
    WHERE EXISTS (
      SELECT 1 FROM ${objectEntries(sql`client.models`)} AS model(id, usage)
      WHERE (model.usage @> ${zeroCache}::jsonb) IS NOT TRUE
    )
  )`;
}

export function archiveClientsOverlap(a: SQLWrapper, b: SQLWrapper) {
  return sql`(${a} && ${b}
    OR ('unknown' = ANY(${a}::text[]) AND cardinality(${b}) > 0)
    OR ('unknown' = ANY(${b}::text[]) AND cardinality(${a}) > 0))`;
}

export function archiveWindowLowerBound(start: SQLWrapper, totals: SQLWrapper) {
  // The stored start of a legacy window is only a display label.
  return sql<string | null>`CASE WHEN jsonb_path_exists(
    ${totals}, 'strict $.*.* ? (@.windowStartVerified == true)'
  ) THEN ${start} END`;
}

export function archiveWindowCoversDate(
  date: SQLWrapper, start: SQLWrapper, end: SQLWrapper, totals: SQLWrapper,
) {
  return sql`${date} < ${end} AND ${date} >= coalesce(${archiveWindowLowerBound(start, totals)}, '-infinity'::date)`;
}
