import { NavLink } from "react-router";

const items = [
  { to: "/library", label: "Library" },
  { to: "/notes", label: "Notes" },
  { to: "/settings", label: "Settings" },
];

export function Sidebar() {
  return (
    <nav className="sidebar" aria-label="Main">
      <p className="sidebar__title">Libris</p>
      <ul className="sidebar__list">
        {items.map((item) => (
          <li key={item.to}>
            <NavLink
              to={item.to}
              className={({ isActive }) =>
                isActive ? "sidebar__link sidebar__link--active" : "sidebar__link"
              }
            >
              {item.label}
            </NavLink>
          </li>
        ))}
      </ul>
    </nav>
  );
}
