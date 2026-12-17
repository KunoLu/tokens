import { writeFile } from "node:fs/promises";
import { join } from "node:path";

export function registerArchiveWindowCases({test, expect, scope, user, archive, post, archiveRows, cliFixture, transcript, client, sql}) {
  test("首笔非零日之前的纯缓存日也须去重", scope("leadingWindow"), async ({request}) => {
    const pathFor = (account) => "/api/users/" + account.username;
    for (const [reverse, legacy] of [[false, false], [true, false], [true, true]]) {
      const label = legacy ? "legacy" : String(reverse);
      const account = await user("leading-" + label);
      const fixture = await cliFixture("2025-01-04", "leading-import-" + label, account.token, legacy ? process.env.ARCHIVE_PARENT_CLI : undefined);
      await writeFile(join(fixture.claude, "stats-cache.json"), JSON.stringify({
        dailyModelTokens: [
          {date:"2025-01-01", tokensByModel:{[client]:0}},
          {date:"2025-01-02", tokensByModel:{[client]:17}},
          {date:"2025-01-04", tokensByModel:{[client]:5}},
        ],
        firstSessionDate:"2025-01-01T15:00:00.000Z",
        lastComputedDate:"2025-01-04",
        modelUsage:{[client]:{inputTokens:10,outputTokens:12,cacheReadInputTokens:150,cacheCreationInputTokens:5}},
      }));
      const scan = await cliFixture("2025-01-01", "leading-scan-" + label, account.token);
      const log = transcript("2025-01-01");
      log.message.usage = {input_tokens:0,output_tokens:0,cache_read_input_tokens:100,cache_creation_input_tokens:0};
      await writeFile(join(scan.claude, "projects", "fixture", "session.jsonl"), JSON.stringify(log)+"\n");
      const raw = JSON.parse((await scan.call(["submit","--client","claude","--dry-run","--json"])).stdout);
      expect(raw.contributions[0].totals.tokens).toBe(100);
      async function publish() {
        const response = await request.post("/api/submit", {headers:{Authorization:"Bearer "+account.token},data:raw});
        expect(response.status(),await response.text()).toBe(200);
      }
      const importArchive = () => fixture.call(["import","claude-stats-cache","--upload"]);
      if (reverse) await publish();
      await importArchive();
      if (!reverse) await publish();
      const after = await (await request.get(pathFor(account))).json();
      await importArchive();
      const retry = await (await request.get(pathFor(account))).json();
      const windows = await sql`select window_start::text,window_end::text,totals from archived_window_totals where user_id=${account.id}`;
      console.log("LEADING_GAP", JSON.stringify({reverse,windows,days:await archiveRows(account),
        scanned:after.contributions.map(d=>[d.date,d.totals.tokens]),archives:after.archives,retry:retry.archives}));
      expect.soft(windows).toMatchObject([{
        window_start: legacy ? "2025-01-02" : "2025-01-01", window_end: "2025-01-04",
      }]);
      expect.soft(after.archives).toMatchObject([{tokens:17,cache:0}]);
      expect.soft(retry.archives).toMatchObject([{tokens:17,cache:0}]);
    }
  });

  test("不同真实导入来源的纯缓存日重叠必须拒绝", scope("crossOriginCache"), async ({request}) => {
    for (const order of ["window-first", "day-first", "concurrent"]) {
      const account = await user("distinct-" + order);
      const fixture = await cliFixture("2025-01-04","distinct-" + order,account.token);
      const file = join(fixture.home,"daily-cache.json");
      await writeFile(file,JSON.stringify({dailyAggregates:[
        {date:"2025-01-02",source:"claude",modelsUsed:[client],inputTokens:0,outputTokens:0,cacheReadTokens:100,totalCost:"0"},
      ]}));
      await writeFile(join(fixture.claude,"stats-cache.json"),JSON.stringify({
        dailyModelTokens:[
          {date:"2025-01-01",tokensByModel:{[client]:17}},
          {date:"2025-01-02",tokensByModel:{[client]:0}},
          {date:"2025-01-04",tokensByModel:{[client]:5}},
        ],
        lastComputedDate:"2025-01-04",
        modelUsage:{[client]:{inputTokens:10,outputTokens:12,cacheReadInputTokens:150,cacheCreationInputTokens:5}},
      }));
      const statsArgs=["import","claude-stats-cache"];
      const dailyArgs=["import",file,"--scanned-from","2025-01-04"];
      const [window, day] = await Promise.all([statsArgs, dailyArgs].map(input =>
        fixture.call(input).then(result => JSON.parse(result.stdout))));
      const upload = input => fixture.call([...input, "--upload"]).then(() => 200, error =>
        /409|Overlapping usage/.test(error.stderr) ? 409 : 500);
      const args = order === "day-first" ? [dailyArgs, statsArgs] : [statsArgs, dailyArgs];
      const statuses = order === "concurrent"
        ? await Promise.all(args.map(upload))
        : [await upload(args[0]), await upload(args[1])];
      const profile=await(await request.get("/api/users/"+account.username)).json();
      const windows=await sql`select origin,window_start::text,window_end::text,totals from archived_window_totals where user_id=${account.id}`;
      const rows = await archiveRows(account);
      console.log("DISTINCT_WINDOW", JSON.stringify({order,statuses,windows,rows,archives:profile.archives}));
      expect.soft(order === "concurrent" ? [...statuses].sort() : statuses).toEqual([200, 409]);
      const windowWon = order === "concurrent" ? statuses[0] === 200 : order === "window-first";
      const winner = windowWon ? window : day;
      expect.soft(rows).toMatchObject([{origin:winner.origin, date:winner.days[0].date}]);
      expect.soft(rows).toHaveLength(1);
      expect.soft(windows).toHaveLength(windowWon ? 1 : 0);
      expect.soft(profile.archives).toHaveLength(1);
      if (order !== "window-first") continue;

      // A prior version could persist both rows. Read them without rewriting either.
      const saved = day.days[0];
      await sql`insert into archived_breakdown
        (user_id, origin, date, tokens, cost, input_tokens, output_tokens, source_breakdown)
        values (${account.id}, ${day.origin}, ${saved.date}, ${saved.tokens}, ${saved.cost},
          ${saved.input}, ${saved.output}, ${sql.json(saved.clients)})`;
      expect(await upload(statsArgs)).toBe(409);
      expect(await archiveRows(account)).toHaveLength(2);
      const refresh = archive("refresh", ["2025-01-09"], "codex");
      expect((await post(request, account, refresh)).status()).toBe(200);
      expect((await (await request.get("/api/users/" + account.username)).json()).archives)
        .toEqual(expect.arrayContaining([
          expect.objectContaining({origin:window.origin, tokens:17, cache:0}),
          expect.objectContaining({origin:day.origin, tokens:100}),
        ]));
      expect((await sql`select totals from archived_window_totals where user_id=${account.id}`)[0].totals)
        .toEqual(windows[0].totals);
    }

    for (const [tag, date, id, cache, expected] of [
      ["before", "2024-12-31", "kilocode", 20, 200],
      ["start", "2025-01-01", "kilocode", 20, 409],
      ["end", "2025-01-04", "kilocode", 20, 200],
      ["different", "2025-01-01", "codex", 20, 200],
      ["zero", "2025-01-01", "kilocode", 0, 200],
      ["unknown", "2025-01-01", "unknown", 20, 409],
    ]) {
      const variant = await user("distinct-boundary-" + tag);
      const window = archive("window", ["2025-01-02"], "kilo");
      window.windowStart = "2025-01-01";
      window.scannedFrom = "2025-01-04";
      window.windowTotals = { kilo: { model: { cacheWrite: 20, cacheRead: 0 } } };
      const daily = archive("daily", [date], id);
      const usage = { input: 17, output: 0, tokens: 17 + cache, cacheRead: 0, cacheWrite: cache, cost: 0 };
      Object.assign(daily.days[0], { ...usage, clients: { [id]: { ...usage, models: { model: usage } } } });
      for (const windowStart of ["2025-01-03", "2025-02-30"]) {
        expect((await post(request, variant, { ...window, windowStart })).status()).toBe(400);
      }
      expect((await post(request, variant, { ...window, windowTotals: undefined })).status()).toBe(400);
      expect((await post(request, variant, window)).status()).toBe(200);
      expect((await post(request, variant, daily)).status()).toBe(expected);
      const profile = await (await request.get("/api/users/" + variant.username)).json();
      expect(profile.archives).toEqual(expect.arrayContaining([
        expect.objectContaining({origin:"window", tokens:17, cache:20}),
      ]));
    }
  });
}
