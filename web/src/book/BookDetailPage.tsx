import { Link, useParams } from "react-router";
import { useBook, useProgress } from "../api/queries";
import { PinToggle } from "../components/PinToggle";
import { formatBytes, formatDate, formatPublished, languageName } from "../lib/format";
import { BookCover } from "../library/BookCover";

export function BookDetailPage() {
  const { id } = useParams();
  const book = useBook(id);
  const progress = useProgress(id);

  if (book.isPending && !book.data) {
    return (
      <section className="page page--detail">
        <p className="status">Loading…</p>
      </section>
    );
  }

  if (!book.data) {
    return (
      <section className="page page--detail">
        <div className="status status--error">
          <span>Could not open this book.</span>
          <Link className="button" to="/library">
            Back to Library
          </Link>
        </div>
      </section>
    );
  }

  const data = book.data;
  const percent = Math.round((progress.data?.fraction ?? 0) * 100);
  const started = Boolean(progress.data && progress.data.fraction > 0);

  return (
    <section className="page page--detail">
      <div className="detail">
        <div className="detail__cover">
          <BookCover book={data} />
        </div>

        <div className="detail__body">
          <p className="detail__title">{data.title}</p>
          <p className="detail__author">{data.authors.join(", ") || "Unknown author"}</p>

          {progress.data && (
            <div className="detail__progress">
              <div className="detail__bar">
                <span style={{ width: `${percent}%` }} />
              </div>
              <p className="detail__percent">{percent}% read</p>
            </div>
          )}

          <div className="detail__actions">
            <Link className="button button--primary" to={`/books/${data.id}/read`}>
              {started ? "Continue Reading" : "Read"}
            </Link>
            <PinToggle book={data} />
          </div>

          <dl className="detail__meta">
            {data.publisher && (
              <>
                <dt>Publisher</dt>
                <dd>{data.publisher}</dd>
              </>
            )}
            {data.published_at && (
              <>
                <dt>Published</dt>
                <dd>{formatPublished(data.published_at)}</dd>
              </>
            )}
            {data.language && (
              <>
                <dt>Language</dt>
                <dd>{languageName(data.language)}</dd>
              </>
            )}
            <dt>Added</dt>
            <dd>{formatDate(data.added_at)}</dd>
            <dt>Format</dt>
            <dd>{data.format.toUpperCase()}</dd>
            <dt>Size</dt>
            <dd>{formatBytes(data.file_size)}</dd>
            <dt>Chapters</dt>
            <dd>{data.section_count}</dd>
          </dl>

          {data.description && <p className="detail__description">{data.description}</p>}
        </div>
      </div>
    </section>
  );
}
