import { Link } from "react-router";
import { useBooks, useProgress } from "../api/queries";
import { openedLabel } from "../lib/format";
import { BookCard } from "../library/BookCard";
import { BookCover } from "../library/BookCover";
import { BookMenu } from "../library/BookMenu";
import { GoalCard } from "./GoalCard";

export function ReadingNowPage() {
  const reading = useBooks({ status: "reading", sort: "recent" });
  const want = useBooks({ status: "want", sort: "recent" });
  const current = reading.data?.[0];
  const progress = useProgress(current?.id);
  const percent = Math.round((progress.data?.fraction ?? 0) * 100);
  const started = Boolean(progress.data && progress.data.fraction > 0);

  return (
    <section className="page page--reading">
      <div className="reading__top">
        <div>
          {reading.isPending && !reading.data && <p className="status">Loading…</p>}
          {reading.isError && !reading.data && (
            <div className="status status--error">
              <span>Could not load your reading list.</span>
              <button type="button" className="button" onClick={() => void reading.refetch()}>
                Try Again
              </button>
            </div>
          )}

          {reading.data && !current && (
            <div className="reading__empty">
              <p className="empty__title">Nothing in progress</p>
              <p className="empty__body">Books you open appear here.</p>
              <Link className="button" to="/library">
                Browse Library
              </Link>
            </div>
          )}

          {current && (
            <article className="current">
              <Link
                to={`/books/${current.id}`}
                className="current__cover"
                aria-label={`Open ${current.title}`}
              >
                <BookCover book={current} />
              </Link>
              <div className="current__body">
                <h2 className="current__title">
                  <Link to={`/books/${current.id}`}>{current.title}</Link>
                </h2>
                <p className="current__author">{current.authors.join(", ") || "Unknown author"}</p>

                <div className="current__progress">
                  <div className="current__bar">
                    <span style={{ width: `${percent}%` }} />
                  </div>
                  <p className="current__percent">{percent}% read</p>
                </div>

                <p className="current__meta">{openedLabel(current.last_opened_at)}</p>

                <div className="current__actions">
                  <Link className="button button--primary" to={`/books/${current.id}/read`}>
                    {progress.isPending || started ? "Continue Reading" : "Start Reading"}
                  </Link>
                  <BookMenu book={current} />
                </div>
              </div>
            </article>
          )}
        </div>

        <GoalCard />
      </div>

      {want.data && want.data.length > 0 && (
        <section className="reading__shelf">
          <h2 className="section-title">Want to Read</h2>
          <div className="shelf shelf--row">
            {want.data.map((book) => (
              <BookCard key={book.id} book={book} />
            ))}
          </div>
        </section>
      )}
    </section>
  );
}
