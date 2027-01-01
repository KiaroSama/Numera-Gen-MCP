import { test, expect } from "@playwright/test";

test("production export hydrates under strict CSP and recovers four active modalities", async ({
  page,
}) => {
  const errors: Array<string> = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.emulateMedia({ reducedMotion: "reduce" });
  const response = await page.goto("/desk/waiting00/create");
  expect(response?.headers()["content-security-policy"]).toContain("script-src 'self'");
  await expect(page.locator("[data-generation-kind] ")).toHaveCount(4);
  for (const kind of ["image", "video", "audio", "3d"]) {
    await expect(page.locator(`[data-generation-kind="${kind}"]`)).toBeVisible();
  }
  await expect(page.getByText("Decorative animation", { exact: true })).toHaveCount(4);
  await page.reload();
  await expect(page.locator("[data-request-id]")).toHaveCount(4);
  expect(errors).toEqual([]);
});

test("partial receipts render all per-output media kinds and allow fallback downloads", async ({
  page,
}) => {
  await page.goto("/desk/terminal0/jobs");
  await page.getByRole("button", { name: "Receipt", exact: true }).click();
  await expect(page.locator("[data-media-kind]")).toHaveCount(4);
  for (const kind of ["image", "audio", "video", "3d"]) {
    await expect(page.locator(`[data-media-kind="${kind}"]`)).toHaveCount(1);
  }
  await expect(page.getByRole("link", { name: "Download original" })).toHaveCount(4);
  await expect(page.getByText("Decorative animation", { exact: true })).toHaveCount(0);
  await expect(page.getByText("Partial result", { exact: true })).toHaveCount(4);
});

test("cancellation remains pending while the persisted provider job is running", async ({
  page,
}) => {
  await page.goto("/desk/cancel00/create");
  const first = page.locator("[data-request-id]").first();
  await first.getByRole("button", { name: "Cancel wait" }).click();
  await expect(first.getByText(/Cancellation requested/)).toBeVisible();
  await expect(first.getByText("Generating", { exact: true })).toBeVisible();
  await expect(first.getByText("Cancelled", { exact: true })).toHaveCount(0);
});

test("approval submits once and returning to Create restores accepted jobs", async ({
  page,
  request,
}) => {
  await page.goto("/desk/submit00/create");
  await page.getByRole("textbox", { name: "Prompt", exact: true }).fill("Offline fixture only");
  await page.getByRole("button", { name: "Generate", exact: true }).click();
  const send = page.getByRole("button", { name: "Send request", exact: true });
  await send.dblclick({ delay: 10 });
  await expect(page.locator('[data-request-id="approved-1"]')).toBeVisible();
  const state = await request.get("/desk/submit00/api/test-state");
  expect(await state.json()).toEqual({ submissions: 1 });
  await page.reload();
  await expect(page.locator('[data-request-id="approved-1"]')).toBeVisible();
});

test("Library uses the same accessible media renderer at mobile width in light theme", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/desk/library00/library");
  await page.getByRole("button", { name: /Switch to Light mode/i }).click();
  await page
    .getByRole("button")
    .filter({ has: page.getByAltText("Offline fixture") })
    .click();
  await expect(page.locator('[role="dialog"] [data-media-kind="image"]')).toBeVisible();
  await expect(
    page.locator('[role="dialog"]').getByRole("link", { name: "Download original" }),
  ).toBeVisible();
  const width = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(width).toBeLessThanOrEqual(390);
});

test("saved silent audio decodes a real seekable waveform and a self-contained GLB renders", async ({
  page,
}) => {
  await page.goto("/desk/terminal1/jobs");
  await page.getByRole("button", { name: "Receipt", exact: true }).click();
  const audio = page.locator('[data-media-kind="audio"] audio');
  await expect.poll(() => audio.evaluate((element: HTMLAudioElement) => element.duration)).toBe(1);
  await page.getByRole("button", { name: "Show actual waveform" }).click();
  await expect(page.getByRole("img", { name: "Waveform decoded from this audio" })).toBeVisible();
  const seek = page.getByRole("slider", { name: "Seek audio" });
  await seek.fill("0.5");
  await expect
    .poll(() => audio.evaluate((element: HTMLAudioElement) => element.currentTime))
    .toBeCloseTo(0.5);
  const model = page.getByLabel("Interactive 3D model");
  await expect(model).toHaveAttribute("aria-busy", "false");
  await expect(model.locator("canvas")).toHaveCount(1);
  const wireframe = page.getByRole("button", { name: "Wireframe", exact: true });
  await wireframe.click();
  await expect(wireframe).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByText(/Invalid GLB/)).toHaveCount(0);
});

function deferred(): { promise: Promise<void>; resolve: () => void } {
  let resolve!: () => void;
  const promise = new Promise<void>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

test("a delayed jobs refresh cannot overwrite a newer status filter", async ({ page }) => {
  await page.goto("/desk/jobsrace1/jobs");
  await expect(page.getByText("fixture-image", { exact: true })).toBeVisible();

  const refreshGate = deferred();
  const refreshStarted = deferred();
  await page.route("**/api/jobs", async (route) => {
    refreshStarted.resolve();
    await refreshGate.promise;
    await route.fulfill({
      json: { jobs: [{ request_id: "obsolete-refresh", status: "running", model: "Old list" }] },
    });
  });
  await page.route("**/api/jobs?status=failed", (route) =>
    route.fulfill({
      json: { jobs: [{ request_id: "filtered-failure", status: "failed", model: "New list" }] },
    }),
  );

  await page.getByRole("button", { name: "Refresh", exact: true }).click();
  await refreshStarted.promise;
  await page.getByRole("button", { name: "failed", exact: true }).click();
  await expect(page.getByText("filtered-failure", { exact: true })).toBeVisible();
  const stale = page.waitForResponse((response) => response.url().endsWith("/api/jobs"));
  refreshGate.resolve();
  await stale;
  await page.evaluate(
    () =>
      new Promise<void>((resolve) => {
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
      }),
  );
  await expect(page.getByText("filtered-failure", { exact: true })).toBeVisible();
  await expect(page.getByText("obsolete-refresh", { exact: true })).toHaveCount(0);
});
