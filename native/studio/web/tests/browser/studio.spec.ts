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

test("a failed selected provider icon does not poison a different provider icon", async ({
  page,
}) => {
  await page.route("**/api/connections", (route) => route.fulfill({ json: { connections: [] } }));
  await page.route("**/api/providers", (route) =>
    route.fulfill({
      json: {
        providers: [
          {
            id: "fal",
            name: "Fal",
            category: "api",
            total_models: 1,
            icon: { provider_id: "fal", file: "provider-icon/fal.svg", paired: false },
          },
          {
            id: "openai",
            name: "OpenAI",
            category: "api",
            total_models: 1,
            icon: { provider_id: "openai", file: "provider-icon/openai.svg", paired: false },
          },
        ],
      },
    }),
  );
  await page.route("**/api/providers/*", (route) => route.fulfill({ json: { models: [] } }));
  await page.route("**/provider-icon/fal.svg", (route) => route.fulfill({ status: 404 }));
  await page.route("**/provider-icon/openai.svg", (route) =>
    route.fulfill({
      contentType: "image/svg+xml",
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><circle cx="10" cy="10" r="8" fill="green"/></svg>',
    }),
  );

  await page.goto("/desk/iconfail0/connections");
  const fal = page.getByRole("button", { name: "Provider, Fal" });
  await expect(fal.locator(".prov-tile")).toHaveText("FA");
  await fal.click();
  await page.getByRole("option", { name: /OpenAI/ }).click();
  const selected = page.getByRole("button", { name: "Provider, OpenAI" });
  const logo = selected.locator('img[src$="/provider-icon/openai.svg"]');
  await expect(logo).toBeVisible();
  await expect.poll(() => logo.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(20);
});

test("paired provider icons fail independently across dark and light themes", async ({ page }) => {
  await page.route("**/api/connections", (route) => route.fulfill({ json: { connections: [] } }));
  await page.route("**/api/providers", (route) =>
    route.fulfill({
      json: {
        providers: [
          {
            id: "fal",
            name: "Fal",
            category: "api",
            total_models: 1,
            icon: { provider_id: "fal", file: "provider-icon/fal.svg", paired: false },
          },
          {
            id: "midjourney",
            name: "Midjourney",
            category: "api",
            total_models: 1,
            icon: {
              provider_id: "midjourney",
              paired: true,
              dark_file: "provider-icon/midjourney-dark.svg",
              light_file: "provider-icon/midjourney-light.svg",
            },
          },
        ],
      },
    }),
  );
  await page.route("**/api/providers/*", (route) => route.fulfill({ json: { models: [] } }));
  await page.route("**/provider-icon/*.svg", (route) =>
    route.fulfill({
      contentType: "image/svg+xml",
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><circle cx="10" cy="10" r="8" fill="white"/></svg>',
    }),
  );
  await page.route("**/provider-icon/midjourney-light.svg", (route) =>
    route.fulfill({ status: 404 }),
  );

  await page.goto("/desk/iconpair0/connections");
  await page.getByRole("button", { name: "Provider, Fal" }).click();
  await page.getByRole("option", { name: /Midjourney/ }).click();
  const selected = page.getByRole("button", { name: "Provider, Midjourney" });
  const darkLogo = selected.locator('img[src$="/provider-icon/midjourney-dark.svg"]');
  const lightFallback = selected.locator(".icon-light");
  await expect(lightFallback).toHaveText("MI");
  await expect(darkLogo).toBeVisible();
  await expect.poll(() => darkLogo.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(20);
  await page.getByRole("button", { name: /Switch to Light mode/i }).click();
  await expect(lightFallback).toBeVisible();
  await expect(darkLogo).toBeHidden();
  await page.getByRole("button", { name: /Switch to Dark mode/i }).click();
  await expect(darkLogo).toBeVisible();
  await expect(lightFallback).toBeHidden();
});
