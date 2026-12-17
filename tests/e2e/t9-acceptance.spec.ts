import { expect, test } from "@playwright/test";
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



test("Docs 页安装入口指向本站", async ({ page }) => {
  const response = await page.goto("/docs");
  expect(response?.status()).toBe(200);
  const origin = new URL(page.url()).origin;
  const html = await page.content();
  expect(html).not.toContain("tokens.ci");
  await expect(page.getByText(/raw\.githubusercontent\.com\/KunoLu\/tokens\/(?:v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?|[0-9a-f]{40})\/pre-install-tokens\.sh/).first()).toBeVisible();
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
  await expect(windowsPanel.getByText(/\. \$PROFILE/)).toBeVisible();
  await expect(windowsPanel.getByRole("code").filter({ hasText: "tokens login" })).toBeVisible();
  await expect(windowsPanel.getByRole("code").filter({ hasText: "tokens submit" })).toBeVisible();
  await expect(windowsPanel.getByRole("code").filter({ hasText: `${origin}/register-tokens-submit-task.ps1` })).toBeVisible();
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(windowsPanel.getByText(/\. \$PROFILE/)).toBeVisible();
  await page.getByRole("tab", { name: /linux/i }).click();
  await expect(page.getByRole("tabpanel").getByRole("code").filter({ hasText: `${origin}/enable-tokens-service.sh` })).toBeVisible();
  await expect(page.getByText("Register on this site and stay signed in before you run tokens login.")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Private mode" })).toBeVisible();
  await expect(page.getByRole("code").filter({ hasText: "tokens login --private" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Privacy in Settings" })).toHaveAttribute("href", "/settings");
  expect(html).toContain("These five cover submitting usage.");
  expect(html).not.toContain("Five commands cover the whole workflow.");
});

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

test("Privacy, Terms, Settings, embed and badge still respond", async ({ page }) => {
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
  const embed = await page.goto("/api/embed/tokens/svg");
  expect(embed?.status()).toBe(200);
  expect(embed?.headers()["content-type"] ?? "").toContain("image/svg+xml");
  const badge = await page.goto("/api/badge/tokens/svg");
  expect(badge?.status()).toBe(200);
  expect(badge?.headers()["content-type"] ?? "").toContain("image/svg+xml");
  const archive = await page.request.post("/api/archive", { data: {} });
  expect(archive.status()).toBe(401);
  expect(await archive.json()).toEqual({ error: "Not authenticated" });
});


test("banned profile still renders and login is 403", async ({ page }) => {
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

test("Docs 分开说明站点目录、CLI 扫描和发现入口", async ({ page }) => {
  for (const [path, explanation] of [
    ["/docs", /accepts 63 client types.*scans 61 of them/i],
    ["/zh-CN/docs", /接受 63 个客户端.*扫描其中 61 个/],
    ["/ja/docs", /63 種類のクライアント.*そのうち 61 種類をスキャン/],
  ]) {
    const response = await page.goto(path);
    expect(response?.status()).toBe(200);
    const clients = page.locator("#clients");
    await expect(clients.getByText(explanation)).toBeVisible();
    await expect(clients.getByText(/Orca.*Paseo.*Cindy/)).toBeVisible();
    for (const name of ["Orca", "Paseo", "Cindy", "Mizar", "Freehand", "Mistral Vibe"]) {
      await expect(clients.getByText(name, { exact: true })).toBeVisible();
    }
    await expect(clients.getByRole("listitem")).toHaveCount(66);
  }
});
