"use client";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { CONTAINER } from "@/components/layout/Container";
import { ProfileView } from "@/components/profile/ProfileView";
import { ProfileToday } from "@/components/profile/ProfileToday";
import { ProfileEmbedDialog } from "@/components/profile/ProfileEmbedDialog";
import { cn } from "@/lib/utils";
import { useLocale, useT } from "@/components/layout/LocaleProvider";
import { localizeHref } from "@/lib/i18n/config";
import { richText } from "@/lib/i18n/rich";

import { useEffect, useId, useMemo, useRef, useState } from "react";
import { useRouter } from "nextjs-toploader/app";
import {
  createContributionRangeOptions,
  getContributionDayForDate,
  getDefaultContributionDate,
  ProfileContributionBreakdown,
  ProfileContributionGraph,
  ProfileDevices,
  ProfileHabits,
  ProfileModels,
  ProfileUsageChart,
  reconcileContributionSelectionRange,
  resolveContributionRange,
  resolveContributionSelectedDate,
  TokenBreakdown,
  type ModelUsage,
  type ProfileDevice,
  type ProfileStatsData,
  type ProfileContributionView,
  type ProfileSocialLink,
  type ProfileUser,
  ProfileMembership,
} from "@/components/profile";
import type { DailyContribution } from "@/lib/types";
import type { ProfileMembership as ProfileMembershipData } from "@/lib/teams/profileMembership";
import {
  dateStringInTimeZone,
  detectBrowserTimeZone,
  resolveViewerTimeZone,
} from "@/lib/timezone";
import type { ProfileViewProps } from "@/components/profile/ProfileView";
import { useSettings } from "@/lib/useSettings";

type ProfilePeriod = "all" | "week" | "month";

export interface ProfileData {
  user: {
    id: string;
    username: string;
    displayName: string | null;
    avatarUrl: string | null;
    createdAt: string;
    rank: number | null;
  };
  stats: {
    totalTokens: number;
    totalCost: number;
    inputTokens: number;
    outputTokens: number;
    cacheReadTokens: number;
    cacheWriteTokens: number;
    reasoningTokens?: number;
    submissionCount: number;
    activeDays: number;
    sessionCount: number;
  };
  dateRange: {
    start: string | null;
    end: string | null;
  };
  chartRange?: {
    start: string | null;
    end: string | null;
  };
  updatedAt: string | null;
  clients: string[];
  models: string[];
  mcpServers?: string[];
  hasBackfill?: boolean;
  archives?: ProfileViewProps["archives"];
  modelUsage?: ModelUsage[];
  contributions: DailyContribution[];
  period?: ProfilePeriod;
}

function getProfileChartRange(
  period: ProfilePeriod,
  apiRange: ProfileData["dateRange"],
  chartRange: ProfileData["chartRange"],
): { start: string | null; end: string | null } {
  return period === "all" ? (chartRange ?? apiRange) : apiRange;
}

interface ProfilePageClientProps {
  initialData: ProfileData;
  initialDevices?: ProfileDevice[];
  socialLinks?: ProfileSocialLink[];
  username: string;
  membership?: ProfileMembershipData | null;
}

const EARLY_ADOPTERS = ["code-yeongyu", "gtg7784", "qodot"];

export default function ProfilePageClient({
  initialData,
  initialDevices,
  socialLinks,
  username,
  membership,
}: ProfilePageClientProps) {
  const router = useRouter();
  const t = useT();
  const locale = useLocale();
  const [isEmbedOpen, setIsEmbedOpen] = useState(false);
  const [devices, setDevices] = useState(initialDevices);
  const [data, setData] = useState(initialData);
  // undefined until the session answer lands: guests and not-yet-loaded
  // viewers both fall through to the browser's detected zone.
  const [savedTimeZone, setSavedTimeZone] = useState<string | null | undefined>(
    undefined,
  );

  useEffect(() => {
    setData(initialData);
  }, [initialData]);

  useEffect(() => {
    let cancelled = false;
    async function refreshOwnerDevices() {
      const sessionResponse = await fetch("/api/auth/session");
      if (!sessionResponse.ok) return;
      const session = (await sessionResponse.json()) as {
        user?: { username?: string; timezone?: string | null } | null;
      };
      // The viewer's own override, needed on every profile they open — not
      // just their own (issue #21, rule 3).
      if (!cancelled) setSavedTimeZone(session.user?.timezone ?? null);
      if (session.user?.username?.toLowerCase() !== username.toLowerCase()) return;
      const devicesResponse = await fetch(`/api/users/${encodeURIComponent(username)}/devices`);
      if (!devicesResponse.ok || cancelled) return;
      const payload = (await devicesResponse.json()) as { devices?: ProfileDevice[] };
      if (!cancelled && Array.isArray(payload.devices)) setDevices(payload.devices);
    }
    void refreshOwnerDevices().catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [username]);

  const [contributionView, setContributionView] =
    useState<ProfileContributionView>("2d");
  const {
    paletteName: contributionPalette,
    setPalette: setContributionPalette,
  } = useSettings();
  const contributionBreakdownId = useId();

  // The redesigned shell renders models as a table rather than a chart.
  const modelRows = useMemo(
    () =>
      (data.modelUsage ?? []).map((m) => ({
        name: m.model,
        tokens: Number(m.tokens ?? 0),
        cost: Number(m.cost ?? 0),
      })),
    [data.modelUsage]
  );
  const period = data.period ?? "all";
  const rollingChartRange = useMemo(
    () => getProfileChartRange(period, data.dateRange, data.chartRange),
    [period, data.chartRange, data.dateRange],
  );
  const contributionRangeOptions = useMemo(
    () =>
      period === "all"
        ? createContributionRangeOptions(
            data.contributions,
            rollingChartRange.start,
            rollingChartRange.end,
            t("profile.graph.recentYear"),
          )
        : [],
    [data.contributions, period, rollingChartRange, t],
  );
  const [contributionRangeValue, setContributionRangeValue] =
    useState("recent");
  const selectedContributionRange = useMemo(
    () =>
      resolveContributionRange(
        contributionRangeOptions,
        contributionRangeValue,
      ),
    [contributionRangeOptions, contributionRangeValue],
  );
  const chartRange = useMemo(
    () =>
      selectedContributionRange
        ? {
            start: selectedContributionRange.startDate,
            end: selectedContributionRange.endDate,
          }
        : rollingChartRange,
    [rollingChartRange, selectedContributionRange],
  );
  const contributionSelectionEnd = useMemo(() => {
    if (!chartRange.end || !rollingChartRange.end) return chartRange.end;
    return chartRange.end > rollingChartRange.end
      ? rollingChartRange.end
      : chartRange.end;
  }, [chartRange.end, rollingChartRange.end]);
  const contributionRangeIdentity = `${chartRange.start ?? ""}:${chartRange.end ?? ""}`;
  const [contributionSelection, setContributionSelection] = useState<{
    date: string | null;
    rangeIdentity: string;
  }>(() => ({ date: null, rangeIdentity: contributionRangeIdentity }));
  const reconciledContributionSelection = reconcileContributionSelectionRange(
    contributionSelection,
    contributionRangeIdentity,
  );
  if (reconciledContributionSelection !== contributionSelection) {
    setContributionSelection(reconciledContributionSelection);
  }
  const defaultContributionDate = useMemo(
    () =>
      getDefaultContributionDate(
        data.contributions,
        chartRange.start,
        contributionSelectionEnd,
        locale,
      ),
    [data.contributions, chartRange.start, contributionSelectionEnd, locale],
  );
  const selectedContributionDate = resolveContributionSelectedDate(
    reconciledContributionSelection,
    contributionRangeIdentity,
    defaultContributionDate,
  );
  const selectedContributionDay = useMemo(
    () =>
      getContributionDayForDate(data.contributions, selectedContributionDate),
    [data.contributions, selectedContributionDate],
  );

  // The viewer's own calendar date, in the viewer's zone: the saved account
  // setting when there is one, otherwise the browser's detection — never the
  // profile owner's zone (issue #21). Contribution days are calendar dates
  // in each submitter's pinned bucketing timezone, so the comparison that
  // means anything here is against another calendar date, not an instant.
  //
  // Resolved after mount rather than during render: the clock and the zone
  // give the server and the browser different answers, which would be a
  // hydration mismatch. Until they land the day card just does not claim to
  // be today, which is the safe direction to be wrong in.
  const [detectedTimeZone, setDetectedTimeZone] = useState<string | null>(null);
  useEffect(() => {
    setDetectedTimeZone(detectBrowserTimeZone());
  }, []);
  const viewerTimeZone = resolveViewerTimeZone(savedTimeZone, detectedTimeZone);
  const [viewerLocalDate, setViewerLocalDate] = useState<string | null>(null);
  useEffect(() => {
    if (viewerTimeZone) {
      setViewerLocalDate(dateStringInTimeZone(new Date(), viewerTimeZone));
    }
  }, [viewerTimeZone]);

  // The ISR payload carries ranges bucketed by the server's UTC date — it
  // cannot know the viewer. When the viewer-zone today disagrees with the
  // range end, refetch once with `tz` so the chart and the week/month filter
  // follow the viewer (issue #21). Equal ends mean the UTC answer was
  // already right; for UTC viewers that is always true, so they never
  // refetch and nothing changes for them. The once-per-key guard stops a
  // skewed viewer clock from looping: if the refetched range still disagrees
  // with the local clock, the server's answer stands.
  const tzRefetchedFor = useRef<string | null>(null);
  useEffect(() => {
    if (!viewerTimeZone || !viewerLocalDate) return;
    const serverEnd = data.chartRange?.end ?? null;
    if (!serverEnd || serverEnd === viewerLocalDate) return;
    const refetchKey = `${period}:${username}:${viewerTimeZone}`;
    if (tzRefetchedFor.current === refetchKey) return;
    tzRefetchedFor.current = refetchKey;
    let cancelled = false;
    fetch(
      `/api/users/${encodeURIComponent(username)}?period=${period}&tz=${encodeURIComponent(viewerTimeZone)}`,
    )
      .then(async (response) => {
        if (!response.ok || cancelled) return;
        const payload = (await response.json()) as ProfileData;
        if (!cancelled) setData(payload);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [
    viewerTimeZone,
    viewerLocalDate,
    data.chartRange?.end,
    period,
    username,
  ]);

  /**
   * The card at the top is about today and nothing else.
   *
   * It used to render `selectedContributionDay` — the same day the graph's
   * breakdown renders — so clicking a cell updated two cards with the same
   * three figures, one of them scrolled far out of view above the graph. Total
   * tokens, cost and message count appeared twice on the page for the same day.
   *
   * `viewerLocalDate` is only known after mount, so the server render falls
   * back to the range's end. For the default range that *is* today, which keeps
   * the first paint from showing zeros and then filling in.
   */
  const todayContributionDate = viewerLocalDate ?? defaultContributionDate;
  const todayContributionDay = useMemo(
    () =>
      getContributionDayForDate(data.contributions, todayContributionDate),
    [data.contributions, todayContributionDate],
  );
  // The calendar day before, whatever "today" resolved to. Built in UTC so
  // that subtracting a day is plain arithmetic on the date, with no DST hour
  // to land on the wrong side of midnight.
  const yesterdayContributionDate = useMemo(() => {
    if (!todayContributionDate || !/^\d{4}-\d{2}-\d{2}$/.test(todayContributionDate)) {
      return null;
    }
    const [year, month, day] = todayContributionDate.split("-").map(Number);
    return new Date(Date.UTC(year, month - 1, day - 1)).toISOString().slice(0, 10);
  }, [todayContributionDate]);
  const yesterdayContributionDay = useMemo(
    () =>
      getContributionDayForDate(data.contributions, yesterdayContributionDate),
    [data.contributions, yesterdayContributionDate],
  );

  const user: ProfileUser = useMemo(
    () => ({
      username: data.user.username,
      displayName: data.user.displayName,
      avatarUrl: data.user.avatarUrl,
      createdAt: data.user.createdAt,
      rank: data.user.rank,
    }),
    [data.user],
  );

  const stats: ProfileStatsData = useMemo(
    () => ({
      totalTokens: data.stats.totalTokens,
      totalCost: data.stats.totalCost,
      inputTokens: data.stats.inputTokens,
      outputTokens: data.stats.outputTokens,
      cacheReadTokens: data.stats.cacheReadTokens,
      cacheWriteTokens: data.stats.cacheWriteTokens,
      reasoningTokens: data.stats.reasoningTokens ?? 0,
      activeDays: data.stats.activeDays,
      submissionCount: data.stats.submissionCount,
      sessionCount: data.stats.sessionCount,
    }),
    [data.stats],
  );

  const showResubmitBanner =
    EARLY_ADOPTERS.includes(data.user.username) &&
    data.stats.submissionCount === 1;

  return (
    <>
      {showResubmitBanner && (
        <div className={cn(CONTAINER, "pt-6")}>
          <Alert>
            <AlertTitle>{t("profile.resubmit.title")}</AlertTitle>
            <AlertDescription>
              {richText(t("profile.resubmit.description"), {
                command: <code className="font-mono">tokens submit</code>,
              })}
            </AlertDescription>
          </Alert>
        </div>
      )}

      <ProfileView
        user={{ ...user, createdAt: user.createdAt ?? new Date().toISOString() }}
        stats={{
          ...stats,
          submissionCount: stats.submissionCount ?? 0,
          sessionCount: stats.sessionCount ?? 0,
        }}
        updatedAt={data.updatedAt ?? null}
        clients={data.clients}
        models={modelRows}
        mcpServers={data.mcpServers}
        socialLinks={socialLinks}
        hasBackfill={data.hasBackfill}
        archives={data.archives}
        period={period}
        onPeriodChange={(next) => {
          const path = next === "all" ? `/u/${username}` : `/u/${username}?period=${next}`;
          router.push(localizeHref(path, locale));
        }}
        onEmbedClick={() => setIsEmbedOpen(true)}
        activity={
          data.contributions.length > 0 ? (
            // The graph drives a selected date; the breakdown beside it renders
            // that day. It resolves to today by default, which is the figure
            // most people open their own profile to check.
            <div className="flex flex-col gap-4">
              <ProfileContributionGraph
                breakdownId={contributionBreakdownId}
                contributions={data.contributions}
                onPaletteChange={setContributionPalette}
                onRangeChange={setContributionRangeValue}
                onSelectedDateChange={(date) => {
                  if (date) {
                    setContributionSelection({
                      date,
                      rangeIdentity: contributionRangeIdentity,
                    });
                  }
                }}
                onViewChange={setContributionView}
                paletteName={contributionPalette}
                persistentSelection
                rangeStart={chartRange.start}
                rangeEnd={chartRange.end}
                rangeOptions={contributionRangeOptions}
                rangeValue={selectedContributionRange?.value}
                selectableRangeEnd={contributionSelectionEnd}
                selectedDate={selectedContributionDate}
                showBreakdown={false}
                view={contributionView}
              />
              {/* Its own card rather than the graph's footer, and it carries
                  the id the selected cell points at with aria-controls. */}
              {selectedContributionDay && (
                <ProfileContributionBreakdown
                  day={selectedContributionDay}
                  id={contributionBreakdownId}
                  paletteName={contributionPalette}
                />
              )}
            </div>
          ) : (
            <p className="py-10 text-center text-sm text-muted-foreground">
              {t("profile.activity.empty")}
            </p>
          )
        }
        today={
          <ProfileToday
            day={todayContributionDay}
            yesterday={yesterdayContributionDay}
          />
        }
        usageChart={
          data.contributions.length > 0 ? (
            <ProfileUsageChart
              contributions={data.contributions}
              rangeStart={chartRange.start}
              rangeEnd={chartRange.end}
            />
          ) : undefined
        }
        habits={
          data.contributions.length > 0 ? (
            <ProfileHabits contributions={data.contributions} />
          ) : undefined
        }
        breakdown={<TokenBreakdown stats={stats} />}
        modelsSection={
          <ProfileModels models={data.models} modelUsage={data.modelUsage} />
        }
        // undefined rather than an always-truthy element: ProfileDevices
        // renders null when the list is empty, and ProfileView cannot tell the
        // difference from the outside.
        devices={
          devices && devices.length > 0 ? (
            <ProfileDevices devices={devices} />
          ) : undefined
        }
        membership={
          membership ? (
            <ProfileMembership username={user.username} membership={membership} />
          ) : undefined
        }
      />

      <ProfileEmbedDialog
        username={username}
        displayName={user.displayName}
        open={isEmbedOpen}
        onClose={() => setIsEmbedOpen(false)}
      />
    </>
  );
}
