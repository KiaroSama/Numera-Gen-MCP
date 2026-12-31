import assert from "node:assert/strict";
import { test } from "node:test";
import { loadModels, negativePromptKey, nextOption } from "../src/lib/modelSelection.ts";

const model = {
  provider: "fixture",
  id: "demo",
  name: "Demo",
  engine: "test",
  modes: ["text-to-image"],
  availability: "api",
};

test("pagination follows the server cursor and retains the final model", async () => {
  const offsets: Array<number> = [];
  const rows = await loadModels(
    async (offset) => {
      offsets.push(offset);
      return offset === 0
        ? { models: Array.from({ length: 100 }, () => model), next_offset: 100 }
        : { models: [{ ...model, id: "last" }], next_offset: null };
    },
    () => false,
  );
  assert.deepEqual(offsets, [0, 100]);
  assert.equal(rows[100]?.id, "last");
});

test("stale pages are discarded and a repeating cursor stops", async () => {
  let cancelled = false;
  const rows = await loadModels(
    async () => {
      cancelled = true;
      return { models: [model], next_offset: 100 };
    },
    () => cancelled,
  );
  assert.deepEqual(rows, []);
  await assert.rejects(
    loadModels(
      async () => ({ models: [model], next_offset: 0 }),
      () => false,
    ),
    /Unexpected model page/,
  );
});

test("an empty list has no target and arrows start at opposite ends", () => {
  assert.equal(nextOption(-1, 0, false), -1);
  assert.equal(nextOption(-1, 5, false), 4);
  assert.equal(nextOption(-1, 5, true), 0);
  assert.equal(nextOption(4, 5, true), 0);
});

test("negative prompts use the exact advertised string key", () => {
  assert.equal(negativePromptKey(null), undefined);
  assert.equal(negativePromptKey(model), undefined);
  assert.equal(
    negativePromptKey({ ...model, limits: { parameters: { negative_prompt: { type: "array" } } } }),
    undefined,
  );
  assert.equal(
    negativePromptKey({ ...model, limits: { parameters: { negativePrompt: { type: "string" } } } }),
    "negativePrompt",
  );
});
