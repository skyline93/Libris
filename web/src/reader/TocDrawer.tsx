import { Icon } from "../components/Icon";
import type { FlatTocItem } from "./toc";

interface TocDrawerProps {
  items: FlatTocItem[];
  activeHref: string | null;
  onSelect: (href: string) => void;
  onClose: () => void;
}

export function TocDrawer({ items, activeHref, onSelect, onClose }: TocDrawerProps) {
  return (
    <div className="reader__panel" role="dialog" aria-label="Contents">
      <header className="reader__panel-header">
        <h2 className="reader__panel-title">Contents</h2>
        <button type="button" className="icon-button" aria-label="Close" onClick={onClose}>
          <Icon name="close" size={15} />
        </button>
      </header>

      {items.length === 0 && (
        <p className="reader__panel-empty">This book has no table of contents.</p>
      )}

      <ol>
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
