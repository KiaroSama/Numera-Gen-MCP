import type { ModelItem } from "./types";

interface ModelPage {
  models: Array<ModelItem>;
  next_offset?: number | null;
}

export async function loadModels(
  fetchPage: (offset: number) => Promise<ModelPage>,
  cancelled: () => boolean,
): Promise<Array<ModelItem>> {
  const models: Array<ModelItem> = [];
  let offset = 0;
  while (!cancelled()) {
    const page = await fetchPage(offset);
    if (cancelled()) {
      return [];
    }
    models.push(...page.models);
    const next = page.next_offset;
    if (next === null || next === undefined) {
      break;
    }
    if (!Number.isInteger(next) || next <= offset || next > 100_000 || !page.models.length) {
      throw new Error("Unexpected model page");
    }
    offset = next;
  }
  return models;
}

export function nextOption(current: number, count: number, down: boolean): number {
  if (!count) {
    return -1;
  }
  if (down) {
    return (current + 1) % count;
  }
  return current <= 0 || current >= count ? count - 1 : current - 1;
}

export function negativePromptKey(model: ModelItem | null) {
  return ["negative_prompt", "negativePrompt", "negativePrompts"].find(
    (key) => model?.limits?.parameters?.[key]?.type === "string",
  );
}
