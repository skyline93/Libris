/** The reader state React subscribes to; the controller owns updates. */

import type { Annotation } from "../api/client";
import type { SelectionPoint } from "./annotations";
import type { FlatTocItem } from "./toc";
import type { AnchorRect } from "./viewport-rect";

export interface ReaderLocation {
  cfi: string | null;
  fraction: number;
  label: string;
  href: string | null;
}

export interface ActiveAnnotation {
  annotation: Annotation;
  anchor: AnchorRect;
}

export interface ReaderSnapshot {
  status: "idle" | "opening" | "ready" | "error";
  error: string | null;
  location: ReaderLocation;
  toc: FlatTocItem[];
  selection: SelectionPoint | null;
  activeAnnotation: ActiveAnnotation | null;
}

export const EMPTY_LOCATION: ReaderLocation = {
  cfi: null,
  fraction: 0,
  label: "",
  href: null,
};

export const INITIAL_SNAPSHOT: ReaderSnapshot = {
  status: "idle",
  error: null,
  location: EMPTY_LOCATION,
  toc: [],
  selection: null,
  activeAnnotation: null,
};

export function sameLocation(a: ReaderLocation, b: ReaderLocation): boolean {
  return a.cfi === b.cfi && a.fraction === b.fraction && a.label === b.label && a.href === b.href;
}

/** A tiny external store: React subscribes, the controller commits changes. */
export class ReaderStore {
  #snapshot: ReaderSnapshot = INITIAL_SNAPSHOT;
  #listeners = new Set<() => void>();

  subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => {
      this.#listeners.delete(listener);
    };
  };

  getSnapshot = (): ReaderSnapshot => this.#snapshot;

  patch(patch: Partial<ReaderSnapshot>) {
    this.commit({ ...this.#snapshot, ...patch });
  }

  commit(next: ReaderSnapshot) {
    const previous = this.#snapshot;
    if (
      previous.status === next.status &&
      previous.error === next.error &&
      previous.toc === next.toc &&
      previous.selection === next.selection &&
      previous.activeAnnotation === next.activeAnnotation &&
      sameLocation(previous.location, next.location)
    ) {
      return;
    }
    this.#snapshot = next;
    for (const listener of [...this.#listeners]) {
      listener();
    }
  }
}
