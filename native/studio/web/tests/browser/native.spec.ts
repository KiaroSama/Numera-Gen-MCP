import { test, expect } from "@playwright/test";
import { spawn } from "node:child_process";
import type { ChildProcess } from "node:child_process";
import { copyFile, chmod, mkdir, mkdtemp, rm } from "node:fs/promises";
import { basename, join, resolve } from "node:path";
import { createServer } from "node:net";
import { once } from "node:events";
import { log } from "../../scripts/log";

function waitForExit(child: ChildProcess, timeout: number): Promise<void> {
  if (child.exitCode !== null || child.signalCode !== null || !child.pid) {
    return Promise.resolve();
  }
  return new Promise((done) => {
    const finish = () => {
      clearTimeout(timer);
      child.removeListener("exit", finish);
      done();
    };
    const timer = setTimeout(finish, timeout);
    child.once("exit", finish);
  });
}

test("real Rust service authenticates and hydrates the packed Next export under production CSP", async ({
  page,
}) => {
  const configured = process.env.NUMERA_STUDIO_BINARY;
  if (!configured) {
    throw new Error("Set NUMERA_STUDIO_BINARY to the freshly built native executable.");
  }
  const work = resolve(import.meta.dirname, "../../../../../.ci-work/studio-browser");
  await mkdir(work, { recursive: true });
  const root = await mkdtemp(join(work, "run-"));
  let child: ChildProcess | null = null;
  try {
    const binary = join(root, basename(configured));
    await copyFile(resolve(configured), binary);
    if (process.platform !== "win32") {
      await chmod(binary, 0o755);
    }
    const reserve = createServer();
    reserve.listen(0, "127.0.0.1");
    await once(reserve, "listening");
    const address = reserve.address();
    if (!address || typeof address === "string") {
      throw new Error("Could not reserve a local test port.");
    }
    const port = address.port;
    await new Promise<void>((done) => {
      reserve.close(() => done());
    });
    const env: NodeJS.ProcessEnv = {
      NODE_ENV: "production",
      HOME: root,
      XDG_CONFIG_HOME: join(root, ".config"),
      XDG_DATA_HOME: join(root, ".local", "share"),
    };
    for (const key of ["PATH", "SystemRoot", "SYSTEMROOT", "WINDIR", "TMP", "TEMP", "LANG"]) {
      if (process.env[key]) {
        env[key] = process.env[key];
      }
    }
    log("INFO", "Starting isolated Rust Studio without provider credentials.");
    child = spawn(binary, ["studio", "--port", String(port), "--no-browser"], {
      cwd: root,
      env,
      stdio: ["ignore", "pipe", "pipe"],
    });
    let stdout = "";
    let stderr = "";
    let entry = "";
    let startFailed = false;
    let exitedCode: number | null = null;
    child.on("error", () => {
      startFailed = true;
    });
    child.on("exit", (code) => {
      exitedCode = code ?? -1;
      if (!entry) {
        startFailed = true;
      }
    });
    child.stdout?.on("data", (data: Buffer) => {
      stdout = `${stdout}${data.toString("utf8")}`.slice(-8192);
      entry = stdout.match(/http:\/\/127\.0\.0\.1:\d+\/open\/[^\s<>"']+/)?.[0] ?? "";
    });
    child.stderr?.on("data", (data: Buffer) => {
      stderr = `${stderr}${data.toString("utf8")}`.slice(-4096);
    });
    await expect
      .poll(() => Boolean(entry) || startFailed, {
        timeout: 20_000,
        message: "Rust Studio did not announce a local entry link.",
      })
      .toBe(true);
    if (startFailed) {
      const summary = stderr
        .replaceAll(/\/open\/[^\s<>"']+/g, "/open/[REDACTED]")
        .replaceAll(/\/desk\/[^\s<>"']+/g, "/desk/[REDACTED]")
        .trim()
        .slice(0, 600);
      throw new Error(
        `The isolated Rust Studio process could not start (exit=${exitedCode ?? "error"}): ${summary || "no stderr output"}`,
      );
    }
    const origin = `http://127.0.0.1:${port}`;
    let outbound = 0;
    await page.route("**/*", (route) => {
      if (new URL(route.request().url()).origin !== origin) {
        outbound += 1;
        return route.abort();
      }
      return route.continue();
    });
    const errors: Array<string> = [];
    page.on("pageerror", () => errors.push("Browser runtime error"));
    const response = await page.goto(entry).catch(() => {
      throw new Error("Could not open the native Studio entry link.");
    });
    expect(response?.headers()["content-security-policy"]).toContain("script-src 'self'");
    await expect(page.getByText("Loading Numera Gen Studio…")).toHaveCount(0);
    await expect(page.getByRole("button", { name: /Switch to .* mode/ })).toBeVisible();
    for (const route of ["Create", "Jobs & Logs", "Library"]) {
      await page
        .getByRole("navigation", { name: "Workspace" })
        .getByRole("button", { name: route, exact: true })
        .click();
      await expect(page.getByRole("heading", { name: route, exact: true })).toBeVisible();
    }
    expect(outbound).toBe(0);
    expect(errors).toEqual([]);
    log("INFO", "Real Rust Studio production browser smoke passed.");
  } finally {
    if (child) {
      child.kill("SIGTERM");
      await waitForExit(child, 3000);
      if (child.exitCode === null && child.signalCode === null) {
        child.kill("SIGKILL");
        await waitForExit(child, 3000);
      }
    }
    await rm(root, { recursive: true, force: true });
  }
});
