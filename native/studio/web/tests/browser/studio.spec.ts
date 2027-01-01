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

test("custom gateway imports only image models and saves the exact gateway selection", async ({
  page,
}) => {
  const calls: Array<unknown> = [];
  await page.route("**/api/connections", async (route) => {
    if (route.request().method() === "POST") {
      calls.push(route.request().postDataJSON());
      await route.fulfill({ json: { saved: true } });
    } else {
      await route.fulfill({ json: { connections: [] } });
    }
  });
  await page.route("**/api/providers", (route) => route.fulfill({ json: { providers: [] } }));
  await page.route("**/api/providers/fal", (route) => route.fulfill({ json: { models: [] } }));
  await page.route("**/api/connections/discover", async (route) => {
    calls.push(route.request().postDataJSON());
    await route.fulfill({
      json: {
        models: [
          {
            provider: "custom",
            id: "cx/image-alias",
            name: "Image alias",
            modes: ["text-to-image"],
            engine: "openai-images",
            availability: "advertised",
          },
          {
            provider: "custom",
            id: "gpt-chat",
            name: "Chat",
            modes: ["text-to-text"],
            engine: "openai-images",
            availability: "advertised",
          },
        ],
      },
    });
  });
  await page.goto("/desk/gateway00/connections");
  await page.getByRole("button", { name: /Provider, / }).click();
  await page.getByRole("option", { name: /Custom Provider/ }).click();
  await page.getByLabel("Image gateway").selectOption("9router");
  await page
    .getByRole("textbox", { name: "Gateway API base URL" })
    .fill("http://127.0.0.1:20128/v1");
  await page.getByLabel("Gateway API key").fill("fixture-ephemeral");
  expect(calls).toEqual([]);
  await page.getByRole("button", { name: "Discover image models" }).click();
  await page.getByText("Models (0 of 1 enabled)").click();
  await expect(page.getByText("gpt-chat", { exact: true })).toHaveCount(0);
  await page.getByLabel("cx/image-alias").check();
  await page.getByPlaceholder("e.g. fal-main").fill("fixture-gateway");
  await page.getByRole("button", { name: "Save connection" }).click();
  await expect(page.getByText("Connection saved.")).toBeVisible();
  expect(calls).toEqual([
    { adapter: "9router", base_url: "http://127.0.0.1:20128/v1", api_key: "fixture-ephemeral" },
    {
      models: ["cx/image-alias"],
      action: "upsert",
      name: "fixture-gateway",
      provider: "custom",
      adapter: "9router",
      api_key: "fixture-ephemeral",
      base_url: "http://127.0.0.1:20128/v1",
    },
  ]);
});
