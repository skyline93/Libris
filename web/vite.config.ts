import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

const vendor = fileURLToPath(new URL("../vendor/foliate-js", import.meta.url));

export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: { "foliate-js": vendor },
  },
  optimizeDeps: {
    exclude: ["foliate-js"],
  },
  server: {
    port: 5173,
    fs: { allow: [".."] },
    proxy: {
      "/api": "http://127.0.0.1:8080",
    },
  },
  build: {
    outDir: "dist",
    sourcemap: true,
  },
  test: {
    environment: "node",
    passWithNoTests: true,
  },
});
