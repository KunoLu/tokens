import { eq, sql, type SQLWrapper } from "drizzle-orm";
import { archiveCoverageClients } from "@/lib/archiveCoverage";
import { normalizeClientId } from "@/lib/clientAliases";
import { db, archivedBreakdown, archivedWindowTotals } from "@/lib/db";

interface ArchiveSummary {
  origin: string;
  start: string;
  end: string;
  tokens: number;
  cache: number;
}

function remainingDayTokens(
  tokens: number,
  sources: typeof archivedBreakdown.$inferSelect.sourceBreakdown,
  archiveClients: string[],
  scanClients: string[],
): { tokens: number; covered: boolean } {
  if (scanClients.length === 0 || archiveClients.length === 0) return { tokens, covered: false };
  const clients = new Set(scanClients);
  if (clients.has("unknown") || archiveClients.includes("unknown")) {
    return { tokens: 0, covered: true };
  }
  if (!archiveClients.some(id => clients.has(id))) return { tokens, covered: false };
  const entries = Object.entries(sources ?? {});

  // Only split a recorded total when the client counts account for all of it.
  let total = 0;
  let remaining = 0;
  for (const [id, usage] of entries) {
    const count = usage?.tokens;
    if (typeof count !== "number" || !Number.isSafeInteger(count) || count < 0) {
      return { tokens: 0, covered: true };
    }
    total += count;
    if (!clients.has(normalizeClientId(id))) remaining += count;
  }
  return { tokens: Number.isSafeInteger(total) && total === tokens ? remaining : 0, covered: true };
}

function scanClientsInRange(userId: string, dates: SQLWrapper) {
  return sql<string[]>`ARRAY(
    SELECT DISTINCT client
    FROM daily_breakdown d JOIN submissions s ON s.id = d.submission_id
    CROSS JOIN LATERAL unnest(${archiveCoverageClients(
      sql`d.source_breakdown`, sql`d.tokens > 0 OR d.cost > 0`, { scan: true },
    )}) AS scan(client)
    WHERE s.user_id = ${userId} AND ${dates}
  )`;
}

export async function loadArchivedProfileUsage(userId: string): Promise<ArchiveSummary[]> {
  // An import replaces days and window totals atomically. Reading both under
  // one snapshot prevents pairing a previous import's days with its replacement.
  return db.transaction(async (tx) => {
    const days = await tx.select({
      date: archivedBreakdown.date,
      origin: archivedBreakdown.origin,
      tokens: archivedBreakdown.tokens,
      sources: archivedBreakdown.sourceBreakdown,
      archiveClients: archiveCoverageClients(
        archivedBreakdown.sourceBreakdown, sql`${archivedBreakdown.tokens} > 0 OR ${archivedBreakdown.cost} > 0`,
      ).as("archive_clients"),
      scanClients: scanClientsInRange(userId, sql`d.date = archived_breakdown.date`).as("scan_clients"),
    }).from(archivedBreakdown).where(eq(archivedBreakdown.userId, userId));

    const archives = new Map<string, ArchiveSummary>();
    const incomplete = new Set<string>();
    for (const day of days) {
      const remaining = remainingDayTokens(day.tokens, day.sources, day.archiveClients, day.scanClients);
      if (remaining.covered) {
        incomplete.add(day.origin);
        if (remaining.tokens === 0) continue;
      }
      const summary = archives.get(day.origin) ??
        { origin: day.origin, start: day.date, end: day.date, tokens: 0, cache: 0 };
      if (day.date < summary.start) summary.start = day.date;
      if (day.date > summary.end) summary.end = day.date;
      summary.tokens += remaining.tokens;
      archives.set(day.origin, summary);
    }

    if ([...archives.keys()].some(origin => !incomplete.has(origin))) {
      const windows = await tx.select({
        origin: archivedWindowTotals.origin,
        totals: archivedWindowTotals.totals,
        scanClients: scanClientsInRange(userId, sql`d.date >= archived_window_totals.window_start
          AND d.date < archived_window_totals.window_end`).as("scan_clients"),
      }).from(archivedWindowTotals).where(eq(archivedWindowTotals.userId, userId));
      for (const { origin, totals, scanClients } of windows) {
        const summary = archives.get(origin);
        if (!summary || incomplete.has(origin)) continue;
        // Cache-only days may have no archived day row. The window total does
        // not reveal which day supplied its cache, so hide it on overlap.
        const clients = Object.entries(totals)
          .filter(([, models]) => Object.values(models).some(model => model.cacheRead !== 0 || model.cacheWrite !== 0))
          .map(([id]) => normalizeClientId(id));
        if (scanClients.some(id => id === "unknown" || clients.includes("unknown") || clients.includes(id))) continue;
        for (const models of Object.values(totals)) {
          for (const model of Object.values(models)) summary.cache += model.cacheRead + model.cacheWrite;
        }
      }
    }

    return [...archives.values()].sort((a, b) => a.origin.localeCompare(b.origin));
  }, { isolationLevel: "repeatable read", accessMode: "read only" });
}
