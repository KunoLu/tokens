/**
 * Client-level merge helpers for submission API
 */

import { mergeSpeedUsage, type SpeedUsage } from "../speedUsage";

export interface ModelBreakdownData {
  tokens: number;
  cost: number;
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
  reasoning: number;
  messages: number;
  /**
   * Known-speed usage for this model only (absent === all Unknown). Lives on
   * the nested model, never on the client-level totals.
   */
  speedUsage?: SpeedUsage[];
  routes?: string[];
}

interface ClientBreakdownProvenanceData {
  schemaVersion: number;
  messageCount: number;
  modelCount: number;
  /**
   * "backfill" when this client's contribution was written by a
   * backfill-origin submission (`tokens import`); absent (or "cli") for
   * locally-scanned CLI usage. Preserved by deriveClientBreakdownProvenance
   * so merges do not silently drop the tag.
   */
  origin?: "cli" | "backfill";
}

export interface ClientBreakdownData {
  tokens: number;
  cost: number;
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
  reasoning: number;
  messages: number;
  models: Record<string, ModelBreakdownData>;
  provenance?: ClientBreakdownProvenanceData;
  /** Server-maintained basis for same-device legacy Codex replays only. */
  legacyCodexRows?: Record<string, LegacyCodexRow>;
  /** @deprecated Legacy field for backward compat - use models instead */
  modelId?: string;
}

interface MergeClientBreakdownsResult {
  merged: Record<string, ClientBreakdownData>;
  warnings: string[];
}

interface IncomingClientModelBreakdown {
  client: string;
  modelId: string;
  breakdown: ModelBreakdownData;
  provenance?: ClientBreakdownProvenanceData;
}

interface RejectedClientRevision {
  client: string;
  incomingRevision: number;
  storedRevision: number;
}

interface FilterClientBreakdownsResult {
  accepted: Record<string, ClientBreakdownData>;
  rejected: RejectedClientRevision[];
}

interface AuthoritativeClientCoverage {
  client: string;
  parserRevision: number;
  start: string;
  end: string;
}

interface ApplyAuthoritativeClientCoverageResult {
  mergeBase: Record<string, ClientBreakdownData>;
  tombstonedClients: string[];
}

interface DayTotals {
  tokens: number;
  cost: number;
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens: number;
  cacheWriteTokens: number;
  reasoningTokens: number;
}

export function recalculateDayTotals(
  clientBreakdown: Record<string, ClientBreakdownData>
): DayTotals {
  let tokens = 0;
  let cost = 0;
  let inputTokens = 0;
  let outputTokens = 0;
  let cacheReadTokens = 0;
  let cacheWriteTokens = 0;
  let reasoningTokens = 0;

  for (const client of Object.values(clientBreakdown)) {
    tokens += client.tokens || 0;
    cost += client.cost || 0;
    inputTokens += client.input || 0;
    outputTokens += client.output || 0;
    cacheReadTokens += client.cacheRead || 0;
    cacheWriteTokens += client.cacheWrite || 0;
    reasoningTokens += client.reasoning || 0;
  }

  return {
    tokens,
    cost,
    inputTokens,
    outputTokens,
    cacheReadTokens,
    cacheWriteTokens,
    reasoningTokens,
  };
}

function formatTokens(value: number): string {
  return Math.round(value).toLocaleString("en-US");
}

export function deriveClientBreakdownProvenance(
  breakdown: ClientBreakdownData
): ClientBreakdownProvenanceData {
  const modelCount = breakdown.models
    ? Object.keys(breakdown.models).length
    : breakdown.modelId
    ? 1
    : 0;

  const origin = breakdown.provenance?.origin;

  return {
    schemaVersion: Math.max(1, breakdown.provenance?.schemaVersion ?? 1),
    messageCount: Math.max(
      0,
      breakdown.provenance?.messageCount ?? 0,
      breakdown.messages ?? 0
    ),
    modelCount: Math.max(0, breakdown.provenance?.modelCount ?? 0, modelCount),
    // Carry the origin tag through re-derivation (merges, alias folding) so
    // a backfill-tagged client row keeps its tag.
    ...(origin ? { origin } : {}),
  };
}

function withDerivedProvenance(breakdown: ClientBreakdownData): ClientBreakdownData {
  return {
    ...breakdown,
    provenance: deriveClientBreakdownProvenance(breakdown),
  };
}

/**
 * Sum counters and speed metadata, but union requested routes per model.
 * Never mutate the incoming model or its arrays.
 */
export function addModelBreakdown(
  models: Record<string, ModelBreakdownData>,
  modelId: string,
  model: ModelBreakdownData
): void {
  const existing = models[modelId];
  const speedUsage = mergeSpeedUsage(existing?.speedUsage, model.speedUsage);
  const next: ModelBreakdownData = {
    tokens: (existing?.tokens || 0) + (model.tokens || 0),
    cost: (existing?.cost || 0) + (model.cost || 0),
    input: (existing?.input || 0) + (model.input || 0),
    output: (existing?.output || 0) + (model.output || 0),
    cacheRead: (existing?.cacheRead || 0) + (model.cacheRead || 0),
    cacheWrite: (existing?.cacheWrite || 0) + (model.cacheWrite || 0),
    reasoning: (existing?.reasoning || 0) + (model.reasoning || 0),
    messages: (existing?.messages || 0) + (model.messages || 0),
  };
  if (existing?.speedUsage || model.speedUsage) {
    next.speedUsage = speedUsage ?? [];
  }
  if (existing?.routes || model.routes) {
    next.routes = [...new Set([...(existing?.routes ?? []), ...(model.routes ?? [])])].sort();
  }
  models[modelId] = next;
}

/**
 * "kilocode" is a legacy alias of "kilo". A stored source_breakdown can still
 * carry a "kilocode" key written before submit-time normalization existed;
 * fold it into "kilo" so merges treat both as the SAME client instead of
 * summing them as disjoint clients.
 */
const LEGACY_CLIENT_ALIASES: Record<string, string> = { kilocode: "kilo" };

export function normalizeClientBreakdownAliases(
  breakdown: Record<string, ClientBreakdownData>
): Record<string, ClientBreakdownData> {
  const normalized: Record<string, ClientBreakdownData> = {};

  for (const [rawClientName, data] of Object.entries(breakdown)) {
    const clientName = LEGACY_CLIENT_ALIASES[rawClientName] ?? rawClientName;
    const existing = normalized[clientName];

    if (!existing) {
      normalized[clientName] = { ...data, models: { ...data.models } };
      continue;
    }

    existing.tokens += data.tokens || 0;
    existing.cost += data.cost || 0;
    existing.input += data.input || 0;
    existing.output += data.output || 0;
    existing.cacheRead += data.cacheRead || 0;
    existing.cacheWrite += data.cacheWrite || 0;
    existing.reasoning = (existing.reasoning || 0) + (data.reasoning || 0);
    existing.messages += data.messages || 0;
    for (const [modelId, modelData] of Object.entries(data.models || {})) {
      addModelBreakdown(existing.models, modelId, modelData);
    }
    existing.provenance = deriveClientBreakdownProvenance(existing);
  }

  return normalized;
}

export function aggregateIncomingClientBreakdowns(
  contributions: IncomingClientModelBreakdown[]
): Record<string, ClientBreakdownData> {
  const aggregated: Record<string, ClientBreakdownData> = {};

  for (const contribution of contributions) {
    const { client, modelId, breakdown, provenance } = contribution;
    const existing = aggregated[client];

    if (!existing) {
      const models: Record<string, ModelBreakdownData> = {};
      addModelBreakdown(models, modelId, breakdown);
      const clientBreakdown: ClientBreakdownData = {
        // Client-level totals only: speed metadata stays on the nested model.
        tokens: breakdown.tokens,
        cost: breakdown.cost,
        input: breakdown.input,
        output: breakdown.output,
        cacheRead: breakdown.cacheRead,
        cacheWrite: breakdown.cacheWrite,
        reasoning: breakdown.reasoning,
        messages: breakdown.messages,
        models,
        provenance: {
          schemaVersion: Math.max(1, provenance?.schemaVersion ?? 1),
          messageCount: Math.max(0, provenance?.messageCount ?? 0),
          modelCount: Math.max(0, provenance?.modelCount ?? 0),
        },
      };
      aggregated[client] = withDerivedProvenance(clientBreakdown);
      continue;
    }

    existing.tokens += breakdown.tokens;
    existing.cost += breakdown.cost;
    existing.input += breakdown.input;
    existing.output += breakdown.output;
    existing.cacheRead += breakdown.cacheRead;
    existing.cacheWrite += breakdown.cacheWrite;
    existing.reasoning = (existing.reasoning || 0) + breakdown.reasoning;
    existing.messages += breakdown.messages;
    addModelBreakdown(existing.models, modelId, breakdown);

    existing.provenance = deriveClientBreakdownProvenance({
      ...existing,
      provenance: {
        schemaVersion: Math.min(
          existing.provenance?.schemaVersion ?? 1,
          provenance?.schemaVersion ?? 1
        ),
        messageCount: Math.max(
          existing.provenance?.messageCount ?? 0,
          provenance?.messageCount ?? 0
        ),
        modelCount: Math.max(
          existing.provenance?.modelCount ?? 0,
          provenance?.modelCount ?? 0
        ),
      },
    });
  }

  return aggregated;
}

export function deriveStoredClientRevisionFloors(
  storedDays: Array<Record<string, ClientBreakdownData> | null | undefined>
): Map<string, number> {
  const floors = new Map<string, number>();

  for (const storedDay of storedDays) {
    for (const [client, breakdown] of Object.entries(storedDay ?? {})) {
      const revision = deriveClientBreakdownProvenance(breakdown).schemaVersion;
      floors.set(client, Math.max(floors.get(client) ?? 1, revision));
    }
  }

  return floors;
}

export function filterClientBreakdownsByRevisionFloor(
  incoming: Record<string, ClientBreakdownData>,
  storedRevisionFloors: Map<string, number>
): FilterClientBreakdownsResult {
  const accepted: Record<string, ClientBreakdownData> = {};
  const rejected: RejectedClientRevision[] = [];

  for (const [client, breakdown] of Object.entries(incoming)) {
    const normalized = withDerivedProvenance(breakdown);
    const incomingRevision = normalized.provenance?.schemaVersion ?? 1;
    const storedRevision = storedRevisionFloors.get(client) ?? 1;

    if (incomingRevision < storedRevision) {
      rejected.push({ client, incomingRevision, storedRevision });
    } else {
      accepted[client] = normalized;
    }
  }

  return { accepted, rejected };
}

export function applyAuthoritativeClientCoverage(
  existing: Record<string, ClientBreakdownData>,
  incoming: Record<string, ClientBreakdownData>,
  date: string,
  coverages: AuthoritativeClientCoverage[]
): ApplyAuthoritativeClientCoverageResult {
  const mergeBase = { ...existing };
  const tombstonedClients: string[] = [];

  for (const coverage of coverages) {
    if (
      date >= coverage.start &&
      date <= coverage.end &&
      mergeBase[coverage.client]
    ) {
      delete mergeBase[coverage.client];
      if (!incoming[coverage.client]) {
        tombstonedClients.push(coverage.client);
      }
    }
  }

  return { mergeBase, tombstonedClients };
}

const tokenParts = ["input", "output", "cacheRead", "cacheWrite", "reasoning"] as const;
const usageCounts = ["tokens", "messages", ...tokenParts] as const;

type UsageCounts = Pick<ModelBreakdownData, (typeof usageCounts)[number]>;
type LegacyCodexRow = UsageCounts & { quotedCost?: number };
const emptyUsage: UsageCounts = {
  tokens: 0, messages: 0, input: 0, output: 0, cacheRead: 0, cacheWrite: 0, reasoning: 0,
};

function modelUsageDelta(next: LegacyCodexRow, previous?: LegacyCodexRow): LegacyCodexRow {
  return {
    tokens: next.tokens - (previous?.tokens ?? 0),
    messages: next.messages - (previous?.messages ?? 0),
    input: next.input - (previous?.input ?? 0),
    output: next.output - (previous?.output ?? 0),
    cacheRead: next.cacheRead - (previous?.cacheRead ?? 0),
    cacheWrite: next.cacheWrite - (previous?.cacheWrite ?? 0),
    reasoning: next.reasoning - (previous?.reasoning ?? 0),
  };
}

function legacyRowGrowthCost(next: ModelBreakdownData, prior: LegacyCodexRow | undefined): number {
  if (prior && next.tokens === prior.tokens && next.messages === prior.messages) return 0;
  if (!prior) return next.cost;
  // Zero from an old CLI may mean the tariff was unavailable. An overlapping
  // row without a comparable quote cannot price its growth from totals alone.
  if (prior.quotedCost === undefined) return 0;
  return Math.max(0, next.cost - prior.quotedCost);
}

function hasCompleteTokenUsage(usage: UsageCounts): boolean {
  return usageCounts.every((field) => Number.isSafeInteger(usage[field]) && usage[field] >= 0) &&
    usage.messages > 0 && usage.messages <= usage.tokens &&
    tokenParts.reduce((total, field) => total + usage[field], 0) === usage.tokens;
}

type RouteCapacity = { key: string; usage: UsageCounts; owners: string[] };
type UsageDemand = { amount: number; suppliers: number[] };
const maxFlowRouteBindings = 256;

function fitsUsageLowerBounds(capacity: number[], demands: UsageDemand[]): boolean {
  // Spend exclusive demands first. A shared demand may use only residual
  // suppliers; their capacity also bounds the sum of all shared demands.
  const remaining = [...capacity];
  for (const { amount, suppliers } of demands) {
    if (amount < 0) return false;
    if (suppliers.length === 1) remaining[suppliers[0]] -= amount;
  }
  if (remaining.some((amount) => amount < 0)) return false;

  const sharedSuppliers = new Set<number>();
  let sharedDemand = 0;
  for (const { amount, suppliers } of demands) {
    if (!amount || suppliers.length === 1) continue;
    let available = 0;
    for (const supplier of suppliers) {
      available += remaining[supplier];
      sharedSuppliers.add(supplier);
    }
    if (available < amount) return false;
    sharedDemand += amount;
  }
  let sharedCapacity = 0;
  for (const supplier of sharedSuppliers) sharedCapacity += remaining[supplier];
  return sharedDemand <= sharedCapacity;
}

function canSupplyUsage(capacity: number[], demands: UsageDemand[]): boolean {
  type Edge = { to: number; residual: number; reverse: Edge };
  const source = capacity.length + demands.length;
  const sink = source + 1;
  const graph: Edge[][] = Array.from({ length: sink + 1 }, () => []);
  function connect(from: number, to: number, residual: number) {
    if (!residual) return;
    const edge = { to, residual } as Edge;
    const reverse = { to: from, residual: 0, reverse: edge };
    edge.reverse = reverse;
    graph[from].push(edge);
    graph[to].push(reverse);
  }
  let unallocated = demands.reduce((sum, demand) => sum + demand.amount, 0);
  if (unallocated > capacity.reduce((sum, amount) => sum + amount, 0)) return false;

  capacity.forEach((amount, supplier) => connect(source, supplier, amount));
  demands.forEach(({ amount, suppliers }, index) => {
    const demand = capacity.length + index;
    for (const supplier of suppliers) connect(supplier, demand, Math.min(capacity[supplier], amount));
    connect(demand, sink, amount);
  });

  // Shortest augmenting paths bound the work by graph size, not token count.
  while (unallocated > 0) {
    const visited = new Set([source]);
    const queue = [source];
    const path: (Edge | undefined)[] = [];
    for (const vertex of queue) {
      if (visited.has(sink)) break;
      for (const edge of graph[vertex]) {
        if (!edge.residual || visited.has(edge.to)) continue;
        visited.add(edge.to);
        path[edge.to] = edge;
        queue.push(edge.to);
      }
    }
    if (!visited.has(sink)) return false;

    let amount = unallocated;
    for (let edge = path[sink]; edge; edge = path[edge.reverse.to]) {
      amount = Math.min(amount, edge.residual);
    }
    for (let edge = path[sink]; edge; edge = path[edge.reverse.to]) {
      edge.residual -= amount;
      edge.reverse.residual += amount;
    }
    unallocated -= amount;
  }
  return true;
}

function canCoverRequiredRoutes(
  models: Map<string, UsageCounts>,
  routes: RouteCapacity[],
  fields: readonly ("tokens" | (typeof tokenParts)[number])[],
  useFlow: boolean,
): boolean {
  const suppliersByModel = new Map<string, number[]>();
  const remainingMessages = new Map<string, number>();
  const capacity: number[] = [];
  const demands: UsageDemand[] = [];
  for (const [id, usage] of models) {
    suppliersByModel.set(id, fields.map((field) => capacity.push(usage[field]) - 1));
    remainingMessages.set(id, usage.messages);
  }

  for (const { usage, owners } of routes) {
    const saturated = usage.messages === owners.length;
    const demand = fields.map((field) => usage[field]);
    const eligible = fields.map((): number[] => []);
    for (const owner of owners) {
      remainingMessages.set(owner, remainingMessages.get(owner)! - 1);
      const suppliers = suppliersByModel.get(owner)!;
      const allowed = suppliers.filter((_, i) => usage[fields[i]] > 0 && models.get(owner)![fields[i]] > 0);
      if (!allowed.length) return false;

      // Each owner supplies one nonzero message. In a saturated row all its
      // tokens are historical, so a known part spent here also meets demand.
      if (saturated) {
        for (let i = 0; i < fields.length; i++) eligible[i].push(suppliers[i]);
        if (allowed.length === 1) {
          capacity[allowed[0]]--;
          demand[suppliers.indexOf(allowed[0])]--;
        }
      } else {
        demands.push({ amount: 1, suppliers: allowed });
      }
    }

    if (saturated) {
      demand.forEach((amount, i) => demands.push({ amount, suppliers: eligible[i] }));
    }
  }

  for (const [owner, messages] of remainingMessages) {
    demands.push({ amount: messages, suppliers: suppliersByModel.get(owner)! });
  }
  return fitsUsageLowerBounds(capacity, demands) && (!useFlow || canSupplyUsage(capacity, demands));
}

function hasCapacityForHistory(
  models: Map<string, UsageCounts>,
  routes: RouteCapacity[],
  useFlow: boolean,
): boolean {
  // Both checks are necessary. Total capacity reserves one token per route
  // owner even when the part is unknown. Part capacity couples route demands
  // to the same shared model budgets without assigning mixed messages to parts.
  return canCoverRequiredRoutes(models, routes, ["tokens"], useFlow) &&
    canCoverRequiredRoutes(models, routes, tokenParts, useFlow);
}

function canKeepRouteHistory(usage: UsageCounts, owners: UsageCounts[]): boolean {
  if (usage.messages < owners.length || usage.tokens < usage.messages ||
    tokenParts.some((field) => usage[field] < 0)) return false;
  if (!usage.messages) return !usage.tokens;
  if (!owners.every((owner) => tokenParts.some((field) => usage[field] > 0 && owner[field] > 0))) return false;
  // When every remaining message is required, all its parts are historical.
  return usage.messages !== owners.length || tokenParts.every((field) =>
    owners.reduce((sum, owner) => sum + owner[field], 0) >= usage[field]
  );
}

function singleMessageHosts(
  previous: ClientBreakdownData,
  incoming: ClientBreakdownData,
  modelsByKey: Map<string, string[]>,
  ownersByRoute: Map<string, string[]>,
): Map<string, UsageCounts> | undefined {
  const growth = modelUsageDelta(incoming, previous);
  if (growth.messages !== 1 || !hasCompleteTokenUsage(growth) ||
    !hasCompleteTokenUsage(previous) || !hasCompleteTokenUsage(incoming) ||
    Object.hasOwn(previous.models, "unknown") || Object.hasOwn(incoming.models, "unknown") ||
    !Object.values(previous.models).every(hasCompleteTokenUsage) ||
    !Object.values(incoming.models).every(hasCompleteTokenUsage) ||
    [...ownersByRoute.keys()].some((key) => !Object.hasOwn(incoming.models, key))) return;

  const rows = Object.entries(incoming.models);
  const hosts = new Map<string, UsageCounts>();
  const newKeys = rows.filter(([key]) => !modelsByKey.has(key));
  if (newKeys.length > 1) return;
  for (const [key, row] of newKeys.length ? newKeys : rows) {
    const remaining = modelUsageDelta(row, growth);
    const owners = ownersByRoute.get(key) ?? [];
    if (!canKeepRouteHistory(remaining, owners.map((id) => previous.models[id]))) continue;
    if (!modelsByKey.has(key) && remaining.messages) continue;
    const direct = Object.hasOwn(previous.models, key) ? previous.models[key] : undefined;
    if (direct && !direct.routes?.length && usageCounts.some((field) => remaining[field] < direct[field])) continue;
    hosts.set(key, remaining);
  }
  return hosts.size ? hosts : undefined;
}

type LegacyCodexGroup = {
  history: Map<string, UsageCounts>;
  historical: LegacyCodexRow;
  keys: Set<string>;
  routes: RouteCapacity[];
  routeBindings: number;
  canCheckRoutes: boolean;
};

function canCoverLegacyGroup(
  group: LegacyCodexGroup,
  incoming: Record<string, ModelBreakdownData>,
  modelsByKey: Map<string, string[]>,
  host?: [string, UsageCounts],
): boolean {
  const { history, keys, routes, routeBindings } = group;
  const modelIds = [...history.keys()];
  const indices = new Map(modelIds.map((id, index) => [id, index]));
  const rows = [...keys].filter((key) => Object.hasOwn(incoming, key)).map((key) => ({
    usage: key === host?.[0] ? host[1] : incoming[key],
    suppliers: modelsByKey.get(key)!.map((id) => indices.get(id)!),
  }));
  const useFlow = routeBindings + modelIds.length <= maxFlowRouteBindings;
  const adjusted = routes.map((route) =>
    route.key === host?.[0] ? { ...route, usage: host[1] } : route
  );

  // These are necessary bounds, not a reconstruction of individual
  // messages. Each part and message count must be supplied without using
  // the same historical capacity twice across legacy rows.
  for (const field of ["messages", ...tokenParts] as const) {
    const capacity = modelIds.map((model) => history.get(model)![field]);
    const demands = rows.map(({ usage, suppliers }) => ({ amount: usage[field], suppliers }));
    if (!fitsUsageLowerBounds(capacity, demands) || (useFlow && !canSupplyUsage(capacity, demands))) return false;
  }
  return hasCapacityForHistory(history, adjusted, useFlow);
}

function filterSingleMessageHosts(
  hosts: Map<string, UsageCounts>,
  growth: UsageCounts,
  groups: LegacyCodexGroup[],
  incoming: Record<string, ModelBreakdownData>,
  modelsByKey: Map<string, string[]>,
): Map<string, UsageCounts> | undefined {
  const possible = new Map(hosts);
  for (const group of groups) {
    const { history, historical, keys, routeBindings, canCheckRoutes } = group;
    const excess = modelUsageDelta(emptyUsage, historical);
    for (const key of keys) {
      if (!Object.hasOwn(incoming, key)) continue;
      for (const field of usageCounts) excess[field] += incoming[key][field];
    }
    if (usageCounts.every((field) => excess[field] === 0)) {
      // Groups have disjoint legacy keys. Removing a message from this
      // unchanged group would leave its history under-covered.
      for (const key of keys) possible.delete(key);
      if (canCheckRoutes && !canCoverLegacyGroup(group, incoming, modelsByKey)) return;
      continue;
    }
    if (!usageCounts.every((field) => excess[field] === growth[field])) return;

    for (const key of possible.keys()) {
      if (!keys.has(key)) possible.delete(key);
    }
    // When several candidate rows survive the group totals, keep the
    // per-row bounds if repeating the allocation would be too expensive.
    const bindings = routeBindings + history.size;
    if (!canCheckRoutes || (possible.size > 1 && possible.size * bindings > maxFlowRouteBindings)) continue;
    for (const host of possible) {
      if (!canCoverLegacyGroup(group, incoming, modelsByKey, host)) possible.delete(host[0]);
    }
  }
  // An inconsistent snapshot provides no additional overlap evidence.
  return possible.size ? possible : undefined;
}

// A served model may aggregate direct traffic and several routes. If models
// share a route, its legacy row can only cover the combined history once.
function firstLegacyCodexBasis(
  stored: ClientBreakdownData,
  submitted: ClientBreakdownData,
  basis: Map<string, LegacyCodexRow>,
): LegacyCodexRow | undefined {
  const modelsByKey = new Map<string, string[]>();
  const keysByModel = new Map<string, string[]>();
  const previous = Object.entries(stored.models ?? {});
  const incoming = submitted.models;
  const models = new Map(previous);
  const pending = new Set(models.keys());
  const requiredModelsByRoute = new Map<string, string[]>();
  for (const [modelId, model] of previous) {
    const routes = new Set(model.routes ?? []);
    for (const route of routes) {
      const owners = requiredModelsByRoute.get(route);
      if (owners) owners.push(modelId);
      else requiredModelsByRoute.set(route, [modelId]);
    }
    // Each requested route accounts for at least one message. When those
    // messages already exhaust the row, a direct request cannot overlap it.
    if (model.messages > routes.size || !routes.size) routes.add(modelId);
    const keys = [...routes];
    keysByModel.set(modelId, keys);
    for (const key of keys) {
      const models = modelsByKey.get(key);
      if (models) models.push(modelId);
      else modelsByKey.set(key, [modelId]);
    }
  }

  let complete = !pending.has("unknown");
  for (const [key, owners] of requiredModelsByRoute) {
    const row = Object.hasOwn(incoming, key) ? incoming[key] : undefined;
    if (!row || !hasCompleteTokenUsage(row) || !owners.every((id) => hasCompleteTokenUsage(models.get(id)!))) continue;
    if (row.messages < owners.length) complete = false;
    if (row.messages === owners.length && tokenParts.some((field) =>
      owners.reduce((total, id) => total + models.get(id)![field], 0) < row[field]
    )) complete = false;
  }

  const groups: LegacyCodexGroup[] = [];
  for (const modelId of pending) {
    const group = [modelId];
    const history = new Map<string, UsageCounts>();
    const keys = new Set<string>();
    const historical: LegacyCodexRow = { ...emptyUsage };
    for (const member of group) {
      if (!pending.delete(member)) continue;
      const model = models.get(member)!;
      history.set(member, model);
      if (!model.routes?.length && model.cost > 0) historical.quotedCost = model.cost;
      for (const field of usageCounts) historical[field] += model[field];
      if (model.routes?.some((route) => !Object.hasOwn(incoming, route))) complete = false;
      for (const key of keysByModel.get(member) ?? []) {
        if (keys.has(key)) continue;
        keys.add(key);
        for (const linked of modelsByKey.get(key) ?? []) {
          if (pending.has(linked)) group.push(linked);
        }
      }
    }

    const routes: RouteCapacity[] = [];
    let routeBindings = 0;
    for (const key of keys) {
      const owners = requiredModelsByRoute.get(key);
      if (!owners || !Object.hasOwn(incoming, key)) continue;
      routes.push({ key, owners, usage: incoming[key] });
      routeBindings += owners.length;
    }
    const canCheckRoutes = Number.isSafeInteger(historical.tokens) &&
      [...history.values()].every(hasCompleteTokenUsage) &&
      routes.every(({ usage, owners }) =>
        hasCompleteTokenUsage(usage) && usage.messages >= owners.length
      );
    groups.push({ history, historical, keys, routes, routeBindings, canCheckRoutes });
  }

  const rowHosts = singleMessageHosts(stored, submitted, modelsByKey, requiredModelsByRoute);
  const checkedHosts = complete && rowHosts
    ? filterSingleMessageHosts(rowHosts, modelUsageDelta(submitted, stored), groups, incoming, modelsByKey)
    : undefined;
  const hosts = checkedHosts ?? rowHosts;
  const exclusiveHost = checkedHosts?.size === 1 ? checkedHosts.entries().next().value : undefined;
  const groupedGrowth = { ...emptyUsage };
  for (const { history, historical, keys, routes, routeBindings, canCheckRoutes } of groups) {
    // Keep the linear bounds for large components without building a flow graph.
    const useFlow = routeBindings <= maxFlowRouteBindings;
    let originalCapacity: boolean | undefined;

    const matching = [...keys].filter((key) => {
      if (!Object.hasOwn(incoming, key)) return false;
      if (requiredModelsByRoute.has(key)) return true;

      const row = incoming[key];
      if (!hasCompleteTokenUsage(row)) return true;
      return (modelsByKey.get(key) ?? []).some((member) => {
        const model = models.get(member)!;
        if (!hasCompleteTokenUsage(model)) return true;

        // A single Codex usage message carries all its parts together.
        // With several messages, even a partial overlap may be historical.
        if (row.messages === 1) {
          const remaining = modelUsageDelta(model, row);
          if (usageCounts.some((field) => remaining[field] < 0) || remaining.tokens < remaining.messages) {
            return false;
          }
          if (!canCheckRoutes) return true;
          originalCapacity ??= hasCapacityForHistory(history, routes, useFlow);
          if (!originalCapacity) return true;
          const candidate = new Map(history).set(member, remaining);
          if (!hasCapacityForHistory(candidate, routes, useFlow)) return false;
          if (!hosts) return true;

          // Assuming this single direct message is historical, the entire
          // increment must fit another old row, including its required owners.
          const alternatives = [...hosts].filter(([host, usage]) =>
            host !== key && canKeepRouteHistory(usage, (requiredModelsByRoute.get(host) ?? []).map(
              (id) => candidate.get(id) ?? models.get(id)!,
            ))
          );
          // Bound repeated checks when several rows could contain the new
          // message. Fall back to each row's necessary bounds in that case.
          if (alternatives.length > 1 && alternatives.length * routeBindings > maxFlowRouteBindings) return true;
          return alternatives.some(([host, usage]) => {
            if (!keys.has(host) || !requiredModelsByRoute.has(host)) return true;
            return hasCapacityForHistory(candidate, routes.map((route) =>
              route.key === host ? { ...route, usage } : route
            ), useFlow);
          });
        }
        return tokenParts.some((field) => row[field] > 0 && model[field] > 0);
      });
    });
    if (matching.length === 1) {
      const [key] = matching;
      if (history.size > 1) delete historical.quotedCost;
      basis.set(key, historical);
      continue;
    }

    // Verify the whole group. It can prove that unrelated keys are new
    // without dividing the preserved usage or price among overlapping keys.
    const growth = { ...emptyUsage };
    for (const key of matching) {
      const counts = key === exclusiveHost?.[0] && !requiredModelsByRoute.has(key)
        ? exclusiveHost[1]
        : modelUsageDelta(incoming[key]);
      // The location can be known even when an overlapping legacy row's
      // quote cannot be split. The new full quote will anchor later replays.
      if (counts.messages) basis.set(key, counts);
      for (const field of usageCounts) growth[field] += counts[field];
    }
    for (const field of usageCounts) {
      growth[field] -= historical[field];
      if (growth[field] < 0) complete = false;
      groupedGrowth[field] += growth[field];
    }
  }
  return complete ? groupedGrowth : undefined;
}

// Older Codex snapshots include requested routes as model keys. Reserve the
// same-day growth for verifiable ordinary rows before assigning any remainder.
function reconcileLegacyCodexRoutes(
  previous: ClientBreakdownData,
  incoming: ClientBreakdownData
): ClientBreakdownData | undefined {
  const incomingModels = Object.entries(incoming.models);
  if (incomingModels.some(([, model]) => model.routes !== undefined)) return;
  const previousModels = Object.entries(previous.models ?? {});
  const incomingKeys = new Set(Object.keys(incoming.models));
  const matchedRoutes = new Set<string>();
  const overlappingModels = new Set<string>();
  for (const [modelId, model] of previousModels) {
    for (const route of model.routes ?? []) {
      if (!incomingKeys.has(route)) continue;
      matchedRoutes.add(route);
      overlappingModels.add(modelId);
    }
  }
  if (!matchedRoutes.size) return;

  const basis = new Map<string, LegacyCodexRow>();
  const groupedGrowth = previous.legacyCodexRows
    ? undefined
    : firstLegacyCodexBasis(previous, incoming, basis);
  for (const [key, row] of Object.entries(previous.legacyCodexRows ?? {})) basis.set(key, row);

  const nextRows = new Map<string, LegacyCodexRow>();
  for (const [modelId, model] of incomingModels) {
    const counts = modelUsageDelta(model);
    const prior = basis.get(modelId);
    const sameUsage = prior && usageCounts.every((field) => prior[field] === counts[field]);
    const quote = model.cost || (sameUsage ? prior.quotedCost : undefined);
    if (quote !== undefined) counts.quotedCost = quote;
    nextRows.set(modelId, counts);
  }
  const monotone = [...basis].every(([key, row]) => {
    const next = nextRows.get(key);
    return next && usageCounts.every((field) => next[field] >= row[field]);
  });
  const tokens = incoming.tokens - previous.tokens;
  const messages = Math.max(0, incoming.messages - previous.messages);
  const savedRows = (monotone || !previous.legacyCodexRows) && incoming.messages >= previous.messages
    ? Object.fromEntries(nextRows)
    : previous.legacyCodexRows;
  if (!tokens && !messages) return { ...previous, legacyCodexRows: savedRows };

  const ordinary = new Map<string, ModelBreakdownData>();
  const knownGrowth: ModelBreakdownData = {
    tokens: 0, messages: 0, cost: 0, input: 0, output: 0, cacheRead: 0, cacheWrite: 0, reasoning: 0,
  };
  for (const [modelId, next] of incomingModels) {
    const stored = previous.models[modelId];
    if (modelId === "unknown" || /^(group|auto)\//.test(modelId) || stored?.routes?.length) continue;

    const prior = basis.get(modelId);
    if (prior && usageCounts.some((field) => prior[field] !== (stored?.[field] ?? 0))) continue;
    const delta = modelUsageDelta(next, stored);
    if (usageCounts.some((field) => delta[field] < 0)) continue;

    // On a monotone ordinary row an omitted speed field leaves the stored
    // coverage valid. Equal usage keeps the stored fee.
    const storedCost = stored?.cost ?? 0;
    const addedCost = legacyRowGrowthCost(next, prior);
    ordinary.set(modelId, {
      ...next,
      cost: storedCost + addedCost,
      ...(stored?.routes && { routes: stored.routes }),
      ...(next.speedUsage === undefined && stored?.speedUsage && { speedUsage: stored.speedUsage }),
    });
    for (const field of usageCounts) knownGrowth[field] += delta[field];
    knownGrowth.cost += addedCost;
  }
  // Conflicting deltas cannot all fit this cumulative snapshot. Leave the
  // entire disputed allocation unresolved so model order cannot pick a winner.
  if (knownGrowth.tokens > tokens || knownGrowth.messages > messages) {
    ordinary.clear();
    for (const field of usageCounts) knownGrowth[field] = 0;
    knownGrowth.cost = 0;
  }

  const residualTokens = tokens - knownGrowth.tokens;
  const residualMessages = messages - knownGrowth.messages;
  // Charge residual growth only if the per-row deltas fully account for
  // the remaining budget. Unchanged rows contribute no cost to other rows.
  const proven = groupedGrowth ?? { ...emptyUsage };
  let residualCost = 0;
  if ((groupedGrowth || previous.legacyCodexRows) && monotone) {
    for (const [modelId, next] of incomingModels) {
      if (ordinary.has(modelId)) continue;
      const prior = basis.get(modelId);
      const growth = modelUsageDelta(next, prior);
      for (const field of usageCounts) proven[field] += growth[field];
      if (modelId !== "unknown") residualCost += legacyRowGrowthCost(next, prior);
    }
  }
  if (!usageCounts.every((field) =>
    proven[field] === (incoming[field] ?? 0) - (previous[field] ?? 0) - knownGrowth[field]
  )) residualCost = 0;

  let remaining = residualTokens;
  const residual: ModelBreakdownData = {
    tokens: residualTokens, messages: residualMessages, cost: residualCost,
    input: 0, output: 0, cacheRead: 0, cacheWrite: 0, reasoning: 0,
  };
  for (const field of tokenParts) {
    const added = Math.max(0, (incoming[field] ?? 0) - (previous[field] ?? 0) - knownGrowth[field]);
    residual[field] = Math.min(remaining, added);
    remaining -= residual[field];
  }

  const models = { ...previous.models, ...Object.fromEntries(ordinary) };
  if (residualTokens || residualMessages) {
    const unresolvedKeys = [...incomingKeys].filter((modelId) => !ordinary.has(modelId));
    const [route] = unresolvedKeys;
    const singleRoute = unresolvedKeys.length === 1 &&
      matchedRoutes.has(route) &&
      overlappingModels.size === 1 &&
      previousModels.every(([modelId, model]) =>
        ordinary.has(modelId) || modelId === route ||
        (model.routes?.length === 1 && model.routes[0] === route)
      );
    addModelBreakdown(models, singleRoute ? route : "unknown", residual);
  }
  return withDerivedProvenance({
    ...previous,
    legacyCodexRows: savedRows,
    tokens: incoming.tokens,
    messages: previous.messages + messages,
    cost: previous.cost + knownGrowth.cost + residual.cost,
    input: previous.input + knownGrowth.input + residual.input,
    output: previous.output + knownGrowth.output + residual.output,
    cacheRead: previous.cacheRead + knownGrowth.cacheRead + residual.cacheRead,
    cacheWrite: previous.cacheWrite + knownGrowth.cacheWrite + residual.cacheWrite,
    reasoning: (previous.reasoning ?? 0) + knownGrowth.reasoning + residual.reasoning,
    models,
  });
}

export function mergeClientBreakdownsWithRegressionGuard(
  existing: Record<string, ClientBreakdownData> | null | undefined,
  incoming: Record<string, ClientBreakdownData>,
  incomingClients: Set<string>
): MergeClientBreakdownsResult {
  const merged: Record<string, ClientBreakdownData> = { ...(existing || {}) };
  const warnings: string[] = [];

  for (const clientName of incomingClients) {
    const existingClient = existing?.[clientName];
    const incomingClient = incoming[clientName];

    if (!incomingClient) {
      if (existingClient && existingClient.tokens > 0) {
        merged[clientName] = withDerivedProvenance(existingClient);
        warnings.push(
          `Preserved ${clientName} because it disappeared from this same-device resubmit; kept ${formatTokens(existingClient.tokens)} tokens.`
        );
      } else {
        delete merged[clientName];
      }
      continue;
    }

    const nextClient = withDerivedProvenance(incomingClient);
    const existingWithProvenance = existingClient
      ? withDerivedProvenance(existingClient)
      : undefined;
    const existingSchemaVersion = existingWithProvenance?.provenance?.schemaVersion ?? 1;
    const incomingSchemaVersion = nextClient.provenance?.schemaVersion ?? 1;

    if (existingWithProvenance && incomingSchemaVersion < existingSchemaVersion) {
      merged[clientName] = existingWithProvenance;
      warnings.push(
        `Preserved ${clientName} because parser revision ${incomingSchemaVersion} is older than stored revision ${existingSchemaVersion}.`
      );
      continue;
    }

    if (
      existingWithProvenance &&
      incomingSchemaVersion === existingSchemaVersion &&
      nextClient.tokens < existingWithProvenance.tokens
    ) {
      // Within one parser revision, a token decrease signals a regression
      // (e.g. the CLI re-parsed only a subset of history). A newer revision is
      // allowed to submit a deliberate lower correction before reaching here.
      merged[clientName] = existingWithProvenance;
      const existingTokens = formatTokens(existingWithProvenance.tokens);
      const nextTokens = formatTokens(nextClient.tokens);
      warnings.push(
        `Preserved ${clientName} because this same-device resubmit would reduce ${existingTokens} tokens to ${nextTokens}.`
      );
      continue;
    }

    // An older CLI can still add usage without knowing these optional fields.
    // Keep previously identified usage as a subset; only the added remainder
    // becomes Unknown. A new CLI's explicit [] can clear stale attribution.
    if (existingWithProvenance && incomingSchemaVersion === existingSchemaVersion) {
      if (clientName === "codex") {
        const reconciled = reconcileLegacyCodexRoutes(existingWithProvenance, nextClient);
        if (reconciled) {
          merged[clientName] = reconciled;
          continue;
        }
      }
      nextClient.models = { ...nextClient.models };
      for (const [modelId, model] of Object.entries(nextClient.models)) {
        const previous = existingWithProvenance.models?.[modelId];
        if (previous && model.tokens >= previous.tokens && model.messages >= previous.messages) {
          nextClient.models[modelId] = {
            ...model,
            ...(model.speedUsage === undefined && previous.speedUsage && { speedUsage: previous.speedUsage }),
            ...(model.routes === undefined && previous.routes && { routes: previous.routes }),
          };
        }
      }
    }
    merged[clientName] = nextClient;
  }

  return { merged, warnings };
}

export function clientContributionToBreakdownData(
  client_contrib: {
    tokens: { input: number; output: number; cacheRead: number; cacheWrite: number; reasoning?: number };
    cost: number;
    modelId: string;
    messages: number;
    speedUsage?: readonly SpeedUsage[];
    routes?: readonly string[];
  }
): ModelBreakdownData {
  const { input, output, cacheRead, cacheWrite, reasoning = 0 } = client_contrib.tokens;
  const speedUsage = mergeSpeedUsage(client_contrib.speedUsage);
  return {
    tokens: input + output + cacheRead + cacheWrite + reasoning,
    cost: client_contrib.cost,
    input,
    output,
    cacheRead,
    cacheWrite,
    reasoning,
    messages: client_contrib.messages,
    ...(client_contrib.speedUsage ? { speedUsage: speedUsage ?? [] } : {}),
    ...(client_contrib.routes ? { routes: [...client_contrib.routes] } : {}),
  };
}

/**
 * Merge two nullable timestamps, keeping the earliest non-null value.
 * Used by both submit and profile aggregation to maintain consistent merge semantics.
 */
export function mergeTimestampMs(
  existing: number | null | undefined,
  incoming: number | null | undefined,
): number | null {
  if (incoming != null && existing != null) return Math.min(existing, incoming);
  return incoming ?? existing ?? null;
}
