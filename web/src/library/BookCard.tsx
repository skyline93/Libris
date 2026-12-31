import { Link } from "react-router";
import type { BookSummary } from "../api/client";
import { Icon } from "../components/Icon";
import { useIsPinned } from "../store/pins";
import { BookCover } from "./BookCover";
import { BookMenu } from "./BookMenu";

interface BookCardProps {
  book: BookSummary;
}

export function BookCard({ book }: BookCardProps) {
  const pinned = useIsPinned(book.id);
  return (
    <figure className="book">
      <div className="book__cover-wrap">
        <Link to={`/books/${book.id}`} className="book__cover" aria-label={`Open ${book.title}`}>
          <BookCover book={book} />
        </Link>
        {pinned && (
          <span
            className="book__pin"
            title="Available offline"
            role="img"
            aria-label="Available offline"
          >
            <Icon name="pin" size={11} filled />
          </span>
        )}
        <div className="book__actions">
          <BookMenu book={book} variant="cover" />
        </div>
      </div>
      <figcaption className="book__meta">
        <p className="book__title" title={book.title}>
          {book.title}
        </p>
        <p className="book__author">{book.authors.join(", ") || "Unknown author"}</p>
      </figcaption>
    </figure>
  );
}
