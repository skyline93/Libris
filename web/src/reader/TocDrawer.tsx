import type { FlatTocItem } from "./toc";

interface TocDrawerProps {
  items: FlatTocItem[];
  activeHref: string | null;
  onSelect: (href: string) => void;
  onClose: () => void;
}

export function TocDrawer({ items, activeHref, onSelect, onClose }: TocDrawerProps) {
  return (
    <div className="panel panel--left" role="dialog" aria-label="Table of contents">
      <header className="panel__header">
        <h2 className="panel__title">Contents</h2>
        <button type="button" className="icon-button" aria-label="Close" onClick={onClose}>
          ×
        </button>
      </header>
      {items.length === 0 && <p className="panel__empty">This book has no table of contents.</p>}
      <ol className="toc">
        {items.map((item) => (
          <li key={`${item.href}-${item.label}`} style={{ paddingLeft: item.depth * 14 }}>
            <button
              type="button"
              className={item.href === activeHref ? "toc__item toc__item--active" : "toc__item"}
              onClick={() => onSelect(item.href)}
            >
              {item.label}
            </button>
          </li>
        ))}
      </ol>
    </div>
  );
}
