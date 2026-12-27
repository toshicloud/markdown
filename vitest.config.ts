import solid from "@solidjs/vite-plugin";
import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    projects: [
      { test: { name: "core", environment: "node", include: ["ts/test/**/*.test.ts"] } },
      {
        plugins: [solid()],
        resolve: { conditions: ["development", "browser"] },
        test: { name: "solid", environment: "happy-dom", include: ["ts/test/**/*.test.tsx"] },
      },
    ],
  },
});
