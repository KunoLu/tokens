import { eq, sql, type SQLWrapper } from "drizzle-orm";
import {
  archiveCacheDayClients, archiveCoverageClients, archiveWindowCoversDate, archiveWindowLowerBound,
} from "@/lib/archiveCoverage";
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

function windowCacheCoverage(userId: string) {
  const inWindow = archiveWindowCoversDate(
    sql`d.date`, sql`archived_window_totals.window_start`,
    sql`archived_window_totals.window_end`, sql`archived_window_totals.totals`,
  );
  return sql<string[]>`ARRAY(
    SELECT client FROM daily_breakdown d JOIN submissions s ON s.id = d.submission_id
    CROSS JOIN LATERAL unnest(${archiveCacheDayClients(
      sql`d.source_breakdown`, sql`d.tokens > 0 OR d.cost > 0`,
    )}) AS scan(client)
    WHERE s.user_id = ${userId} AND ${inWindow}
    UNION
    SELECT client FROM archived_breakdown d
    CROSS JOIN LATERAL unnest(${archiveCacheDayClients(
      sql`d.source_breakdown`, sql`d.tokens > 0 OR d.cost > 0`,
    )}) AS archive(client)
    WHERE d.user_id = ${userId} AND d.origin <> archived_window_totals.origin AND ${inWindow}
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
        start: archiveWindowLowerBound(archivedWindowTotals.windowStart, archivedWindowTotals.totals).as("effective_start"),
        end: archivedWindowTotals.windowEnd,
        totals: archivedWindowTotals.totals,
        coveredClients: windowCacheCoverage(userId).as("covered_clients"),
      }).from(archivedWindowTotals).where(eq(archivedWindowTotals.userId, userId)).orderBy(archivedWindowTotals.origin);
      const visible: { start: string | null; end: string; clients: Set<string> }[] = [];
      for (const { origin, start, end, totals, coveredClients } of windows) {
        const summary = archives.get(origin);
        if (!summary || incomplete.has(origin)) continue;
        // Start with daily coverage. For old overlapping windows, keep the
        // first visible share in origin order. There is no daily cache split.
        const covered = new Set(coveredClients);
        for (const earlier of visible) {
          if ((start === null || start < earlier.end) && (earlier.start === null || earlier.start < end)) {
            for (const id of earlier.clients) covered.add(id);
          }
        }
        if (covered.has("unknown")) continue;
        const clients = new Set<string>();
        for (const [id, models] of Object.entries(totals)) {
          const client = normalizeClientId(id);
          if (covered.has(client) || (client === "unknown" && covered.size > 0)) continue;
          const cache = Object.values(models).reduce((sum, model) => sum + model.cacheRead + model.cacheWrite, 0);
          if (cache > 0) {
            summary.cache += cache;
            clients.add(client);
          }
        }
        if (clients.size > 0) visible.push({ start, end, clients });
      }
    }

    return [...archives.values()].sort((a, b) => a.origin.localeCompare(b.origin));
  }, { isolationLevel: "repeatable read", accessMode: "read only" });
}
