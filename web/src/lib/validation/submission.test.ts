/// <reference types="bun-types" />
import { describe, expect, test } from "bun:test";
import {
  maxSupportedParserRevision,
  optedInMcpServers,
  validateSubmission,
} from "./submission";
import {
  aggregateIncomingClientBreakdowns,
  applyAuthoritativeClientCoverage,
  clientContributionToBreakdownData,
  mergeClientBreakdownsWithRegressionGuard,
  type ClientBreakdownData,
} from "../db/helpers";
import {
  SOURCE_COLORS,
  SOURCE_DISPLAY_NAMES,
  SOURCE_LOGOS,
  SUPPORTED_CLIENTS,
} from "../constants";

// One client, one model, one day; totals are derived so only the revision
// under test can make the payload invalid.
function submissionAt(client: string, revision: number, input = 1000) {
  const tokens = { input, output: 100, cacheRead: 0, cacheWrite: 0, reasoning: 0 };
  const total = input + 100;
  const range = { start: "2026-10-01", end: "2026-10-01" };
  return {
    meta: { generatedAt: "2026-10-02T00:00:00Z", version: "1.0.0", dateRange: range },
    device: { id: "device-1" },
    clientManifest: {
      schemaVersion: 1,
      clients: [{ client, parserRevision: revision }],
    },
    summary: {
      totalTokens: total,
      totalCost: 1,
      totalDays: 1,
      activeDays: 1,
      averagePerDay: 1,
      maxCostInSingleDay: 1,
      clients: [client],
      models: ["gpt-5"],
    },
    years: [{ year: "2026", totalTokens: total, totalCost: 1, range }],
    contributions: [
      {
        date: "2026-10-01",
        totals: { tokens: total, cost: 1, messages: 2 },
        intensity: 1,
        tokenBreakdown: tokens,
        clients: [
          {
            client,
            modelId: "gpt-5",
            tokens,
            cost: 1,
            messages: 2,
            provenance: { schemaVersion: revision, messageCount: 2, modelCount: 1 },
          },
        ],
      },
    ],
  };
}

function breakdownAt(revision: number, tokens: number): ClientBreakdownData {
  return {
    tokens,
    cost: 1,
    input: tokens,
    output: 0,
    cacheRead: 0,
    cacheWrite: 0,
    reasoning: 0,
    messages: 2,
    models: {},
    provenance: { schemaVersion: revision, messageCount: 2, modelCount: 1 },
  };
}

test("accepts ARTEX as a distinct client", () => {
  expect(validateSubmission(submissionAt("artex", 1)).valid).toBe(true);
});

test("accepts Devin Cloud as a client", () => {
  expect(validateSubmission(submissionAt("devin-cloud", 1)).valid).toBe(true);
});

test("registers all 69 web clients while retaining historical source metadata", () => {
  expect(SUPPORTED_CLIENTS).toHaveLength(69);
  for (const client of ["mizar", "freehand", "vibe"] as const) {
    expect(SUPPORTED_CLIENTS).toContain(client);
    expect(validateSubmission(submissionAt(client, 1)).valid).toBe(true);
  }
  expect(SOURCE_DISPLAY_NAMES.artex).toBe("ARTEX");
  expect(SOURCE_COLORS.artex).toBe("#126A9B");
  expect(SOURCE_LOGOS.artex).toBe("/clients/client-artex.png");
  expect(SOURCE_COLORS.mizar).toBe("#7C3AED");
  expect(SOURCE_DISPLAY_NAMES["factory-cloud"]).toBe("Factory Cloud");
  expect(SOURCE_COLORS["factory-cloud"]).toBe("#1F1D1C");
  expect(SOURCE_LOGOS["factory-cloud"]).toBe("/clients/client-droid.png");
  expect(SOURCE_DISPLAY_NAMES["devin-cloud"]).toBe("Devin Cloud");
  expect(SOURCE_COLORS["devin-cloud"]).toBe("#334155");
  expect(SOURCE_LOGOS["devin-cloud"]).toBe("/clients/client-devin.jpg");
});

test.each([
  ["raven", "Raven", "/clients/client-raven.png"],
  ["raycast-agents", "Raycast Agents", "/clients/client-raycast-agents.png"],
  ["alma", "Alma", "/clients/client-generic.svg"],
  ["new-api", "New API", "/clients/client-generic.svg"],
  ["zhanlu", "湛卢", "/clients/client-zhanlu.png"],
  ["ada", "Ada", "/clients/client-ada.svg"],
] as const)("lists %s with its deployment-served icon", (client, name, logo) => {
  expect(SUPPORTED_CLIENTS).toContain(client);
  expect(SOURCE_DISPLAY_NAMES[client]).toBe(name);
  expect(SOURCE_LOGOS[client]).toBe(logo);
});

describe("per-client parser revision caps", () => {
  test("caps are pinned per client", () => {
    expect(maxSupportedParserRevision("codex")).toBe(4);
    // missuo/tokens#109: Devin CLI rows sharing a request_id count once.
    expect(maxSupportedParserRevision("devin-cli")).toBe(2);
    expect(maxSupportedParserRevision("hermes")).toBe(2);
    expect(maxSupportedParserRevision("amp")).toBe(2);
    expect(maxSupportedParserRevision("antigravity")).toBe(2);
    expect(maxSupportedParserRevision("antigravity-cli")).toBe(3);
    // missuo/tokens#152: OpenCode claude-agent rows yield to Claude transcripts.
    expect(maxSupportedParserRevision("opencode")).toBe(2);
    expect(maxSupportedParserRevision("devin-desktop")).toBe(1);
    expect(maxSupportedParserRevision("devin-cloud")).toBe(1);
    expect(maxSupportedParserRevision("artex")).toBe(1);
    expect(maxSupportedParserRevision("factory-cloud")).toBe(1);
    expect(maxSupportedParserRevision("claude")).toBe(1);
    // Prototype keys are not clients with a raised cap.
    expect(maxSupportedParserRevision("constructor")).toBe(1);
  });

  for (const [client, cap] of [
    ["codex", 4],
    ["devin-cli", 2],
    ["hermes", 2],
    ["amp", 2],
    ["antigravity", 2],
    ["antigravity-cli", 3],
    ["opencode", 2],
    ["qoder", 1],
    ["kwwk", 1],
    ["trae-cli", 1],
    ["raven", 1],
    ["raycast-agents", 1],
    ["alma", 1],
    ["new-api", 1],
    ["zhanlu", 1],
    ["ada", 1],
    ["artex", 1],
    ["factory-cloud", 1],
    ["devin-cloud", 1],
    ["claude", 1],
  ] as const) {
    test(`${client} accepts revision ${cap} and rejects ${cap + 1}`, () => {
      expect(validateSubmission(submissionAt(client, cap)).errors).toEqual([]);
      const rejected = validateSubmission(submissionAt(client, cap + 1)).errors.join("\n");
      expect(rejected).toContain(`${client} provenance schemaVersion must be at most ${cap}`);
      expect(rejected).toContain(`${client} parserRevision must be at most ${cap}`);
    });
  }

  test("Antigravity CLI revision 3 corrects inflated totals and rejects an older replay", () => {
    const client = "antigravity-cli";
    const revision = maxSupportedParserRevision(client);
    const updatedClients = new Set([client]);
    const original = { [client]: breakdownAt(2, 220) };
    const { merged } = mergeClientBreakdownsWithRegressionGuard(
      original, { [client]: breakdownAt(revision, 150) }, updatedClients
    );
    expect(merged[client].tokens).toBe(150);
    expect(merged[client].provenance?.schemaVersion).toBe(3);
    const replay = mergeClientBreakdownsWithRegressionGuard(merged, original, updatedClients);
    expect(replay.merged[client].tokens).toBe(150);
  });

  for (const client of [
    "devin-cli",
    "hermes",
    "amp",
    "antigravity",
    "antigravity-cli",
    "opencode",
  ]) {
    test(`${client} revision 2 corrects the day without letting an old replay restore it`, () => {
      expect(validateSubmission(submissionAt(client, 1)).errors).toEqual([]);
      const clients = new Set([client]);
      const original = { [client]: breakdownAt(1, 3000) };
      const merge = (existing: typeof original, revision: number, tokens: number) =>
        mergeClientBreakdownsWithRegressionGuard(
          existing, { [client]: breakdownAt(revision, tokens) }, clients
        ).merged;

      expect(merge(original, 1, 1000)[client].tokens).toBe(3000);
      const corrected = merge(original, 2, 1000);
      expect(corrected[client].tokens).toBe(1000);
      expect(corrected[client].provenance?.schemaVersion).toBe(2);
      expect(merge(corrected, 1, 3000)[client].tokens).toBe(1000);
    });
  }
});

function submission(extra: Record<string, unknown> = {}) {
  const tokens = { input: 600, output: 400, cacheRead: 0, cacheWrite: 0, reasoning: 0 };
  return {
    meta: {
      generatedAt: "2026-10-13T00:00:00.000Z",
      version: "1.0.0",
      dateRange: { start: "2026-10-12", end: "2026-10-12" },
    },
    device: { id: "dev_laptop", name: "laptop" },
    summary: {
      totalTokens: 1000,
      totalCost: 0.5,
      totalDays: 1,
      activeDays: 1,
      averagePerDay: 1000,
      maxCostInSingleDay: 0.5,
      clients: ["codex"],
      models: ["gpt-5"],
    },
    years: [],
    contributions: [
      {
        date: "2026-10-12",
        totals: { tokens: 1000, cost: 0.5, messages: 1 },
        intensity: 1,
        tokenBreakdown: tokens,
        clients: [{ client: "codex", modelId: "gpt-5", tokens, cost: 0.5, messages: 1 }],
      },
    ],
    ...extra,
  };
}

describe("client identifiers", () => {
  test("factory-cloud client id validates", () => {
    const payload = submission();
    payload.summary.clients = ["factory-cloud"];
    payload.contributions[0].clients[0].client = "factory-cloud";
    expect(validateSubmission(payload).valid).toBe(true);
  });
});

describe("MCP server names opt-in (#121)", () => {
  test("an old CLI's payload still validates, but its names are dropped", () => {
    const payload = submission({ mcpServers: ["example-internal-service"] });
    expect(validateSubmission(payload).valid).toBe(true);
    expect(optedInMcpServers(payload)).toBeNull();
  });

  test("a payload without MCP fields validates and stores no names", () => {
    const payload = submission();
    expect(validateSubmission(payload).valid).toBe(true);
    expect(optedInMcpServers(payload)).toBeNull();
  });

  test("names are kept only with mcpServersOptIn: true", () => {
    const payload = submission({
      mcpServersOptIn: true,
      mcpServers: ["github", "", 7, "slack"],
    });
    expect(validateSubmission(payload).valid).toBe(true);
    expect(optedInMcpServers(payload)).toEqual(["github", "slack"]);
  });

  test("an explicit opt-out or an empty list stores no names", () => {
    expect(
      optedInMcpServers(submission({ mcpServersOptIn: false, mcpServers: ["github"] })),
    ).toBeNull();
    expect(optedInMcpServers(submission({ mcpServersOptIn: true, mcpServers: [] }))).toBeNull();
    expect(optedInMcpServers(submission({ mcpServersOptIn: true }))).toBeNull();
    expect(optedInMcpServers(null)).toBeNull();
  });

  test("a non-boolean opt-in signal is rejected", () => {
    expect(validateSubmission(submission({ mcpServersOptIn: "yes" })).valid).toBe(false);
  });
});

const adaReplacement = {
  client: "ada",
  parserRevision: 1,
  coverage: {
    mode: "full",
    start: "2026-09-30",
    end: "2026-10-01",
    missingData: "tombstone",
  },
};

test("Ada anchored replacement lowers usage and tombstones only missing dates in coverage", () => {
  const payload = submissionAt("ada", 1, 20);
  const validation = validateSubmission({
    ...payload,
    clientManifest: { schemaVersion: 1, clients: [adaReplacement] },
  });
  const entry = validation.data?.clientManifest?.clients[0];
  if (!validation.valid || !validation.data || !entry?.coverage) {
    throw new Error(`Expected valid Ada replacement: ${validation.errors.join("; ")}`);
  }

  const [day] = validation.data.contributions;
  const [contribution] = day.clients;
  const corrected = aggregateIncomingClientBreakdowns([{
    client: contribution.client,
    modelId: contribution.modelId,
    breakdown: clientContributionToBreakdownData(contribution),
    provenance: contribution.provenance,
  }]);
  const stored = { ada: breakdownAt(1, 300), codex: breakdownAt(1, 40) };
  const coverages = [{ client: entry.client, parserRevision: entry.parserRevision, ...entry.coverage }];
  const mergeDate = (date: string, incoming: Record<string, ClientBreakdownData>) => {
    const { mergeBase, tombstonedClients } =
      applyAuthoritativeClientCoverage(stored, incoming, date, coverages);
    const { merged } =
      mergeClientBreakdownsWithRegressionGuard(mergeBase, incoming, new Set(Object.keys(incoming)));
    return { merged, tombstonedClients };
  };

  const anchored = mergeDate(day.date, corrected);
  expect(anchored.merged.ada.tokens).toBe(120);
  expect(anchored.merged.codex).toEqual(stored.codex);
  expect(anchored.tombstonedClients).toEqual([]);

  expect(mergeDate("2026-09-30", {})).toEqual({
    merged: { codex: stored.codex },
    tombstonedClients: ["ada"],
  });
  for (const date of ["2026-09-29", "2026-10-02"]) {
    expect(mergeDate(date, {})).toEqual({ merged: stored, tombstonedClients: [] });
  }
});

test("Ada full coverage requires a contribution when the entire payload is empty", () => {
  const payload = submissionAt("ada", 1);
  const validation = validateSubmission({
    ...payload,
    summary: {
      totalTokens: 0,
      totalCost: 0,
      totalDays: 0,
      activeDays: 0,
      averagePerDay: 0,
      maxCostInSingleDay: 0,
      clients: [],
      models: [],
    },
    years: [],
    contributions: [],
    clientManifest: { schemaVersion: 1, clients: [adaReplacement] },
  });
  expect(validation.valid).toBe(false);
  expect(validation.errors).toEqual([
    "clientManifest.clients.0.coverage: full coverage for ada requires at least one submitted contribution",
  ]);
});

test("Codex contributions cannot anchor Ada full coverage", () => {
  const payload = submissionAt("codex", 1);
  const validation = validateSubmission({
    ...payload,
    clientManifest: {
      ...payload.clientManifest,
      clients: [...payload.clientManifest.clients, adaReplacement],
    },
  });
  expect(validation.valid).toBe(false);
  expect(validation.errors).toEqual([
    "clientManifest.clients.1.coverage: full coverage for ada requires at least one submitted contribution",
  ]);
});

test("Codex correction honors scoped replacement without disabling same-device protection", () => {
  const stored = { codex: breakdownAt(4, 66), claude: breakdownAt(1, 40) };
  const corrected = { codex: breakdownAt(4, 33) };
  const clients = new Set(["codex"]);
  const coverage = [{ client: "codex", parserRevision: 4, start: "2026-12-01", end: "2026-12-02" }];

  expect(mergeClientBreakdownsWithRegressionGuard(stored, corrected, clients).merged.codex.tokens).toBe(66);
  expect(mergeClientBreakdownsWithRegressionGuard(stored, {}, clients).merged.codex.tokens).toBe(66);

  const inRange = applyAuthoritativeClientCoverage(stored, corrected, "2026-12-01", coverage);
  expect(inRange.tombstonedClients).toEqual([]);
  const merged = mergeClientBreakdownsWithRegressionGuard(inRange.mergeBase, corrected, clients).merged;
  expect(merged.codex.tokens).toBe(33);
  expect(merged.codex.provenance?.schemaVersion).toBe(4);
  expect(merged.claude).toEqual(stored.claude);

  const missing = applyAuthoritativeClientCoverage(stored, {}, "2026-12-02", coverage);
  expect(missing.tombstonedClients).toEqual(["codex"]);
  expect(missing.mergeBase).toEqual({ claude: stored.claude });
  for (const date of ["2026-11-30", "2026-12-03"]) {
    const outside = applyAuthoritativeClientCoverage(stored, {}, date, coverage);
    expect(outside.tombstonedClients).toEqual([]);
    expect(outside.mergeBase).toEqual(stored);
  }
});
