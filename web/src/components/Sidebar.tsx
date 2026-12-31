import { useTranslation } from "react-i18next";
import { Link, useLocation, useSearchParams } from "react-router";
import { libraryHref } from "../lib/library";
import { CollectionList } from "./CollectionList";
import { Icon } from "./Icon";
import { OfflineStatus } from "./OfflineStatus";

function linkClass(active: boolean, extra = "") {
  const base = active ? "sidebar__link sidebar__link--active" : "sidebar__link";
  return extra ? `${base} ${extra}` : base;
}

export function Sidebar() {
  const { t } = useTranslation();
  const location = useLocation();
  const [params] = useSearchParams();
  const path = location.pathname;
  const status = params.get("status");
  const collection = params.get("collection");
  const sort = params.get("sort");
  const inLibrary = path === "/" || path === "/library";
  const base = new URLSearchParams(sort ? { sort } : undefined);

  const allHref = libraryHref(base, { status: null, collection: null, q: null });
  const wantHref = libraryHref(base, { status: "want", collection: null, q: null });
  const finishedHref = libraryHref(base, { status: "finished", collection: null, q: null });

  return (
    <aside className="sidebar" id="app-sidebar">
      <nav className="sidebar__nav" aria-label={t("nav.librarySection")}>
        <ul className="sidebar__list">
          <li>
            <Link
              to="/reading"
              className={linkClass(path === "/reading")}
              aria-current={path === "/reading" ? "page" : undefined}
            >
              <Icon name="reading" className="sidebar__icon" />
              <span className="sidebar__label">{t("nav.readingNow")}</span>
            </Link>
          </li>
        </ul>

        <p className="sidebar__section">{t("nav.librarySection")}</p>
        <ul className="sidebar__list">
          <li>
            <Link
              to={allHref}
              className={linkClass(inLibrary && !status && !collection)}
              aria-current={inLibrary && !status && !collection ? "page" : undefined}
            >
              <Icon name="books" className="sidebar__icon" />
              <span className="sidebar__label">{t("nav.allBooks")}</span>
            </Link>
          </li>
          <li>
            <Link
              to={wantHref}
              className={linkClass(
                inLibrary && status === "want" && !collection,
                "sidebar__link--sub",
              )}
              aria-current={inLibrary && status === "want" && !collection ? "page" : undefined}
            >
              <span className="sidebar__label">{t("nav.wantToRead")}</span>
            </Link>
          </li>
          <li>
            <Link
              to={finishedHref}
              className={linkClass(
                inLibrary && status === "finished" && !collection,
                "sidebar__link--sub",
              )}
              aria-current={inLibrary && status === "finished" && !collection ? "page" : undefined}
            >
              <span className="sidebar__label">{t("nav.finished")}</span>
            </Link>
          </li>
        </ul>

        <CollectionList />
      </nav>

      <div className="sidebar__footer">
        <OfflineStatus />
        <Link
          to="/settings"
          className={linkClass(path === "/settings")}
          aria-current={path === "/settings" ? "page" : undefined}
        >
          <Icon name="gear" className="sidebar__icon" />
          <span className="sidebar__label">{t("nav.settings")}</span>
        </Link>
      </div>
    </aside>
  );
}
