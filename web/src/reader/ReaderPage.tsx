import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type { CSSProperties } from "react";
import { useEffect, useMemo, useRef, useState } from "react";
import { Link, useParams, useSearchParams } from "react-router";
import { api, type HighlightColor } from "../api/client";
import { useClientConfig } from "../api/queries";
import { AppearanceMenu } from "./AppearanceMenu";
import { buildAnnotation, buildBookmark } from "./annotations";
import type { FoliateView, RelocateDetail } from "./foliate-types";
import { NotesDrawer } from "./NotesDrawer";
import { ReaderView, type SelectionPoint } from "./ReaderView";
import { SelectionPopover } from "./SelectionPopover";
import { loadSettings, type ReaderSettings, saveSettings, themeColors } from "./settings";
import { TocDrawer } from "./TocDrawer";
import { flattenToc, labelOf } from "./toc";
import { useProgressSaver } from "./useProgressSaver";

export function ReaderPage() {
  const { id = "" } = useParams();
  const [params] = useSearchParams();
  // A search result opens the book at its chapter instead of the saved position.
  const section = params.get("section");
  const config = useClientConfig();
  const book = useQuery({ queryKey: ["book", id], queryFn: () => api.book(id) });
  const progress = useQuery({ queryKey: ["progress", id], queryFn: () => api.progress(id) });
  const annotationsQuery = useQuery({
    queryKey: ["annotations", id],
    queryFn: () => api.annotations(id),
  });
  const file = useQuery({
    queryKey: ["file", id],
    queryFn: async () => {
      const response = await fetch(api.fileUrl(id));
      if (!response.ok) {
        throw new Error("book file is unavailable");
      }
      const blob = await response.blob();
      // foliate-js inspects the file name to tell formats apart.
      return new File([blob], `${id}.epub`, { type: "application/epub+zip" });
    },
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 30 * 60 * 1000,
  });

  const [settings, setSettingsState] = useState<ReaderSettings>(loadSettings);
  const [showToc, setShowToc] = useState(false);
  const [showAppearance, setShowAppearance] = useState(false);
  const [location, setLocation] = useState<{
    fraction: number;
    label: string;
    href: string | null;
  }>({
    fraction: 0,
    label: "",
    href: null,
  });
  const [error, setError] = useState<string | null>(null);
  const [selection, setSelection] = useState<SelectionPoint | null>(null);
  const [showNotes, setShowNotes] = useState(false);
  const [currentCfi, setCurrentCfi] = useState<string | null>(null);
  const view = useRef<FoliateView | null>(null);
  const [toc, setToc] = useState<ReturnType<typeof flattenToc>>([]);

  // The offset is fixed when the config arrives; recomputing it later would
  // drift by the time spent reading and make fresh saves look stale.
  const clockOffset = useRef(0);
  useEffect(() => {
    if (config.data) {
      clockOffset.current = config.data.server_time - Date.now();
    }
  }, [config.data]);
  const saver = useProgressSaver(id, () => clockOffset.current);

  const queryClient = useQueryClient();
  const invalidateAnnotations = () =>
    queryClient.invalidateQueries({ queryKey: ["annotations", id] });

  const saveAnnotation = useMutation({
    mutationFn: api.saveAnnotation,
    onSuccess: () => invalidateAnnotations(),
  });
  const deleteAnnotation = useMutation({
    mutationFn: api.deleteAnnotation,
    onSuccess: () => invalidateAnnotations(),
  });

  const annotations = annotationsQuery.data ?? [];
  const bookmarkHere = currentCfi
    ? annotations.find((item) => item.kind === "bookmark" && item.cfi === currentCfi)
    : undefined;

  const createHighlight = (color: HighlightColor, note: string | null) => {
    if (!selection) {
      return;
    }
    saveAnnotation.mutate(buildAnnotation(id, color, selection, note, clockOffset.current));
    setSelection(null);
    window.getSelection()?.removeAllRanges();
  };

  const toggleBookmark = () => {
    if (!currentCfi) {
      return;
    }
    if (bookmarkHere) {
      deleteAnnotation.mutate(bookmarkHere.id);
      return;
    }
    saveAnnotation.mutate(
      buildBookmark(
        id,
        currentCfi,
        location.label,
        location.href,
        location.fraction,
        clockOffset.current,
      ),
    );
  };

  const exportAnnotations = (format: "markdown" | "json") => {
    window.open(api.exportUrl(id, format), "_blank", "noopener");
  };

  const patchSettings = (patch: Partial<ReaderSettings>) => {
    setSettingsState((current) => {
      const next = { ...current, ...patch };
      saveSettings(next);
      return next;
    });
  };

  const onRelocate = (detail: RelocateDetail) => {
    setCurrentCfi(detail.cfi);
    setLocation({
      fraction: detail.fraction ?? 0,
      label: labelOf(detail.tocItem?.label),
      href: detail.tocItem?.href ?? null,
    });
    saver.record(detail);
  };

  const ready = !book.isPending && !progress.isPending && !file.isPending;

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) {
        return;
      }
      const target = event.target as HTMLElement | null;
      if (target && ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName)) {
        return;
      }
      const element = view.current;
      if (!element) {
        return;
      }
      if (event.key === "ArrowRight" || event.key === "PageDown" || event.key === " ") {
        event.preventDefault();
        void element.next();
      } else if (event.key === "ArrowLeft" || event.key === "PageUp") {
        event.preventDefault();
        void element.prev();
      } else if (event.key === "Escape") {
        setShowToc(false);
        setShowAppearance(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const theme = themeColors(settings.theme);
  const items = useMemo(() => toc, [toc]);
  const percent = Math.round(location.fraction * 100);

  if (book.isError || file.isError) {
    return (
      <div className="reader reader--message">
        <p>{error ?? "Could not open this book."}</p>
        <Link to="/library">Back to library</Link>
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
          background: theme.bg,
          color: theme.fg,
        } as CSSProperties
      }
    >
      <header className="reader__bar">
        <Link to="/library" className="icon-button" aria-label="Back to library">
          ‹
        </Link>
        <div className="reader__title">
          <p className="reader__book">{book.data?.title ?? "Loading…"}</p>
          {location.label && <p className="reader__chapter">{location.label}</p>}
        </div>
        <div className="reader__actions">
          <button
            type="button"
            className={bookmarkHere ? "icon-button icon-button--active" : "icon-button"}
            aria-label={bookmarkHere ? "Remove bookmark" : "Add bookmark"}
            onClick={toggleBookmark}
          >
            ⚑
          </button>
          <button
            type="button"
            className="icon-button"
            aria-label="Annotations"
            onClick={() => {
              setShowNotes((open) => !open);
              setShowToc(false);
              setShowAppearance(false);
            }}
          >
            ✎
          </button>
          <button
            type="button"
            className="icon-button"
            aria-label="Table of contents"
            onClick={() => {
              setShowToc((open) => !open);
              setShowAppearance(false);
            }}
          >
            ☰
          </button>
          <button
            type="button"
            className="icon-button"
            aria-label="Appearance"
            onClick={() => {
              setShowAppearance((open) => !open);
              setShowToc(false);
            }}
          >
            Aa
          </button>
        </div>
      </header>

      {error && (
        <p className="reader__error" role="alert">
          {error}
        </p>
      )}

      <main className="reader__content">
        {ready && file.data && (
          <ReaderView
            blob={file.data}
            initialTarget={section ?? progress.data?.cfi ?? null}
            settings={settings}
            annotations={annotations}
            onRelocate={onRelocate}
            onSelect={setSelection}
            onReady={(element) => {
              view.current = element;
              setToc(flattenToc(element.book?.toc));
            }}
            onError={setError}
          />
        )}
        {!ready && <p className="reader__loading">Opening…</p>}

        {showToc && (
          <TocDrawer
            items={items}
            activeHref={location.href}
            onSelect={(href) => {
              void view.current?.goTo(href);
              setShowToc(false);
            }}
            onClose={() => setShowToc(false)}
          />
        )}
        {showNotes && (
          <NotesDrawer
            annotations={annotations}
            onSelect={(annotation) => {
              void view.current?.goTo(annotation.cfi);
              setShowNotes(false);
            }}
            onDelete={(annotation) => deleteAnnotation.mutate(annotation.id)}
            onExport={exportAnnotations}
            onClose={() => setShowNotes(false)}
          />
        )}
        {selection && (
          <SelectionPopover
            x={selection.x}
            y={selection.y}
            onCreate={createHighlight}
            onDismiss={() => setSelection(null)}
          />
        )}
        {showAppearance && (
          <AppearanceMenu
            settings={settings}
            onChange={patchSettings}
            onClose={() => setShowAppearance(false)}
          />
        )}
      </main>

      <footer className="reader__footer">
        <input
          className="reader__slider"
          type="range"
          min={0}
          max={1}
          step={0.001}
          value={location.fraction}
          aria-label="Reading position"
          onChange={(event) => void view.current?.goToFraction(Number(event.target.value))}
        />
        <span className="reader__percent">{percent}%</span>
      </footer>
    </div>
  );
}
