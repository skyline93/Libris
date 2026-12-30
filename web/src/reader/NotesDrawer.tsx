import type { Annotation } from "../api/client";
import { colorCss } from "./annotations";

interface NotesDrawerProps {
  annotations: Annotation[];
  onSelect: (annotation: Annotation) => void;
  onDelete: (annotation: Annotation) => void;
  onExport: (format: "markdown" | "json") => void;
  onClose: () => void;
}

export function NotesDrawer({
  annotations,
  onSelect,
  onDelete,
  onExport,
  onClose,
}: NotesDrawerProps) {
  return (
    <div className="panel panel--left" role="dialog" aria-label="Annotations">
      <header className="panel__header">
        <h2 className="panel__title">Annotations</h2>
        <button type="button" className="icon-button" aria-label="Close" onClick={onClose}>
          ×
        </button>
      </header>

      <div className="panel__actions">
        <button type="button" className="button" onClick={() => onExport("markdown")}>
          Export Markdown
        </button>
        <button type="button" className="button" onClick={() => onExport("json")}>
          JSON
        </button>
      </div>

      {annotations.length === 0 && (
        <p className="panel__empty">Select text to add a highlight, or bookmark a page.</p>
      )}

      <ol className="notes">
        {annotations.map((annotation) => (
          <li key={annotation.id} className="notes__item">
            <button
              type="button"
              className="notes__body"
              onClick={() => onSelect(annotation)}
              title="Jump to this annotation"
            >
              <span
                className={
                  annotation.kind === "bookmark"
                    ? "notes__mark notes__mark--bookmark"
                    : "notes__mark"
                }
                style={
                  annotation.kind === "bookmark"
                    ? undefined
                    : { background: colorCss(annotation.color) }
                }
              />
              <span className="notes__text">
                {annotation.kind === "bookmark"
                  ? `Bookmark · ${Math.round(annotation.fraction * 100)}%`
                  : annotation.text}
              </span>
              {annotation.note && <span className="notes__note">{annotation.note}</span>}
            </button>
            <button
              type="button"
              className="icon-button"
              aria-label="Delete annotation"
              onClick={() => onDelete(annotation)}
            >
              ×
            </button>
          </li>
        ))}
      </ol>
    </div>
  );
}
