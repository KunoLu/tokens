/**
 * Fixed-window limiter for register / login / forgot-password /
 * resend-verification: 10 requests per minute per IP. Public usage has a
 * separate shared budget of 60 requests per minute per IP.
 *
 * Default store is the in-process map. Docker/self-host does not set Upstash
 * env, so that path is unchanged. Both UPSTASH_REDIS_REST_URL and
 * UPSTASH_REDIS_REST_TOKEN must be set before the same window is enforced in
 * Upstash instead. Keys include the limiter scope and environment so
 * Preview and Production do not share a bucket on one Redis. A Redis error
 * or timeout fails closed and does not fall through to the process map —
 * that would split the budget across isolates.
 *
 * Client IP, default: first X-Forwarded-For hop, else 0.0.0.0. The self-host
 * reverse proxy overwrites XFF; a client must not pick its own bucket. Do NOT
 * honor CF-Connecting-IP on that path.
 *
 * VERCEL=1 (set by the platform) or TRUST_PROXY=1|true|yes: prefer
 * x-vercel-forwarded-for, then x-real-ip. Vercel writes those; an outer proxy
 * can rewrite x-forwarded-for, so XFF is only the fallback. Still never
 * CF-Connecting-IP.
 */
import { Ratelimit } from "@upstash/ratelimit";
import { Redis } from "@upstash/redis";

const WINDOW_MS = 60_000;
const limits = { auth: 10, "public-usage": 60 } as const;
type Scope = keyof typeof limits;
const MAX_BUCKETS = 10_000;
const UPSTASH_TIMEOUT_MS = 2_000;

type Bucket = { count: number; resetAt: number };
const memoryBuckets: Record<Scope, Map<string, Bucket>> = {
  auth: new Map(),
  "public-usage": new Map(),
};

function firstHop(header: string | null): string {
  return header?.split(",")[0]?.trim() || "";
}

function trustPlatformIp(): boolean {
  const trust = process.env.TRUST_PROXY?.trim().toLowerCase();
  return (
    process.env.VERCEL === "1" ||
    trust === "1" ||
    trust === "true" ||
    trust === "yes"
  );
}

export function clientIp(request: Request): string {
  if (trustPlatformIp()) {
    const platform =
      firstHop(request.headers.get("x-vercel-forwarded-for")) ||
      request.headers.get("x-real-ip")?.trim() ||
      "";
    if (platform) return platform;
  }
  return firstHop(request.headers.get("x-forwarded-for")) || "0.0.0.0";
}

function upstashConfigured(): boolean {
  return Boolean(
    process.env.UPSTASH_REDIS_REST_URL?.trim() &&
      process.env.UPSTASH_REDIS_REST_TOKEN?.trim(),
  );
}

const shared = new Map<Scope, { prefix: string; limiter: Ratelimit }>();

function upstashLimiter(scope: Scope): Ratelimit {
  const url = process.env.UPSTASH_REDIS_REST_URL?.trim();
  const token = process.env.UPSTASH_REDIS_REST_TOKEN?.trim();
  if (!url || !token) {
    throw new Error("Upstash rate limiter is not configured");
  }
  const prefix = `tokens:${scope}:${process.env.VERCEL_ENV || "local"}`;
  const existing = shared.get(scope);
  if (existing?.prefix === prefix) return existing.limiter;

  const limiter = new Ratelimit({
    redis: new Redis({ url, token }),
    limiter: Ratelimit.fixedWindow(limits[scope], "60 s"),
    prefix,
    timeout: UPSTASH_TIMEOUT_MS,
    analytics: false,
  });
  shared.set(scope, { prefix, limiter });
  return limiter;
}

function memoryAllowed(scope: Scope, key: string): boolean {
  const buckets = memoryBuckets[scope];
  const now = Date.now();
  let bucket = buckets.get(key);
  if (!bucket || bucket.resetAt <= now) {
    if (buckets.size >= MAX_BUCKETS) {
      // At capacity: evict expired entries, and if the map is still full fail
      // closed rather than grow without bound — a flood of distinct IPs must
      // not grow memory or turn every request into a full-map scan.
      for (const [k, b] of buckets) {
        if (b.resetAt <= now) buckets.delete(k);
      }
      if (buckets.size >= MAX_BUCKETS) return false;
    }
    bucket = { count: 0, resetAt: now + WINDOW_MS };
    buckets.set(key, bucket);
  }
  bucket.count += 1;

  return bucket.count <= limits[scope];
}

async function sharedAllowed(scope: Scope, key: string): Promise<boolean> {
  try {
    const result = await upstashLimiter(scope).limit(key);
    // The library opens on timeout by default; keep the configured limit.
    if (result.reason === "timeout") {
      console.error("[rateLimit] Upstash timed out; denying");
      return false;
    }
    void result.pending.catch((error: unknown) => {
      console.error("[rateLimit] Upstash pending failed", error);
    });
    return result.success;
  } catch (error) {
    console.error("[rateLimit] Upstash limiter failed", error);
    return false;
  }
}

async function rateLimitAllowed(scope: Scope, request: Request): Promise<boolean> {
  const key = clientIp(request);
  if (upstashConfigured()) return sharedAllowed(scope, key);
  return memoryAllowed(scope, key);
}

export function authRateLimitAllowed(request: Request): Promise<boolean> {
  return rateLimitAllowed("auth", request);
}

export function publicUsageRateLimitAllowed(request: Request): Promise<boolean> {
  return rateLimitAllowed("public-usage", request);
}
