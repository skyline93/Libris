import { describe, expect, it, vi } from "vitest";
import {
  type FullscreenHost,
  isFullscreenActive,
  isFullscreenSupported,
  toggleFullscreen,
} from "./useFullscreen";

function host(overrides: Partial<FullscreenHost> = {}) {
  const requestFullscreen = vi.fn(async () => {});
  const exitFullscreen = vi.fn(async () => {});
  const value: FullscreenHost = {
    fullscreenEnabled: true,
    fullscreenElement: null,
    documentElement: { requestFullscreen },
    exitFullscreen,
    ...overrides,
  };
  return { value, requestFullscreen, exitFullscreen };
}

describe("fullscreen helpers", () => {
  it("reports support only when the browser enables fullscreen", () => {
    expect(isFullscreenSupported(host().value)).toBe(true);
    expect(isFullscreenSupported(host({ fullscreenEnabled: false }).value)).toBe(false);
    expect(isFullscreenSupported(host({ fullscreenEnabled: undefined }).value)).toBe(false);
  });

  it("tracks the browser's current fullscreen element", () => {
    expect(isFullscreenActive(host().value)).toBe(false);
    expect(isFullscreenActive(host({ fullscreenElement: {} }).value)).toBe(true);
  });

  it("requests fullscreen on the document element when windowed", async () => {
    const fake = host();
    await toggleFullscreen(fake.value);
    expect(fake.requestFullscreen).toHaveBeenCalledTimes(1);
    expect(fake.exitFullscreen).not.toHaveBeenCalled();
  });

  it("exits fullscreen when already active", async () => {
    const fake = host({ fullscreenElement: {} });
    await toggleFullscreen(fake.value);
    expect(fake.exitFullscreen).toHaveBeenCalledTimes(1);
    expect(fake.requestFullscreen).not.toHaveBeenCalled();
  });

  it("does nothing when the browser does not support fullscreen", async () => {
    const fake = host({ fullscreenEnabled: false });
    await toggleFullscreen(fake.value);
    expect(fake.requestFullscreen).not.toHaveBeenCalled();
  });

  it("swallows a rejected request", async () => {
    const fake = host();
    fake.requestFullscreen.mockRejectedValueOnce(new Error("denied"));
    await expect(toggleFullscreen(fake.value)).resolves.toBeUndefined();
  });
});
