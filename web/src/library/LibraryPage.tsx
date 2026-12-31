import type { DragEvent } from "react";
import { useDeferredValue, useState } from "react";
import { Link, useSearchParams } from "react-router";
import { useBooks, useImportBook, useSearch } from "../api/queries";
import { parseSort, parseStatus, STATUS_OPTIONS } from "../lib/library";
import { SearchResults } from "../search/SearchResults";
import { useOutbox } from "../store/outbox";
import { AddBooksButton } from "./AddBooksButton";
import { BookCard } from "./BookCard";

function importError(cause: unknown): string {
  return cause instanceof Error && cause.message
    ? cause.message
    : "The file may be damaged or not an EPUB.";
}

export function LibraryPage() {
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
        setError(`Couldn’t import “${file.name}”. ${importError(cause)}`);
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
      setError("Only EPUB files can be imported.");
      return;
    }
    void importFiles(files);
  };

  const empty = books.data?.length === 0;
  const filtered = Boolean(status || collectionId);
  const statusLabel = STATUS_OPTIONS.find((option) => option.value === status)?.label;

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
            {pendingCount === 1
              ? "1 change is waiting to sync. Clearing this browser’s data would lose it."
              : `${pendingCount} changes are waiting to sync. Clearing this browser’s data would lose them.`}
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
            {books.isPending && !books.data && <p className="status">Loading…</p>}
            {books.isError && !books.data && (
              <div className="status status--error">
                <span>Could not reach the server.</span>
                <button type="button" className="button" onClick={() => void books.refetch()}>
                  Try Again
                </button>
              </div>
            )}

            {empty && !filtered && (
              <div className="empty">
                <h2 className="empty__title">Your library is empty</h2>
                <p className="empty__body">Add EPUB files, or drop them here.</p>
                <div className="empty__actions">
                  <AddBooksButton variant="empty" />
                </div>
              </div>
            )}

            {empty && filtered && collectionId && (
              <div className="empty">
                <h2 className="empty__title">This collection is empty</h2>
                <p className="empty__body">
                  Open a book’s menu in All Books and tick this collection to add it.
                </p>
                <div className="empty__actions">
                  <Link className="button" to="/library">
                    Browse All Books
                  </Link>
                </div>
              </div>
            )}

            {empty && filtered && !collectionId && (
              <div className="empty">
                <h2 className="empty__title">No books in “{statusLabel}”</h2>
                <p className="empty__body">Change the filter to see the rest of your library.</p>
                <div className="empty__actions">
                  <Link className="button" to="/library">
                    Show All Books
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

        {dragging && <div className="library__veil">Drop to import</div>}
      </div>
    </section>
  );
}
