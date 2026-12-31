/** Draws highlights into the foliate overlayer and keeps it in sync. */

import { Overlayer } from "foliate-js/overlayer.js";
import type { Annotation } from "../api/client";
import { colorCss } from "./annotations";
import type { DrawAnnotationDetail, FoliateView } from "./foliate-types";

function isDrawn(annotation: Annotation): boolean {
  return annotation.kind === "highlight";
}

/** Handle foliate's draw-annotation event. */
export function drawAnnotationEvent(event: Event) {
  const detail = (event as CustomEvent<DrawAnnotationDetail>).detail;
  const color = colorCss((detail.annotation.color as Annotation["color"]) ?? "yellow");
  const draw = detail.annotation.color === "underline" ? Overlayer.underline : Overlayer.highlight;
  detail.draw(draw, { color });
}

/** Tracks which annotations are painted so edits and deletes stay incremental. */
export class AnnotationPainter {
  #view: FoliateView | null = null;
  #applied = new Map<string, Annotation>();

  reset(view: FoliateView) {
    this.#view = view;
    this.#applied.clear();
  }

  clear() {
    this.#view = null;
    this.#applied.clear();
  }

  sync(annotations: Annotation[]) {
    const view = this.#view;
    if (!view) {
      return;
    }
    const drawn = annotations.filter(isDrawn);
    const next = new Map(drawn.map((annotation) => [annotation.id, annotation]));
    for (const [id, annotation] of this.#applied) {
      if (!next.has(id)) {
        void view.deleteAnnotation({ value: annotation.cfi });
      }
    }
    for (const annotation of drawn) {
      const previous = this.#applied.get(annotation.id);
      if (!previous || previous.cfi !== annotation.cfi || previous.color !== annotation.color) {
        void view.addAnnotation({ value: annotation.cfi, color: annotation.color });
      }
    }
    this.#applied = next;
  }

  /** A new chapter document needs every highlight painted again. */
  repaint() {
    const view = this.#view;
    if (!view) {
      return;
    }
    for (const annotation of this.#applied.values()) {
      void view.addAnnotation({ value: annotation.cfi, color: annotation.color });
    }
  }
}
