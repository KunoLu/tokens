import { expect, test } from "bun:test";
import { getPeriodDateRange, periodCacheKey } from "./getLeaderboard";

test("year includes leap day and uses UTC instead of the viewer's date", () => {
  expect(getPeriodDateRange("year", new Date("2024-03-01T01:00:00+08:00"))).toEqual({
    start: "2024-01-01",
    end: "2024-02-29",
  });
});

test("year and last-year switch at midnight UTC", () => {
  const before = new Date("2024-12-31T23:59:59.999Z");
  const midnight = new Date("2025-01-01T00:00:00Z");

  expect(getPeriodDateRange("year", before)).toEqual({ start: "2024-01-01", end: "2024-12-31" });
  expect(getPeriodDateRange("last-year", before)).toEqual({ start: "2023-01-01", end: "2023-12-31" });
  expect(getPeriodDateRange("year", midnight)).toEqual({ start: "2025-01-01", end: "2025-01-01" });
  expect(getPeriodDateRange("last-year", midnight)).toEqual({ start: "2024-01-01", end: "2024-12-31" });
});

test("both annual cache entries switch at UTC New Year", () => {
  const before = new Date("2024-12-31T23:59:59.999Z");
  const midnight = new Date("2025-01-01T00:00:00Z");
  for (const period of ["year", "last-year"] as const) {
    expect(periodCacheKey(period, undefined, undefined, midnight))
      .not.toBe(periodCacheKey(period, undefined, undefined, before));
  }
});
