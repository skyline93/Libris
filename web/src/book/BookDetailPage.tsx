import { useTranslation } from "react-i18next";
import { Link, useParams } from "react-router";
import { useBook, useProgress } from "../api/queries";
import { PinToggle } from "../components/PinToggle";
import { formatBytes, formatDate, formatPublished, languageName } from "../lib/format";
import { BookCover } from "../library/BookCover";
import { ensureBookFile } from "../store/bookFiles";

export function BookDetailPage() {
  const { t } = useTranslation();
  const { id } = useParams();
  const book = useBook(id);
  const progress = useProgress(id);

  if (book.isPending && !book.data) {
    return (
      <section className="page page--detail">
        <p className="status">{t("common.loading")}</p>
      </section>
    );
  }

  if (!book.data) {
    return (
      <section className="page page--detail">
        <div className="status status--error">
          <span>{t("detail.couldNotOpen")}</span>
          <Link className="button" to="/library">
            {t("detail.backLibrary")}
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
          <p className="detail__author">{data.authors.join(", ") || t("common.unknownAuthor")}</p>

          {progress.data && (
            <div className="detail__progress">
              <div className="detail__bar">
                <span style={{ width: `${percent}%` }} />
              </div>
              <p className="detail__percent">{t("detail.percent", { percent })}</p>
            </div>
          )}

          <div className="detail__actions">
            <Link
              className="button button--primary"
              to={`/books/${data.id}/read`}
              onPointerEnter={() => void ensureBookFile(data.id)}
              onPointerDown={() => void ensureBookFile(data.id)}
            >
              {started ? t("detail.continue") : t("detail.read")}
            </Link>
            <PinToggle book={data} />
          </div>

          <dl className="detail__meta">
            {data.publisher && (
              <>
                <dt>{t("detail.publisher")}</dt>
                <dd>{data.publisher}</dd>
              </>
            )}
            {data.published_at && (
              <>
                <dt>{t("detail.published")}</dt>
                <dd>{formatPublished(data.published_at)}</dd>
              </>
            )}
            {data.language && (
              <>
                <dt>{t("detail.language")}</dt>
                <dd>{languageName(data.language)}</dd>
              </>
            )}
            <dt>{t("detail.added")}</dt>
            <dd>{formatDate(data.added_at)}</dd>
            <dt>{t("detail.format")}</dt>
            <dd>{data.format.toUpperCase()}</dd>
            <dt>{t("detail.size")}</dt>
            <dd>{formatBytes(data.file_size)}</dd>
            <dt>{t("detail.chapters")}</dt>
            <dd>{data.section_count}</dd>
          </dl>

          {data.description && <p className="detail__description">{data.description}</p>}
        </div>
      </div>
    </section>
  );
}
