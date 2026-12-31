import { useTranslation } from "react-i18next";
import { Link } from "react-router";

export function NotesPage() {
  const { t } = useTranslation();
  return (
    <section className="page page--notes">
      <div className="empty">
        <p className="empty__title">{t("notes.emptyTitle")}</p>
        <p className="empty__body">{t("notes.emptyBody")}</p>
        <div className="empty__actions">
          <Link className="button" to="/library">
            {t("notes.browse")}
          </Link>
        </div>
      </div>
    </section>
  );
}
