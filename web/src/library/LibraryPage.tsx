import { useDeferredValue, useState } from "react";
import { useSearchParams } from "react-router";
import type { BookSort, ReadingStatus } from "../api/client";
import {
  useBooks,
  useCollections,
  useDeleteBook,
  useDeleteCollection,
  useImportBook,
  useRenameCollection,
  useSearch,
} from "../api/queries";
import { SearchResults } from "../search/SearchResults";
import { BookCard } from "./BookCard";
import { ImportButton } from "./ImportButton";

const STATUS_FILTERS: { value: ReadingStatus | null; label: string }[] = [
  { value: null, label: "All" },
  { value: "want", label: "Want to Read" },
  { value: "reading", label: "Reading" },
  { value: "finished", label: "Finished" },
];

const SORT_OPTIONS: { value: BookSort; label: string }[] = [
  { value: "recent", label: "Recently Read" },
  { value: "title", label: "Title" },
  { value: "author", label: "Author" },
  { value: "added", label: "Date Added" },
];

function parseStatus(value: string | null): ReadingStatus | undefined {
  switch (value) {
    case "none":
    case "want":
    case "reading":
    case "finished":
      return value;
    default:
      return undefined;
  }
}

function parseSort(value: string | null): BookSort {
  return SORT_OPTIONS.some((option) => option.value === value) ? (value as BookSort) : "recent";
}

export function LibraryPage() {
  const [params, setParams] = useSearchParams();
  const status = parseStatus(params.get("status"));
  const sort = parseSort(params.get("sort"));
  const collectionId = params.get("collection");
  const books = useBooks({ sort, status, collection: collectionId ?? undefined });
  const collections = useCollections();
  const importBook = useImportBook();
  const deleteBook = useDeleteBook();
  const renameCollection = useRenameCollection();
  const deleteCollection = useDeleteCollection();
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const searchTerm = useDeferredValue(query.trim());
  const search = useSearch(searchTerm);
  const searching = searchTerm.length > 0;

  const collection = collections.data?.find((item) => item.id === collectionId);
  const filtersActive = Boolean(status) || Boolean(collectionId);

  const setFilter = (key: string, value: string | null) => {
    const next = new URLSearchParams(params);
    if (value) {
      next.set(key, value);
    } else {
      next.delete(key);
    }
    setParams(next, { replace: true });
  };

  const importFiles = async (files: File[]) => {
    setError(null);
    for (const file of files) {
      try {
        await importBook.mutateAsync(file);
      } catch (cause) {
        setError(cause instanceof Error ? cause.message : "Import failed");
        break;
      }
    }
  };

  const renameActiveCollection = () => {
    if (!collection) {
      return;
    }
    const name = window.prompt("Rename collection", collection.name)?.trim();
    if (name && name !== collection.name) {
      renameCollection.mutate({ id: collection.id, name });
    }
  };

  const deleteActiveCollection = () => {
    if (!collection) {
      return;
    }
    if (
      !window.confirm(`Delete the collection “${collection.name}”? The books stay in the library.`)
    ) {
      return;
    }
    deleteCollection.mutate(collection.id, {
      onSuccess: () => setParams(new URLSearchParams(), { replace: true }),
    });
  };

  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: the drop target wraps the whole grid
    <section
      className="page"
      onDragOver={(event) => event.preventDefault()}
      onDrop={(event) => {
        event.preventDefault();
        const files = Array.from(event.dataTransfer.files).filter((file) =>
          file.name.toLowerCase().endsWith(".epub"),
        );
        if (files.length > 0) {
          void importFiles(files);
        }
      }}
    >
      <header className="page__header">
        <div className="library__heading">
          <h1 className="page__title">{collection?.name ?? "Library"}</h1>
        </div>
        <div className="page__actions">
          <input
            className="search-field"
            type="search"
            value={query}
            placeholder="Search all books"
            aria-label="Search all books"
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape") {
                setQuery("");
              }
            }}
          />
          <ImportButton onFiles={(files) => void importFiles(files)} busy={importBook.isPending} />
        </div>
      </header>

      <div className="library__toolbar">
        <fieldset className="segmented">
          <legend className="visually-hidden">Filter by reading status</legend>
          {STATUS_FILTERS.map((filter) => (
            <button
              key={filter.label}
              type="button"
              className={
                status === (filter.value ?? undefined)
                  ? "segmented__item segmented__item--active"
                  : "segmented__item"
              }
              aria-pressed={status === (filter.value ?? undefined)}
              onClick={() => setFilter("status", filter.value)}
            >
              {filter.label}
            </button>
          ))}
        </fieldset>
        <label className="library__sort">
          <span>Sort</span>
          <select
            value={sort}
            onChange={(event) =>
              setFilter("sort", event.target.value === "recent" ? null : event.target.value)
            }
          >
            {SORT_OPTIONS.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
        </label>
        {collection && (
          <div className="library__collection-actions">
            <button type="button" className="button" onClick={renameActiveCollection}>
              Rename
            </button>
            <button type="button" className="button" onClick={deleteActiveCollection}>
              Delete
            </button>
          </div>
        )}
      </div>

      {error && (
        <p className="page__error" role="alert">
          {error}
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
          {books.isPending && <p className="page__empty">Loading…</p>}
          {books.isError && <p className="page__error">Could not reach the server.</p>}

          {books.data?.length === 0 && (
            <p className="page__empty">
              {filtersActive
                ? "No books match these filters."
                : "No books yet. Import an EPUB to start building your library."}
            </p>
          )}

          {books.data && books.data.length > 0 && (
            <div className="grid">
              {books.data.map((book) => (
                <BookCard
                  key={book.id}
                  book={book}
                  onDelete={(id) => {
                    if (window.confirm("Remove this book from the library?")) {
                      void deleteBook.mutateAsync(id);
                    }
                  }}
                />
              ))}
            </div>
          )}
        </>
      )}
    </section>
  );
}
