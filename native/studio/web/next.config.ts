import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import type { NextConfig } from "next";

const nextConfig: NextConfig = {
  output: "export",
  generateBuildId: () => {
    const hash = createHash("sha256");
    const walk = (directory: string) => {
      for (const entry of readdirSync(directory, { withFileTypes: true }).sort((left, right) =>
        left.name < right.name ? -1 : left.name > right.name ? 1 : 0,
      )) {
        const path = join(directory, entry.name);
        if (entry.isDirectory()) {
          walk(path);
        } else if (entry.isFile()) {
          hash
            .update(relative(process.cwd(), path).replaceAll("\\", "/"))
            .update(readFileSync(path));
        }
      }
    };
    walk(join(process.cwd(), "src"));
    if (existsSync(join(process.cwd(), "public"))) {
      walk(join(process.cwd(), "public"));
    }
    for (const file of ["package.json", "pnpm-lock.yaml", "next.config.ts", "postcss.config.mjs"]) {
      hash.update(file).update(readFileSync(file));
    }
    return `numera-${hash.digest("hex").slice(0, 20)}`;
  },
  trailingSlash: false,
  images: {
    unoptimized: true,
  },
  assetPrefix: "/__NUMERA_BASE__",
  reactStrictMode: true,
};

export default nextConfig;
