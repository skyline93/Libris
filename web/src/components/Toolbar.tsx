import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Link, useLocation, useNavigate, useSearchParams } from "react-router";
import { useBook, useCollections } from "../api/queries";
import { BookMenu } from "../library/BookMenu";
import { Icon } from "./Icon";
import { LibraryActions } from "./LibraryActions";

interface ToolbarProps {
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
}

export function Toolbar({ sidebarOpen, onToggleSidebar }: ToolbarProps) {
  const { t } = useTranslation();
  const location = useLocation();
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const path = location.pathname;
  const bookId = path.match(/^\/books\/([^/]+)$/)?.[1];
  const book = useBook(bookId);
  const collections = useCollections();

  const isLibrary = path === "/" || path === "/library";
  const isDetail = Boolean(bookId);
  const collection = isLibrary
    ? collections.data?.find((item) => item.id === params.get("collection"))
    : undefined;

  let title = t("app.name");
  if (isLibrary) {
    title = collection?.name ?? t("library.title");
  } else if (path === "/reading") {
    title = t("nav.readingNow");
  } else if (path === "/settings") {
    title = t("nav.settings");
  } else if (path === "/notes") {
    title = t("nav.notes");
  } else if (isDetail) {
    title = book.data?.title ?? t("toolbar.book");
  }

  useEffect(() => {
    document.title = title === t("app.name") ? t("app.name") : `${title} — ${t("app.name")}`;
  }, [title, t]);

  return (
    <header className="toolbar">
      <button
        type="button"
        className="icon-button toolbar__toggle"
        aria-label={sidebarOpen ? t("sidebar.hide") : t("sidebar.show")}
        aria-expanded={sidebarOpen}
        aria-controls="app-sidebar"
        title={sidebarOpen ? t("sidebar.hide") : t("sidebar.show")}
        onClick={onToggleSidebar}
      >
        <Icon name="sidebar" size={17} />
      </button>

      {isDetail && (
        <Link
          to="/library"
          className="icon-button toolbar__back"
          aria-label={t("detail.backLibrary")}
          title={t("detail.backLibrary")}
        >
          <Icon name="chevron-left" size={17} />
        </Link>
      )}

      <h1 className="toolbar__title" title={title}>
        {title}
      </h1>

      <div className="toolbar__actions">
        {isLibrary && <LibraryActions />}
        {isDetail && book.data && (
          <BookMenu book={book.data} onDeleted={() => navigate("/library")} />
        )}
      </div>
    </header>
  );
}
