/**
 * Generate src/lib/og/fonts.generated.ts from Google Fonts.
 *
 * The share-card renderer (Satori) cannot use next/font and has no font of its
 * own beyond Noto Sans, so the faces the site uses are inlined as base64. That
 * keeps `/api/og` free of filesystem reads and outbound fetches, which matters
 * because the same route runs under standalone Node and under Workers.
 *
 * Two font groups come out of this:
 *
 * - the Latin faces, `latin` subset only;
 * - shared CJK subset chunks (Noto Sans JP), subsetted to the characters the
 *   card actually has to draw: every ideograph and kana in the `og` catalogue,
 *   all `wrapped.personas.*.title` strings (en / zh-CN / ja), compact number
 *   units (`万亿億兆`), the most common 800 hanzi, and the kana block.
 *
 * The CJK face is Noto Sans JP for both Chinese and Japanese because it carries
 * the full hanzi set *and* kana — a Simplified-Chinese face has no kana at all,
 * and two faces would double the payload for a few glyph-shape differences
 * nobody reads on a 600px thumbnail.
 *
 * Google Fonts' `text=` parameter silently falls back to 124 pre-split full-font
 * `@font-face` slices once the request exceeds ~800 CJK characters, and Satori
 * only uses one font buffer per `(family, weight, style)` tuple. We therefore
 * chunk the character set into batches of <= 550 characters, collect every WOFF
 * `url(...)` returned for each batch, emit each chunk under its own family name
 * in `OG_CJK_FONT_FAMILIES`, and verify the resulting WOFF `cmap` tables cover
 * 100% of required CJK glyphs.
 *
 * Satori takes TTF/OTF/WOFF (not WOFF2).
 *
 * Run with: bun scripts/generate-og-fonts.ts
 */
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { inflateSync } from "node:zlib";
import wrappedEn from "../src/lib/i18n/messages/wrapped/en";
import wrappedJa from "../src/lib/i18n/messages/wrapped/ja";
import wrappedZhCN from "../src/lib/i18n/messages/wrapped/zh-CN";

const here = dirname(fileURLToPath(import.meta.url));
const outFile = join(here, "../src/lib/og/fonts.generated.ts");

const FACES = [
  { family: "Geist", query: "Geist", weight: 500 },
  { family: "Geist", query: "Geist", weight: 600 },
  { family: "JetBrains Mono", query: "JetBrains+Mono", weight: 600 },
] as const;

/** How many of the common hanzi to carry for display names. */
const CJK_HANZI_LIMIT = 800;

/**
 * Max CJK characters per Google Fonts `text=` request. Staying well under
 * Google's ~800-character threshold guarantees dynamic subset WOFF responses
 * instead of falling back to 100+ static unicode-range slices.
 */
const CJK_TEXT_CHUNK_SIZE = 550;

const CJK_CHAR_RE = /[\u3000-\u9fff\u3040-\u30ff\uff00-\uffef]/;

/** Compact number unit characters used by Intl.NumberFormat in zh-CN and ja. */
const COMPACT_NUMBER_UNITS = "万亿億兆";

// An old WebKit UA makes the css2 API answer with WOFF rather than WOFF2.
const LEGACY_UA =
  "Mozilla/5.0 (Windows NT 6.1) AppleWebKit/534.30 (KHTML, like Gecko) Safari/534.30";

async function latinWoffUrl(query: string, weight: number): Promise<string> {
  const res = await fetch(
    `https://fonts.googleapis.com/css2?family=${query}:wght@${weight}&display=swap`,
    { headers: { "User-Agent": LEGACY_UA } },
  );
  if (!res.ok) throw new Error(`css2 ${query}@${weight}: ${res.status}`);
  const css = await res.text();
  const block = css.split("/* latin */")[1];
  const url = block?.match(/src:\s*url\(([^)]+)\)\s*format\('woff'\)/)?.[1];
  if (!url) throw new Error(`no latin woff for ${query}@${weight}`);
  return url;
}

function collectCjkChars(text: string, target: Set<string>) {
  for (const char of text) {
    if (CJK_CHAR_RE.test(char)) target.add(char);
  }
}

/**
 * The characters the CJK face must be able to draw.
 *
 * Ordered as: required UI/card strings (`og` catalogue + `wrapped.personas.*.title`
 * across en / zh-CN / ja + compact number units `万亿億兆`), then the common
 * hanzi, then the kana block.
 */
async function cjkCharacters(): Promise<{ all: string[]; required: Set<string> }> {
  const dir = join(here, "../src/lib/i18n/messages/og");
  const required = new Set<string>();
  const seen = new Set<string>();

  const addRequired = (text: string) => {
    collectCjkChars(text, required);
    collectCjkChars(text, seen);
  };

  for (const file of ["zh-CN.ts", "ja.ts"]) {
    addRequired(await Bun.file(join(dir, file)).text());
  }

  for (const catalog of [wrappedEn, wrappedZhCN, wrappedJa]) {
    const personas = catalog.personas;
    if (!personas) continue;
    for (const entry of Object.values(personas)) {
      if (entry && typeof entry === "object" && "title" in entry && typeof entry.title === "string") {
        addRequired(entry.title);
      }
    }
  }

  addRequired(COMPACT_NUMBER_UNITS);

  // The hanzi list is checked in beside this script rather than decoded here:
  // Bun's TextDecoder has no `gbk`, and transpiling GB2312 by hand for 800
  // characters is more code than a file. `og-cjk-hanzi.txt` is the first 800 of
  // GB2312 level 1 (the 3755 most common hanzi) in row order — the tail of a
  // display name, not a dictionary.
  const hanzi = (await Bun.file(join(here, "og-cjk-hanzi.txt")).text()).slice(
    0,
    CJK_HANZI_LIMIT,
  );
  for (const char of hanzi) {
    if (/[\u4e00-\u9fff]/.test(char)) seen.add(char);
  }

  for (let code = 0x3041; code <= 0x3096; code++) seen.add(String.fromCodePoint(code));
  for (let code = 0x30a1; code <= 0x30fa; code++) seen.add(String.fromCodePoint(code));
  seen.add("\u30fb"); // ・
  seen.add("\u30fc"); // ー

  return { all: [...seen], required };
}

/** Extract all mapped Unicode codepoints from a WOFF 1.0 binary's `cmap` table. */
function woffCodepoints(buf: Buffer): Set<number> {
  const numTables = buf.readUInt16BE(12);
  let cmapBuf: Buffer | null = null;
  for (let i = 0; i < numTables; i++) {
    const off = 44 + i * 20;
    const tag = buf.toString("ascii", off, off + 4);
    const offset = buf.readUInt32BE(off + 4);
    const compLen = buf.readUInt32BE(off + 8);
    const origLen = buf.readUInt32BE(off + 12);
    if (tag === "cmap") {
      const slice = buf.subarray(offset, offset + compLen);
      cmapBuf = compLen < origLen ? inflateSync(slice) : slice;
      break;
    }
  }
  const codepoints = new Set<number>();
  if (!cmapBuf) return codepoints;

  const numSubtables = cmapBuf.readUInt16BE(2);
  for (let i = 0; i < numSubtables; i++) {
    const subOff = cmapBuf.readUInt32BE(4 + i * 8 + 4);
    const format = cmapBuf.readUInt16BE(subOff);
    if (format === 4) {
      const segCount = cmapBuf.readUInt16BE(subOff + 6) / 2;
      for (let s = 0; s < segCount; s++) {
        const endCode = cmapBuf.readUInt16BE(subOff + 14 + s * 2);
        const startCode = cmapBuf.readUInt16BE(subOff + 16 + segCount * 2 + s * 2);
        if (startCode === 0xffff) break;
        for (let c = startCode; c <= endCode; c++) codepoints.add(c);
      }
    } else if (format === 12) {
      const nGroups = cmapBuf.readUInt32BE(subOff + 12);
      for (let g = 0; g < nGroups; g++) {
        const start = cmapBuf.readUInt32BE(subOff + 16 + g * 12);
        const end = cmapBuf.readUInt32BE(subOff + 16 + g * 12 + 4);
        for (let c = start; c <= end; c++) codepoints.add(c);
      }
    }
  }
  return codepoints;
}

async function fetchGoogleCjkChunks(
  familyQuery: string,
  chars: string[],
): Promise<Buffer[]> {
  const seenUrls = new Set<string>();
  const chunks: Buffer[] = [];

  for (let i = 0; i < chars.length; i += CJK_TEXT_CHUNK_SIZE) {
    const batch = chars.slice(i, i + CJK_TEXT_CHUNK_SIZE).join("");
    const res = await fetch(
      `https://fonts.googleapis.com/css2?family=${familyQuery}:wght@600&text=${encodeURIComponent(batch)}&display=swap`,
      { headers: { "User-Agent": LEGACY_UA } },
    );
    if (!res.ok) throw new Error(`css2 ${familyQuery} batch ${i}: ${res.status}`);
    const css = await res.text();
    const urls = [...css.matchAll(/url\(([^)]+)\)/g)].map((match) =>
      match[1].replace(/^['"]|['"]$/g, ""),
    );
    if (urls.length === 0) throw new Error(`no woff for ${familyQuery} batch ${i}`);
    if (urls.length > 10) {
      throw new Error(
        `Google Fonts fell back to ${urls.length} static slices for ${familyQuery} batch ${i} (${batch.length} chars); reduce CJK_TEXT_CHUNK_SIZE`,
      );
    }

    for (const url of urls) {
      if (seenUrls.has(url)) continue;
      seenUrls.add(url);
      const fontRes = await fetch(url);
      if (!fontRes.ok) throw new Error(`${familyQuery} woff fetch failed: ${fontRes.status}`);
      chunks.push(Buffer.from(await fontRes.arrayBuffer()));
    }
  }

  return chunks;
}

const entries: string[] = [];
for (const face of FACES) {
  const url = await latinWoffUrl(face.query, face.weight);
  const bytes = Buffer.from(await (await fetch(url)).arrayBuffer());
  console.log(`${face.family} ${face.weight}: ${bytes.length} bytes`);
  entries.push(
    `  { name: ${JSON.stringify(face.family)}, weight: ${face.weight}, data: ${JSON.stringify(bytes.toString("base64"))} },`,
  );
}

const { all: allCjkChars, required: requiredCjkChars } = await cjkCharacters();
const coveredCodepoints = new Set<number>();
const cjkFamilies: string[] = [];

const jpChunks = await fetchGoogleCjkChunks("Noto+Sans+JP", allCjkChars);
for (let i = 0; i < jpChunks.length; i++) {
  const bytes = jpChunks[i];
  const family = i === 0 ? "Noto Sans JP" : `Noto Sans JP ${i + 1}`;
  cjkFamilies.push(family);
  const cps = woffCodepoints(bytes);
  for (const cp of cps) coveredCodepoints.add(cp);
  console.log(`${family} (CJK subset): ${bytes.length} bytes (${cps.size} glyphs)`);
  entries.push(
    `  { name: ${JSON.stringify(family)}, weight: 600, data: ${JSON.stringify(bytes.toString("base64"))} },`,
  );
}

// Noto Sans JP omits Simplified-Chinese-only hanzi (e.g. 总/结/节/师/缓/专/亿).
// Fetch every remaining character from Noto Sans SC so both zh-CN and ja render
// completely offline with zero missing glyphs.
const scOnlyChars = allCjkChars.filter(
  (char) => !coveredCodepoints.has(char.codePointAt(0)!),
);
if (scOnlyChars.length > 0) {
  const scChunks = await fetchGoogleCjkChunks("Noto+Sans+SC", scOnlyChars);
  for (let i = 0; i < scChunks.length; i++) {
    const bytes = scChunks[i];
    const family = i === 0 ? "Noto Sans SC" : `Noto Sans SC ${i + 1}`;
    cjkFamilies.push(family);
    const cps = woffCodepoints(bytes);
    for (const cp of cps) coveredCodepoints.add(cp);
    console.log(`${family} (CJK SC fallback): ${bytes.length} bytes (${cps.size} glyphs)`);
    entries.push(
      `  { name: ${JSON.stringify(family)}, weight: 600, data: ${JSON.stringify(bytes.toString("base64"))} },`,
    );
  }
}

const missingRequired = [...requiredCjkChars].filter(
  (char) => !coveredCodepoints.has(char.codePointAt(0)!),
);
if (missingRequired.length > 0) {
  throw new Error(
    `Generated CJK WOFFs are missing ${missingRequired.length} required characters: ${missingRequired.join("")}`,
  );
}
console.log(
  `Verified 100% coverage of ${requiredCjkChars.size} required CJK characters across ${coveredCodepoints.size} total CJK glyphs.`,
);

writeFileSync(
  outFile,
  `/**
 * AUTO-GENERATED by scripts/generate-og-fonts.ts — do not edit by hand.
 * Latin WOFF subsets of the site's faces plus shared CJK subset chunks, inlined
 * for the Open Graph renderer.
 * Regenerate with: bun scripts/generate-og-fonts.ts
 */

export interface OgFontSource {
  name: string;
  weight: 500 | 600;
  /** Base64-encoded WOFF. */
  data: string;
}

export const OG_CJK_FONT_FAMILIES = ${JSON.stringify(cjkFamilies)} as const;

export const OG_FONT_SOURCES: OgFontSource[] = [
${entries.join("\n")}
];
`,
);
console.log(`wrote ${outFile}`);
