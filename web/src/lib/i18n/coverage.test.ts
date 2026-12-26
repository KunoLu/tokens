import { describe, expect, test } from "bun:test";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { resolveMessages } from "./messages";
import docsEn from "./messages/docs/en";
import docsZh from "./messages/docs/zh-CN";
import docsJa from "./messages/docs/ja";
import wrappedEn from "./messages/wrapped/en";
import wrappedZh from "./messages/wrapped/zh-CN";
import wrappedJa from "./messages/wrapped/ja";

/**
 * `TranslationKey` is a plain string on purpose (see translate.ts), so a typo'd
 * key compiles fine and renders the key itself to a user. This test is the net
 * for that: every literal key handed to `t()` (or carried in a `*Keys` table)
 * must resolve to a string in the English catalogue.
 *
 * And the fork namespaces (auth / teams / teamboard, plus the fork-owned docs
 * and legal) ship complete zh-CN and ja translations, so for those the
 * fall back to English is a bug, not a grace period: every leaf in en must
 * exist in all three locales there.
 */

const SRC = join(import.meta.dir, "../..");

function* walk(dir: string): Generator<string> {
  for (const entry of readdirSync(dir)) {
    if (entry === "node_modules" || entry.startsWith(".")) continue;
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) yield* walk(full);
    else if (/\.(ts|tsx)$/.test(entry)) yield full;
  }
}

const KEY_PATTERN = /["'`]((?:nav|common|leaderboard|teamboard|profile|settings|meta|footer|errors|docs|legal|auth|teams|og|wrapped)\.[a-zA-Z0-9]+(?:\.[a-zA-Z0-9]+)*)["'`]/g;

function collectKeys(): Set<string> {
  const keys = new Set<string>();
  for (const file of walk(SRC)) {
    const rel = relative(SRC, file);
    if (rel.startsWith("lib/i18n/")) continue;
    if (rel.includes(".test.")) continue;
    for (const match of readFileSync(file, "utf8").matchAll(KEY_PATTERN)) {
      keys.add(match[1]);
    }
  }
  return keys;
}

function readPath(messages: unknown, key: string): unknown {
  let node = messages;
  for (const segment of key.split(".")) {
    if (node === null || typeof node !== "object") return undefined;
    node = (node as Record<string, unknown>)[segment];
  }
  return node;
}

describe("catalogue coverage", () => {
  const keys = collectKeys();

  test("every referenced key exists in the source catalogue", () => {
    const en = resolveMessages("en");
    const missing = [...keys].filter((key) => typeof readPath(en, key) !== "string");
    expect(missing).toEqual([]);
  });

  test("fork namespaces are fully translated (no silent English fallback)", () => {
    const zh = resolveMessages("zh-CN");
    const ja = resolveMessages("ja");
    const forkKeys = [...keys].filter((key) =>
      ["auth", "teams", "teamboard", "docs", "legal"].includes(key.split(".")[0]),
    );
    expect(forkKeys.length).toBeGreaterThan(100);
    for (const key of forkKeys) {
      expect(typeof readPath(zh, key), `zh-CN missing ${key}`).toBe("string");
      expect(typeof readPath(ja, key), `ja missing ${key}`).toBe("string");
    }
  });

  test("every docs translation retains all three history-refresh commands", () => {
    for (const { upgradeRefreshHint } of [docsEn, docsZh, docsJa]) {
      expect(upgradeRefreshHint.match(/\{\w+\}/g)?.sort()).toEqual([
        "{grokReplace}", "{replace}", "{submit}",
      ]);
    }
  });

  test("wrapped namespace has complete zh-CN and ja translations", () => {
    const collectLeafKeys = (obj: Record<string, unknown>, prefix = ""): string[] => {
      const out: string[] = [];
      for (const [k, v] of Object.entries(obj)) {
        const next = prefix ? `${prefix}.${k}` : k;
        if (typeof v === "string") out.push(next);
        else if (v && typeof v === "object") out.push(...collectLeafKeys(v as Record<string, unknown>, next));
      }
      return out;
    };

    const enLeaves = collectLeafKeys(wrappedEn as unknown as Record<string, unknown>);
    expect(enLeaves.length).toBeGreaterThan(100);
    for (const key of enLeaves) {
      expect(typeof readPath(wrappedZh, key), `wrapped zh-CN missing ${key}`).toBe("string");
      expect(typeof readPath(wrappedJa, key), `wrapped ja missing ${key}`).toBe("string");
    }
  });

  test("catalogue values carry no stray escape backslashes", () => {
    // Regression: teamboard.en noSearchDesc shipped as \\\"{q}\\\" and rendered
    // a literal backslash before each quote. No catalogue value should ever
    // contain a backslash; the English string keeps plain double quotes.
    for (const locale of ["en", "zh-CN", "ja"] as const) {
      const value = readPath(resolveMessages(locale), "teamboard.noSearchDesc");
      expect(typeof value).toBe("string");
      expect(value as string).not.toContain("\\");
    }
    expect(readPath(resolveMessages("en"), "teamboard.noSearchDesc")).toBe(
      'No developer matches "{q}" for this period.',
    );
  });
});
