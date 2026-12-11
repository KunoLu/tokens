/// <reference types="bun-types" />
import { describe, expect, mock, test } from "bun:test";
import * as schema from "@/lib/db/schema";

const tagCalls: Array<[string, unknown]> = [];
const pathCalls: string[] = [];
const cacheEntries: Array<{ key: string; tags: string[] }> = [];

mock.module("next/cache", () => ({
  unstable_cache: (
    fn: (...args: unknown[]) => unknown,
    key: string[],
    options: { tags?: string[] },
  ) => {
    cacheEntries.push({ key: key.join("|"), tags: options?.tags ?? [] });
    return fn;
  },
  revalidateTag: (tag: string, profile: unknown) => {
    tagCalls.push([tag, profile]);
  },
  revalidatePath: (path: string) => {
    pathCalls.push(path);
  },
}));

let selectQueue: unknown[][] = [];

function queryChain(result: unknown[] = []) {
  const builder: unknown = new Proxy(
    {},
    {
      get: (_target, prop) => {
        if (prop === "then") {
          return (
            resolve: (value: unknown) => unknown,
            reject: (error: unknown) => unknown,
          ) => Promise.resolve(result).then(resolve, reject);
        }
        return () => builder;
      },
    },
  );
  return builder;
}

mock.module("@/lib/db", () => ({
  ...schema,
  db: {
    select: () => queryChain(selectQueue.shift() ?? []),
    update: () => queryChain([]),
    delete: () => queryChain([{ id: "u1" }]),
    execute: async () => [{ user_id: "u1", rank: 1 }],
    transaction: async (fn: (tx: unknown) => Promise<unknown>) =>
      fn({
        update: () => queryChain([]),
        delete: () => queryChain([{ id: "sub1" }]),
      }),
  },
}));

mock.module("@/lib/auth/requestSession", () => ({
  getSessionFromRequest: async () => ({ id: "u1", username: "Alice" }),
}));

mock.module("@/lib/auth/personalTokens", () => ({
  authenticatePersonalToken: async () => ({
    status: "valid",
    userId: "u1",
    username: "Alice",
  }),
}));

mock.module("@/lib/auth/readTokens", () => ({
  READ_TOKEN_PREFIX: "tkr_",
  DEFAULT_READ_TOKEN_NAME: "Read token",
  issueReadTokenInTransaction: async () => ({
    id: "rt1",
    name: "default",
    token: "tt_read_secret",
    createdAt: new Date("2026-12-12"),
  }),
  normalizeReadTokenName: (name: unknown) => name ?? "default",
  verifyReadTokenForUser: async () => false,
}));

const { PRIVATE_CACHE_CONTROL, revalidateUserVisibility } = await import("@/lib/privacy");
const { PATCH: patchPrivacy } = await import("@/app/api/settings/privacy/route");
const { POST: postMePrivate } = await import("@/app/api/me/private/route");
const { DELETE: deleteAccount } = await import("@/app/api/settings/account/route");
const { DELETE: deleteSubmittedData } = await import("@/app/api/settings/submitted-data/route");
const { getWrappedResponse, loadPublicWrappedForPage } = await import("./getWrappedData");

function resetCalls() {
  tagCalls.length = 0;
  pathCalls.length = 0;
  cacheEntries.length = 0;
  selectQueue = [];
}

function expectWrappedHardExpired(usernameLower: string) {
  expect(tagCalls).toContainEqual([`wrapped:${usernameLower}`, { expire: 0 }]);
  expect(tagCalls).toContainEqual(["wrapped-rankings", { expire: 0 }]);
  expect(tagCalls).toContainEqual(["wrapped-rankings:2026", { expire: 0 }]);

  // Wrapped tags must never use SWR `"max"` invalidation on privacy/deletion paths.
  const wrappedCalls = tagCalls.filter(([tag]) => tag.startsWith("wrapped"));
  expect(wrappedCalls.length).toBeGreaterThanOrEqual(3);
  for (const [, profile] of wrappedCalls) {
    expect(profile).toEqual({ expire: 0 });
    expect(profile).not.toBe("max");
  }
}

describe("wrapped privacy and deletion cache hard invalidation", () => {
  test("revalidateUserVisibility hard-expires wrapped user and ranking tags and localized paths", () => {
    resetCalls();
    revalidateUserVisibility("Alice");
    expectWrappedHardExpired("alice");
    expect(pathCalls).toContain("/u/Alice/wrapped/2026");
    expect(pathCalls).toContain("/zh-CN/u/Alice/wrapped/2026");
    expect(pathCalls).toContain("/ja/u/Alice/wrapped/2026");
    expect(pathCalls).toContain("/u/alice/wrapped/2026");
    expect(pathCalls).toContain("/api/users/alice/wrapped/2026");
  });

  test("PATCH /api/settings/privacy hard-expires wrapped tags with { expire: 0 }", async () => {
    resetCalls();
    const res = await patchPrivacy(
      new Request("https://tokens.test/api/settings/privacy", {
        method: "PATCH",
        body: JSON.stringify({ private: true }),
      }),
    );
    expect(res.status).toBe(200);
    expectWrappedHardExpired("alice");
  });

  test("POST /api/me/private hard-expires wrapped tags with { expire: 0 }", async () => {
    resetCalls();
    const res = await postMePrivate(
      new Request("https://tokens.test/api/me/private", {
        method: "POST",
        headers: { Authorization: "Bearer tt_submit_secret" },
        body: JSON.stringify({}),
      }),
    );
    expect(res.status).toBe(200);
    expectWrappedHardExpired("alice");
  });

  test("DELETE /api/settings/submitted-data hard-expires wrapped tags with { expire: 0 }", async () => {
    resetCalls();
    const res = await deleteSubmittedData(
      new Request("https://tokens.test/api/settings/submitted-data", {
        method: "DELETE",
      }),
    );
    expect(res.status).toBe(200);
    expectWrappedHardExpired("alice");
  });

  test("DELETE /api/settings/account hard-expires wrapped tags with { expire: 0 }", async () => {
    resetCalls();
    const res = await deleteAccount(
      new Request("https://tokens.test/api/settings/account", {
        method: "DELETE",
      }),
    );
    expect(res.status).toBe(200);
    expectWrappedHardExpired("alice");
  });

  test("loadPublicWrappedForPage registers the exact wrapped tags invalidated above", async () => {
    resetCalls();
    selectQueue = [
      [
        {
          id: "u1",
          username: "Alice",
          displayName: "Alice",
          avatarUrl: null,
          createdAt: new Date("2026-01-01T00:00:00Z"),
          bannedAt: null,
          banReason: null,
          isPrivate: false,
        },
      ],
      [], // daily rows
      [], // device rows
      [], // submission meta
    ];

    const result = await loadPublicWrappedForPage("Alice", 2026);
    expect(result.kind).toBe("data");

    const allRegisteredTags = cacheEntries.flatMap((e) => e.tags);
    expect(allRegisteredTags).toContain("wrapped:alice");
    expect(allRegisteredTags).toContain("wrapped-rankings");
    expect(allRegisteredTags).toContain("wrapped-rankings:2026");
  });

  test("private user 308 canonical redirect sets PRIVATE_CACHE_CONTROL", async () => {
    resetCalls();
    selectQueue = [
      [
        {
          id: "u1",
          username: "Alice",
          displayName: "Alice",
          avatarUrl: null,
          createdAt: new Date("2026-01-01T00:00:00Z"),
          bannedAt: null,
          banReason: null,
          isPrivate: true,
        },
      ],
      [{ userId: "u1" }], // getSessionUserIdFromRequest owner lookup
    ];

    const res = await getWrappedResponse(
      new Request("https://tokens.test/api/users/alice/wrapped/2026?token=tkr_secret", {
        headers: { cookie: "tt_session=valid_session" },
      }),
      "alice",
      2026,
    );

    expect(res.status).toBe(308);
    expect(res.headers.get("Cache-Control")).toBe(PRIVATE_CACHE_CONTROL);
    expect(res.headers.get("location")).toBe(
      "https://tokens.test/api/users/Alice/wrapped/2026?token=tkr_secret",
    );
  });

  test("public user 308 canonical redirect does not set PRIVATE_CACHE_CONTROL", async () => {
    resetCalls();
    selectQueue = [
      [
        {
          id: "u1",
          username: "Alice",
          displayName: "Alice",
          avatarUrl: null,
          createdAt: new Date("2026-01-01T00:00:00Z"),
          bannedAt: null,
          banReason: null,
          isPrivate: false,
        },
      ],
    ];

    const res = await getWrappedResponse(
      new Request("https://tokens.test/api/users/alice/wrapped/2026"),
      "alice",
      2026,
    );

    expect(res.status).toBe(308);
    expect(res.headers.get("Cache-Control")).not.toBe(PRIVATE_CACHE_CONTROL);
    expect(res.headers.get("location")).toBe(
      "https://tokens.test/api/users/Alice/wrapped/2026",
    );
  });
});
