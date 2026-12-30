import { useEffect } from "react";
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

  let title = "Libris";
  if (isLibrary) {
    title = collection?.name ?? "Library";
  } else if (path === "/reading") {
    title = "Reading Now";
  } else if (path === "/settings") {
    title = "Settings";
  } else if (path === "/notes") {
    title = "Notes";
  } else if (isDetail) {
    title = book.data?.title ?? "Book";
  }

  useEffect(() => {
    document.title = title === "Libris" ? "Libris" : `${title} — Libris`;
  }, [title]);

  return (
    <header className="toolbar">
      <button
        type="button"
        className="icon-button toolbar__toggle"
        aria-label={sidebarOpen ? "Hide sidebar" : "Show sidebar"}
        aria-expanded={sidebarOpen}
        aria-controls="app-sidebar"
        title={sidebarOpen ? "Hide sidebar" : "Show sidebar"}
        onClick={onToggleSidebar}
      >
        <Icon name="sidebar" size={17} />
      </button>

      {isDetail && (
        <Link
          to="/library"
          className="icon-button toolbar__back"
          aria-label="Back to Library"
          title="Back to Library"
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
