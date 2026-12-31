import * as Popover from "@radix-ui/react-popover";
import type { CSSProperties } from "react";
import { Link } from "react-router";
import { Icon } from "../components/Icon";
import { AppearanceMenu } from "./AppearanceMenu";
import type { ReaderSettings } from "./settings";

interface ReaderChromeProps {
  bookId: string;
  title: string;
  chapter: string;
  visible: boolean;
  fraction: number;
  percent: number;
  bookmarked: boolean;
  pinned: boolean;
  settings: ReaderSettings;
  appearanceOpen: boolean;
  tocOpen: boolean;
  notesOpen: boolean;
  theme: { bg: string; fg: string; link: string };
  onToggleBookmark: () => void;
  onTogglePin: () => void;
  onToggleToc: () => void;
  onToggleNotes: () => void;
  onGoToFraction: (fraction: number) => void;
  onChangeSettings: (patch: Partial<ReaderSettings>) => void;
  onAppearanceOpenChange: (open: boolean) => void;
}

export function ReaderChrome({
  bookId,
  title,
  chapter,
  visible,
  fraction,
  percent,
  bookmarked,
  pinned,
  settings,
  appearanceOpen,
  tocOpen,
  notesOpen,
  theme,
  onToggleBookmark,
  onTogglePin,
  onToggleToc,
  onToggleNotes,
  onGoToFraction,
  onChangeSettings,
  onAppearanceOpenChange,
}: ReaderChromeProps) {
  const popoverStyle = {
    "--reader-bg": theme.bg,
    "--reader-fg": theme.fg,
    "--reader-accent": theme.link,
    "--reader-hairline": `color-mix(in srgb, ${theme.fg} 14%, transparent)`,
    "--reader-fill": `color-mix(in srgb, ${theme.fg} 9%, transparent)`,
  } as CSSProperties;

  return (
    <>
      <header className={visible ? "reader__bar" : "reader__bar reader__bar--hidden"}>
        <Link
          to={`/books/${bookId}`}
          className="reader__back"
          aria-label="Back to book"
          title="Back to book"
        >
          <Icon name="chevron-left" size={18} />
        </Link>

        <div className="reader__title">
          <p className="reader__book">{title}</p>
          {chapter && <p className="reader__chapter">{chapter}</p>}
        </div>

        <div className="reader__actions">
          <button
            type="button"
            className={pinned ? "reader__icon reader__icon--active" : "reader__icon"}
            aria-label={pinned ? "Remove offline pin" : "Pin for offline reading"}
            aria-pressed={pinned}
            title={pinned ? "Remove offline pin" : "Pin for offline reading"}
            onClick={onTogglePin}
          >
            <Icon name="pin" size={17} filled={pinned} />
          </button>
          <button
            type="button"
            className={bookmarked ? "reader__icon reader__icon--active" : "reader__icon"}
            aria-label={bookmarked ? "Remove bookmark" : "Add bookmark"}
            aria-pressed={bookmarked}
            title={bookmarked ? "Remove bookmark" : "Add bookmark"}
            onClick={onToggleBookmark}
          >
            <Icon name="bookmark" size={17} filled={bookmarked} />
          </button>
          <button
            type="button"
            className={notesOpen ? "reader__icon reader__icon--active" : "reader__icon"}
            aria-label="Notes"
            aria-expanded={notesOpen}
            title="Notes"
            onClick={onToggleNotes}
          >
            <Icon name="note" size={17} />
          </button>
          <button
            type="button"
            className={tocOpen ? "reader__icon reader__icon--active" : "reader__icon"}
            aria-label="Contents"
            aria-expanded={tocOpen}
            title="Contents"
            onClick={onToggleToc}
          >
            <Icon name="toc" size={17} />
          </button>
          <Popover.Root open={appearanceOpen} onOpenChange={onAppearanceOpenChange}>
            <Popover.Trigger asChild>
              <button
                type="button"
                className={
                  appearanceOpen
                    ? "reader__icon reader__aa reader__icon--active"
                    : "reader__icon reader__aa"
                }
                aria-label="Appearance"
                title="Appearance"
              >
                Aa
              </button>
            </Popover.Trigger>
            <Popover.Portal>
              <Popover.Content
                className="ui-popover reader-popover"
                align="end"
                sideOffset={8}
                collisionPadding={12}
                style={popoverStyle}
              >
                <AppearanceMenu settings={settings} onChange={onChangeSettings} />
              </Popover.Content>
            </Popover.Portal>
          </Popover.Root>
        </div>
      </header>

      <footer className={visible ? "reader__footer" : "reader__footer reader__footer--hidden"}>
        {chapter && <span className="reader__chapter-label">{chapter}</span>}
        <input
          className="reader__slider"
          type="range"
          min={0}
          max={1}
          step={0.001}
          value={fraction}
          aria-label="Reading position"
          onChange={(event) => onGoToFraction(Number(event.target.value))}
        />
        <span className="reader__percent">{percent}%</span>
      </footer>

      <div className="reader__progress" style={{ width: `${percent}%` }} aria-hidden="true" />
    </>
  );
}
