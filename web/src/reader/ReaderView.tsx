import { useEffect, useRef } from "react";
import type { Annotation } from "../api/client";
import type { ReaderController } from "./ReaderController";
import type { ReaderSettings } from "./settings";

interface ReaderViewProps {
  controller: ReaderController;
  bookId: string;
  blob: File;
  /** Where to open: a CFI, a section href, or null for the start of the book. */
  initialTarget: string | null;
  settings: ReaderSettings;
  annotations: Annotation[];
  matchText?: string | null;
}

/**
 * Mounts the foliate host. All engine behavior lives in ReaderController so a
 * React render cannot accidentally reapply layout or navigate the book.
 */
export function ReaderView({
  controller,
  bookId,
  blob,
  initialTarget,
  settings,
  annotations,
  matchText = null,
}: ReaderViewProps) {
  const host = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const container = host.current;
    if (!container) {
      return;
    }
    controller.attach(container);
    return () => controller.detach();
  }, [controller]);

  useEffect(() => {
    controller.setSettings(settings);
  }, [controller, settings]);

  useEffect(() => {
    controller.setAnnotations(annotations);
  }, [controller, annotations]);

  useEffect(() => {
    void controller.open(bookId, blob, initialTarget, matchText);
  }, [controller, bookId, blob, initialTarget, matchText]);

  return <div className="reader__stage" ref={host} />;
}
