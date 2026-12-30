import { useState } from "react";
import { useBooks, useDeleteBook, useImportBook } from "../api/queries";
import { BookCard } from "./BookCard";
import { ImportButton } from "./ImportButton";

export function LibraryPage() {
  const books = useBooks();
  const importBook = useImportBook();
  const deleteBook = useDeleteBook();
  const [error, setError] = useState<string | null>(null);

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
        <ImportButton onFiles={(files) => void importFiles(files)} busy={importBook.isPending} />
      </header>

      {error && (
        <p className="page__error" role="alert">
          {error}
        </p>
      )}

      {books.isPending && <p className="page__empty">Loading…</p>}
      {books.isError && <p className="page__error">Could not reach the server.</p>}

      {books.data?.length === 0 && (
        <p className="page__empty">No books yet. Import an EPUB to start building your library.</p>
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
    </section>
  );
}
