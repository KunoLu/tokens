import { sql, type SQLWrapper } from "drizzle-orm";
import { KILO_CLIENT_IDS } from "@/lib/clientAliases";

// Scan ingestion can synthesize a message count for a row with no token usage.
const usageFields = ["tokens", "cost", "input", "output", "cacheRead", "cacheWrite", "reasoning"];
const zeroUsage = JSON.stringify(Object.fromEntries(usageFields.map(field => [field, 0])));
const nonzero = usageFields.map(field => `(@.${field}.type() == "number" && @.${field} != 0)`).join(" || ");
const nonzeroUsage = `lax $ ? (${nonzero})`;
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
        array_agg(DISTINCT CASE WHEN client.id = ${KILO_CLIENT_IDS[1]}
          THEN ${KILO_CLIENT_IDS[0]} ELSE client.id END) FILTER (WHERE (${isZero}) IS NOT TRUE),
        CASE WHEN ${dayHasUsage} OR count(*) = 0 THEN ARRAY['unknown'] ELSE ARRAY[]::text[] END
      )
    END
    FROM jsonb_each(CASE WHEN jsonb_typeof(${source}) = 'object'
      THEN ${source} ELSE '{}'::jsonb END) AS client(id, usage)
  )`;
}
