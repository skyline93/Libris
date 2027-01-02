import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

interface FakeOpfs {
  files: Map<string, Blob>;
  root: unknown;
}

function fakeOpfs(): FakeOpfs {
  const files = new Map<string, Blob>();
  const directory = {
    async getFileHandle(name: string, options?: { create?: boolean }) {
      if (!files.has(name) && !options?.create) {
        throw new DOMException("not found", "NotFoundError");
      }
      return {
        async getFile() {
          return new File([files.get(name) ?? new Blob()], name, {
            type: "application/epub+zip",
          });
        },
        async createWritable() {
          return {
            async write(data: Blob) {
              files.set(name, data);
            },
            async close() {},
          };
        },
      };
    },
    async removeEntry(name: string) {
      files.delete(name);
    },
  };
  return {
    files,
    root: {
      async getDirectoryHandle() {
        return directory;
      },
    },
  };
}

function stubLocalStorage() {
  const values = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => values.set(key, value),
    removeItem: (key: string) => values.delete(key),
  });
}

describe("local book files", () => {
  let opfs: FakeOpfs;

  beforeEach(() => {
    vi.resetModules();
    opfs = fakeOpfs();
    vi.stubGlobal("navigator", { storage: { getDirectory: async () => opfs.root } });
    stubLocalStorage();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("keeps a downloaded book and reads it back without another request", async () => {
    const fetch = vi.fn(async () => new Response(new Blob(["book"]), { status: 200 }));
    vi.stubGlobal("fetch", fetch);
    const { ensureBookFile, readBookFile } = await import("./bookFiles");

    expect(await ensureBookFile("book-1")).toBe(true);
    expect(fetch).toHaveBeenCalledTimes(1);

    const file = await readBookFile("book-1");
    expect(file?.name).toBe("book-1.epub");
    expect(file?.size).toBe(4);

    expect(await ensureBookFile("book-1")).toBe(true);
    expect(fetch).toHaveBeenCalledTimes(1);
  });

  it("shares one download between concurrent callers", async () => {
    const fetch = vi.fn(async () => new Response(new Blob(["book"]), { status: 200 }));
    vi.stubGlobal("fetch", fetch);
    const { ensureBookFile } = await import("./bookFiles");

    await Promise.all([ensureBookFile("book-2"), ensureBookFile("book-2")]);

    expect(fetch).toHaveBeenCalledTimes(1);
  });

  it("reports a miss when the server cannot provide the file", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(null, { status: 503 })),
    );
    const { ensureBookFile, readBookFile } = await import("./bookFiles");

    expect(await ensureBookFile("book-3")).toBe(false);
    expect(await readBookFile("book-3")).toBeNull();
  });

  it("degrades to no local copy when OPFS is unavailable", async () => {
    vi.stubGlobal("navigator", {});
    const { ensureBookFile, readBookFile } = await import("./bookFiles");

    expect(await readBookFile("book-4")).toBeNull();
    expect(await ensureBookFile("book-4")).toBe(false);
  });

  describe("pruning", () => {
    async function keptBook() {
      const fetch = vi.fn(async () => new Response(new Blob(["book"]), { status: 200 }));
      vi.stubGlobal("fetch", fetch);
      const files = await import("./bookFiles");
      await files.ensureBookFile("book-5");
      return { files, fetch };
    }

    it("keeps a copy the list is missing but the server still has", async () => {
      const { files } = await keptBook();
      vi.stubGlobal(
        "fetch",
        vi.fn(async () => new Response("{}", { status: 200 })),
      );

      await files.pruneBookFiles([]);

      expect(await files.readBookFile("book-5")).not.toBeNull();
    });

    it("keeps every copy when the server cannot be reached", async () => {
      const { files } = await keptBook();
      vi.stubGlobal(
        "fetch",
        vi.fn(async () => {
          throw new TypeError("network down");
        }),
      );

      await files.pruneBookFiles([]);

      expect(await files.readBookFile("book-5")).not.toBeNull();
    });

    it("forgets a copy the server answers 404 for", async () => {
      const { files } = await keptBook();
      vi.stubGlobal(
        "fetch",
        vi.fn(async () => new Response(null, { status: 404 })),
      );

      await files.pruneBookFiles([]);

      expect(await files.readBookFile("book-5")).toBeNull();
    });

    it("does not ask the server about books the list has", async () => {
      const { files } = await keptBook();
      const fetch = vi.fn(async () => new Response(null, { status: 404 }));
      vi.stubGlobal("fetch", fetch);

      await files.pruneBookFiles(["book-5"]);

      expect(fetch).not.toHaveBeenCalled();
      expect(await files.readBookFile("book-5")).not.toBeNull();
    });
  });
});
