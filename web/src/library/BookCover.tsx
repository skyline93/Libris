import { api, type CoverBook } from "../api/client";

interface BookCoverProps {
  book: CoverBook;
  compact?: boolean;
}

/**
 * A cover image, or a quiet typographic cover when the EPUB has none.
 * The surrounding link or heading carries the accessible name.
 */
export function BookCover({ book, compact = false }: BookCoverProps) {
  if (book.cover_ext) {
    return (
      <img
        className="cover__image"
        src={api.coverUrl(book.id)}
        alt=""
        loading="lazy"
        decoding="async"
      />
    );
  }

  const authors = book.authors.join(", ");

  return (
    <div
      className={compact ? "cover cover--placeholder cover--compact" : "cover cover--placeholder"}
      aria-hidden="true"
    >
      {!compact && <span className="cover__title">{book.title}</span>}
      {!compact && authors.length > 0 && <span className="cover__author">{authors}</span>}
    </div>
  );
}
