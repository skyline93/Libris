import { useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useImportBook } from "../api/queries";
import { Icon } from "../components/Icon";
import { errorText } from "../i18n/errors";

interface AddBooksButtonProps {
  variant?: "toolbar" | "empty";
  onError?: (message: string | null) => void;
}

export function AddBooksButton({ variant = "toolbar", onError }: AddBooksButtonProps) {
  const { t } = useTranslation();
  const inputId = useId();
  const input = useRef<HTMLInputElement>(null);
  const importBook = useImportBook();
  const [error, setError] = useState<string | null>(null);

  const report = (message: string | null) => {
    setError(message);
    onError?.(message);
  };

  const importFiles = async (files: File[]) => {
    report(null);
    for (const file of files) {
      try {
        await importBook.mutateAsync(file);
      } catch (cause) {
        report(
          t("library.importFailed", {
            name: file.name,
            detail: errorText(cause, t),
          }),
        );
        break;
      }
    }
  };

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
            void importFiles(files);
          }
          event.target.value = "";
        }}
      />
      <button
        type="button"
        className={variant === "toolbar" ? "icon-button" : "button"}
        aria-label={variant === "toolbar" ? t("library.addBooks") : undefined}
        title={variant === "toolbar" ? t("library.addBooks") : undefined}
        disabled={importBook.isPending}
        onClick={() => input.current?.click()}
      >
        {importBook.isPending ? (
          <span className="spinner" aria-hidden="true" />
        ) : (
          <Icon name="plus" size={16} />
        )}
        {variant === "empty" &&
          (importBook.isPending ? t("library.importing") : t("library.addBooksButton"))}
      </button>
      {variant === "toolbar" && importBook.isPending && (
        <span className="toolbar__status">{t("library.importing")}</span>
      )}
      {error && !onError && (
        <p className="status status--error" role="alert">
          {error}
        </p>
      )}
    </>
  );
}
