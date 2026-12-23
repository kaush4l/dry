import path from "node:path";
import type { NextConfig } from "next";

const config: NextConfig = {
  poweredByHeader: false,
  // stop Next writing an AGENTS.md into the package on every dev start
  agentRules: false,
  experimental: { agentUpgrade: false },
  // @dry/ui is a workspace package that ships TypeScript source
  transpilePackages: ["@dry/ui"],
  // @dry/ui lives next to web, so Turbopack must be allowed to read the lanes folder
  turbopack: { root: path.join(__dirname, "..") },
  async headers() {
    // Cross-origin isolation: the in-browser kernel (unkernel) needs SharedArrayBuffer.
    return [
      {
        source: "/:path*",
        headers: [
          { key: "Cross-Origin-Opener-Policy", value: "same-origin" },
          { key: "Cross-Origin-Embedder-Policy", value: "require-corp" },
        ],
      },
      // Next serves .js as application/javascript; say text/javascript as asked
      {
        source: "/unkernel/:path*.(js|mjs)",
        headers: [{ key: "Content-Type", value: "text/javascript; charset=utf-8" }],
      },
    ];
  },
};

export default config;
