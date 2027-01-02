import { createBrowserRouter, Navigate, useParams, useSearchParams } from "react-router";
import { AuthGate } from "./auth/AuthGate";
import { LoginPage } from "./auth/LoginPage";
import { BookDetailPage } from "./book/BookDetailPage";
import { Shell } from "./components/Shell";
import { LibraryPage } from "./library/LibraryPage";
import { NotesPage } from "./notes/NotesPage";
import { ReaderPage } from "./reader/ReaderPage";
import { ReadingNowPage } from "./reading/ReadingNowPage";
import { SettingsPage } from "./settings/SettingsPage";

/** Old links used `/book/:id` for the reader; keep them working. */
function LegacyBookRedirect() {
  const { id } = useParams();
  const [params] = useSearchParams();
  if (!id) {
    return <Navigate to="/library" replace />;
  }
  const section = params.get("section");
  const target = section
    ? `/books/${id}/read?section=${encodeURIComponent(section)}`
    : `/books/${id}`;
  return <Navigate to={target} replace />;
}

export const router = createBrowserRouter([
  { path: "/login", element: <LoginPage /> },
  {
    path: "/",
    element: (
      <AuthGate>
        <Shell />
      </AuthGate>
    ),
    children: [
      { index: true, element: <Navigate to="/library" replace /> },
      { path: "library", element: <LibraryPage /> },
      { path: "reading", element: <ReadingNowPage /> },
      { path: "notes", element: <NotesPage /> },
      { path: "settings", element: <SettingsPage /> },
      { path: "books/:id", element: <BookDetailPage /> },
    ],
  },
  { path: "/books/:id/read", element: <ReaderPage /> },
  { path: "/book/:id", element: <LegacyBookRedirect /> },
  { path: "*", element: <Navigate to="/library" replace /> },
]);
