import { defineConfig } from "oxlint";
import cloudflare from "@cloudflare/oxlint-config";

export default defineConfig({
  extends: [cloudflare],
  ignorePatterns: ["node_modules/**", ".next/**", "out/**", "scripts/**"],
  env: {
    browser: true,
    es2022: true,
  },
  rules: {
    "no-console": "error",
  },
});
