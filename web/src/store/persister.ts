/** Persists the TanStack Query cache to IndexedDB for offline reads. */

import type { Persister } from "@tanstack/query-persist-client-core";
import { getDb } from "./db";

const CACHE_KEY = "query-cache";

export const persister: Persister = {
  persistClient: async (client) => {
    const db = await getDb();
    await db.put("kv", client, CACHE_KEY);
  },
  restoreClient: async () => {
    const db = await getDb();
    return (await db.get("kv", CACHE_KEY)) as Awaited<ReturnType<Persister["restoreClient"]>>;
  },
  removeClient: async () => {
    const db = await getDb();
    await db.delete("kv", CACHE_KEY);
  },
};
