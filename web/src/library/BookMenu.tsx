import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import type { TFunction } from "i18next";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { BookSummary, ReadingStatus } from "../api/client";
import {
  useCollections,
  useDeleteBook,
  useToggleCollectionBook,
  useUpdateBook,
} from "../api/queries";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { Icon } from "../components/Icon";
import { errorText } from "../i18n/errors";
import { STATUS_OPTIONS } from "../lib/library";
import { pushNotice } from "../store/notices";
import { pinBook, unpinBook, useIsPinned } from "../store/pins";

interface BookMenuProps {
  book: BookSummary;
  variant?: "cover" | "button";
  onDeleted?: () => void;
}

function errorMessage(cause: unknown, t: TFunction): string {
  return errorText(cause, t);
}

/** Per-book actions: reading status, collections and removal. */
export function BookMenu({ book, variant = "button", onDeleted }: BookMenuProps) {
  const { t } = useTranslation();
  const collections = useCollections();
  const updateBook = useUpdateBook();
  const toggleCollection = useToggleCollectionBook();
  const deleteBook = useDeleteBook();
  const [confirming, setConfirming] = useState(false);
  const [deleteError, setDeleteError] = useState<string | null>(null);
  const pinned = useIsPinned(book.id);
  const [pinBusy, setPinBusy] = useState(false);

  const togglePin = async () => {
    if (pinBusy) {
      return;
    }
    setPinBusy(true);
    try {
      if (pinned) {
        await unpinBook(book.id);
      } else {
        await pinBook(book);
      }
    } catch (cause) {
      pushNotice(cause instanceof Error ? errorText(cause, t) : t("book.pinFailed"));
    } finally {
      setPinBusy(false);
    }
  };

  return (
    <>
      <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild>
          <button
            type="button"
            className={variant === "cover" ? "book__menu-trigger" : "icon-button"}
            aria-label={t("book.manage", { title: book.title })}
            title={t("book.actions")}
          >
            <Icon name="ellipsis" size={16} />
          </button>
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content
            className="ui-menu"
            align="end"
            sideOffset={6}
            collisionPadding={12}
          >
            <DropdownMenu.Label className="ui-menu__label">
              {t("book.readingStatus")}
            </DropdownMenu.Label>
            <DropdownMenu.RadioGroup
              value={book.status}
              onValueChange={(value) =>
                updateBook.mutate({ id: book.id, status: value as ReadingStatus })
              }
            >
              {STATUS_OPTIONS.map((option) => (
                <DropdownMenu.RadioItem
                  key={option.value}
                  className="ui-menu__item"
                  value={option.value}
                >
                  {t(option.labelKey)}
                  <DropdownMenu.ItemIndicator className="ui-menu__indicator">
                    <Icon name="check" size={14} />
                  </DropdownMenu.ItemIndicator>
                </DropdownMenu.RadioItem>
              ))}
            </DropdownMenu.RadioGroup>

            <DropdownMenu.Separator className="ui-menu__separator" />
            <DropdownMenu.Label className="ui-menu__label">
              {t("book.collections")}
            </DropdownMenu.Label>
            {collections.isPending && (
              <DropdownMenu.Item className="ui-menu__item" disabled>
                {t("common.loading")}
              </DropdownMenu.Item>
            )}
            {collections.data?.length === 0 && (
              <DropdownMenu.Item className="ui-menu__item" disabled>
                {t("book.noCollections")}
              </DropdownMenu.Item>
            )}
            {collections.isError && (
              <DropdownMenu.Item className="ui-menu__item" disabled>
                {t("book.collectionsFailed")}
              </DropdownMenu.Item>
            )}
            {collections.data?.map((collection) => (
              <DropdownMenu.CheckboxItem
                key={collection.id}
                className="ui-menu__item"
                checked={collection.book_ids.includes(book.id)}
                onSelect={(event) => event.preventDefault()}
                onCheckedChange={(checked) =>
                  toggleCollection.mutate({
                    collectionId: collection.id,
                    bookId: book.id,
                    member: checked,
                  })
                }
              >
                {collection.name}
                <DropdownMenu.ItemIndicator className="ui-menu__indicator">
                  <Icon name="check" size={14} />
                </DropdownMenu.ItemIndicator>
              </DropdownMenu.CheckboxItem>
            ))}

            <DropdownMenu.Separator className="ui-menu__separator" />
            <DropdownMenu.Item
              className="ui-menu__item"
              disabled={pinBusy}
              onSelect={(event) => {
                event.preventDefault();
                void togglePin();
              }}
            >
              {pinned ? t("book.unpinOffline") : t("book.pinOffline")}
            </DropdownMenu.Item>

            <DropdownMenu.Separator className="ui-menu__separator" />
            <DropdownMenu.Item
              className="ui-menu__item ui-menu__item--danger"
              onSelect={() => {
                setDeleteError(null);
                setConfirming(true);
              }}
            >
              {t("book.removeFromLibrary")}
            </DropdownMenu.Item>
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>

      <ConfirmDialog
        open={confirming}
        onOpenChange={(open) => {
          setConfirming(open);
          if (!open) {
            setDeleteError(null);
          }
        }}
        title={t("book.removeTitle", { title: book.title })}
        description={t("book.removeBody")}
        confirmLabel={t("book.removeConfirm")}
        busy={deleteBook.isPending}
        error={deleteError}
        onConfirm={() => {
          deleteBook.mutate(book.id, {
            onSuccess: () => {
              setConfirming(false);
              onDeleted?.();
            },
            onError: (cause) => setDeleteError(errorMessage(cause, t)),
          });
        }}
      />
    </>
  );
}
