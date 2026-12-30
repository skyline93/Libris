import type { BookSummary, ReadingStatus } from "../api/client";
import { useCollections, useToggleCollectionBook, useUpdateBook } from "../api/queries";

const STATUS_OPTIONS: { value: ReadingStatus; label: string }[] = [
  { value: "none", label: "None" },
  { value: "want", label: "Want to Read" },
  { value: "reading", label: "Reading" },
  { value: "finished", label: "Finished" },
];

interface BookMenuProps {
  book: BookSummary;
  onDelete: (id: string) => void;
}

/** Per-book actions: reading status, collection membership and removal. */
export function BookMenu({ book, onDelete }: BookMenuProps) {
  const collections = useCollections();
  const updateBook = useUpdateBook();
  const toggleCollection = useToggleCollectionBook();

  return (
    <details className="book__menu">
      <summary className="book__menu-toggle" aria-label={`Manage ${book.title}`}>
        ⋯
      </summary>
      <div className="book__menu-panel">
        <p className="book__menu-label">Reading status</p>
        {STATUS_OPTIONS.map((option) => (
          <button
            key={option.value}
            type="button"
            className={
              option.value === book.status
                ? "book__menu-item book__menu-item--active"
                : "book__menu-item"
            }
            onClick={() => updateBook.mutate({ id: book.id, status: option.value })}
          >
            {option.label}
          </button>
        ))}

        <p className="book__menu-label">Collections</p>
        {collections.data && collections.data.length > 0 ? (
          collections.data.map((collection) => (
            <label key={collection.id} className="book__menu-check">
              <input
                type="checkbox"
                checked={collection.book_ids.includes(book.id)}
                onChange={(event) =>
                  toggleCollection.mutate({
                    collectionId: collection.id,
                    bookId: book.id,
                    member: event.target.checked,
                  })
                }
              />
              <span className="book__menu-check-label">{collection.name}</span>
            </label>
          ))
        ) : (
          <p className="book__menu-empty">No collections yet</p>
        )}

        <button
          type="button"
          className="book__menu-item book__menu-item--danger"
          onClick={() => onDelete(book.id)}
        >
          Remove book
        </button>
      </div>
    </details>
  );
}
