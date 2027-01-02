import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import type { BookSummary } from "../api/client";
import { Icon } from "../components/Icon";
import { ensureBookFile } from "../store/bookFiles";
import { useIsPinned } from "../store/pins";
import { BookCover } from "./BookCover";
import { BookMenu } from "./BookMenu";

interface BookCardProps {
  book: BookSummary;
}

export function BookCard({ book }: BookCardProps) {
  const { t } = useTranslation();
  const pinned = useIsPinned(book.id);
  return (
    <figure className="book">
      <div className="book__cover-wrap">
        <Link
          to={`/books/${book.id}`}
          className="book__cover"
          aria-label={t("library.openBook", { title: book.title })}
          onPointerEnter={() => void ensureBookFile(book.id)}
          onPointerDown={() => void ensureBookFile(book.id)}
        >
          <BookCover book={book} />
        </Link>
        {pinned && (
          <span
            className="book__pin"
            title={t("library.availableOffline")}
            role="img"
            aria-label={t("library.availableOffline")}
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
        <p className="book__author">{book.authors.join(", ") || t("common.unknownAuthor")}</p>
      </figcaption>
    </figure>
  );
}
