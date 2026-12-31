import { useEffect } from "react";
import type { ReaderController } from "./ReaderController";

/** Arrow keys and space turn pages; Escape closes whatever is open. */
export function useReaderKeys(controller: ReaderController, onEscape: () => void) {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) {
        return;
      }
      if (event.shiftKey) {
        return;
      }
      if (event.key === "Escape") {
        onEscape();
        return;
      }
      const target = event.target as HTMLElement | null;
      if (
        target instanceof HTMLElement &&
        target.closest("input, textarea, select, [contenteditable='true']")
      ) {
        return;
      }
      if (event.key === "ArrowRight" || event.key === "PageDown") {
        event.preventDefault();
        void controller.next();
      } else if (event.key === "ArrowLeft" || event.key === "PageUp") {
        event.preventDefault();
        void controller.prev();
      } else if (event.key === "Home") {
        event.preventDefault();
        void controller.goToStart();
      } else if (event.key === "End") {
        event.preventDefault();
        void controller.goToEnd();
      } else if (event.key === "[") {
        event.preventDefault();
        void controller.previousChapter();
      } else if (event.key === "]") {
        event.preventDefault();
        void controller.nextChapter();
      } else if (event.key === " ") {
        // Space activates a focused button or link; do not also turn the page.
        if (target?.closest("button, a")) {
          return;
        }
        event.preventDefault();
        void controller.next();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [controller, onEscape]);
}
