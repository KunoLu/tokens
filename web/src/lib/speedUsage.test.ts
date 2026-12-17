/// <reference types="bun-types" />
import { describe, expect, test } from "bun:test";
import { generateSubmissionHash, validateSubmission } from "./validation/submission";
import {
  aggregateIncomingClientBreakdowns,
  applyAuthoritativeClientCoverage,
  clientContributionToBreakdownData,
  mergeClientBreakdownsWithRegressionGuard,
  normalizeClientBreakdownAliases,
  type ClientBreakdownData,
} from "./db/helpers";
import { formatWholePercents } from "./format";
import { getSpeedTierRows, type SpeedUsage } from "./speedUsage";

type Contribution = {
  client: string;
  modelId: string;
  providerId?: string;
  tokens: { input: number; output: number; cacheRead: number; cacheWrite: number; reasoning: number };
  cost: number;
  messages: number;
  provenance?: { schemaVersion: number; messageCount: number; modelCount: number };
  speedUsage?: unknown[];
  routes?: unknown[];
};

// Each contribution totals input + output + 16 tokens.
function contrib(
  client: string,
  modelId: string,
  input: number,
  output: number,
  messages: number,
  extra: Partial<Contribution> = {}
): Contribution {
  return {
    client,
    modelId,
    tokens: { input, output, cacheRead: 10, cacheWrite: 5, reasoning: 1 },
    cost: 0.5,
    messages,
    ...extra,
  };
}

function withRevision(c: Contribution, schemaVersion: number): Contribution {
  return { ...c, provenance: { schemaVersion, messageCount: c.messages, modelCount: 1 } };
}

function submission(clients: Contribution[]) {
  const sum = (pick: (c: Contribution) => number) => clients.reduce((s, c) => s + pick(c), 0);
  const tokens = sum((c) => Object.values(c.tokens).reduce((a, b) => a + b, 0));
  const cost = sum((c) => c.cost);
  const range = { start: "2026-10-01", end: "2026-10-01" };
  const revisions = new Map(clients.map((c) => [c.client, c.provenance?.schemaVersion ?? 1]));
  const needsManifest = [...revisions.values()].some((r) => r > 1);
  return {
    meta: { generatedAt: "2026-10-02T00:00:00Z", version: "1.0.0", dateRange: range },
    ...(needsManifest
      ? {
          device: { id: "device-1" },
          clientManifest: {
            schemaVersion: 1,
            clients: [...revisions].map(([client, parserRevision]) => ({ client, parserRevision })),
          },
        }
      : {}),
    summary: {
      totalTokens: tokens,
      totalCost: cost,
      totalDays: 1,
      activeDays: 1,
      averagePerDay: cost,
      maxCostInSingleDay: cost,
      clients: [...revisions.keys()],
      models: [...new Set(clients.map((c) => c.modelId))],
    },
    years: [{ year: "2026", totalTokens: tokens, totalCost: cost, range }],
    contributions: [
      {
        date: "2026-10-01",
        totals: { tokens, cost, messages: sum((c) => c.messages) },
        intensity: 1,
        tokenBreakdown: {
          input: sum((c) => c.tokens.input),
          output: sum((c) => c.tokens.output),
          cacheRead: sum((c) => c.tokens.cacheRead),
          cacheWrite: sum((c) => c.tokens.cacheWrite),
          reasoning: sum((c) => c.tokens.reasoning),
        },
        clients,
      },
    ],
  };
}

function hashOf(clients: Contribution[]): string {
  const result = validateSubmission(submission(clients));
  expect(result.errors).toEqual([]);
  return generateSubmissionHash(result.data!);
}

const legacyClients = () => [
  contrib("codex", "gpt-5", 1000, 200, 4, { providerId: "openai" }),
  contrib("claude", "claude-opus-4", 500, 100, 2),
];

// Computed with the pre-speedUsage implementation of generateSubmissionHash.
const LEGACY_HASH = "f8e6a787f523f85e2292adbacbb50234ca0c603859156834c515a59198e657a5";

const fast = (source: "reported" | "selected", tokens: number, messages: number) => ({
  speed: "fast",
  source,
  tokens,
  messages,
});

describe("model route metadata", () => {
  const routed = (routes?: unknown[], modelId = "gpt-5") =>
    contrib("codex", modelId, 100, 20, 1, { routes });

  const aggregate = (clients: Contribution[]) => {
    const result = validateSubmission(submission(clients));
    expect(result.errors).toEqual([]);
    return aggregateIncomingClientBreakdowns(result.data!.contributions[0].clients.map((client) => ({
      client: client.client,
      modelId: client.modelId,
      breakdown: clientContributionToBreakdownData(client),
      provenance: client.provenance,
    })));
  };

  test("accepts only bounded route identifiers and hashes them as a set", () => {
    for (const routes of [[1], ["group/"], ["gpt-5"], ["auto/x?key=y"], ["group/with spaces"],
      ["group/https://example.com"], ["auto/" + "x".repeat(128)], Array(65).fill("group/a")]) {
      expect(validateSubmission(submission([routed(routes)])).errors.length).toBeGreaterThan(0);
    }
    expect(hashOf([routed([])])).toBe(hashOf([routed()]));
    const tagged = hashOf([routed(["group/a", "auto/openai/gpt-6.1:fast+", "group/a"])]);
    expect(tagged).not.toBe(hashOf([routed()]));
    expect(tagged).toBe(hashOf([routed(["auto/openai/gpt-6.1:fast+", "group/a"])]));
  });

  test("old Codex routing keys preserve confirmed history and keep the growth on the route", () => {
    const stored = aggregate([{
      ...routed(["group/a"]),
      speedUsage: [{ speed: "fast", source: "reported", tokens: 136, messages: 1 }],
    }]);
    const legacy = (input: number) => aggregate([
      contrib("codex", "group/a", input, 20, input === 100 ? 1 : 2, { cost: 0 }),
    ]);
    const clients = new Set(["codex"]);
    const equal = mergeClientBreakdownsWithRegressionGuard(stored, legacy(100), clients).merged.codex;
    expect(equal.models).toEqual(stored.codex.models);
    const larger = mergeClientBreakdownsWithRegressionGuard(stored, legacy(250), clients).merged.codex;
    expect(larger.models["gpt-5"]).toEqual(stored.codex.models["gpt-5"]);
    expect(larger.models["group/a"]?.tokens).toBe(150);
    expect(larger.tokens).toBe(286);
    expect(larger.cost).toBe(0.5);
    const hot = mergeClientBreakdownsWithRegressionGuard({codex: larger}, legacy(250), clients).merged.codex;
    expect(hot.models).toEqual(larger.models);
  });

  test("mixed legacy route totals preserve the attributed rows without guessing a served model", () => {
    const original = aggregate([
      routed(["group/a", "auto/b"]),
      routed(["group/a"], "gpt-5-mini"),
      routed([], "gpt-4"),
    ]);
    const old = aggregate([
      contrib("codex", "group/a", 220, 40, 2, { cost: 0 }),
      contrib("codex", "auto/b", 100, 20, 1, { cost: 0 }),
      contrib("codex", "gpt-4", 100, 20, 1),
    ]);
    const codex = new Set(["codex"]);
    const result = mergeClientBreakdownsWithRegressionGuard(original, old, codex).merged;
    for (const [modelId, model] of Object.entries(original.codex.models)) {
      expect(result.codex.models[modelId]).toEqual(model);
    }
    expect(result.codex.models.unknown.tokens).toBe(old.codex.tokens - original.codex.tokens);
    expect(result.codex.tokens).toBe(old.codex.tokens);
    expect(result.codex.cost).toBe(original.codex.cost);

    const explicit = aggregate([routed([], "group/a"), routed([], "auto/b"), routed([], "gpt-4")]);
    const cleared = mergeClientBreakdownsWithRegressionGuard(original, explicit, codex).merged;
    expect(cleared.codex.models).toEqual(explicit.codex.models);
    const replaced = applyAuthoritativeClientCoverage(original, old, "2026-10-01", [
      { client: "codex", parserRevision: 4, start: "2026-10-01", end: "2026-10-01" },
    ]);
    expect(mergeClientBreakdownsWithRegressionGuard(replaced.mergeBase, old, codex).merged).toEqual(old);
  });

  test("old mixed submissions keep ordinary model growth and fees before unresolved route growth", () => {
    const known = { ...routed(["group/a"]), cost: 0.0003 };
    const ordinary = (input: number, output: number, messages: number, cost: number) =>
      contrib("codex", "gpt-5-mini", input, output, messages, { cost });
    const legacyRoute = (modelId: string) => ({ ...routed(undefined, modelId), cost: 0 });
    const codex = new Set(["codex"]);
    const merge = (previous: Record<string, ClientBreakdownData>, next: Contribution[]) =>
      mergeClientBreakdownsWithRegressionGuard(previous, aggregate(next), codex).merged;
    const first = ordinary(10, 2, 1, 0.00006);
    const added = merge(aggregate([known]), [legacyRoute("group/a"), first]);
    expect(added.codex.models["gpt-5"]).toEqual(aggregate([known]).codex.models["gpt-5"]);
    expect(added.codex.models["gpt-5-mini"]).toEqual(aggregate([first]).codex.models["gpt-5-mini"]);
    expect(added.codex.models.unknown).toBeUndefined();
    expect(added.codex.cost).toBeCloseTo(0.00036, 10);
    expect(merge(added, [legacyRoute("group/a"), first])).toEqual(added);

    const second = { ...ordinary(40, 8, 3, 0.00024), speedUsage: [fast("reported", 28, 1)] };
    const mixed = [legacyRoute("group/a"), { ...legacyRoute("auto/b"), cost: 0.00012 }, second];
    const grown = merge(added, mixed);
    const row = grown.codex;
    expect(row.models["gpt-5-mini"]).toEqual(aggregate([second]).codex.models["gpt-5-mini"]);
    expect(row.models.unknown).toMatchObject({ tokens: 136, messages: 1, cost: 0.00012 });
    expect(row.cost).toBeCloseTo(0.00066, 10);
    for (const field of ["tokens", "input", "output", "cacheRead", "cacheWrite", "reasoning", "messages", "cost"] as const) {
      const sum = Object.values(row.models).reduce((total, model) => total + model[field], 0);
      expect(row[field]).toBeCloseTo(sum, 10);
    }
    expect(merge(grown, mixed)).toEqual(grown);
    const refreshed = [known, { ...second, routes: [] }, { ...legacyRoute("auto/b"), routes: [] }];
    expect(merge(grown, refreshed)).toEqual(aggregate(refreshed));
  });

  test("legacy Codex charges only the rows that grew after a persisted replay", () => {
    const clients = new Set(["codex"]);
    const row = (id: string, input: number, cost: number, routes?: string[]) =>
      contrib("codex", id, input, 0, 1, { cost, routes });
    const submit = (previous: Record<string, ClientBreakdownData>, ...rows: Contribution[]) =>
      mergeClientBreakdownsWithRegressionGuard(
        JSON.parse(JSON.stringify(previous)), aggregate(rows), clients,
      ).merged;
    const attributed = aggregate([row("gpt-5", 100, 0.00012, ["auto/a"])]);
    const route = row("auto/a", 100, 0.000225);
    const a = row("auto/rated-a", 160, 0.00048);
    const b = row("auto/rated-b", 80, 0.00024);
    const ordinary = row("gpt-5", 20, 0.00006);
    const unpriced = row("group/no-rate", 50, 0);

    const withA = submit(attributed, route, a);
    const priced = submit(withA, route, { ...a, cost: 0 }, b);
    expect(priced.codex.cost).toBeCloseTo(0.00084, 10);
    expect(submit(priced, b, { ...a, cost: 0 }, route)).toEqual(priced);

    const withOrdinary = submit(withA, route, a, ordinary);
    expect(withOrdinary.codex.cost).toBeCloseTo(0.00066, 10);
    expect(withOrdinary.codex.models.unknown.cost).toBeCloseTo(0.00054, 10);

    const noRate = submit(attributed, route, ordinary);
    const extra = submit(noRate, route, ordinary, unpriced);
    expect(extra.codex.cost).toBeCloseTo(0.00018, 10);
    expect(extra.codex.models.unknown.tokens).toBe(102);
    expect(extra.codex.models.unknown.cost).toBeCloseTo(0.00006, 10);
    expect(submit(extra, unpriced, ordinary, route)).toEqual(extra);
  });

  for (const topology of ["direct and route", "two routes", "shared route", "ordinary growth", "parts conflict", "cross-group conflict"] as const) {
    test(`first legacy growth reconciles ${topology} without spending a shared row twice`, () => {
      const a = contrib("codex", "group/a", 100, 20, 1, { cost: 0.8 });
      const b = contrib("codex", "group/b", 40, 8, 1, { cost: 0.3 });
      const direct = topology === "direct and route";
      const shared = topology === "shared route";
      const badParts = topology === "parts conflict" || topology === "cross-group conflict";
      const crossGroup = topology === "cross-group conflict";
      const ordinary = contrib("codex", "gpt-4", 10, 2, 1, { cost: 0.25 });
      const ordinaryGrew = contrib("codex", "gpt-4", 20, 4, 2, { cost: 0.5 });
      const fromBoth = {
        ...contrib("codex", "gpt-5", 140, 28, 2, { cost: 1.2 }),
        tokens: { input: 140, output: 28, cacheRead: 20, cacheWrite: 10, reasoning: 2 },
        routes: direct ? ["group/a"] : ["group/a", "group/b"],
      };
      const previous = shared ? [
        contrib("codex", "gpt-5", 100, 20, 1, { cost: 0.6, routes: ["group/a"] }),
        contrib("codex", "gpt-5-mini", 40, 8, 1, { cost: 0.6, routes: ["group/a"] }),
      ] : [fromBoth];
      const sameUsage = shared
        ? [{ ...fromBoth, modelId: "group/a", routes: undefined, cost: 1.1 }]
        : [a, direct ? { ...b, modelId: "gpt-5" } : b];
      const independent = [
        contrib("codex", "auto/new-a", 30, 6, 1, { cost: 0.2 }),
        contrib("codex", "auto/new-b", 20, 4, 1, { cost: 0.1 }),
      ];
      if (topology === "ordinary growth") {
        previous.push({ ...ordinary, routes: [] });
        sameUsage.push(ordinary);
      }

      if (crossGroup) {
        const c = contrib("codex", "group/c", 50, 10, 1, { cost: 0.5 });
        previous.push({ ...c, modelId: "gpt-5-mini", routes: ["group/c"] });
        sameUsage.push({ ...c, tokens: { ...c.tokens, input: 49, output: 11 } });
      }

      const original = aggregate(previous);
      const oldRows = [...sameUsage, ...independent].map((row) => {
        if (topology === "ordinary growth" && row.modelId === "gpt-4") return ordinaryGrew;
        if (!badParts || row.modelId !== "group/a") return row;
        return { ...row, tokens: { ...row.tokens, input: 101, output: 19 } };
      });
      const merge = (stored: Record<string, ClientBreakdownData>, rows: Contribution[]) =>
        mergeClientBreakdownsWithRegressionGuard(
          JSON.parse(JSON.stringify(stored)), aggregate(rows), new Set(["codex"]),
        ).merged;
      const result = merge(original, oldRows);
      const oldDay = aggregate(oldRows).codex;
      expect(result.codex.tokens).toBe(oldDay.tokens);
      expect(result.codex.messages).toBe(oldDay.messages);
      expect(result.codex.cost).toBeCloseTo(
        original.codex.cost + (badParts ? 0 : 0.3) + (topology === "ordinary growth" ? 0.25 : 0),
        10,
      );
      for (const row of previous.filter((row) => row.modelId !== "gpt-4")) {
        expect(result.codex.models[row.modelId]).toEqual(original.codex.models[row.modelId]);
      }
      expect(merge(result, [...oldRows].reverse())).toEqual(result);
      expect(merge(original, [...oldRows].reverse())).toEqual(result);
      if (!badParts) expect(merge(merge(original, sameUsage), oldRows)).toEqual(result);
    });
  }

  const splitUsage = (parts: Partial<Contribution["tokens"]>): Contribution["tokens"] => ({
    input: 0, output: 0, cacheRead: 0, cacheWrite: 0, reasoning: 0, ...parts,
  });

  for (const [existingPart, newPart] of [
    ["input", "output"], ["output", "input"], ["input", "cacheRead"],
    ["cacheRead", "cacheWrite"], ["output", "reasoning"],
  ] as const) {
    test(`first legacy growth prices same-name traffic with disjoint ${existingPart}/${newPart} usage`, () => {
      const route = contrib("codex", "group/a", 0, 0, 2, {
        tokens: splitUsage({ [existingPart]: 100 }), cost: 0,
      });
      const stored = contrib("codex", "gpt-5", 0, 0, 2, {
        tokens: route.tokens, cost: 0.0002, routes: ["group/a"],
      });
      const direct = contrib("codex", "gpt-5", 0, 0, 1, {
        tokens: splitUsage({ [newPart]: 20 }), cost: 0.0002,
      });
      const initial = aggregate([stored]).codex;
      const merge = (before: ClientBreakdownData, ...rows: Contribution[]) =>
        mergeClientBreakdownsWithRegressionGuard(
          { codex: JSON.parse(JSON.stringify(before)) }, aggregate(rows), new Set(["codex"]),
        ).merged.codex;
      const actual = merge(initial, route, direct);
      expect(actual).toEqual(merge(merge(initial, route), direct, route));
      expect(actual.cost).toBeCloseTo(0.0004, 10);
      expect(actual.models.unknown).toMatchObject({ tokens: 20, messages: 1, [newPart]: 20 });
      expect(actual.models["gpt-5"]).toEqual(initial.models["gpt-5"]);
      expect(merge(actual, direct, route)).toEqual(actual);
    });
  }

  for (const topology of ["shared", "multiple", "partial overlap", "missing history", "short history"] as const) {
    test(`first legacy growth prices only provably new rows within a ${topology} component`, () => {
      const routeKey = "group/shared";
      const row = (id: string, parts: Partial<Contribution["tokens"]>, messages: number, cost: number,
        routes?: string[]) => contrib("codex", id, 0, 0, messages, { tokens: splitUsage(parts), cost, routes });
      const initial = aggregate([
        row("gpt-5", { input: 100 }, 2, 0.0002, [routeKey]),
        row("gpt-5-mini", { output: 90 }, 2, 0.0009, [routeKey]),
      ]);
      const usesSamePart = topology === "partial overlap";
      const missingHistory = topology === "missing history" || topology === "short history";
      const before = row(routeKey, { input: 100, output: 90 }, 4, 0);
      const route = {
        ...before,
        messages: topology === "missing history" ? 3 : 4,
        tokens: topology === "short history" ? splitUsage({ input: 99, output: 90 }) : before.tokens,
      };
      const direct = row("gpt-5", { input: 1, output: 20 }, usesSamePart ? 2 : 1, 0.0002);
      const second = row("gpt-5-mini", { input: 20 }, 1, 0.0001);
      const independent = row("auto/paid", { input: 80, output: 8 }, 1, 0.00024);
      const rows = [route, direct, independent];
      if (topology === "multiple") rows.push(second);
      const merge = (stored: Record<string, ClientBreakdownData>, next: Contribution[]) =>
        mergeClientBreakdownsWithRegressionGuard(
          JSON.parse(JSON.stringify(stored)), aggregate(next), new Set(["codex"]),
        ).merged;
      const result = merge(initial, rows);
      const extraCost = missingHistory ? 0 : 0.00024 + (usesSamePart ? 0 : 0.0002)
        + (topology === "multiple" ? 0.0001 : 0);
      expect(result.codex.cost).toBeCloseTo(initial.codex.cost + extraCost, 10);
      expect(result.codex.tokens).toBe(aggregate(rows).codex.tokens);
      expect(result.codex.models["gpt-5"]).toEqual(initial.codex.models["gpt-5"]);
      expect(merge(initial, [...rows].reverse())).toEqual(result);
      expect(merge(result, [...rows].reverse())).toEqual(result);
      if (!missingHistory && !usesSamePart) expect(merge(merge(initial, [before]), rows)).toEqual(result);
    });
  }

  for (const [name, historical, addition, messages, priceProven] of [
    ["missing output", { input: 100 }, { input: 20, output: 20 }, 1, true],
    ["missing input", { output: 100 }, { input: 20, output: 20 }, 1, true],
    ["insufficient output", { input: 100, output: 19 }, { input: 20, output: 20 }, 1, true],
    ["insufficient cache writes", { cacheWrite: 19 }, { cacheWrite: 20 }, 1, true],
    ["exact output is possible overlap", { input: 100, output: 20 }, { input: 20, output: 20 }, 1, false],
    ["multiple messages can overlap in part", { input: 100 }, { input: 20, output: 20 }, 2, false],
    ["missing message count", { input: 100 }, { input: 20, output: 20 }, 0, false],
  ] as const) {
    test(`first legacy mixed direct usage: ${name}`, () => {
      const route = contrib("codex", "group/a", 0, 0, 2, { tokens: splitUsage(historical), cost: 0 });
      const stored = contrib("codex", "gpt-5", 0, 0, 2, {
        tokens: route.tokens, cost: 0.0002, routes: ["group/a"],
      });
      const direct = contrib("codex", "gpt-5", 0, 0, messages, {
        tokens: splitUsage(addition), cost: 0.00024,
      });
      const initial = aggregate([stored]);
      const merge = (previous: Record<string, ClientBreakdownData>, ...rows: Contribution[]) =>
        mergeClientBreakdownsWithRegressionGuard(
          JSON.parse(JSON.stringify(previous)), aggregate(rows), new Set(["codex"]),
        ).merged;
      const result = merge(initial, route, direct);
      const addedTokens = Object.values(direct.tokens).reduce((sum, count) => sum + count, 0);
      expect(result.codex.models["gpt-5"]).toEqual(initial.codex.models["gpt-5"]);
      expect(result.codex.models.unknown).toMatchObject({
        ...direct.tokens, tokens: addedTokens, messages, cost: priceProven ? direct.cost : 0,
      });
      expect(merge(initial, direct, route)).toEqual(result);
      expect(merge(result, direct, route)).toEqual(result);
      if (priceProven) expect(merge(merge(initial, route), direct, route)).toEqual(result);
    });
  }

  test("first legacy growth reserves the mandatory route and other nonzero messages", () => {
    const fixedRoute = contrib("codex", "group/fixed", 0, 0, 1, { tokens: splitUsage({ input: 3 }), cost: 0 });
    const flexibleRoute = contrib("codex", "group/flexible", 0, 0, 2, { tokens: splitUsage({ input: 1, output: 2 }), cost: 0 });
    const stored = contrib("codex", "gpt-5", 0, 0, 3, {
      tokens: splitUsage({ input: 4, output: 2 }),
      cost: 0.0004, routes: [fixedRoute.modelId, flexibleRoute.modelId],
    });
    const initial = aggregate([stored]);
    const merge = (previous: Record<string, ClientBreakdownData>, rows: Contribution[]) =>
      mergeClientBreakdownsWithRegressionGuard(
        JSON.parse(JSON.stringify(previous)), aggregate(rows), new Set(["codex"]),
      ).merged;

    for (let input = 0; input <= 4; input++) {
      for (let output = 0; output <= 2; output++) {
        if (!input && !output) continue;
        const direct = contrib("codex", "gpt-5", 0, 0, 1, { tokens: splitUsage({ input, output }), cost: 0.0003 });
        const rows = [fixedRoute, flexibleRoute, direct];
        // Try each nonzero message that could have been one of the historical
        // records on the flexible route. The fixed route has exactly one.
        const possibleHistory = [[1, 0], [0, 1], [1, 1], [0, 2]].some(([pastInput, pastOutput]) =>
          3 + input + pastInput === 4 && output + pastOutput === 2
        );
        const result = merge(initial, rows);
        expect(result.codex.models.unknown, JSON.stringify(direct.tokens)).toMatchObject({
          tokens: input + output, messages: 1, cost: possibleHistory ? 0 : direct.cost,
        });
        expect(merge(initial, [...rows].reverse())).toEqual(result);
        expect(merge(result, rows)).toEqual(result);
        if (!possibleHistory) expect(merge(merge(initial, [fixedRoute, flexibleRoute]), rows)).toEqual(result);
      }
    }
  });

  for (const [name, routeMessages, directInput, directOutput, priceProven] of [
    ["entire history leaves no token for another message", 2, 100, 20, true],
    ["one token exactly fits the remaining message", 2, 99, 20, false],
    ["two remaining messages cannot share one token", 3, 99, 20, true],
    ["two remaining messages can each use one token", 3, 98, 20, false],
  ] as const) {
    test(`first legacy growth checks remaining message capacity: ${name}`, () => {
      const route = contrib("codex", "group/a", 0, 0, routeMessages, {
        tokens: splitUsage({ input: 100, output: 20 }), cost: 0,
      });
      const stored = { ...route, modelId: "gpt-5", cost: 0.0004, routes: [route.modelId] };
      const direct = contrib("codex", "gpt-5", 0, 0, 1, {
        tokens: splitUsage({ input: directInput, output: directOutput }), cost: 0.0004,
      });
      const result = mergeClientBreakdownsWithRegressionGuard(
        aggregate([stored]), aggregate([route, direct]), new Set(["codex"]),
      ).merged.codex;
      expect(result.cost).toBeCloseTo(priceProven ? 0.0008 : 0.0004, 10);
    });
  }

  for (const [directInput, priceProven] of [[2, false], [3, true]] as const) {
    test(`first legacy growth reserves the forced share of a shared route: ${directInput}`, () => {
      const route = contrib("codex", "group/shared", 0, 0, 2, { tokens: splitUsage({ input: 5 }), cost: 0 });
      const otherRoute = contrib("codex", "group/other", 0, 0, 3, { tokens: splitUsage({ input: 2, output: 2 }), cost: 0 });
      const stored = contrib("codex", "gpt-5", 0, 0, 3, {
        tokens: splitUsage({ input: 4, output: 1 }), cost: 0.0004, routes: [route.modelId, otherRoute.modelId],
      });
      const peer = contrib("codex", "gpt-5-mini", 0, 0, 2, {
        tokens: splitUsage({ input: 3, output: 1 }), cost: 0.0002, routes: [route.modelId, otherRoute.modelId],
      });
      // The shared route is saturated. At least two of the shared route's input
      // tokens must belong to gpt-5, since its peer has at most three.
      const direct = contrib("codex", "gpt-5", 0, 0, 1, { tokens: splitUsage({ input: directInput }), cost: 0.0003 });
      const result = mergeClientBreakdownsWithRegressionGuard(
        aggregate([stored, peer]), aggregate([route, otherRoute, direct]), new Set(["codex"]),
      ).merged.codex;
      expect(result.cost).toBeCloseTo(priceProven ? 0.0009 : 0.0006, 10);
    });
  }

  // Each synthetic route has one historical message per owner. Enumerate only
  // these tiny fixtures, including every split of the incoming route totals.
  for (const { name, models, routes } of [
    {
      name: "two shared routes plus a flexible route",
      models: [[6, 0], [4, 0]],
      routes: [[4, 0, [0, 1]], [4, 0, [0, 1]], [2, 0, [0], 1]],
    },
    {
      name: "shared route after a peer's private route",
      models: [[6, 0], [4, 0]],
      routes: [[5, 0, [0, 1]], [3, 0, [1]], [2, 0, [0], 1]],
    },
    {
      name: "route chain with mixed parts and a private route",
      models: [[5, 1], [2, 2], [2, 1]],
      routes: [[3, 2, [0, 1]], [3, 1, [1, 2]], [1, 1, [2]], [2, 0, [0], 1]],
    },
    {
      name: "cycle with a bottleneck in a subset of models",
      models: [[6, 1], [3, 1], [3, 1], [2, 2]],
      routes: [[5, 1, [0, 1]], [4, 1, [1, 2]], [2, 1, [2, 3]], [1, 2, [0, 3]], [2, 0, [0], 1]],
    },
  ] as { name: string; models: [number, number][]; routes: [number, number, number[], 1?][] }[]) {
    test(`first legacy growth shares each model's capacity across ${name}`, () => {
      const routeKey = (index: number) => `group/route-${index}`;
      const routeRows = routes.map(([input, output, owners, extra], index) =>
        contrib("codex", routeKey(index), 0, 0, owners.length + (extra ?? 0), {
          tokens: splitUsage({ input, output }), cost: 0,
        }));
      const stored = models.map(([input, output], owner) => {
        const keys = routes.flatMap((route, index) => route[2].includes(owner) ? [routeKey(index)] : []);
        return contrib("codex", `gpt-${owner}`, 0, 0, keys.length + Number(owner === 0), {
          tokens: splitUsage({ input, output }), cost: 0.0002, routes: keys,
        });
      });
      const initial = aggregate(stored);
      const merge = (previous: Record<string, ClientBreakdownData>, rows: Contribution[]) =>
        mergeClientBreakdownsWithRegressionGuard(
          JSON.parse(JSON.stringify(previous)), aggregate(rows), new Set(["codex"]),
        ).merged;

      function canAssign(
        available: [number, number][],
        index = 0,
        ownerIndex = 0,
        [input, output]: [number, number] = [routes[index]?.[0] ?? 0, routes[index]?.[1] ?? 0],
      ): boolean {
        if (index === routes.length) return available.every(([input, output]) => !input && !output);
        const [, , owners, extra] = routes[index];
        if (ownerIndex === owners.length) {
          return (extra ? input + output >= 1 : input + output === 0) && canAssign(available, index + 1);
        }
        const owner = owners[ownerIndex];
        for (let i = 0; i <= Math.min(input, available[owner][0]); i++) {
          for (let o = 0; o <= Math.min(output, available[owner][1]); o++) {
            if (!i && !o) continue;
            const remaining = [...available];
            remaining[owner] = [available[owner][0] - i, available[owner][1] - o];
            if (canAssign(remaining, index, ownerIndex + 1, [input - i, output - o])) return true;
          }
        }
        return false;
      }

      const [maxInput, maxOutput] = models[0];
      let possible = 0;
      let impossible = 0;
      for (let input = 0; input <= maxInput; input++) {
        for (let output = 0; output <= maxOutput; output++) {
          if (!input && !output) continue;
          const direct = contrib("codex", "gpt-0", 0, 0, 1, {
            tokens: splitUsage({ input, output }), cost: 0.0003,
          });
          const rows = [...routeRows, direct];
          const historical = canAssign([[maxInput - input, maxOutput - output], ...models.slice(1)]);
          const result = merge(initial, rows);
          const expected = initial.codex.cost + (historical ? 0 : direct.cost);
          expect(result.codex.cost, JSON.stringify(direct.tokens)).toBeCloseTo(expected, 10);
          expect(merge(initial, [...rows].reverse())).toEqual(result);
          expect(merge(result, rows)).toEqual(result);
          if (historical) possible++;
          else impossible++;
        }
      }
      expect(possible).toBeGreaterThan(0);
      expect(impossible).toBeGreaterThan(0);
    });
  }

  test("a single new message must fit one old row with its historical messages", () => {
    const row = (key: string, input: number, output: number, messages: number, routes?: string[]) =>
      contrib("codex", key, 0, 0, messages, {
        tokens: splitUsage({ input, output }), cost: key === "gpt-5" ? 0.00024 : 0, routes,
      });
    const merge = (previous: Record<string, ClientBreakdownData>, rows: Contribution[]) =>
      mergeClientBreakdownsWithRegressionGuard(
        JSON.parse(JSON.stringify(previous)), aggregate(rows), new Set(["codex"]),
      ).merged;

    for (const [input, output] of [[3, 0], [2, 1], [2, 2], [3, 2]]) {
      const routes = [row("group/a", input, output, 2), row("group/b", 0, 4, 2)];
      const initial = aggregate([row("gpt-5", input, output + 4, 4, routes.map((route) => route.modelId))]);
      for (const [addedInput, addedOutput] of [[1, 1], [2, 1], [1, 2], [0, 3]]) {
        const direct = row("gpt-5", addedInput, addedOutput, 1);
        // Enumerate every nonzero historical message for the only route that
        // could host the new record, leaving its other route unchanged.
        const possible = routes.some(({ tokens }) =>
          Array.from({ length: tokens.input + 1 }, (_, i) => i).some((i) =>
            Array.from({ length: tokens.output + 1 }, (_, o) => o).some((o) =>
              i + o > 0 && i + addedInput === tokens.input && o + addedOutput === tokens.output
            )
          )
        );
        const incoming = [...routes, direct];
        const result = merge(initial, incoming);
        expect(result.codex.cost, JSON.stringify({ input, output, addedInput, addedOutput })).toBeCloseTo(
          initial.codex.cost + (possible ? 0 : direct.cost), 10,
        );
        expect(merge(initial, [...incoming].reverse())).toEqual(result);
        expect(merge(result, [...incoming].reverse())).toEqual(result);
      }
    }
  });

  test("a different history component can contain the only added message", () => {
    const parts = (id: string, input: number, output: number, messages: number, routes?: string[]) =>
      contrib("codex", id, 0, 0, messages, {
        tokens: splitUsage({ input, output }), cost: 0.0002, routes,
      });
    const history = aggregate([
      parts("gpt-5", 4, 3, 3, ["group/a", "group/b"]),
      parts("gpt-5-mini", 1, 0, 1, ["group/c"]),
    ]);
    const incoming = [
      parts("group/a", 3, 0, 1),
      parts("group/b", 0, 2, 1),
      parts("gpt-5", 1, 1, 1),
      parts("group/c", 2, 1, 2),
    ];
    const merge = (rows: Contribution[]) =>
      mergeClientBreakdownsWithRegressionGuard(history, aggregate(rows), new Set(["codex"])).merged.codex;
    const result = merge(incoming);
    expect(result.cost).toBeCloseTo(history.codex.cost, 10);
    expect(merge([...incoming].reverse())).toEqual(result);
  });

  for (const variant of ["forced", "forced-route", "direct-growth", "ambiguous"] as const) {
    test(`single-message growth checks every history component: ${variant}`, () => {
      const row = (key: string, input: number, output: number, messages: number, cost = 0, routes?: string[]) =>
        contrib("codex", key, 0, 0, messages, {
          tokens: splitUsage({ input, output }), cost, routes, speedUsage: [],
        });
      const forced = variant === "forced" || variant === "forced-route";
      const history = aggregate([
        row("gpt-5", 100, 100, 4, 0.0012, ["group/in", "group/out"]),
        row("gpt-5-mini", 21, 20, 2, 0.000242, ["group/mini"]),
      ]);
      const incoming = [
        row("group/in", forced ? 100 : 80, 0, 2),
        row("group/out", 0, forced ? 100 : 80, forced ? 2 : 1),
        row("gpt-5", 20, 20, 1, 0.00024),
        row("group/mini", variant === "forced-route" || variant === "ambiguous" ? 21 : 1,
          variant === "forced-route" || variant === "ambiguous" ? 20 : 0,
          variant === "forced-route" || variant === "ambiguous" ? 2 : 1),
      ];
      if (variant !== "forced-route") {
        const repeat = variant === "direct-growth";
        incoming.push(row("gpt-5-mini", repeat ? 40 : 20, repeat ? 40 : 20, repeat ? 2 : 1,
          repeat ? 0.00048 : 0.00024));
      }
      const merge = (base: Record<string, ClientBreakdownData>, rows: Contribution[]) =>
        mergeClientBreakdownsWithRegressionGuard(
          JSON.parse(JSON.stringify(base)), aggregate(rows), new Set(["codex"]),
        ).merged;
      const result = merge(history, incoming);
      expect(result.codex.tokens).toBe(281);
      expect(result.codex.cost).toBeCloseTo(forced ? 0.001682 : 0.001442, 10);
      expect(merge(history, [...incoming].reverse())).toEqual(result);
      expect(merge(result, [...incoming].reverse())).toEqual(result);
      if (variant === "direct-growth") {
        expect(result.codex.legacyCodexRows?.["gpt-5-mini"]).toMatchObject({
          tokens: 80, messages: 2, quotedCost: 0.00048,
        });
        const grown = incoming.map((part) => part.modelId === "gpt-5-mini"
          ? row("gpt-5-mini", 41, 40, 3, 0.000482)
          : part);
        expect(merge(result, grown).codex.cost).toBeCloseTo(0.001444, 10);
      }
    });
  }

  for (const bindings of [255, 256, 257]) {
    test(`first legacy growth retains message and part bounds at ${bindings} route bindings`, () => {
      const keys = Array.from({ length: 5 }, (_, model) => [
        ...Array.from({ length: model === 4 ? bindings - 208 : 50 }, (_, index) => `group/${model}-${index}`),
        ...(model > 0 ? [`group/link-${model - 1}`] : []),
        ...(model < 4 ? [`group/link-${model}`] : []),
      ]);
      const legacy = new Map<string, Contribution>();
      const row = (id: string, input: number, messages: number, cost = 0, routes?: string[]) =>
        contrib("codex", id, input, 0, messages, { tokens: splitUsage({ input }), cost, routes });
      const stored = keys.map((routes, model) => {
        routes.forEach((id, index) => {
          const input = model === 0 && index === 0 ? 100 : model === 0 && index === 1 ? 101 : 1;
          const messages = model === 0 && index === 1 ? 2 : 1;
          const previous = legacy.get(id);
          legacy.set(id, row(id, input + (previous?.tokens.input ?? 0), messages + (previous?.messages ?? 0)));
        });
        return row(`gpt-${model}`, model === 0 ? 250 : routes.length, routes.length + Number(model === 0), 0.0001, routes);
      });
      expect(keys.flat().length).toBe(bindings);
      const initial = aggregate(stored);
      for (const [input, priceProven] of [[100, false], [101, true]] as const) {
        const direct = row("gpt-0", input, 1, input * 0.000002);
        const incoming = aggregate([...legacy.values(), direct]);
        const result = mergeClientBreakdownsWithRegressionGuard(initial, incoming, new Set(["codex"])).merged;
        expect(result.codex.cost).toBeCloseTo(initial.codex.cost + (priceProven ? direct.cost : 0), 10);
        const multiple = aggregate([...legacy.values(), direct, row("group/new", 1, 1, 0.000002)]);
        const grown = mergeClientBreakdownsWithRegressionGuard(initial, multiple, new Set(["codex"])).merged;
        expect(grown.codex.cost).toBeCloseTo(initial.codex.cost + 0.000002 + (priceProven ? direct.cost : 0), 10);
      }
    });
  }

  test("a new legacy quote at unchanged usage anchors only future growth", () => {
    const first = aggregate([routed(["auto/a"])]);
    const route = { ...routed(undefined, "auto/a"), cost: 0.0003 };
    const clients = new Set(["codex"]);
    const merge = (previous: Record<string, ClientBreakdownData>, model: Contribution) =>
      mergeClientBreakdownsWithRegressionGuard(previous, aggregate([model]), clients).merged;
    const baseline = merge(first, route);
    const requoted = merge(baseline, { ...route, cost: 0.0006 });
    expect(requoted.codex.cost).toBe(first.codex.cost);
    const growth = contrib("codex", "auto/a", 200, 40, 2, { cost: 0.0012 });
    const next = merge(requoted, growth);
    expect(next.codex.models["auto/a"].cost).toBeCloseTo(0.0006, 10);
    expect(merge(next, growth)).toEqual(next);
  });

  test("unambiguous single route growth keeps its key alongside ordinary growth", () => {
    const original = aggregate([routed(["group/a"])]);
    const ordinary = contrib("codex", "gpt-5-mini", 10, 2, 1, { cost: 0.00006 });
    const legacy = aggregate([contrib("codex", "group/a", 200, 20, 2, { cost: 0 }), ordinary]);
    const clients = new Set(["codex"]);
    const result = mergeClientBreakdownsWithRegressionGuard(original, legacy, clients).merged;
    expect(result.codex.models["group/a"]).toMatchObject({ tokens: 100, input: 100, messages: 1, cost: 0 });
    expect(result.codex.models["gpt-5-mini"]).toEqual(aggregate([ordinary]).codex.models["gpt-5-mini"]);
    expect(result.codex.models.unknown).toBeUndefined();
    expect(mergeClientBreakdownsWithRegressionGuard(result, legacy, clients).merged).toEqual(result);
  });

  test("conflicting ordinary increments leave the available growth unresolved in either order", () => {
    const original = aggregate([routed(["group/a"])]);
    const rows = [
      contrib("codex", "group/a", 30, 4, 1, { cost: 0 }),
      contrib("codex", "gpt-5-mini", 65, 19, 1, { cost: 0 }),
      contrib("codex", "gpt-4", 65, 19, 1, { cost: 0 }),
    ];
    for (const snapshot of [rows, [...rows].reverse()]) {
      const next = aggregate(snapshot);
      const { codex } = mergeClientBreakdownsWithRegressionGuard(original, next, new Set(["codex"])).merged;
      expect(codex.models["gpt-5"]).toEqual(original.codex.models["gpt-5"]);
      expect(Object.keys(codex.models).sort()).toEqual(["gpt-5", "unknown"]);
      expect(codex.models.unknown).toMatchObject({ tokens: 114, messages: 2, cost: 0 });
      expect(codex.tokens).toBe(next.codex.tokens);
    }
  });

  test("old ordinary rows sharing a served model key do not inflate attributed usage", () => {
    const original = aggregate([{
      ...routed(["group/a"]),
      speedUsage: [fast("reported", 136, 1)],
    }]);
    const old = [
      { ...routed(undefined, "group/a"), cost: 0 },
      contrib("codex", "gpt-5", 40, 8, 1, { cost: 0 }),
    ];
    const result = mergeClientBreakdownsWithRegressionGuard(original, aggregate(old), new Set(["codex"])).merged;
    expect(result.codex.models["gpt-5"]).toEqual(original.codex.models["gpt-5"]);
    expect(result.codex.models.unknown).toMatchObject({ tokens: 64, messages: 1 });
    expect(result.codex.tokens).toBe(200);
  });

  test("does not interpret Windows drive-relative paths as model, provider or route identifiers", () => {
    for (const path of ["C:synthetic-private/usage.jsonl", "c:/private/usage.jsonl", "C:\\private\\usage.jsonl"]) {
      expect(validateSubmission(submission([routed(undefined, path)])).errors).not.toEqual([]);
      expect(validateSubmission(submission([{...routed(), providerId: path}])).errors).not.toEqual([]);
    }
    expect(validateSubmission(submission([routed(["group/C:private/file.jsonl"])])).errors).not.toEqual([]);
    expect(validateSubmission(submission([routed(["auto/openai/gpt-6.1:fast+"], "openai/gpt-6.1:fast+")])).errors).toEqual([]);
  });

  test("corrected history replaces the routing key without counting usage twice", () => {
    const stored = aggregate([routed(undefined, "group/a")]);
    const corrected = aggregate([routed(["group/a"])]);
    const clients = new Set(["codex"]);
    const { merged } = mergeClientBreakdownsWithRegressionGuard(stored, corrected, clients);
    expect(merged.codex.tokens).toBe(136);
    expect(Object.keys(merged.codex.models)).toEqual(["gpt-5"]);
    expect("routes" in merged.codex).toBe(false);
    for (const routes of [undefined, [], ["auto/b"]]) {
      const next = mergeClientBreakdownsWithRegressionGuard(merged, aggregate([routed(routes)]), clients);
      expect(next.merged.codex.models["gpt-5"].routes).toEqual(routes ?? ["group/a"]);
    }
  });
});

describe("speedUsage submission contract", () => {
  test("legacy payloads validate and keep their previous hash (absent or empty)", () => {
    expect(hashOf(legacyClients())).toBe(LEGACY_HASH);
    const empty = legacyClients().map((c) => ({ ...c, speedUsage: [] }));
    expect(hashOf(empty)).toBe(LEGACY_HASH);
  });

  test("accepts mixed reported/selected speeds and stores them on the nested model only", () => {
    const codex = withRevision(
      contrib("codex", "gpt-5", 1000, 200, 4, {
        speedUsage: [
          { speed: "ultrafast", source: "selected", tokens: 100, messages: 1 },
          fast("reported", 600, 2),
          { speed: "standard", source: "reported", tokens: 300, messages: 1 },
        ],
      }),
      2
    );
    const result = validateSubmission(submission([codex]));
    expect(result.errors).toEqual([]);

    const day = result.data!.contributions[0];
    const aggregated = aggregateIncomingClientBreakdowns(
      day.clients.map((c) => ({
        client: c.client,
        modelId: c.modelId,
        breakdown: clientContributionToBreakdownData(c),
        provenance: c.provenance,
      }))
    );
    expect(aggregated.codex.tokens).toBe(1216);
    expect("speedUsage" in aggregated.codex).toBe(false);
    expect(aggregated.codex.models["gpt-5"].tokens).toBe(1216);
    // Canonical (speed, source) order; uncovered 216 tokens remain Unknown.
    expect(aggregated.codex.models["gpt-5"].speedUsage).toEqual([
      { speed: "standard", source: "reported", tokens: 300, messages: 1 },
      { speed: "fast", source: "reported", tokens: 600, messages: 2 },
      { speed: "ultrafast", source: "selected", tokens: 100, messages: 1 },
    ]);
  });

  test("speed metadata alone changes the hash; entry order does not", () => {
    const tagged = (entries: unknown[]) =>
      legacyClients().map((c) => (c.client === "codex" ? { ...c, speedUsage: entries } : c));
    const a = hashOf(tagged([fast("reported", 600, 2), fast("selected", 100, 1)]));
    const b = hashOf(tagged([fast("selected", 100, 1), fast("reported", 600, 2)]));
    const c = hashOf(tagged([fast("reported", 601, 2), fast("selected", 100, 1)]));
    expect(a).not.toBe(LEGACY_HASH);
    expect(a).toBe(b);
    expect(c).not.toBe(a);
  });

  test("rejects invalid counts, duplicate pairs, unknown values, and over-total sums", () => {
    const invalid: unknown[][] = [
      [fast("reported", -1, 0)],
      [fast("reported", 1.5, 0)],
      [fast("reported", Number.MAX_SAFE_INTEGER + 1, 0)],
      [fast("reported", 10, 1), fast("reported", 20, 1)],
      [{ speed: "turbo", source: "reported", tokens: 1, messages: 0 }],
      [{ speed: "fast", source: "guessed", tokens: 1, messages: 0 }],
      // Contribution totals: 1216 tokens, 4 messages.
      [fast("reported", 1000, 1), fast("selected", 217, 1)],
      [fast("reported", 10, 3), fast("selected", 10, 2)],
      Array.from({ length: 7 }, () => fast("reported", 0, 0)),
    ];
    for (const speedUsage of invalid) {
      const result = validateSubmission(
        submission([contrib("codex", "gpt-5", 1000, 200, 4, { speedUsage })])
      );
      expect(result.valid).toBe(false);
    }

    // Exactly the totals is fine (all usage known).
    const exact = validateSubmission(
      submission([
        contrib("codex", "gpt-5", 1000, 200, 4, {
          speedUsage: [fast("reported", 1000, 3), fast("selected", 216, 1)],
        }),
      ])
    );
    expect(exact.errors).toEqual([]);
  });
});

describe("speedUsage storage merges", () => {
  const model = (tokens: number, messages: number, speedUsage?: SpeedUsage[]) => ({
    tokens,
    cost: 1,
    input: tokens,
    output: 0,
    cacheRead: 0,
    cacheWrite: 0,
    reasoning: 0,
    messages,
    ...(speedUsage ? { speedUsage } : {}),
  });

  test("incoming contributions for one model sum per pair without changing totals", () => {
    const first: SpeedUsage[] = [{ speed: "fast", source: "reported", tokens: 40, messages: 1 }];
    const aggregated = aggregateIncomingClientBreakdowns([
      { client: "claude", modelId: "opus", breakdown: model(100, 2, first) },
      {
        client: "claude",
        modelId: "opus",
        breakdown: model(50, 1, [
          { speed: "fast", source: "reported", tokens: 10, messages: 1 },
          { speed: "standard", source: "selected", tokens: 5, messages: 0 },
        ]),
      },
      { client: "claude", modelId: "sonnet", breakdown: model(30, 1) },
    ]);
    expect(Object.keys(aggregated.claude.models).sort()).toEqual(["opus", "sonnet"]);
    expect(aggregated.claude.tokens).toBe(180);
    expect(aggregated.claude.models.opus.tokens).toBe(150);
    expect(aggregated.claude.models.opus.speedUsage).toEqual([
      { speed: "standard", source: "selected", tokens: 5, messages: 0 },
      { speed: "fast", source: "reported", tokens: 50, messages: 2 },
    ]);
    expect("speedUsage" in aggregated.claude.models.sonnet).toBe(false);
    // Inputs are not mutated.
    expect(first).toEqual([{ speed: "fast", source: "reported", tokens: 40, messages: 1 }]);
  });

  test("legacy kilocode/kilo alias folding merges speed metadata", () => {
    const client = (m: ReturnType<typeof model>): ClientBreakdownData => ({
      ...model(m.tokens, m.messages),
      models: { k2: m },
    });
    const normalized = normalizeClientBreakdownAliases({
      kilocode: client(model(10, 1, [{ speed: "fast", source: "selected", tokens: 4, messages: 1 }])),
      kilo: client(model(20, 1, [{ speed: "fast", source: "selected", tokens: 6, messages: 1 }])),
    });
    expect(Object.keys(normalized)).toEqual(["kilo"]);
    expect(normalized.kilo.tokens).toBe(30);
    expect(normalized.kilo.models.k2.speedUsage).toEqual([
      { speed: "fast", source: "selected", tokens: 10, messages: 2 },
    ]);
  });

  test("legacy resubmits add usage without erasing speed; explicit empty clears it", () => {
    const stored: Record<string, ClientBreakdownData> = {
      claude: {
        ...model(100, 2),
        models: { opus: model(100, 2, [{ speed: "fast", source: "reported", tokens: 100, messages: 2 }]) },
        provenance: { schemaVersion: 1, messageCount: 2, modelCount: 1 },
      },
    };
    const incoming = aggregateIncomingClientBreakdowns([
      {
        client: "claude",
        modelId: "opus",
        breakdown: model(120, 3),
        provenance: { schemaVersion: 1, messageCount: 3, modelCount: 1 },
      },
    ]);

    const merged = mergeClientBreakdownsWithRegressionGuard(stored, incoming, new Set(["claude"]));
    expect(merged.warnings).toEqual([]);
    expect(merged.merged.claude.tokens).toBe(120);
    expect(merged.merged.claude.models.opus.speedUsage).toEqual([
      { speed: "fast", source: "reported", tokens: 100, messages: 2 },
    ]);
    expect(incoming.claude.models.opus.speedUsage).toBeUndefined();

    const reclassified = aggregateIncomingClientBreakdowns([{
      client: "claude", modelId: "opus",
      breakdown: clientContributionToBreakdownData({
        modelId: "opus", tokens: { input: 120, output: 0, cacheRead: 0, cacheWrite: 0 },
        cost: 1, messages: 3, speedUsage: [],
      }),
    }]);
    const cleared = mergeClientBreakdownsWithRegressionGuard(stored, reclassified, new Set(["claude"]));
    expect(cleared.merged.claude.models.opus.speedUsage).toEqual([]);
  });
});

describe("speed tier rows", () => {
  test("no known speed yields no rows", () => {
    expect(getSpeedTierRows(undefined)).toEqual([]);
    expect(getSpeedTierRows([])).toEqual([]);
    expect(getSpeedTierRows([{ speed: "fast", source: "reported", tokens: 0, messages: 0 }])).toEqual([]);
  });

  test("sums sources per speed in canonical order with no unknown row", () => {
    const rows = getSpeedTierRows([
      { speed: "ultrafast", source: "selected", tokens: 10, messages: 1 },
      { speed: "fast", source: "selected", tokens: 20, messages: 1 },
      { speed: "standard", source: "reported", tokens: 30, messages: 2 },
      { speed: "fast", source: "reported", tokens: 25, messages: 1 },
    ]);
    expect(rows).toEqual([
      { speed: "standard", sources: ["reported"], tokens: 30, messages: 2 },
      { speed: "fast", sources: ["reported", "selected"], tokens: 45, messages: 2 },
      { speed: "ultrafast", sources: ["selected"], tokens: 10, messages: 1 },
    ]);
  });

  test("a single known speed yields one row", () => {
    expect(getSpeedTierRows([{ speed: "standard", source: "reported", tokens: 100, messages: 4 }])).toEqual([
      { speed: "standard", sources: ["reported"], tokens: 100, messages: 4 },
    ]);
  });

  test("60 of 100 model tokens format as 60%, not a renormalized 100%", () => {
    const totalTokens = 100;
    const rows = getSpeedTierRows([
      { speed: "fast", source: "reported", tokens: 60, messages: 2 },
    ]);
    expect(rows.map((row) => row.speed)).toEqual(["fast"]);
    // Same share ProfileModels and the day tooltip pass in: tier tokens over
    // model tokens. formatWholePercents rounds those parts to their own sum.
    expect(
      formatWholePercents(
        rows.map((row) => (totalTokens > 0 ? (row.tokens / totalTokens) * 100 : 0)),
      ),
    ).toEqual(["60%"]);
  });
});
