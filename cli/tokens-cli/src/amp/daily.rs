use super::{check_cache_dirs, run_amp, unexpected_output, Amp, LIST_TIMEOUT};
use crate::commands::usage::helpers::atomic_write_secret;
use anyhow::{Context, Result};
use chrono::{DateTime, Days, Local, NaiveDate, TimeDelta, TimeZone, Utc};
use std::collections::BTreeMap;
use std::path::Path;
use tokens_core::{sessions::amp::DailyUsage, BucketTimezone, TokenBreakdown};

pub(super) fn sync(amp: &Amp, cache_dir: &Path, days: u16, force: bool) -> Result<()> {
    let zone = crate::timezone::current();
    let today = zone.today();
    let dir = cache_dir.join("daily");
    let directories = [cache_dir, dir.as_path()];
    let now = Utc::now();
    let mut end = midnight(&zone, today + Days::new(1))?;
    for offset in 0..days {
        check_cache_dirs(&directories)?;
        let date = today - Days::new(offset.into());
        let start = midnight(&zone, date)?;
        let path = dir.join(format!("{date}.json"));
        // Account and thread usage share a quota. Only recent windows expire
        // so a backfill can resume without spending requests on completed days.
        let cutoff = match offset {
            0 => start.max(now - TimeDelta::minutes(5)),
            1 => end.max(now - TimeDelta::hours(1)),
            _ => end,
        };
        if force || !fresh(&path, start, end, cutoff, now) {
            let fetched = Utc::now().timestamp_millis();
            let output = run_amp(
                amp,
                "usage",
                &[
                    "--details",
                    "--start",
                    &start.to_rfc3339(),
                    "--end",
                    &end.to_rfc3339(),
                ],
                LIST_TIMEOUT,
            )?;
            let models = std::str::from_utf8(&output)
                .ok()
                .and_then(parse_report)
                .ok_or_else(|| unexpected_output("usage"))?;
            let usage = DailyUsage {
                start: start.timestamp_millis(),
                end: end.timestamp_millis(),
                fetched,
                models,
            };
            check_cache_dirs(&directories)?;
            atomic_write_secret(&path, &serde_json::to_vec(&usage)?)?;
        }
        end = start;
    }
    Ok(())
}

fn fresh(
    path: &Path,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    cutoff: DateTime<Utc>,
    now: DateTime<Utc>,
) -> bool {
    DailyUsage::read(path).is_some_and(|day| {
        day.start == start.timestamp_millis()
            && day.end == end.timestamp_millis()
            && (cutoff.timestamp_millis()..=now.timestamp_millis()).contains(&day.fetched)
    })
}

fn midnight(zone: &BucketTimezone, date: NaiveDate) -> Result<DateTime<Utc>> {
    let local = date.and_time(chrono::NaiveTime::MIN);
    match zone {
        BucketTimezone::Local => Local
            .from_local_datetime(&local)
            .earliest()
            .map(|t| t.to_utc()),
        BucketTimezone::Pinned(tz) => tz
            .from_local_datetime(&local)
            .earliest()
            .map(|t| t.to_utc()),
    }
    .with_context(|| format!("Invalid Amp day boundary: {date}"))
}

fn number(text: &str) -> Option<i64> {
    let digits = |s: &str| {
        if !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse::<i64>().ok()
    };
    let mut groups = text.trim().split(',');
    let first = groups.next()?;
    groups.try_fold(digits(first)?, |n, group| {
        if first.len() > 3 || group.len() != 3 {
            return None;
        }
        n.checked_mul(1000)?.checked_add(digits(group)?)
    })
}

fn table_cells(line: &str) -> Option<impl Iterator<Item = &str>> {
    Some(
        line.strip_prefix('|')?
            .strip_suffix('|')?
            .split('|')
            .map(str::trim),
    )
}

// The rest of the report may contain private thread titles and repeats usage.
fn parse_report(report: &str) -> Option<BTreeMap<String, TokenBreakdown>> {
    let mut lines = report.lines().map(str::trim);
    let total = number(lines.find_map(|line| line.strip_prefix("Total tokens:"))?)?;
    let mut models = BTreeMap::new();
    if lines.find(|line| line.starts_with("## ")) != Some("## Models") {
        return (total == 0).then_some(models);
    }

    let mut table = lines
        .take_while(|line| !line.starts_with('#'))
        .skip_while(|line| !line.starts_with('|'));
    let Some(header) = table.next() else {
        return (total == 0).then_some(models);
    };
    let columns = [
        "Model",
        "Uncached input",
        "Cache read",
        "Cache write",
        "Output",
        "Tokens",
    ];
    let mut header = table_cells(header)?;
    let mut separator = table_cells(table.next()?)?;
    for column in columns {
        if header.next()? != column {
            return None;
        }
        let dashes = separator.next()?.trim_matches(':');
        if dashes.is_empty() || !dashes.bytes().all(|b| b == b'-') {
            return None;
        }
    }

    let mut sum = 0i64;
    for row in table.take_while(|line| line.starts_with('|')) {
        let mut cells = table_cells(row)?;
        let name = cells.next()?.trim_matches('`');
        let tokens = TokenBreakdown {
            input: number(cells.next()?)?,
            cache_read: number(cells.next()?)?,
            cache_write: number(cells.next()?)?,
            output: number(cells.next()?)?,
            reasoning: 0,
        };
        let row_total = DailyUsage::checked_model_total(name, &tokens)?;
        if row_total != number(cells.next()?)? {
            return None;
        }
        sum = sum.checked_add(row_total)?;
        *models.entry(name.to_owned()).or_default() += &tokens;
    }
    (sum == total).then_some(models)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = "Total tokens: 1,010
## Models

Sorted by recorded cost.

| Model | Uncached input | Cache read | Cache write | Output | Tokens | Recorded cost |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Opus 5.6 | 2 | 1,000 | 3 | 4 | 1,009 | $0.00 |
| `GPT-6.3 Astra` | 0 | 0 | 0 | 1 | 1 | $0.00 |
## Usage by Thread
| private title | 1,010 |";

    #[test]
    fn only_accepts_model_rows_that_match_checked_totals() {
        let rows = parse_report(REPORT).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows["Opus 5.6"],
            TokenBreakdown {
                input: 2,
                cache_read: 1000,
                cache_write: 3,
                output: 4,
                reasoning: 0,
            }
        );
        assert_eq!(rows["GPT-6.3 Astra"].output, 1);
        for bad in [
            REPORT.replace("1,010", "1,011"),
            REPORT.replace("1,009", "1,008"),
            REPORT.replace("Cache read", "Other"),
            REPORT.replace("1,000", "1,00,0"),
            REPORT.replace("| 2 |", "| -2 |"),
            REPORT.replace("1,000", "9223372036854775807"),
        ] {
            assert!(parse_report(&bad).is_none());
        }
        let overflow = REPORT
            .split_once("| Opus 5.6")
            .unwrap()
            .0
            .replace("1,010", "9223372036854775807")
            + "| Opus 5.6 | 9223372036854775807 | 1 | 0 | 0 | 9223372036854775807 |";
        assert!(parse_report(&overflow).is_none());
        assert!(parse_report("Total tokens: 0").unwrap().is_empty());
    }

    #[test]
    fn account_window_follows_pinned_day_across_dst() {
        let zone = BucketTimezone::from_pinned_name(Some("America/New_York"));
        let date = NaiveDate::from_ymd_opt(2026, 3, 8).unwrap();
        assert_eq!(
            (midnight(&zone, date.succ_opt().unwrap()).unwrap() - midnight(&zone, date).unwrap())
                .num_hours(),
            23
        );
    }
}
