import { useCallback, useEffect, useState, useSyncExternalStore } from "react";

/** Just the parts of `document` the fullscreen API touches, for tests. */
export interface FullscreenHost {
  fullscreenEnabled?: boolean;
  fullscreenElement: unknown | null;
  documentElement: { requestFullscreen: () => Promise<void> };
  exitFullscreen: () => Promise<void>;
}

export interface FullscreenState {
  supported: boolean;
  active: boolean;
  toggle: () => void;
}

export function isFullscreenSupported(host: FullscreenHost): boolean {
  return host.fullscreenEnabled === true;
}

export function isFullscreenActive(host: FullscreenHost): boolean {
  return host.fullscreenElement !== null;
}

/** Toggle browser fullscreen on the whole document; rejections are ignored. */
export async function toggleFullscreen(host: FullscreenHost): Promise<void> {
  try {
    if (isFullscreenActive(host)) {
      await host.exitFullscreen();
    } else if (isFullscreenSupported(host)) {
      await host.documentElement.requestFullscreen();
    }
  } catch {
    // Browsers reject when fullscreen is blocked; state stays driven by events.
  }
}

function subscribe(onChange: () => void) {
  document.addEventListener("fullscreenchange", onChange);
  document.addEventListener("fullscreenerror", onChange);
  return () => {
    document.removeEventListener("fullscreenchange", onChange);
    document.removeEventListener("fullscreenerror", onChange);
  };
}

function getSnapshot() {
  return isFullscreenActive(document);
}

/**
 * Browser fullscreen for the reader. The document-wide target keeps portals
 * and drawers mounted on `body` visible, and the state follows the browser so
 * native exits such as Escape stay in sync.
 */
export function useFullscreen(): FullscreenState {
  const active = useSyncExternalStore(subscribe, getSnapshot, getSnapshot);
  const [supported] = useState(() => isFullscreenSupported(document));

  // Leaving the reader must not leave the rest of the app fullscreen.
  useEffect(
    () => () => {
      if (isFullscreenActive(document)) {
        void toggleFullscreen(document);
      }
    },
    [],
  );

  const toggle = useCallback(() => {
    void toggleFullscreen(document);
  }, []);

  return { supported, active, toggle };
}
