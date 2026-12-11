import { revalidatePath, revalidateTag } from "next/cache";
import { DEFAULT_LOCALE, LOCALES } from "@/lib/i18n/config";
import { normalizeUsernameCacheKey } from "@/lib/db/usernameLookup";
import { WRAPPED_YEAR } from "./compute";

export const WRAPPED_RANKINGS_CACHE_TAG = "wrapped-rankings";
export const SUPPORTED_WRAPPED_YEARS = [WRAPPED_YEAR] as const;

export function wrappedUserCacheTag(username: string): string {
  return `wrapped:${normalizeUsernameCacheKey(username)}`;
}

export function wrappedRankingsYearCacheTag(year: number): string {
  return `wrapped-rankings:${year}`;
}

/**
 * Synchronously hard-expire every Wrapped cache entry tied to `username` and
 * the shared annual ranking snapshots (`{ expire: 0 }`, never SWR `"max"`),
 * plus every localized page path and API route variant.
 *
 * Used whenever account visibility changes, submitted data is wiped, or an
 * account is deleted so private or removed data never lingers in shared caches.
 */
export function revalidateWrappedCache(username: string): void {
  const canonical = username;
  const lower = normalizeUsernameCacheKey(username);
  const variants = canonical === lower ? [canonical] : [canonical, lower];

  revalidateTag(wrappedUserCacheTag(username), { expire: 0 });
  revalidateTag(WRAPPED_RANKINGS_CACHE_TAG, { expire: 0 });
  for (const year of SUPPORTED_WRAPPED_YEARS) {
    revalidateTag(wrappedRankingsYearCacheTag(year), { expire: 0 });
    for (const variant of variants) {
      for (const locale of LOCALES) {
        const prefix = locale === DEFAULT_LOCALE ? "" : `/${locale}`;
        revalidatePath(`${prefix}/u/${variant}/wrapped/${year}`);
      }
      revalidatePath(`/api/users/${variant}/wrapped/${year}`);
    }
  }
}
