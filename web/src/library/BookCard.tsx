import { Link } from "react-router";
import { api, type BookSummary } from "../api/client";

interface BookCardProps {
  book: BookSummary;
  onDelete: (id: string) => void;
}

export function BookCard({ book, onDelete }: BookCardProps) {
  return (
    <figure className="book">
      <div className="book__cover">
        <Link to={`/book/${book.id}`} className="book__link" aria-label={`Read ${book.title}`}>
          {book.cover_ext ? (
            <img
              className="book__image"
              src={api.coverUrl(book.id)}
              alt=""
              loading="lazy"
              decoding="async"
            />
          ) : (
            <div className="book__cover--empty" aria-hidden="true">
              <span>{book.title.slice(0, 1)}</span>
            </div>
          )}
        </Link>
        <button
          type="button"
          className="book__remove"
          aria-label={`Remove ${book.title}`}
          onClick={() => onDelete(book.id)}
        >
          ×
        </button>
      </div>
      <figcaption>
        <p className="book__title" title={book.title}>
          {book.title}
        </p>
        <p className="book__author">{book.authors.join(", ") || "Unknown author"}</p>
      </figcaption>
    </figure>
  );
}
