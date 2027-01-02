import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Outlet, useLocation } from "react-router";
import { useBooks } from "../api/queries";
import { pruneBookFiles } from "../store/bookFiles";
import { pruneBookSnapshots } from "../store/bookSnapshots";
import { reconcilePins } from "../store/pins";
import { Sidebar } from "./Sidebar";
import { Toast } from "./Toast";
import { Toolbar } from "./Toolbar";

const MOBILE_QUERY = "(max-width: 900px)";

export function Shell() {
  const { t } = useTranslation();
  const location = useLocation();
  const main = useRef<HTMLElement>(null);
  const [sidebarOpen, setSidebarOpen] = useState(() => !window.matchMedia(MOBILE_QUERY).matches);
  const allBooks = useBooks({});

  // Pins and local copies for books removed on another device are dropped
  // once the library refreshes from the server.
  useEffect(() => {
    if (allBooks.data) {
      const ids = allBooks.data.map((book) => book.id);
      void reconcilePins(ids);
      void pruneBookFiles(ids);
      void pruneBookSnapshots(ids);
    }
  }, [allBooks.data]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: each navigation resets scroll and closes the mobile drawer
  useEffect(() => {
    main.current?.scrollTo(0, 0);
    if (window.matchMedia(MOBILE_QUERY).matches) {
      setSidebarOpen(false);
    }
  }, [location.key]);

  return (
    <>
      <div className={sidebarOpen ? "window window--sidebar-open" : "window"}>
        <Toolbar
          sidebarOpen={sidebarOpen}
          onToggleSidebar={() => setSidebarOpen((open) => !open)}
        />
        <div className="window__body">
          <Sidebar />
          {sidebarOpen && (
            <button
              type="button"
              className="window__scrim"
              aria-label={t("sidebar.close")}
              onClick={() => setSidebarOpen(false)}
            />
          )}
          <main className="main" id="main" ref={main}>
            <Outlet />
          </main>
        </div>
      </div>
      <Toast />
    </>
  );
}
