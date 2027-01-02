import { useQuery } from "@tanstack/react-query";
import type { CSSProperties } from "react";
import { useCallback, useEffect, useState, useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";
import { Link, useParams, useSearchParams } from "react-router";
import { api, type HighlightColor } from "../api/client";
import { useClientConfig } from "../api/queries";
import { AssistantDrawer, type DrawerSelection } from "../assistant/AssistantDrawer";
import { errorText } from "../i18n/errors";
import { nextTimestamp } from "../store/clock";
import { deleteAnnotation, saveAnnotation } from "../store/mutations";
import { pushNotice } from "../store/notices";
import { pinBook, unpinBook, useIsPinned } from "../store/pins";
import { AnnotationPopover } from "./AnnotationPopover";
import { buildAnnotation, buildBookmark } from "./annotations";
import { NotesDrawer } from "./NotesDrawer";
import { ReaderChrome } from "./ReaderChrome";
import { ReaderController } from "./ReaderController";
import { ReaderView } from "./ReaderView";
import { useOpeningTarget, useReaderColumns, useThemeColor } from "./reader-hooks";
import { SelectionPopover } from "./SelectionPopover";
import { marginInset, themeColors } from "./settings";
import { TocDrawer } from "./TocDrawer";
import { useChromeIdle } from "./useChromeIdle";
import { useFullscreen } from "./useFullscreen";
import { useProgressSaver } from "./useProgressSaver";
import { useReaderKeys } from "./useReaderKeys";
import { useReaderSettings } from "./useReaderSettings";

export function ReaderPage() {
  const { t } = useTranslation();
  const { id = "" } = useParams();
  const [params] = useSearchParams();
  // A search result opens the book at its chapter instead of the saved position.
  const section = params.get("section");
  const matchText = params.get("match");
  const from = params.get("from");
  const backTo = from?.startsWith("/library") ? from : null;
  const book = useQuery({ queryKey: ["book", id], queryFn: () => api.book(id) });
  const clientConfig = useClientConfig();
  const progress = useQuery({ queryKey: ["progress", id], queryFn: () => api.progress(id) });
  const annotationsQuery = useQuery({
    queryKey: ["annotations", id],
    queryFn: () => api.annotations(id),
  });
  const file = useQuery({
    queryKey: ["file", id],
    queryFn: async () => {
      let response: Response;
      try {
        response = await fetch(api.fileUrl(id));
      } catch {
        throw new Error(t("reader.offlineUnavailable"));
      }
      if (!response.ok) {
        if (response.status === 503 || response.headers.get("X-Libris-Offline") === "1") {
          throw new Error(t("reader.offlineUnavailableLong"));
        }
        throw new Error(t("reader.fileUnavailable"));
      }
      const blob = await response.blob();
      // foliate-js inspects the file name to tell formats apart.
      return new File([blob], `${id}.epub`, { type: "application/epub+zip" });
    },
    retry: false,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 30 * 60 * 1000,
  });

  const { settings, patchSettings, resetSettings, scope, setScope } = useReaderSettings(
    id,
    book.data?.reader_overrides,
  );
  const theme = themeColors(settings.theme);
  useThemeColor(theme.bg);
  const { effectiveColumns, canDouble } = useReaderColumns(settings);
  const initialTarget = useOpeningTarget(section, progress);
  const [controller] = useState(() => new ReaderController());
  const snapshot = useSyncExternalStore(
    controller.subscribe,
    controller.getSnapshot,
    controller.getSnapshot,
  );
  const { location, selection, toc, error, activeAnnotation } = snapshot;

  const [showToc, setShowToc] = useState(false);
  const [showNotes, setShowNotes] = useState(false);
  const [showAssistant, setShowAssistant] = useState(false);
  const [askSelection, setAskSelection] = useState<DrawerSelection | null>(null);
  const [appearanceOpen, setAppearanceOpen] = useState(false);
  const fullscreen = useFullscreen();
  const saver = useProgressSaver(id);
  const pinned = useIsPinned(id);
  const recordProgress = saver.record;

  useEffect(() => {
    document.title = `${book.data?.title ?? t("reader.loadingTitle")} — ${t("app.name")}`;
  }, [book.data?.title, t]);

  // Only meaningful location changes reach this effect; the controller coalesces
  // engine relocations and ignores reflows that do not change the position.
  useEffect(() => {
    if (!location.cfi || !Number.isFinite(location.fraction)) {
      return;
    }
    recordProgress({
      cfi: location.cfi,
      fraction: location.fraction,
      tocItem: location.href ? { href: location.href, label: location.label } : undefined,
    });
  }, [location, recordProgress]);

  const annotations = annotationsQuery.data ?? [];
  const bookmarkHere = location.cfi
    ? annotations.find((item) => item.kind === "bookmark" && item.cfi === location.cfi)
    : undefined;

  const createHighlight = (color: HighlightColor, note: string | null) => {
    if (!selection) {
      return;
    }
    void saveAnnotation(buildAnnotation(id, color, selection, note, nextTimestamp()));
    controller.clearSelection();
  };

  const toggleBookmark = () => {
    if (!location.cfi) {
      return;
    }
    if (bookmarkHere) {
      void deleteAnnotation(bookmarkHere);
      return;
    }
    void saveAnnotation(
      buildBookmark(
        id,
        location.cfi,
        location.label,
        location.href,
        location.fraction,
        nextTimestamp(),
      ),
    );
  };

  const exportAnnotations = (format: "markdown" | "json") => {
    window.open(api.exportUrl(id, format), "_blank", "noopener");
  };

  const togglePin = async () => {
    try {
      if (pinned) {
        await unpinBook(id);
      } else if (book.data) {
        await pinBook(book.data);
      }
    } catch (cause) {
      pushNotice(cause instanceof Error ? errorText(cause, t) : t("reader.pinFailed"));
    }
  };

  const closeOverlays = useCallback(() => {
    setShowToc(false);
    setShowNotes(false);
    setAppearanceOpen(false);
    controller.clearSelection();
    controller.dismissAnnotation();
  }, [controller]);

  useReaderKeys(controller, closeOverlays);

  const overlayOpen =
    showToc ||
    showNotes ||
    showAssistant ||
    appearanceOpen ||
    selection !== null ||
    activeAnnotation !== null;
  const {
    visible: chromeVisible,
    toggle: toggleChrome,
    hide: hideChrome,
  } = useChromeIdle(overlayOpen);

  useEffect(() => {
    controller.setChromeHandlers({ onToggleChrome: toggleChrome, onPageTurned: hideChrome });
    return () => controller.setChromeHandlers(null);
  }, [controller, toggleChrome, hideChrome]);

  const ready =
    !book.isPending && !progress.isPending && !file.isPending && initialTarget !== undefined;

  const percent = Math.round(location.fraction * 100);
  const fileError = file.error instanceof Error ? file.error.message : null;

  if ((book.isError && !book.data) || file.isError) {
    return (
      <div className="reader reader--message">
        <p>{fileError ?? t("reader.couldNotOpen")}</p>
        <Link className="button" to={`/books/${id}`}>
          {t("reader.backToBook")}
        </Link>
      </div>
    );
  }

  return (
    <div
      className="reader"
      style={
        {
          "--reader-bg": theme.bg,
          "--reader-fg": theme.fg,
          "--reader-accent": theme.link,
          "--reader-margin": `${marginInset(settings.margins)}px`,
          background: theme.bg,
          color: theme.fg,
        } as CSSProperties
      }
    >
      <ReaderChrome
        bookId={id}
        backTo={backTo}
        visible={chromeVisible}
        fraction={location.fraction}
        percent={percent}
        bookmarked={Boolean(bookmarkHere)}
        pinned={pinned}
        settings={settings}
        effectiveColumns={effectiveColumns}
        canDouble={canDouble}
        appearanceOpen={appearanceOpen}
        fullscreen={fullscreen.active}
        fullscreenSupported={fullscreen.supported}
        tocOpen={showToc}
        notesOpen={showNotes}
        assistantOpen={showAssistant}
        assistantAvailable={Boolean(clientConfig.data?.features.ai)}
        theme={theme}
        onToggleBookmark={toggleBookmark}
        onTogglePin={() => void togglePin()}
        onToggleAssistant={() => {
          setShowAssistant((open) => !open);
          setShowToc(false);
          setShowNotes(false);
          setAppearanceOpen(false);
        }}
        onToggleToc={() => {
          setShowToc((open) => !open);
          setShowNotes(false);
          setShowAssistant(false);
          setAppearanceOpen(false);
        }}
        onToggleNotes={() => {
          setShowNotes((open) => !open);
          setShowToc(false);
          setShowAssistant(false);
          setAppearanceOpen(false);
        }}
        onToggleFullscreen={fullscreen.toggle}
        onPreviousPage={() => void controller.prev()}
        onNextPage={() => void controller.next()}
        onGoToFraction={(value) => void controller.goToFraction(value)}
        onChangeSettings={patchSettings}
        onResetSettings={resetSettings}
        settingsScope={scope}
        onChangeScope={setScope}
        onAppearanceOpenChange={(open) => {
          setAppearanceOpen(open);
          if (open) {
            setShowToc(false);
            setShowNotes(false);
            setShowAssistant(false);
          }
        }}
      />

      {error && (
        <p className="reader__error" role="alert">
          {error}
        </p>
      )}

      <main className="reader__content">
        {ready && file.data && (
          <ReaderView
            controller={controller}
            blob={file.data}
            initialTarget={initialTarget ?? null}
            settings={settings}
            annotations={annotations}
            matchText={matchText}
          />
        )}
        {(!ready || snapshot.status === "opening") && (
          <p className="reader__loading">{t("reader.opening")}</p>
        )}

        {showToc && (
          <TocDrawer
            items={toc}
            activeHref={location.href}
            onSelect={(href) => {
              void controller.goTo(href);
              setShowToc(false);
            }}
            onClose={() => setShowToc(false)}
          />
        )}
        {showAssistant && (
          <AssistantDrawer
            bookId={id}
            selection={askSelection}
            onClearSelection={() => setAskSelection(null)}
            onJump={(href) => {
              void controller.goTo(href);
              setShowAssistant(false);
            }}
            onClose={() => {
              setShowAssistant(false);
              setAskSelection(null);
            }}
          />
        )}
        {showNotes && (
          <NotesDrawer
            annotations={annotations}
            onSelect={(annotation) => {
              void controller.goTo(annotation.cfi);
              setShowNotes(false);
            }}
            onDelete={(annotation) => void deleteAnnotation(annotation)}
            onExport={exportAnnotations}
            onClose={() => setShowNotes(false)}
          />
        )}
        {selection && (
          <SelectionPopover
            anchor={selection.anchor}
            text={selection.text}
            onCreate={createHighlight}
            onAsk={
              clientConfig.data?.features.ai
                ? () => {
                    setAskSelection({
                      href: selection.sectionHref ?? location.href,
                      text: selection.text,
                    });
                    controller.clearSelection();
                    setShowAssistant(true);
                    setShowToc(false);
                    setShowNotes(false);
                  }
                : undefined
            }
            onDismiss={() => controller.clearSelection()}
          />
        )}
        {activeAnnotation && (
          <AnnotationPopover
            key={activeAnnotation.annotation.id}
            annotation={activeAnnotation.annotation}
            anchor={activeAnnotation.anchor}
            onSave={(note, color) => {
              void saveAnnotation({
                ...activeAnnotation.annotation,
                note,
                color,
                updated_at: nextTimestamp(),
              });
              controller.dismissAnnotation();
            }}
            onDelete={() => {
              void deleteAnnotation(activeAnnotation.annotation);
              controller.dismissAnnotation();
            }}
            onDismiss={() => controller.dismissAnnotation()}
          />
        )}
      </main>
    </div>
  );
}
