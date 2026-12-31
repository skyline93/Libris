import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { FoliateView } from "./foliate-types";
import { applyLayout } from "./layout";
import { DEFAULT_SETTINGS } from "./settings";

function fakeView(body: unknown = {}) {
  const attributes = new Map<string, string>();
  const render = vi.fn();
  const renderer = {
    getAttribute: (name: string) => attributes.get(name) ?? null,
    setAttribute: (name: string, value: string) => {
      attributes.set(name, value);
    },
    removeAttribute: (name: string) => {
      attributes.delete(name);
    },
    hasAttribute: (name: string) => attributes.has(name),
    render,
    getContents: () => [{ doc: { body } }],
  };
  const view = { clientWidth: 1440, renderer } as unknown as FoliateView;
  return { view, renderer, attributes };
}

describe("applyLayout", () => {
  beforeEach(() => {
    vi.stubGlobal("window", { matchMedia: () => ({ matches: false }) });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("does not write or render when the layout inputs are unchanged", () => {
    const { view, renderer, attributes } = fakeView();
    applyLayout(view, DEFAULT_SETTINGS);
    const writes = [...attributes.entries()];
    renderer.render.mockClear();

    applyLayout(view, { ...DEFAULT_SETTINGS });

    expect([...attributes.entries()]).toEqual(writes);
    expect(renderer.render).not.toHaveBeenCalled();
  });

  it("re-renders once when only the column count changes", () => {
    const { view, renderer } = fakeView();
    applyLayout(view, DEFAULT_SETTINGS);
    renderer.render.mockClear();

    applyLayout(view, { ...DEFAULT_SETTINGS, columns: 1 });

    expect(renderer.render).toHaveBeenCalledTimes(1);
  });

  it("waits for a live document before touching layout", () => {
    const { view, renderer, attributes } = fakeView(null);

    expect(applyLayout(view, DEFAULT_SETTINGS)).toBe(false);
    expect(attributes.size).toBe(0);
    expect(renderer.render).not.toHaveBeenCalled();
  });
});
