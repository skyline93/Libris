import { Link, useLocation, useSearchParams } from "react-router";
import { useCollections, useCreateCollection } from "../api/queries";

const items = [
  { to: "/library", label: "Library" },
  { to: "/notes", label: "Notes" },
  { to: "/settings", label: "Settings" },
];

export function Sidebar() {
  const collections = useCollections();
  const createCollection = useCreateCollection();
  const location = useLocation();
  const [params] = useSearchParams();
  const activeCollection = params.get("collection");
  const inLibrary = location.pathname === "/" || location.pathname === "/library";

  const isActive = (to: string) =>
    to === "/library" ? inLibrary && !activeCollection : location.pathname.startsWith(to);

  const newCollection = () => {
    const name = window.prompt("Name for the new collection");
    if (name?.trim()) {
      createCollection.mutate(name.trim());
    }
  };

  return (
    <nav className="sidebar" aria-label="Main">
      <p className="sidebar__title">Libris</p>
      <ul className="sidebar__list">
        {items.map((item) => (
          <li key={item.to}>
            <Link
              to={item.to}
              className={
                isActive(item.to) ? "sidebar__link sidebar__link--active" : "sidebar__link"
              }
              aria-current={isActive(item.to) ? "page" : undefined}
            >
              {item.label}
            </Link>
          </li>
        ))}
      </ul>

      <p className="sidebar__title sidebar__title--section">Collections</p>
      <ul className="sidebar__list">
        {collections.data?.map((collection) => {
          const active = activeCollection === collection.id;
          return (
            <li key={collection.id}>
              <Link
                to={`/library?collection=${encodeURIComponent(collection.id)}`}
                className={active ? "sidebar__link sidebar__link--active" : "sidebar__link"}
                aria-current={active ? "page" : undefined}
              >
                <span className="sidebar__name">{collection.name}</span>
                <span className="sidebar__count">{collection.book_ids.length}</span>
              </Link>
            </li>
          );
        })}
        {collections.data?.length === 0 && <li className="sidebar__hint">No collections yet</li>}
      </ul>
      <button
        type="button"
        className="sidebar__add"
        onClick={newCollection}
        disabled={createCollection.isPending}
      >
        New Collection
      </button>
    </nav>
  );
}
