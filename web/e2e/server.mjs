/**
 * Starts a throwaway Libris server for the end-to-end tests: a temporary data
 * directory, the built web client and one sample EPUB uploaded through the API.
 */

import { spawn } from "node:child_process";
import { mkdtemp, rm, access } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { startMockLlm } from "./mock-llm.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "../..");
const port = process.env.LIBRIS_E2E_PORT ?? "8091";
const base = `http://127.0.0.1:${port}`;
const mockPort = Number(process.env.LIBRIS_E2E_MOCK_PORT ?? Number(port) + 1);
const dataDir = await mkdtemp(path.join(tmpdir(), "libris-e2e-"));
const mockLlm = await startMockLlm(mockPort);
export const E2E_SECRET = process.env.LIBRIS_E2E_PASSWORD ?? "e2e-test-secret";

const candidates = [
  process.env.LIBRIS_SERVER_BIN,
  path.join(root, "target/release/libris-server"),
  path.join(root, "target/debug/libris-server"),
].filter(Boolean);

let binary = null;
for (const candidate of candidates) {
  try {
    await access(candidate);
    binary = candidate;
    break;
  } catch {
    // Try the next location.
  }
}
if (!binary) {
  console.error("No Libris server binary found. Build it with `cargo build --release`.");
  process.exit(1);
}

const child = spawn(binary, [], {
  cwd: root,
  stdio: "inherit",
  env: {
    ...process.env,
    LIBRIS_DATA_DIR: dataDir,
    LIBRIS_WEB_DIR: path.join(root, "web/dist"),
    LIBRIS_BIND: `127.0.0.1:${port}`,
    LIBRIS_PASSWORD: E2E_SECRET,
    LIBRIS_FEATURES_AI: "1",
    LIBRIS_LLM_BASE_URL: `http://127.0.0.1:${mockPort}/v1`,
    LIBRIS_LLM_MODEL: "mock-chat",
    LIBRIS_EMBED_MODEL: "mock-embed",
    RUST_LOG: process.env.RUST_LOG ?? "warn",
  },
});

let stopping = false;
async function stop(code = 0) {
  if (stopping) {
    return;
  }
  stopping = true;
  mockLlm.close();
  child.kill("SIGTERM");
  await new Promise((resolve) => child.once("exit", resolve));
  await rm(dataDir, { recursive: true, force: true });
  process.exit(code);
}
process.on("SIGTERM", () => void stop(0));
process.on("SIGINT", () => void stop(0));
child.on("exit", (code) => {
  if (!stopping) {
    console.error(`Libris server exited with code ${code ?? "unknown"}`);
    process.exit(1);
  }
});

async function waitForHealth() {
  for (let attempt = 0; attempt < 100; attempt += 1) {
    try {
      const response = await fetch(`${base}/api/health`);
      if (response.ok) {
        return;
      }
    } catch {
      // Not listening yet.
    }
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  throw new Error("Libris server did not become healthy");
}

await waitForHealth();

const login = await fetch(`${base}/api/auth/login`, {
  method: "POST",
  headers: { "Content-Type": "application/json", "X-Libris-Request": "1" },
  body: JSON.stringify({ password: E2E_SECRET }),
});
if (!login.ok) {
  console.error(`Could not sign in to the e2e server: ${login.status}`);
  await stop(1);
}
const session = (login.headers.getSetCookie?.() ?? [])
  .map((cookie) => cookie.split(";")[0])
  .find((cookie) => cookie.startsWith("libris_session="));
if (!session) {
  console.error("The e2e server did not set a session cookie");
  await stop(1);
}

const fixture = await import("node:fs/promises").then((fs) =>
  fs.readFile(path.join(here, "fixtures/sample.epub")),
);
const uploaded = await fetch(`${base}/api/books?filename=sample.epub`, {
  method: "POST",
  headers: {
    "Content-Type": "application/epub+zip",
    "X-Libris-Request": "1",
    Cookie: session,
  },
  body: fixture,
});
if (!uploaded.ok) {
  console.error(`Could not seed the sample book: ${uploaded.status}`);
  await stop(1);
}
console.log(`Libris e2e server ready at ${base}`);
