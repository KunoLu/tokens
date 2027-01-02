import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { createServer } from "node:http";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { banFixtureUser, deleteFixtureUsers, fixtureUser, registerUser } from "./users";

test("/shame is 404 and Hall of Shame is gone from the nav", async ({ page }) => {
  const response = await page.goto("/shame");
  expect(response?.status()).toBe(404);
  await expect(page.getByRole("link", { name: "Hall of Shame" })).toHaveCount(0);
  await expect(page.getByRole("link", { name: "Teamboard" })).toBeVisible();
});

test("未登录导航 Sign in 是带回跳的登录链接", async ({ page }) => {
  await page.goto("/leaderboard");
  await expect(
    page.getByRole("navigation", { name: "Main navigation" }).getByRole("link", { name: "Sign in" })
  ).toHaveAttribute("href", `/login?returnTo=${encodeURIComponent("/leaderboard")}`);
});

async function openDocsOnConfiguredOrigin(page: Page, baseURL: string | undefined) {
  if (!baseURL) throw new Error("Configure Playwright use.baseURL to verify the Docs origin");
  const origin = new URL(baseURL).origin;
  const response = await page.goto("/docs");
  expect(new URL(page.url()).origin, "Docs must stay on the configured origin").toBe(origin);
  expect(response?.status()).toBe(200);
  return origin;
}

test("Docs 拒绝跳转到另一源的安装页面", async ({ page, baseURL }) => {
  const landing = createServer((_request, response) => {
    response.writeHead(200, { "content-type": "text/html", connection: "close" });
    response.end("<h1>Docs</h1>");
  });
  landing.listen(0, "127.0.0.1");
  try {
    await once(landing, "listening");
    const address = landing.address();
    if (!address || typeof address === "string") throw new Error("Expected a loopback port");
    const redirectedURL = "http://127.0.0.1:" + address.port + "/docs";
    await page.route(new URL("/docs", baseURL).href, (route) =>
      route.fulfill({ status: 307, headers: { location: redirectedURL } }),
    );

    await expect(openDocsOnConfiguredOrigin(page, baseURL))
      .rejects.toThrow("Docs must stay on the configured origin");
    await expect(page).toHaveURL(redirectedURL);
    await expect(page.getByRole("heading", { name: "Docs" })).toBeVisible();
  } finally {
    landing.close();
  }
});

const rawPreinstallURL = String.raw`https://raw\.githubusercontent\.com/KunoLu/tokens/(?:v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?|[0-9a-f]{40})/pre-install-tokens`;

const residentSubmissionScripts = {
  Linux: "enable-tokens-service.sh",
  Windows: "register-tokens-submit-task.ps1",
} as const;

async function readCommand(code: Locator) {
  // The terminal prompt is a separate span and is excluded when copying.
  return (await code.innerText()).replace(/^\$ /, "");
}

async function expectResidentSubmissionCommand(
  panel: Locator,
  platform: keyof typeof residentSubmissionScripts,
  origin: string,
) {
  const script = residentSubmissionScripts[platform];
  const downloadURL = `${origin}/${script}`;
  const expected = platform === "Linux"
    ? `curl -fsSL ${downloadURL} | bash -s -- ${origin}`
    : `iex "& { $(irm ${downloadURL}) } -Site ${origin}"`;
  const command = panel.getByRole("code").filter({ hasText: script });
  await expect(command).toBeVisible();
  expect(await readCommand(command), `${platform} resident submission must download and submit to the configured origin`)
    .toBe(expected);
}

test("Docs 页安装入口指向本站", async ({ page, baseURL }) => {
  const origin = await openDocsOnConfiguredOrigin(page, baseURL);
  const escapedOrigin = origin.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const html = await page.content();
  expect(html).not.toContain("tokens.ci");
  const posixPreinstall = page.getByRole("tabpanel", { name: /macos/i })
    .getByRole("code").filter({ hasText: "pre-install-tokens.sh" });
  await expect(posixPreinstall).toBeVisible();
  expect(await readCommand(posixPreinstall)).toMatch(
    new RegExp(String.raw`^curl -fsSL ${rawPreinstallURL}\.sh \| bash -s -- ${escapedOrigin}$`),
  );
  expect(html).toContain("reopen the terminal");
  await expect(page.getByRole("tabpanel", { name: /macos/i }).getByText(/\. \$PROFILE/)).toHaveCount(0);
  const brewPos = html.indexOf("brew install");
  const piPos = html.indexOf("pre-install-tokens.sh");
  const loginPos = html.indexOf("tokens login");
  expect(brewPos).toBeGreaterThan(-1);
  expect(brewPos).toBeLessThan(piPos);
  expect(piPos).toBeLessThan(loginPos);
  expect(html).not.toContain("brew services");
  expect(html).toContain("docs/deploy/tokens-cli-usage.md");
  expect(html).toContain(`site's origin (${origin})`);
  await page.getByRole("tab", { name: /windows/i }).click();
  await expect(page.getByText(/pre-install-tokens\.ps1/).first()).toBeVisible();
  expect(await page.content()).not.toContain("bunx tokens-cli");
  const windowsPanel = page.getByRole("tabpanel");
  const windowsPreinstall = windowsPanel.getByRole("code").filter({ hasText: "pre-install-tokens.ps1" });
  expect(await readCommand(windowsPreinstall)).toMatch(
    new RegExp(String.raw`^iex "& \{ \$\(irm ${rawPreinstallURL}\.ps1\) \} -Site ${escapedOrigin}"$`),
  );
  await expect(windowsPanel.getByText(/\. \$PROFILE/)).toBeVisible();
  await expect(windowsPanel.getByRole("code").filter({ hasText: "tokens login" })).toBeVisible();
  await expect(windowsPanel.getByRole("code").filter({ hasText: "tokens submit" })).toBeVisible();
  await expectResidentSubmissionCommand(windowsPanel, "Windows", origin);
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(windowsPanel.getByText(/\. \$PROFILE/)).toBeVisible();
  await page.getByRole("tab", { name: /linux/i }).click();
  const linuxPanel = page.getByRole("tabpanel");
  await expect(linuxPanel.getByRole("button", {
    name: `Copy command: curl -fsSL ${origin}/install.sh | sh`,
    exact: true,
  })).toBeVisible();
  const linuxInstall = linuxPanel.getByRole("code").filter({ hasText: `${origin}/install.sh | sh` });
  expect(await readCommand(linuxInstall)).toBe(`curl -fsSL ${origin}/install.sh | sh`);
  await expectResidentSubmissionCommand(linuxPanel, "Linux", origin);
  await expect(page.getByText("Register on this site and stay signed in before you run tokens login.")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Private mode" })).toBeVisible();
  await expect(page.getByRole("code").filter({ hasText: "tokens login --private" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Privacy in Settings" })).toHaveAttribute("href", "/settings");
  expect(html).toContain("These five cover submitting usage.");
  expect(html).not.toContain("Five commands cover the whole workflow.");
});

test("Docs 三语 Windows 标签页说明内置自动提交诊断", async ({ page }) => {
  for (const [path, siteTask, builtIn, windowless, priority] of [
    ["/docs", /This site's Scheduled Task script.*TOKENS_API_URL/, /CLI’s built-in autosubmit/, /without a console window/, /normal priority/],
    ["/zh-CN/docs", /本站计划任务脚本.*TOKENS_API_URL/, /CLI 内置自动提交/, /不弹出控制台窗口/, /正常进程优先级/],
    ["/ja/docs", /このサイトのタスク設定スクリプト.*TOKENS_API_URL/, /CLI 組み込みの自動送信/, /コンソールウィンドウを開かず/, /プロセスの優先度を通常に/],
  ] as const) {
    const response = await page.goto(path);
    expect(response?.status()).toBe(200);
    await page.getByRole("tab", { name: "Windows", exact: true }).click();
    const note = page.getByRole("tabpanel").getByText(builtIn).filter({ hasText: "tokensw.exe" });
    await expect(note).toBeVisible();
    for (const text of [siteTask, windowless, priority, /tokens status.*tokens autosubmit status/]) {
      await expect(note).toContainText(text);
    }
  }
});

for (const platform of ["Linux", "Windows"] as const) {
  test(`Docs 拒绝 ${platform} 后台命令上报到错误地址`, async ({ page, baseURL }) => {
    const origin = await openDocsOnConfiguredOrigin(page, baseURL);
    await page.getByRole("tab", { name: platform, exact: true }).click();
    const panel = page.getByRole("tabpanel");
    await expectResidentSubmissionCommand(panel, platform, origin);

    const script = residentSubmissionScripts[platform];
    const command = panel.getByRole("code").filter({ hasText: script });
    const wrongTarget = new URL(origin);
    wrongTarget.port = wrongTarget.port === "19199" ? "19200" : "19199";
    // Change only the last occurrence (the submission target) in the rendered command.
    const original = await command.innerText();
    const targetAt = original.lastIndexOf(origin);
    const wrongCommand = original.slice(0, targetAt) + wrongTarget.origin + original.slice(targetAt + origin.length);
    await command.evaluate((element, value) => { element.textContent = value; }, wrongCommand);

    await expect(expectResidentSubmissionCommand(panel, platform, origin))
      .rejects.toThrow(`${platform} resident submission must download and submit to the configured origin`);
  });
}

test("页脚只保留版权与署名行", async ({ page }) => {
  await page.goto("/leaderboard");
  const footer = page.locator("footer");
  await expect(footer.getByText("Built on Tokscale")).toBeVisible();
  await expect(footer.getByText("Workers")).toHaveCount(0);
  await expect(footer.getByText("V.PS")).toHaveCount(0);
  await expect(footer.getByText("Neon")).toHaveCount(0);
});


test("Leaderboard column order is # Developer Team Group Tokens Cost", async ({
  page,
}) => {
  await page.goto("/leaderboard");
  // Desktop Chrome (≥ sm): Usage is sm:hidden; Tokens/Cost are sm:table-cell.
  // Assert visible headers only — do not drop the mobile cell from the DOM.
  await expect(page.locator("thead th:visible")).toHaveText([
    "#",
    "Developer",
    "Team",
    "Group",
    "Tokens",
    "Cost",
  ]);
});

test("Docs keeps Install / Everyday / Supported clients and drops removed sections", async ({
  page,
}) => {
  const response = await page.goto("/docs");
  expect(response?.status()).toBe(200);
  await expect(page.getByRole("heading", { name: "Install the CLI" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Everyday use" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Supported clients" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "iOS app" })).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Architecture" })).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Sponsors" })).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "The verified badge" })).toHaveCount(0);
});

test("Privacy, Terms, Settings and anonymous archive still respond", async ({ page }) => {
  const privacy = await page.goto("/privacy");
  expect(privacy?.status()).toBe(200);
  await expect(page.getByRole("heading", { name: "Privacy Policy" })).toBeVisible();
  const terms = await page.goto("/terms");
  expect(terms?.status()).toBe(200);
  await expect(page.getByRole("heading", { name: "Terms of Service" })).toBeVisible();
  const settings = await page.goto("/settings");
  expect(settings?.status()).toBe(200);
  await expect(page).toHaveURL(/\/login/);
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
  const archive = await page.request.post("/api/archive", { data: {} });
  expect(archive.status()).toBe(401);
  expect(await archive.json()).toEqual({ error: "Not authenticated" });
});

test("Embed and badge SVG endpoints still respond", async ({ page }) => {
  test.skip(process.env.TOKENS_E2E_SKIP_DB === "1", "Requires the loopback Postgres fixture");
  const embed = await page.goto("/api/embed/tokens/svg");
  expect(embed?.status()).toBe(200);
  expect(embed?.headers()["content-type"] ?? "").toContain("image/svg+xml");
  const badge = await page.goto("/api/badge/tokens/svg");
  expect(badge?.status()).toBe(200);
  expect(badge?.headers()["content-type"] ?? "").toContain("image/svg+xml");
});


test("banned profile still renders and login is 403", async ({ page }) => {
  test.skip(process.env.TOKENS_E2E_SKIP_DB === "1", "Requires the loopback Postgres fixture");
  const user = fixtureUser(`t9${Date.now().toString(36)}`, "a");
  try {
    await registerUser(page, user);
    await banFixtureUser(user.username, "t9 e2e ban");

    const login = await page.request.post("/api/auth/login", {
      headers: { Origin: "http://localhost:3000" },
      data: { email: user.email, password: user.password },
    });
    expect(login.status()).toBe(403);
    expect(await login.json()).toEqual({ error: "Account banned" });

    await page.goto(`/u/${user.username}`);
    await expect(page.getByText("Account banned", { exact: false })).toBeVisible();
    await expect(page.getByText("Banned", { exact: true })).toBeVisible();
  } finally {
    await deleteFixtureUsers([user.username]);
  }
});

test("Docs 分开说明站点目录、CLI 扫描和发现入口", async ({ page }, testInfo) => {
  const repository = new URL("../../", import.meta.url);
  // The v2 validation contract hashes the UTF-8 locator in sorted key order.
  const locator = JSON.stringify({
    examplesFingerprint: null,
    feature: "文档页的安装入口",
    path: "web/features/docs-page.feature",
    repositoryKey: "KunoLu/tokens",
    rule: "区分站点目录、CLI 扫描和发现入口",
    scenario: "文档页在现有语言下准确说明客户端支持",
    sourceCommit: execFileSync("git", ["rev-parse", "HEAD"], { cwd: repository, encoding: "utf8" }).trim(),
    sourceRef: execFileSync("git", ["rev-parse", "--abbrev-ref", "HEAD"], { cwd: repository, encoding: "utf8" }).trim(),
  });
  testInfo.annotations.push(
    { type: "sbtd.sourceLocator", description: locator },
    { type: "sbtd.sourceLocatorDigest", description: createHash("sha256").update(locator).digest("hex") },
  );

  for (const [path, explanation, grokAdvice] of [
    ["/docs", /accepts 69 client types.*scans 66 of them.*72 entries/i, /Grok.*deduplication.*check the local logs/],
    ["/zh-CN/docs", /接受 69 个客户端.*扫描其中 66 个.*72 项/, /Grok.*去重.*核实.*本地日志/],
    ["/ja/docs", /69 種類のクライアント.*そのうち 66 種類をスキャン.*72 件/, /Grok.*重複除外.*ローカルログ.*確認/],
  ] as const) {
    const response = await page.goto(path);
    expect(response?.status()).toBe(200);
    const clients = page.locator("#clients");
    await expect(clients.getByText(explanation)).toBeVisible();
    await expect(clients.getByText(/Orca.*Paseo.*Cindy/)).toBeVisible();
    for (const name of [
      "Orca", "Paseo", "Cindy", "Mizar", "Freehand", "Mistral Vibe",
      "Raven", "Raycast Agents", "Alma", "New API", "湛卢", "Ada",
    ]) {
      await expect(clients.getByText(name, { exact: true })).toBeVisible();
    }
    await expect(clients.getByRole("listitem")).toHaveCount(72);
    const grokCommand = String.raw`tokens submit -c grok --replace --since \d{4}-\d{2}-\d{2} --until \d{4}-\d{2}-\d{2}`;
    await expect(page.getByText(grokAdvice)).toContainText(
      new RegExp(`${grokAdvice.source}.*${grokCommand}`),
    );
  }
});
