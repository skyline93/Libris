import { useState } from "react";
import type { BookSummary } from "../api/client";
import { pushNotice } from "../store/notices";
import { pinBook, unpinBook, useIsPinned } from "../store/pins";
import { Icon } from "./Icon";

interface PinToggleProps {
  book: BookSummary & { file_size?: number };
}

/** Toggle whether a book's file and cover are pinned for offline reading. */
export function PinToggle({ book }: PinToggleProps) {
  const pinned = useIsPinned(book.id);
  const [busy, setBusy] = useState(false);

  const toggle = async () => {
    if (busy) {
      return;
    }
    setBusy(true);
    try {
      if (pinned) {
        await unpinBook(book.id);
      } else {
        await pinBook(book);
      }
    } catch (cause) {
      pushNotice(cause instanceof Error ? cause.message : "Couldn’t update the offline pin.");
    } finally {
      setBusy(false);
    }
  };

  const label = pinned ? "Remove Offline Pin" : "Pin for Offline";
  return (
    <button
      type="button"
      className={pinned ? "button pin-toggle pin-toggle--active" : "button pin-toggle"}
      aria-pressed={pinned}
      title={label}
      disabled={busy}
      onClick={() => void toggle()}
    >
      <Icon name="pin" size={14} filled={pinned} />
      {pinned ? "Pinned Offline" : "Pin for Offline"}
    </button>
  );
}
