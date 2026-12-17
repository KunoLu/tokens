import { writeFile } from "node:fs/promises";
import { join } from "node:path";

// Shared by the isolated PostgreSQL / real CLI archive acceptance harness.
export function registerArchiveCoverageCases({
  test, expect, scope, user, archive, post, archiveRows, cliFixture, publishScan, transcript, client, sql,
}) {
  test("零用量客户端不应挡住其他客户端的真实历史", scope("zeroArchive"), async ({ request }) => {
    const account = await user("zero-archive");
    const day = "2025-01-01";
    await publishScan(request, account, day, "zero-control-live");
    const fixture = await cliFixture("2025-01-03", "zero-tie", account.token);
    const file = join(fixture.home, "zero.json");
    const rows = [{date:day,source:"claude",modelsUsed:[client],inputTokens:0,totalCost:"0"},
      {date:day,source:"codex",modelsUsed:["gpt-5"],inputTokens:43,totalCost:"0.02"}];
    await writeFile(file, JSON.stringify({dailyAggregates:rows}));
    const args = ["import",file,"--scanned-from","2025-01-03"];
    const preview = JSON.parse((await fixture.call(args)).stdout);
    const withZero = await fixture.call([...args,"--upload"]).then(() => 200, error =>
      /409|Overlapping usage/.test(error.stderr) ? 409 : 500);
    await writeFile(file, JSON.stringify({dailyAggregates:rows.slice(1)}));
    const withoutZero = await fixture.call([...args,"--upload"]).then(() => 200, error =>
      /409|Overlapping usage/.test(error.stderr) ? 409 : 500);
    console.log("ZERO_ARCHIVE", JSON.stringify({clients:preview.days[0].clients,withZero,withoutZero,saved:await archiveRows(account)}));
    expect(withoutZero).toBe(200);
    expect(withZero).toBe(200);
    expect(await archiveRows(account)).toMatchObject([{date: day, tokens: "43"}]);
    expect((await post(request, account, archive("other-codex", [day], "codex"))).status()).toBe(409);
    expect((await post(request, account, archive("other-claude", [day]))).status()).toBe(409);
    for (const [oldId, currentId] of [["kilocode", "kilo"], ["kilo", "kilocode"]]) {
      const variant = await user("zero-" + oldId);
      const original = archive("original", [day], "codex");
      original.days[0].clients[oldId] = {tokens:0, cost:0, input:0, output:0, models:{}};
      expect((await post(request, variant, original)).status()).toBe(200);
      expect((await post(request, variant, archive("independent", [day], currentId))).status()).toBe(200);
      expect((await post(request, variant, archive("duplicate", [day], oldId))).status()).toBe(409);

      const costOnly = archive("cost-only", ["2025-01-02"], oldId);
      costOnly.days[0].clients[oldId] = {tokens:0, cost:0.000001, input:0, output:0, models:{}};
      expect((await post(request, variant, costOnly)).status()).toBe(200);
      expect((await post(request, variant, archive("cost-overlap", ["2025-01-02"], currentId))).status()).toBe(409);
    }
  });

  test("混合扫描中的零用量客户端不覆盖历史", scope("zeroScan"), async ({ request }) => {
    const account = await user("scan-zero-mixed");
    const day = "2025-01-01";
    expect((await post(request,account,archive("mixed-zero-scan",[day],"codex"))).status()).toBe(200);
    const fixture = await cliFixture(day,"scan-zero-mixed",account.token);
    const data = JSON.parse((await fixture.call(["submit","--client","claude","--dry-run","--json"])).stdout);
    const live = data.contributions[0].clients[0];
    data.contributions[0].clients.push({
      ...live, client:"codex", modelId:"gpt-5",
      tokens:Object.fromEntries(Object.keys(live.tokens).map(key=>[key,0])),
      cost:0, messageCount:0, speedUsage:[], routes:[],
    });
    const receipt = await request.post("/api/submit",{headers:{Authorization:"Bearer "+account.token},data});
    expect(receipt.status(),await receipt.text()).toBe(200);
    const {archives}=await (await request.get("/api/users/"+account.username)).json();
    const [{keys}] = await sql`select array(select jsonb_object_keys(d.source_breakdown)) as keys from daily_breakdown d join submissions s on s.id=d.submission_id where s.user_id=${account.id}`;
    console.log("SCAN_ZERO_MIXED",JSON.stringify({keys,archives}));
    expect(archives).toMatchObject([{origin:"mixed-zero-scan",tokens:17}]);
    await sql`update daily_breakdown d set source_breakdown =
      jsonb_set(d.source_breakdown, '{codex}', (d.source_breakdown->'codex') - 'tokens')
      from submissions s where s.id=d.submission_id and s.user_id=${account.id}`;
    // The incomplete legacy row still participates. A different device refreshes the profile cache.
    await publishScan(request, account, "2025-01-04", "invalidate-zero-scan", "claude", "later-claude");
    expect((await (await request.get("/api/users/" + account.username)).json()).archives).toEqual([]);
  });

  test("后到的纯缓存扫描覆盖统计窗口内无日明细的一天", scope("cacheWindow"), async ({ request }) => {
    const account = await user("cache-gap");
    const fixture = await cliFixture("2025-01-03", "cache-gap-import", account.token);
    const cache = {
      dailyModelTokens: [
        {date:"2025-01-01",tokensByModel:{[client]:17}},
        {date:"2025-01-02",tokensByModel:{[client]:0}},
        {date:"2025-01-03",tokensByModel:{[client]:5}},
      ],
      lastComputedDate:"2025-01-03",
      modelUsage:{[client]:{inputTokens:10,outputTokens:12,cacheReadInputTokens:150,cacheCreationInputTokens:5}},
    };
    await writeFile(join(fixture.claude,"stats-cache.json"),JSON.stringify(cache));
    await fixture.call(["import","claude-stats-cache","--upload"]);
    const path = "/api/users/" + account.username;
    const before = await (await request.get(path)).json();
    const scan = await cliFixture("2025-01-02","cache-gap-live",account.token);
    const log = transcript("2025-01-02");
    log.message.usage = {input_tokens:0,output_tokens:0,cache_read_input_tokens:100,cache_creation_input_tokens:0};
    await writeFile(join(scan.claude,"projects","fixture","session.jsonl"),JSON.stringify(log)+"\n");
    const raw = JSON.parse((await scan.call(["submit","--client","claude","--dry-run","--json"])).stdout);
    expect(raw.contributions[0].totals.tokens).toBe(100);
    const receipt = await request.post("/api/submit",{headers:{Authorization:"Bearer "+account.token},data:raw});
    expect(receipt.status(),await receipt.text()).toBe(200);
    const after = await (await request.get(path)).json();
    const windows = await sql`select window_start, window_end, totals from archived_window_totals where user_id=${account.id}`;
    console.log("CACHE_GAP",JSON.stringify({before:before.archives,after:after.archives,scanned:after.contributions.map(d=>[d.date,d.totals.tokens]),windows,days:await archiveRows(account)}));
    const retry = await fixture.call(["import","claude-stats-cache","--upload"]);
    const afterRetry = await (await request.get(path)).json();
    console.log("CACHE_GAP_REIMPORT",JSON.stringify({accepted:retry.stderr.includes("Archived 1 days"),archives:afterRetry.archives}));
    expect(before.archives).toMatchObject([{tokens:17,cache:100}]);
    expect(after.archives).toMatchObject([{tokens:17,cache:0}]);
    expect(afterRetry.archives).toMatchObject([{tokens:17,cache:0}]);
    expect(await archiveRows(account)).toMatchObject([{date:"2025-01-01",tokens:"17"}]);

    // In all variants, the original payload contains one dated row and a separate window.
    const preview = JSON.parse((await fixture.call(["import", "claude-stats-cache"])).stdout);
    const payload = {
      origin: "window-coverage",
      scannedFrom: "2025-01-03",
      windowStart: "2025-01-01",
      days: preview.days,
      windowTotals: {claude: {[client]: {cacheRead:100,cacheWrite:0}}},
    };
    for (const [tag, date, scanClient, expectedCache] of [
      ["reverse", "2025-01-02", "claude", 0],
      ["exclusive-end", "2025-01-03", "claude", 100],
      ["before-start", "2024-12-31", "claude", 100],
      ["other-client", "2025-01-02", "codex", 100],
    ]) {
      const variant = await user("window-" + tag);
      await publishScan(request, variant, date, "gap-" + tag, scanClient, "gap-" + tag);
      expect((await post(request, variant, payload)).status()).toBe(200);
      const profile = await (await request.get("/api/users/" + variant.username)).json();
      expect(profile.archives).toMatchObject([{tokens:17,cache:expectedCache}]);
    }
  });
}
