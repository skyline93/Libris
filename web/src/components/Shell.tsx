import { useEffect, useRef, useState } from "react";
import { Outlet, useLocation } from "react-router";
import { Sidebar } from "./Sidebar";
import { Toolbar } from "./Toolbar";

const MOBILE_QUERY = "(max-width: 900px)";

export function Shell() {
  const location = useLocation();
  const main = useRef<HTMLElement>(null);
  const [sidebarOpen, setSidebarOpen] = useState(() => !window.matchMedia(MOBILE_QUERY).matches);

  // biome-ignore lint/correctness/useExhaustiveDependencies: each navigation resets scroll and closes the mobile drawer
  useEffect(() => {
    main.current?.scrollTo(0, 0);
    if (window.matchMedia(MOBILE_QUERY).matches) {
      setSidebarOpen(false);
    }
  }, [location.key]);

  return (
    <div className={sidebarOpen ? "window window--sidebar-open" : "window"}>
      <Toolbar sidebarOpen={sidebarOpen} onToggleSidebar={() => setSidebarOpen((open) => !open)} />
      <div className="window__body">
        <Sidebar />
        {sidebarOpen && (
          <button
            type="button"
            className="window__scrim"
            aria-label="Close sidebar"
            onClick={() => setSidebarOpen(false)}
          />
        )}
        <main className="main" id="main" ref={main}>
          <Outlet />
        </main>
      </div>
    </div>
  );
}
