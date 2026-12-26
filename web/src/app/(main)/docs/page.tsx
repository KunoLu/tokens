import type { Metadata } from "next";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { CommandBlock, type DocCommand } from "@/components/docs/CommandBlock";
import { BrandGlyph } from "@/components/profile/ModelIcon";
import { CONTAINER } from "@/components/layout/Container";
import {
  BREW_INSTALL_COMMAND,
  SOURCE_DISPLAY_NAMES,
  SOURCE_LOGOS,
  SUPPORTED_CLIENTS,
} from "@/lib/constants";
import { PageHeader } from "@/components/layout/PageHeader";
import { getTranslator } from "@/lib/i18n/server";
import { richText } from "@/lib/i18n/rich";
import { ogImageUrl } from "@/lib/og/ogImage";
import type { TranslationKey, Translator } from "@/lib/i18n/translate";
import { cn } from "@/lib/utils";
import { SITE_URL } from "@/lib/site";
import { SCRIPTS_RAW_BASE, SCRIPTS_BLOB_BASE } from "@/lib/scriptsRef";


export async function generateMetadata(): Promise<Metadata> {
  const { locale, t } = await getTranslator();

  return {
    title: `${t("docs.meta.title")} - Tokens`,
    description: t("docs.meta.description"),
    openGraph: {
      title: `${t("docs.meta.title")} — Tokens`,
      description: t("docs.meta.ogDescription"),
      url: `${SITE_URL}/docs`,
      siteName: "Tokens",
      images: [
        {
          url: ogImageUrl({ title: t("docs.meta.title"), locale }),
          width: 1200,
          height: 630,
        },
      ],
    },
    twitter: { card: "summary_large_image" },
  };
}

// These three catalog entries accept upstream submissions and have no fork scanner.
const CLI_CLIENT_COUNT = SUPPORTED_CLIENTS.filter(
  (client) => client !== "artex" && client !== "factory-cloud" && client !== "new-api",
).length;

/**
 * What the Supported clients grid renders.
 *
 * Scanned clients plus agent platforms whose native provider sessions are
 * discovered by the scanner. Their usage stays attributed to those providers.
 */
const CLIENT_GRID: ReadonlyArray<{ id: string; name: string; logo: string }> = [
  ...SUPPORTED_CLIENTS.map((client) => ({
    id: client,
    name: SOURCE_DISPLAY_NAMES[client],
    logo: SOURCE_LOGOS[client],
  })),
  { id: "orca", name: "Orca", logo: "/clients/client-orca.png" },
  { id: "paseo", name: "Paseo", logo: "/clients/client-paseo.svg" },
  { id: "cindy", name: "Cindy", logo: "/clients/client-cindy.png" },
].sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));

// Commands stay literal; the notes beside them are dictionary keys resolved
// at render, so the arrays keep working as plain module constants.
const BREW_UPGRADE_COMMAND = "brew upgrade owo-network/brew/tokens";

const MACOS = [
  { command: BREW_INSTALL_COMMAND, note: "docs.note.install" },
  { command: "tokens login", note: "docs.note.signIn" },
  // Starting a Homebrew background service would bypass the shell alias and
  // submit upstream; serve in the foreground honors TOKENS_API_URL.
  { command: "tokens serve", note: "docs.note.submitAuto" },
] as const;

// URL-bearing rows are computed in the component from the site origin so the
// docs page always points at the deployment it is served from.
const LINUX = [
  { command: "tokens login", note: "docs.note.signIn" },
  { command: "tokens serve", note: "docs.note.submitAuto" },
] as const;


const WINDOWS = [
  { command: "tokens login", note: "docs.note.signIn" },
  { command: "tokens submit", note: "docs.note.submitUsage" },
] as const;

const EVERYDAY = [
  { command: "tokens login", note: "docs.note.authenticate" },
  { command: "tokens submit", note: "docs.note.sendNow" },
  { command: "tokens serve", note: "docs.note.keepSubmitting" },
  { command: "tokens status", note: "docs.note.whatSubmitted" },
  { command: "tokens help", note: "docs.note.everythingElse" },
] as const;

function localize(
  t: Translator,
  commands: ReadonlyArray<{ command: string; note: TranslationKey }>
): DocCommand[] {
  return commands.map(({ command, note }) => ({
    command,
    note: t(note),
  }));
}

/**
 * Platform marks. Apple and Microsoft come from the shared brand set so they
 * follow the text colour; Linux has no entry there, so Tux is drawn inline.
 */
function OsIcon({ name }: { name: "macos" | "linux" | "windows" }) {
  if (name === "linux") {
    return (
      <svg
        viewBox="0 0 24 24"
        width={14}
        height={14}
        fill="currentColor"
        aria-hidden="true"
        className="shrink-0"
        data-icon="inline-start"
      >
        <path d="M12 2c-2.4 0-3.7 1.9-3.7 4.3 0 .9.1 1.7.1 2.4 0 .8-.5 1.5-1.1 2.4C6.4 12.4 5 14.3 5 16.4c0 1 .3 1.8.9 2.4-.3.4-.5.9-.5 1.4 0 1.1 1 1.8 2.4 1.8 1 0 1.8-.3 2.4-.8.5.1 1.1.2 1.8.2s1.3-.1 1.8-.2c.6.5 1.4.8 2.4.8 1.4 0 2.4-.7 2.4-1.8 0-.5-.2-1-.5-1.4.6-.6.9-1.4.9-2.4 0-2.1-1.4-4-2.3-5.3-.6-.9-1.1-1.6-1.1-2.4 0-.7.1-1.5.1-2.4C15.7 3.9 14.4 2 12 2zm-1.5 3.3c.4 0 .8.5.8 1.1s-.4 1.1-.8 1.1-.8-.5-.8-1.1.4-1.1.8-1.1zm3 0c.4 0 .8.5.8 1.1s-.4 1.1-.8 1.1-.8-.5-.8-1.1.4-1.1.8-1.1zM12 8.4c.9 0 1.7.4 1.7.8 0 .2-.2.4-.5.6l-1 .6c-.1.1-.3.1-.4 0l-1-.6c-.3-.2-.5-.4-.5-.6 0-.4.8-.8 1.7-.8z" />
      </svg>
    );
  }
  return (
    <BrandGlyph
      slug={name === "macos" ? "apple" : "microsoft"}
      size={14}
      className="fill-current"
    />
  );
}

function Section({
  id,
  title,
  description,
  children,
}: {
  id: string;
  title: string;
  description?: string;
  children: React.ReactNode;
}) {
  return (
    <section id={id} className="scroll-mt-20">
      <h2 className="text-lg font-semibold tracking-tight">{title}</h2>
      {description && (
        <p className="mt-1.5 text-sm leading-relaxed text-muted-foreground">
          {description}
        </p>
      )}
      <div className="mt-4">{children}</div>
    </section>
  );
}

export default async function DocsPage() {
  const { t } = await getTranslator();
  // The install commands must point at the site serving this page.
  const siteUrl = SITE_URL;
  // Pre-install scripts execute straight from this repo's public GitHub at an
  // immutable ref — a release tag or the pinned commit fallback, never a moving
  // branch. Resolution (env override, release-advanced constant) lives in
  // @/lib/scriptsRef.
  const preinstallRaw = SCRIPTS_RAW_BASE;
  const preinstallSh = `curl -fsSL ${preinstallRaw}/pre-install-tokens.sh | bash -s -- ${siteUrl}`;
  const preinstallPs1 = `iex "& { $(irm ${preinstallRaw}/pre-install-tokens.ps1) } -Site ${siteUrl}"`;
  // Resident-submission setup, served from this site like install.sh.
  const enableServiceSh = `curl -fsSL ${siteUrl}/enable-tokens-service.sh | bash -s -- ${siteUrl}`;
  const registerTaskPs1 = `iex "& { $(irm ${siteUrl}/register-tokens-submit-task.ps1) } -Site ${siteUrl}"`;

  return (
    <main
      className={cn(CONTAINER, "pb-24 pt-10 sm:pt-14")}
      id="main-content"
    >
      <div className="mx-auto w-full max-w-[860px]">
      <PageHeader
        title={t("nav.docs")}
        description={t("docs.desc")}
      />

        <div className="flex flex-col gap-12">
        <Section
          id="cli"
          title={t("docs.cliTitle")}
          description={t("docs.cliDesc")}
        >
          <Tabs defaultValue="macos">
            <TabsList>
              {/* Icons are checked in rather than hotlinked; currentColor keeps
                  the monochrome marks legible in both themes. */}
              <TabsTrigger value="macos">
                <OsIcon name="macos" />
                {t("docs.os.macos")}
              </TabsTrigger>
              <TabsTrigger value="linux">
                <OsIcon name="linux" />
                {t("docs.os.linux")}
              </TabsTrigger>
              <TabsTrigger value="windows">
                <OsIcon name="windows" />
                {t("docs.os.windows")}
              </TabsTrigger>
            </TabsList>

            <TabsContent value="macos" className="mt-4 flex flex-col gap-3 data-ending-style:hidden">
              <CommandBlock
                commands={[
                  ...localize(t, [MACOS[0]]),
                  { command: preinstallSh, note: t("docs.note.preinstall") },
                  ...localize(t, MACOS.slice(1)),
                ]}
              />
              <p className="text-sm leading-relaxed text-muted-foreground">
                {t("docs.reloadNote.posix")}
              </p>
              <p className="text-sm leading-relaxed text-muted-foreground">
                <code className="font-mono text-[13px]">tokens serve</code>{" "}
                {t("docs.macosNote", { site: siteUrl })}{" "}
                <a
                  href={`${SCRIPTS_BLOB_BASE}/docs/deploy/tokens-cli-usage.md`}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="text-foreground underline underline-offset-4"
                >
                  {t("docs.cliGuideLink")}
                </a>
              </p>
              <h3 className="mt-2 text-sm font-medium text-foreground">
                {t("docs.upgradeTitle")}
              </h3>
              <CommandBlock
                commands={[
                  { command: BREW_UPGRADE_COMMAND, note: t("docs.note.upgrade") },
                ]}
              />
              <p className="text-sm leading-relaxed text-muted-foreground">
                {t("docs.upgradeMacosNote")}
              </p>
            </TabsContent>

            <TabsContent value="linux" className="mt-4 flex flex-col gap-3 data-ending-style:hidden">
              <CommandBlock
                commands={[
                  { command: `curl -fsSL ${siteUrl}/install.sh | sh`, note: t("docs.note.install") },
                  { command: preinstallSh, note: t("docs.note.preinstall") },
                  ...localize(t, [LINUX[0]]),
                  { command: enableServiceSh, note: t("docs.note.setupService") },
                  ...localize(t, LINUX.slice(1)),
                ]}
              />
              <p className="text-sm leading-relaxed text-muted-foreground">
                {t("docs.reloadNote.posix")}
              </p>
              <p className="text-sm leading-relaxed text-muted-foreground">
                <code className="font-mono text-[13px]">tokens serve</code>{" "}
                {t("docs.linuxNote")}
              </p>
              <h3 className="mt-2 text-sm font-medium text-foreground">
                {t("docs.upgradeTitle")}
              </h3>
              <CommandBlock
                commands={[
                  { command: `curl -fsSL ${siteUrl}/install.sh | TOKENS_NO_SERVICE=1 sh`, note: t("docs.note.upgrade") },
                  { command: "systemctl --user restart tokens", note: t("docs.note.restartService") },
                ]}
              />
              <p className="text-sm leading-relaxed text-muted-foreground">
                {t("docs.upgradeLinuxNote")}
              </p>
            </TabsContent>

            <TabsContent value="windows" className="mt-4 flex flex-col gap-3 data-ending-style:hidden">
              <CommandBlock
                commands={[
                  { command: preinstallPs1, note: t("docs.note.preinstall") },
                  ...localize(t, WINDOWS),
                  { command: registerTaskPs1, note: t("docs.note.setupTask") },
                ]}
              />
              <p className="text-sm leading-relaxed text-muted-foreground">
                {t("docs.reloadNote.windows")}
              </p>
              <p className="text-sm leading-relaxed text-muted-foreground">
                {t("docs.windowsNote")}
              </p>
              <h3 className="mt-2 text-sm font-medium text-foreground">
                {t("docs.upgradeTitle")}
              </h3>
              <CommandBlock
                commands={[
                  { command: "npm i -g tokens-cli@latest", note: t("docs.note.upgrade") },
                ]}
              />
              <p className="text-sm leading-relaxed text-muted-foreground">
                {t("docs.upgradeWindowsNote")}
              </p>
            </TabsContent>
          </Tabs>
          <p className="mt-4 text-sm leading-relaxed text-muted-foreground">
            {t("docs.loginHint")}
          </p>
          <p className="mt-3 text-sm leading-relaxed text-muted-foreground">
            {richText(t("docs.upgradeRefreshHint"), {
              submit: <code className="font-mono text-[13px]">tokens submit</code>,
              replace: (
                <code className="font-mono text-[13px]">
                  <span className="whitespace-nowrap">tokens submit --client codex</span>{" "}
                  <span className="whitespace-nowrap">--since 2026-12-01</span>{" "}
                  <span className="whitespace-nowrap">--until 2026-12-03 --replace</span>
                </code>
              ),
              grokReplace: (
                <code className="font-mono text-[13px]">
                  <span className="whitespace-nowrap">tokens submit -c grok --replace</span>{" "}
                  <span className="whitespace-nowrap">--since 2026-12-01</span>{" "}
                  <span className="whitespace-nowrap">--until 2026-12-03</span>
                </code>
              ),
            })}
          </p>
        </Section>


        <Section
          id="usage"
          title={t("docs.usageTitle")}
          description={t("docs.usageDesc")}
        >
          <CommandBlock commands={localize(t, EVERYDAY)} />
        </Section>

        <Section
          id="public-api"
          title={t("docs.api.title")}
          description={t("docs.api.description")}
        >
          <CommandBlock wrap commands={[
            { command: `curl '${siteUrl}/api/v1/users/<username>'`, noteKey: "docs.api.profile" },
            { command: `curl '${siteUrl}/api/v1/users/<username>/stats?period=week'`, noteKey: "docs.api.stats" },
            { command: `curl '${siteUrl}/api/v1/users/<username>/daily?period=month'`, noteKey: "docs.api.daily" },
            { command: `curl '${siteUrl}/api/v1/users/<username>/models'`, noteKey: "docs.api.models" },
          ]} />
          <p className="mt-3 text-sm leading-relaxed text-muted-foreground">{t("docs.api.limits")}</p>
        </Section>

        <Section
          id="private"
          title={t("docs.privateTitle")}
          description={t("docs.privateDesc")}
        >
          <div className="flex flex-col gap-4">
            <CommandBlock
              commands={[
                {
                  command: "tokens login --private",
                  note: t("docs.privateCommandNote"),
                },
              ]}
            />
            <p className="text-sm leading-relaxed text-muted-foreground">
              {t("docs.privateOnOff")}{" "}
              <a href="/settings" className="text-foreground underline underline-offset-4">
                {t("docs.privateSettingsLink")}
              </a>{" "}
              {t("docs.privateOnOffAfter")}
            </p>
            <p className="text-sm leading-relaxed text-muted-foreground">
              {t("docs.privateTokens")}
            </p>
            <p className="text-sm leading-relaxed text-muted-foreground">
              {t("docs.privateDevices")}
            </p>
            <p className="text-sm leading-relaxed text-muted-foreground">
              {richText(t("docs.privateMcp"), {
                enable: <code className="font-mono text-[13px]">tokens mcp-names enable</code>,
                flag: <code className="font-mono text-[13px]">tokens submit --include-mcp</code>,
                disable: <code className="font-mono text-[13px]">tokens mcp-names disable</code>,
                status: <code className="font-mono text-[13px]">tokens mcp-names status</code>,
              })}
            </p>
          </div>
        </Section>

        <Section
          id="time-zone"
          title={t("docs.timezoneTitle")}
          description={t("docs.timezoneDesc")}
        >
          <p className="text-sm leading-relaxed text-muted-foreground">
            {t("docs.timezoneRule")}{" "}
            <a href="/settings" className="text-foreground underline underline-offset-4">
              {t("docs.timezoneSettingsLink")}
            </a>{" "}
            {t("docs.timezoneRuleAfter")}
          </p>
        </Section>

        <Section
          id="clients"
          title={t("docs.clientsTitle")}
          description={t("docs.clientsDesc")}
        >
          <div className="flex flex-col gap-4">
            <p className="text-sm leading-relaxed text-muted-foreground">
              {t("docs.clientsDetected", {
                web: SUPPORTED_CLIENTS.length,
                cli: CLI_CLIENT_COUNT,
              })}
            </p>

            <p className="text-sm leading-relaxed text-muted-foreground">
              {t("docs.paseoUsage")}
            </p>

            <p className="text-sm leading-relaxed text-muted-foreground">
              {t("docs.cindyUsage")}
            </p>

            {/* A plain responsive grid rather than a table: these are names,
                not tabular data, and at 39 entries a table would force either
                a very long single column or horizontal scrolling on a phone. */}
            <ul className="grid grid-cols-2 gap-x-4 gap-y-2.5 sm:grid-cols-3 lg:grid-cols-4">
              {CLIENT_GRID.map(({ id, name, logo }) => (
                <li key={id} className="flex min-w-0 items-center gap-2.5">
                  {/* Plain <img>: these are small third-party marks in a mix of
                      png/jpg/webp/svg, already served from our own origin, so
                      the optimizer would add requests without adding much. */}
                  <img
                    src={logo}
                    alt=""
                    width={20}
                    height={20}
                    loading="lazy"
                    className="size-5 shrink-0 rounded-[4px] object-contain"
                  />
                  <span className="truncate text-sm text-muted-foreground">
                    {name}
                  </span>
                </li>
              ))}
            </ul>
          </div>
        </Section>


        </div>
      </div>
    </main>
  );
}
