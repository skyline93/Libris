import { Link } from "react-router";

export function NotesPage() {
  return (
    <section className="page page--notes">
      <div className="empty">
        <p className="empty__title">Notes live with their books</p>
        <p className="empty__body">
          Open a book and use the notes button in the reader to see highlights and bookmarks, or
          export them from the same panel.
        </p>
        <div className="empty__actions">
          <Link className="button" to="/library">
            Browse Library
          </Link>
        </div>
      </div>
    </section>
  );
}
