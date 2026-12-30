import { useState } from "react";
import type { HighlightColor } from "../api/client";
import { HIGHLIGHT_COLORS } from "./annotations";

interface SelectionPopoverProps {
  x: number;
  y: number;
  onCreate: (color: HighlightColor, note: string | null) => void;
  onDismiss: () => void;
}

export function SelectionPopover({ x, y, onCreate, onDismiss }: SelectionPopoverProps) {
  const [noteOpen, setNoteOpen] = useState(false);
  const [note, setNote] = useState("");

  const submit = (color: HighlightColor) => {
    const trimmed = note.trim();
    onCreate(color, trimmed.length > 0 ? trimmed : null);
    setNote("");
    setNoteOpen(false);
  };

  return (
    <div
      className="popover"
      role="dialog"
      aria-label="Highlight"
      style={{ left: x, top: y }}
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          onDismiss();
        }
      }}
    >
      <div className="popover__colors">
        {HIGHLIGHT_COLORS.map((color) => (
          <button
            key={color.name}
            type="button"
            className={color.name === "underline" ? "dot dot--underline" : "dot"}
            style={{ background: color.css }}
            aria-label={color.label}
            onClick={() => (noteOpen ? submit(color.name) : submit(color.name))}
          />
        ))}
      </div>
      {noteOpen ? (
        <div className="popover__note">
          <textarea
            className="popover__textarea"
            placeholder="Add a note"
            value={note}
            onChange={(event) => setNote(event.target.value)}
          />
          <div className="popover__actions">
            <button type="button" className="button" onClick={() => submit("yellow")}>
              Save
            </button>
            <button type="button" className="button" onClick={() => setNoteOpen(false)}>
              Cancel
            </button>
          </div>
        </div>
      ) : (
        <button type="button" className="popover__note-button" onClick={() => setNoteOpen(true)}>
          Add note
        </button>
      )}
    </div>
  );
}
