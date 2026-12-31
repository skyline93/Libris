import type { TFunction } from "i18next";
import type { DragEvent } from "react";
import { useDeferredValue, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useSearchParams } from "react-router";
import { useBooks, useImportBook, useSearch } from "../api/queries";
import { errorText } from "../i18n/errors";
import { parseSort, parseStatus, STATUS_OPTIONS } from "../lib/library";
import { SearchResults } from "../search/SearchResults";
import { useOutbox } from "../store/outbox";
import { AddBooksButton } from "./AddBooksButton";
import { BookCard } from "./BookCard";

function importError(cause: unknown, t: TFunction): string {
  return errorText(cause, t);
}

export function LibraryPage() {
  const { t } = useTranslation();
  const [params] = useSearchParams();
  const status = parseStatus(params.get("status"));
  const sort = parseSort(params.get("sort"));
  const collectionId = params.get("collection") ?? undefined;
  const query = params.get("q") ?? "";
  const searchTerm = useDeferredValue(query.trim());
  const searching = searchTerm.length > 0;

  const books = useBooks({ sort, status, collection: collectionId });
  const search = useSearch(searchTerm);
  const importBook = useImportBook();
  const pendingCount = useOutbox((state) => state.ops.filter((op) => !op.dead).length);
  const [error, setError] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);

  const importFiles = async (files: File[]) => {
    setError(null);
    for (const file of files) {
      try {
        await importBook.mutateAsync(file);
      } catch (cause) {
        setError(t("library.importFailed", { name: file.name, detail: importError(cause, t) }));
        break;
      }
    }
  };

  const onDragLeave = (event: DragEvent<HTMLElement>) => {
    if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
      setDragging(false);
    }
  };

  const onDrop = (event: DragEvent<HTMLElement>) => {
    event.preventDefault();
    setDragging(false);
    const files = Array.from(event.dataTransfer.files).filter((file) =>
      file.name.toLowerCase().endsWith(".epub"),
    );
    if (files.length === 0) {
      setError(t("library.onlyEpub"));
      return;
    }
    void importFiles(files);
  };

  const empty = books.data?.length === 0;
  const filtered = Boolean(status || collectionId);
  const statusOption = STATUS_OPTIONS.find((option) => option.value === status);
  const statusLabel = statusOption ? t(statusOption.labelKey) : undefined;

  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: the drop target wraps the whole grid
    <section
      className="page page--library"
      onDragOver={(event) => {
        if (!event.dataTransfer.types.includes("Files")) {
          return;
        }
        event.preventDefault();
        setDragging(true);
      }}
      onDragLeave={onDragLeave}
      onDrop={onDrop}
    >
      <div className="library">
        {error && (
          <p className="status status--error" role="alert">
            {error}
          </p>
        )}

        {pendingCount > 0 && (
          <p className="notice notice--warning library__notice" role="status">
            {t("library.pending", { count: pendingCount })}
          </p>
        )}

        {searching ? (
          <SearchResults
            query={searchTerm}
            hits={search.data ?? []}
            pending={search.isPending}
            failed={search.isError}
          />
        ) : (
          <>
            {books.isPending && !books.data && <p className="status">{t("common.loading")}</p>}
            {books.isError && !books.data && (
              <div className="status status--error">
                <span>{t("library.couldNotReach")}</span>
                <button type="button" className="button" onClick={() => void books.refetch()}>
                  Try Again
                </button>
              </div>
            )}

            {empty && !filtered && (
              <div className="empty">
                <h2 className="empty__title">{t("library.emptyTitle")}</h2>
                <p className="empty__body">{t("library.emptyBody")}</p>
                <div className="empty__actions">
                  <AddBooksButton variant="empty" />
                </div>
              </div>
            )}

            {empty && filtered && collectionId && (
              <div className="empty">
                <h2 className="empty__title">{t("library.collectionEmptyTitle")}</h2>
                <p className="empty__body">{t("library.collectionEmptyBody")}</p>
                <div className="empty__actions">
                  <Link className="button" to="/library">
                    {t("library.browseAll")}
                  </Link>
                </div>
              </div>
            )}

            {empty && filtered && !collectionId && (
              <div className="empty">
                <h2 className="empty__title">
                  {t("library.noStatusTitle", { status: statusLabel })}
                </h2>
                <p className="empty__body">{t("library.noStatusBody")}</p>
                <div className="empty__actions">
                  <Link className="button" to="/library">
                    {t("library.showAll")}
                  </Link>
                </div>
              </div>
            )}

            {books.data && books.data.length > 0 && (
              <div className="shelf">
                {books.data.map((book) => (
                  <BookCard key={book.id} book={book} />
                ))}
              </div>
            )}
          </>
        )}

        {dragging && <div className="library__veil">{t("library.drop")}</div>}
      </div>
    </section>
  );
}
