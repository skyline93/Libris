import { useRef } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "../components/Icon";
import type { FlatTocItem } from "./toc";
import { usePanelDialog } from "./usePanelDialog";

interface TocDrawerProps {
  items: FlatTocItem[];
  activeHref: string | null;
  onSelect: (href: string) => void;
  onClose: () => void;
}

export function TocDrawer({ items, activeHref, onSelect, onClose }: TocDrawerProps) {
  const { t } = useTranslation();
  const panel = useRef<HTMLDivElement>(null);

  usePanelDialog(panel, onClose, { delay: 150 });

  return (
    <div
      ref={panel}
      className="reader__panel"
      role="dialog"
      aria-modal="true"
      aria-label={t("reader.contents")}
      tabIndex={-1}
    >
      <header className="reader__panel-header">
        <h2 className="reader__panel-title">{t("reader.contents")}</h2>
        <button
          type="button"
          className="icon-button"
          aria-label={t("common.close")}
          onClick={onClose}
        >
          <Icon name="close" size={15} />
        </button>
      </header>

      {items.length === 0 && <p className="reader__panel-empty">{t("reader.contentsEmpty")}</p>}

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
