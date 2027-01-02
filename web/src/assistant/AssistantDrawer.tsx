/** Reader-side assistant: ask about the book, get claims with citations. */

import { type FormEvent, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ApiError, askAssistant, type GroundedAnswer } from "../api/client";
import { Icon } from "../components/Icon";
import { usePanelDialog } from "../reader/usePanelDialog";

export interface DrawerSelection {
  href: string | null;
  text: string;
}

interface AssistantDrawerProps {
  bookId: string;
  selection: DrawerSelection | null;
  onClearSelection: () => void;
  onClose: () => void;
  onJump: (sectionHref: string) => void;
}

export function AssistantDrawer({
  bookId,
  selection,
  onClearSelection,
  onClose,
  onJump,
}: AssistantDrawerProps) {
  const { t } = useTranslation();
  const panel = useRef<HTMLDivElement>(null);
  const [question, setQuestion] = useState("");
  const [busy, setBusy] = useState(false);
  const [answer, setAnswer] = useState<GroundedAnswer | null>(null);
  const [error, setError] = useState<string | null>(null);

  usePanelDialog(panel, onClose, { delay: 150 });

  async function ask(event: FormEvent) {
    event.preventDefault();
    const text = question.trim();
    if (!text || busy) {
      return;
    }
    setBusy(true);
    setError(null);
    setAnswer(null);
    try {
      setAnswer(
        await askAssistant(
          bookId,
          text,
          selection ? { section_href: selection.href, text: selection.text, cfi: null } : undefined,
        ),
      );
    } catch (cause) {
      setError(cause instanceof ApiError ? cause.message : t("assistant.unavailable"));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div
      ref={panel}
      className="reader__panel assistant"
      role="dialog"
      aria-modal="true"
      aria-label={t("assistant.title")}
      tabIndex={-1}
    >
      <header className="reader__panel-header">
        <h2 className="reader__panel-title">{t("assistant.title")}</h2>
        <button
          type="button"
          className="icon-button"
          aria-label={t("common.close")}
          onClick={onClose}
        >
          <Icon name="close" size={15} />
        </button>
      </header>

      <div className="assistant__body">
        {selection && (
          <p className="assistant__selection">
            <span className="assistant__selection-text">{selection.text}</span>
            <button type="button" className="button--plain" onClick={onClearSelection}>
              {t("assistant.clearSelection")}
            </button>
          </p>
        )}
        {!answer && !busy && !error && (
          <p className="reader__panel-empty">{t("assistant.empty")}</p>
        )}
        {busy && <p className="assistant__status">{t("assistant.thinking")}</p>}
        {error && (
          <p className="assistant__error" role="alert">
            {error}
          </p>
        )}
        {answer?.refusal && (
          <p className="assistant__refusal">{t(`assistant.refusal.${answer.refusal.reason}`)}</p>
        )}
        {answer && answer.claims.length > 0 && (
          <ol className="assistant__claims">
            {answer.claims.map((claim) => (
              <li key={claim.passage_id} className="assistant__claim">
                <p className="assistant__claim-text">{claim.claim}</p>
                <blockquote className="assistant__quote">{claim.quote}</blockquote>
                <button
                  type="button"
                  className="button--plain assistant__citation"
                  onClick={() => onJump(claim.section_href)}
                >
                  {t("assistant.section", { number: claim.section_index + 1 })}
                </button>
              </li>
            ))}
          </ol>
        )}
      </div>

      <form className="assistant__form" onSubmit={ask}>
        <input
          className="assistant__input"
          value={question}
          onChange={(event) => setQuestion(event.target.value)}
          placeholder={t("assistant.placeholder")}
          aria-label={t("assistant.placeholder")}
          disabled={busy}
        />
        <button type="submit" className="button--primary" disabled={busy || !question.trim()}>
          {t("assistant.ask")}
        </button>
      </form>
    </div>
  );
}
