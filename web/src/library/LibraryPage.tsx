import { useDeferredValue, useState } from "react";
import { useBooks, useDeleteBook, useImportBook, useSearch } from "../api/queries";
import { SearchResults } from "../search/SearchResults";
import { BookCard } from "./BookCard";
import { ImportButton } from "./ImportButton";

export function LibraryPage() {
  const books = useBooks();
  const importBook = useImportBook();
  const deleteBook = useDeleteBook();
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const searchTerm = useDeferredValue(query.trim());
  const search = useSearch(searchTerm);
  const searching = searchTerm.length > 0;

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
        <h1 className="page__title">Library</h1>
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
              No books yet. Import an EPUB to start building your library.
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
