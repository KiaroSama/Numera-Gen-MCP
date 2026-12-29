import type { NextConfig } from "next";

const nextConfig: NextConfig = {
  output: "export",
  trailingSlash: false,
  images: {
    unoptimized: true,
  },
  assetPrefix: "/__NUMERA_BASE__",
  reactStrictMode: true,
};

export default nextConfig;
