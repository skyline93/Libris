import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import * as Popover from "@radix-ui/react-popover";
import type { CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { Icon } from "../components/Icon";
import { AppearanceMenu } from "./AppearanceMenu";
import type { ColumnCount, ReaderSettings } from "./settings";
import type { SettingsScope } from "./useReaderSettings";

interface ReaderChromeProps {
  bookId: string;
  backTo?: string | null;
  visible: boolean;
  fraction: number;
  percent: number;
  bookmarked: boolean;
  pinned: boolean;
  settings: ReaderSettings;
  effectiveColumns: ColumnCount;
  canDouble: boolean;
  appearanceOpen: boolean;
  fullscreen: boolean;
  fullscreenSupported: boolean;
  tocOpen: boolean;
  notesOpen: boolean;
  assistantOpen: boolean;
  assistantAvailable: boolean;
  theme: { bg: string; fg: string; link: string };
  onToggleBookmark: () => void;
  onTogglePin: () => void;
  onToggleToc: () => void;
  onToggleNotes: () => void;
  onToggleAssistant: () => void;
  onToggleFullscreen: () => void;
  onPreviousPage: () => void;
  onNextPage: () => void;
  onGoToFraction: (fraction: number) => void;
  onChangeSettings: (patch: Partial<ReaderSettings>) => void;
  onResetSettings: () => void;
  settingsScope: SettingsScope;
  onChangeScope: (scope: SettingsScope) => void;
  onAppearanceOpenChange: (open: boolean) => void;
}

export function ReaderChrome({
  bookId,
  backTo,
  visible,
  fraction,
  percent,
  bookmarked,
  pinned,
  settings,
  effectiveColumns,
  canDouble,
  appearanceOpen,
  fullscreen,
  fullscreenSupported,
  tocOpen,
  notesOpen,
  assistantOpen,
  assistantAvailable,
  theme,
  onToggleBookmark,
  onTogglePin,
  onToggleToc,
  onToggleNotes,
  onToggleAssistant,
  onToggleFullscreen,
  onPreviousPage,
  onNextPage,
  onGoToFraction,
  onChangeSettings,
  onResetSettings,
  settingsScope,
  onChangeScope,
  onAppearanceOpenChange,
}: ReaderChromeProps) {
  const { t } = useTranslation();
  const popoverStyle = {
    "--reader-bg": theme.bg,
    "--reader-fg": theme.fg,
    "--reader-accent": theme.link,
    "--reader-hairline": `color-mix(in srgb, ${theme.fg} 14%, transparent)`,
    "--reader-fill": `color-mix(in srgb, ${theme.fg} 9%, transparent)`,
  } as CSSProperties;

  return (
    <>
      <div
        className={visible ? "reader-chrome" : "reader-chrome reader-chrome--hidden"}
        aria-hidden={!visible}
        inert={!visible}
      >
        <div className="reader__float-top">
          <Link
            to={backTo ?? `/books/${bookId}`}
            className="reader__float-button reader__float-back"
            aria-label={t("reader.back")}
            title={t("reader.back")}
          >
            <Icon name="chevron-left" size={20} />
          </Link>

          <div className="reader__float-actions">
            {fullscreenSupported && (
              <button
                type="button"
                className="reader__float-button"
                aria-label={fullscreen ? t("reader.exitFullscreen") : t("reader.fullscreen")}
                title={fullscreen ? t("reader.exitFullscreen") : t("reader.fullscreen")}
                aria-pressed={fullscreen}
                onClick={onToggleFullscreen}
              >
                <Icon name={fullscreen ? "collapse" : "expand"} size={18} />
              </button>
            )}

            <DropdownMenu.Root>
              <DropdownMenu.Trigger asChild>
                <button
                  type="button"
                  className="reader__float-button"
                  aria-label={t("reader.menu")}
                  title={t("reader.menu")}
                >
                  <Icon name="ellipsis" size={20} />
                </button>
              </DropdownMenu.Trigger>
              <DropdownMenu.Portal>
                <DropdownMenu.Content
                  className="ui-menu reader-menu"
                  align="end"
                  sideOffset={8}
                  collisionPadding={12}
                >
                  {assistantAvailable && (
                    <DropdownMenu.Item className="ui-menu__item" onSelect={onToggleAssistant}>
                      <Icon name="assistant" size={16} />
                      {t("assistant.title")}
                      {assistantOpen && (
                        <span className="reader-menu__state">{t("reader.openState")}</span>
                      )}
                    </DropdownMenu.Item>
                  )}
                  <DropdownMenu.Item className="ui-menu__item" onSelect={onToggleToc}>
                    <Icon name="toc" size={16} />
                    {t("reader.contents")}
                    {tocOpen && <span className="reader-menu__state">{t("reader.openState")}</span>}
                  </DropdownMenu.Item>
                  <DropdownMenu.Item className="ui-menu__item" onSelect={onToggleNotes}>
                    <Icon name="note" size={16} />
                    {t("reader.notes")}
                    {notesOpen && (
                      <span className="reader-menu__state">{t("reader.openState")}</span>
                    )}
                  </DropdownMenu.Item>

                  <DropdownMenu.Separator className="ui-menu__separator" />

                  <DropdownMenu.CheckboxItem
                    className="ui-menu__item"
                    checked={bookmarked}
                    onCheckedChange={onToggleBookmark}
                  >
                    <Icon name="bookmark" size={16} filled={bookmarked} />
                    {bookmarked ? t("reader.removeBookmark") : t("reader.addBookmark")}
                    <DropdownMenu.ItemIndicator className="ui-menu__indicator">
                      <Icon name="check" size={14} />
                    </DropdownMenu.ItemIndicator>
                  </DropdownMenu.CheckboxItem>
                  <DropdownMenu.CheckboxItem
                    className="ui-menu__item"
                    checked={pinned}
                    onCheckedChange={onTogglePin}
                  >
                    <Icon name="pin" size={16} filled={pinned} />
                    {pinned ? t("reader.unpinOffline") : t("reader.pinOffline")}
                    <DropdownMenu.ItemIndicator className="ui-menu__indicator">
                      <Icon name="check" size={14} />
                    </DropdownMenu.ItemIndicator>
                  </DropdownMenu.CheckboxItem>
                </DropdownMenu.Content>
              </DropdownMenu.Portal>
            </DropdownMenu.Root>

            <Popover.Root open={appearanceOpen} onOpenChange={onAppearanceOpenChange}>
              <Popover.Trigger asChild>
                <button
                  type="button"
                  className={
                    appearanceOpen
                      ? "reader__float-button reader__float-aa reader__float-button--active"
                      : "reader__float-button reader__float-aa"
                  }
                  aria-label={t("reader.appearance")}
                  title={t("reader.appearance")}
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
                  <AppearanceMenu
                    settings={settings}
                    effectiveColumns={effectiveColumns}
                    canDouble={canDouble}
                    onChange={onChangeSettings}
                    onReset={onResetSettings}
                    scope={settingsScope}
                    onScopeChange={onChangeScope}
                  />
                </Popover.Content>
              </Popover.Portal>
            </Popover.Root>
          </div>
        </div>

        <button
          type="button"
          className="reader__float-button reader__page-turn reader__page-turn--prev"
          aria-label={t("reader.previousPage")}
          title={t("reader.previousPage")}
          onClick={onPreviousPage}
        >
          <Icon name="chevron-left" size={22} />
        </button>
        <button
          type="button"
          className="reader__float-button reader__page-turn reader__page-turn--next"
          aria-label={t("reader.nextPage")}
          title={t("reader.nextPage")}
          onClick={onNextPage}
        >
          <Icon name="chevron-right" size={22} />
        </button>

        <div className="reader__float-bottom">
          <input
            className="reader__slider"
            type="range"
            min={0}
            max={1}
            step={0.001}
            value={fraction}
            aria-label={t("reader.readingPosition")}
            onChange={(event) => onGoToFraction(Number(event.target.value))}
          />
          <span className="reader__percent" aria-hidden="true">
            {percent}%
          </span>
        </div>
      </div>

      {!visible && (
        <div className="reader__progress" style={{ width: `${percent}%` }} aria-hidden="true" />
      )}
    </>
  );
}
