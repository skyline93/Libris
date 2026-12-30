import { Outlet } from "react-router";
import { Sidebar } from "./Sidebar";

export function Shell() {
  return (
    <div className="shell">
      <Sidebar />
      <main className="shell__content">
        <Outlet />
      </main>
    </div>
  );
}
