import { createBrowserRouter } from "react-router";
import { Shell } from "./components/Shell";
import { LibraryPage } from "./library/LibraryPage";
import { NotesPage } from "./notes/NotesPage";
import { SettingsPage } from "./settings/SettingsPage";

export const router = createBrowserRouter([
  {
    path: "/",
    element: <Shell />,
    children: [
      { index: true, element: <LibraryPage /> },
      { path: "library", element: <LibraryPage /> },
      { path: "notes", element: <NotesPage /> },
      { path: "settings", element: <SettingsPage /> },
    ],
  },
]);
