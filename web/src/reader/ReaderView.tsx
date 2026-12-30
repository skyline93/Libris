import { useEffect, useRef } from "react";
import "foliate-js/view.js";
import type { FoliateView, RelocateDetail } from "./foliate-types";
import { type ReaderSettings, readerCss } from "./settings";

interface ReaderViewProps {
  blob: File;
  initialCfi: string | null;
  settings: ReaderSettings;
  onRelocate: (detail: RelocateDetail) => void;
  onReady: (view: FoliateView) => void;
  onError: (message: string) => void;
}

export function ReaderView({
  blob,
  initialCfi,
  settings,
  onRelocate,
  onReady,
  onError,
}: ReaderViewProps) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<FoliateView | null>(null);
  const callbacks = useRef({ onRelocate, onReady, onError, settings });
  callbacks.current = { onRelocate, onReady, onError, settings };

  useEffect(() => {
    const container = host.current;
    if (!container) {
      return;
    }

    const element = document.createElement("foliate-view") as FoliateView;
    container.append(element);
    view.current = element;

    let disposed = false;
    const handleRelocate = (event: Event) => {
      callbacks.current.onRelocate((event as CustomEvent<RelocateDetail>).detail);
    };
    element.addEventListener("relocate", handleRelocate);

    const open = async () => {
      try {
        await element.open(blob);
        if (disposed) {
          return;
        }
        element.renderer?.setStyles?.(readerCss(callbacks.current.settings));
        // foliate-js only renders after the first navigation.
        await element.goTo(initialCfi ?? 0).catch(() => element.goTo(0).catch(() => undefined));
        callbacks.current.onReady(element);
      } catch (cause) {
        if (!disposed) {
          callbacks.current.onError(
            cause instanceof Error ? cause.message : "Could not open this book",
          );
        }
      }
    };
    void open();

    return () => {
      disposed = true;
      element.removeEventListener("relocate", handleRelocate);
      element.remove();
      view.current = null;
    };
  }, [blob, initialCfi]);

  useEffect(() => {
    const element = view.current;
    if (!element?.renderer) {
      return;
    }
    const anchor = element.lastLocation?.cfi;
    element.renderer.setStyles?.(readerCss(settings));
    if (anchor) {
      void element.goTo(anchor);
    }
  }, [settings]);

  return <div className="reader__stage" ref={host} />;
}
