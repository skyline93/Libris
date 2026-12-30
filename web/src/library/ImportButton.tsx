import { useId, useRef } from "react";

interface ImportButtonProps {
  onFiles: (files: File[]) => void;
  busy: boolean;
}

export function ImportButton({ onFiles, busy }: ImportButtonProps) {
  const inputId = useId();
  const input = useRef<HTMLInputElement>(null);

  return (
    <>
      <input
        ref={input}
        id={inputId}
        className="visually-hidden"
        type="file"
        accept="application/epub+zip,.epub"
        multiple
        onChange={(event) => {
          const files = Array.from(event.target.files ?? []);
          if (files.length > 0) {
            onFiles(files);
          }
          event.target.value = "";
        }}
      />
      <button
        type="button"
        className="button button--primary"
        disabled={busy}
        onClick={() => input.current?.click()}
      >
        {busy ? "Importing…" : "Import"}
      </button>
    </>
  );
}
