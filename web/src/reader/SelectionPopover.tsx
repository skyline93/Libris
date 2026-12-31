import { useEffect, useRef, useState } from "react";
import type { HighlightColor } from "../api/client";
import { Icon } from "../components/Icon";
import { HIGHLIGHT_COLORS } from "./annotations";

interface SelectionPopoverProps {
  x: number;
  y: number;
  onCreate: (color: HighlightColor, note: string | null) => void;
  onDismiss: () => void;
}

export function SelectionPopover({ x, y, onCreate, onDismiss }: SelectionPopoverProps) {
  const root = useRef<HTMLDivElement>(null);
  const textarea = useRef<HTMLTextAreaElement>(null);
  const [composing, setComposing] = useState(false);
  const [note, setNote] = useState("");
  const [color, setColor] = useState<HighlightColor>("yellow");

  useEffect(() => {
    const onPointerDown = (event: PointerEvent) => {
      if (root.current && !root.current.contains(event.target as Node)) {
        onDismiss();
      }
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        onDismiss();
      }
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("keydown", onKey);
    };
  }, [onDismiss]);

  useEffect(() => {
    if (composing) {
      textarea.current?.focus();
    }
  }, [composing]);

  const left = Math.min(Math.max(x, 150), window.innerWidth - 150);
  const top = Math.min(y, window.innerHeight - (composing ? 230 : 90));

  const submit = (next: HighlightColor) => {
    const trimmed = note.trim();
    onCreate(next, trimmed.length > 0 ? trimmed : null);
    setNote("");
    setComposing(false);
  };

  return (
    <div
      ref={root}
      className="selection"
      role="dialog"
      aria-modal="true"
      aria-label="Highlight"
      style={{ left, top }}
    >
      <div className="selection__colors">
        {HIGHLIGHT_COLORS.map((entry) => (
          <button
            key={entry.name}
            type="button"
            className={
              entry.name === "underline"
                ? "selection__dot selection__dot--underline"
                : "selection__dot"
            }
            style={entry.name === "underline" ? undefined : { background: entry.css }}
            aria-label={entry.label}
            aria-pressed={composing ? color === entry.name : undefined}
            onClick={() => {
              if (composing) {
                setColor(entry.name);
              } else {
                submit(entry.name);
              }
            }}
          />
        ))}
        {!composing && (
          <button
            type="button"
            className="selection__note-button"
            onClick={() => setComposing(true)}
          >
            <Icon name="note" size={13} />
            Note
          </button>
        )}
      </div>

      {composing && (
        <div className="selection__composer">
          <textarea
            ref={textarea}
            className="selection__textarea"
            placeholder="Add a note"
            aria-label="Note"
            value={note}
            onChange={(event) => setNote(event.target.value)}
          />
          <div className="selection__actions">
            <button
              type="button"
              className="selection__button"
              onClick={() => {
                setComposing(false);
                setNote("");
              }}
            >
              Cancel
            </button>
            <button
              type="button"
              className="selection__button selection__button--primary"
              onClick={() => submit(color)}
            >
              Save
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
