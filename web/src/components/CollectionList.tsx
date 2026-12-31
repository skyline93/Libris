import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate, useSearchParams } from "react-router";
import type { Collection } from "../api/client";
import {
  useCollections,
  useCreateCollection,
  useDeleteCollection,
  useRenameCollection,
} from "../api/queries";
import { errorText } from "../i18n/errors";
import { libraryHref } from "../lib/library";
import { ConfirmDialog } from "./ConfirmDialog";
import { Icon } from "./Icon";

interface InlineInputProps {
  initial: string;
  label: string;
  onCommit: (value: string) => void;
  onCancel: () => void;
}

/** A one-line editor used for creating and renaming collections in place. */
function InlineInput({ initial, label, onCommit, onCancel }: InlineInputProps) {
  const [value, setValue] = useState(initial);
  const input = useRef<HTMLInputElement>(null);
  const finished = useRef(false);
  const cancelled = useRef(false);

  useEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, []);

  const finish = () => {
    if (finished.current) {
      return;
    }
    finished.current = true;
    if (cancelled.current) {
      onCancel();
    } else {
      onCommit(value);
    }
  };

  return (
    <input
      ref={input}
      className="sidebar__input"
      value={value}
      aria-label={label}
      placeholder={label}
      onChange={(event) => setValue(event.target.value)}
      onBlur={finish}
      onKeyDown={(event) => {
        if (event.key === "Enter") {
          event.currentTarget.blur();
        } else if (event.key === "Escape") {
          cancelled.current = true;
          event.currentTarget.blur();
        }
      }}
    />
  );
}

export function CollectionList() {
  const { t } = useTranslation();
  const collections = useCollections();
  const createCollection = useCreateCollection();
  const renameCollection = useRenameCollection();
  const deleteCollection = useDeleteCollection();
  const [params] = useSearchParams();
  const navigate = useNavigate();
  const sort = params.get("sort");
  const activeId = params.get("collection");
  const base = new URLSearchParams(sort ? { sort } : undefined);
  const allHref = libraryHref(base, { status: null, collection: null, q: null });

  const [creating, setCreating] = useState(false);
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [deleting, setDeleting] = useState<Collection | null>(null);
  const [deleteError, setDeleteError] = useState<string | null>(null);

  const startCreate = () => {
    setError(null);
    setRenamingId(null);
    setCreating(true);
  };

  const commitCreate = (value: string) => {
    const name = value.trim();
    if (!name) {
      setCreating(false);
      return;
    }
    setError(null);
    createCollection.mutate(name, {
      onSuccess: () => setCreating(false),
      onError: (cause) => {
        setCreating(false);
        setError(errorText(cause, t));
      },
    });
  };

  const commitRename = (collection: Collection, value: string) => {
    const name = value.trim();
    setRenamingId(null);
    if (!name || name === collection.name) {
      return;
    }
    setError(null);
    renameCollection.mutate(
      { id: collection.id, name },
      {
        onError: (cause) => setError(errorText(cause, t)),
      },
    );
  };

  return (
    <section aria-label={t("nav.collections")}>
      <div className="sidebar__section">
        <span>{t("nav.collections")}</span>
        <button
          type="button"
          className="sidebar__add"
          aria-label={t("nav.newCollection")}
          title={t("nav.newCollection")}
          onClick={startCreate}
        >
          <Icon name="plus" size={14} />
        </button>
      </div>

      <ul className="sidebar__list">
        {collections.data?.map((collection) => {
          const active = activeId === collection.id;
          const href = libraryHref(base, {
            collection: collection.id,
            status: null,
            q: null,
          });

          if (renamingId === collection.id) {
            return (
              <li key={collection.id}>
                <InlineInput
                  initial={collection.name}
                  label={t("nav.collectionName")}
                  onCommit={(value) => commitRename(collection, value)}
                  onCancel={() => setRenamingId(null)}
                />
              </li>
            );
          }

          return (
            <li key={collection.id} className="sidebar__row">
              <Link
                to={href}
                className={active ? "sidebar__link sidebar__link--active" : "sidebar__link"}
                aria-current={active ? "page" : undefined}
                title={collection.name}
              >
                <Icon name="folder" size={14} className="sidebar__icon" />
                <span className="sidebar__label">{collection.name}</span>
              </Link>
              <DropdownMenu.Root>
                <DropdownMenu.Trigger asChild>
                  <button
                    type="button"
                    className="sidebar__row-menu"
                    aria-label={t("nav.manageCollection", { name: collection.name })}
                  >
                    <Icon name="ellipsis" size={14} />
                  </button>
                </DropdownMenu.Trigger>
                <DropdownMenu.Portal>
                  <DropdownMenu.Content
                    className="ui-menu"
                    align="start"
                    sideOffset={2}
                    collisionPadding={12}
                  >
                    <DropdownMenu.Item
                      className="ui-menu__item"
                      onSelect={() => {
                        setError(null);
                        setRenamingId(collection.id);
                      }}
                    >
                      {t("nav.rename")}
                    </DropdownMenu.Item>
                    <DropdownMenu.Item
                      className="ui-menu__item ui-menu__item--danger"
                      onSelect={() => {
                        setDeleteError(null);
                        setDeleting(collection);
                      }}
                    >
                      {t("nav.delete")}
                    </DropdownMenu.Item>
                  </DropdownMenu.Content>
                </DropdownMenu.Portal>
              </DropdownMenu.Root>
            </li>
          );
        })}

        {creating && (
          <li>
            <InlineInput
              initial=""
              label={t("nav.collectionName")}
              onCommit={commitCreate}
              onCancel={() => {
                setCreating(false);
                setError(null);
              }}
            />
          </li>
        )}

        {collections.isError && <li className="sidebar__hint">{t("nav.collectionsLoadError")}</li>}
        {error && (
          <li className="sidebar__error" role="alert">
            {error}
          </li>
        )}
      </ul>

      <ConfirmDialog
        open={deleting !== null}
        onOpenChange={(open) => {
          if (!open) {
            setDeleting(null);
            setDeleteError(null);
          }
        }}
        title={
          deleting
            ? t("nav.deleteCollectionTitle", { name: deleting.name })
            : t("nav.deleteCollectionTitleFallback")
        }
        description={t("nav.deleteCollectionBody")}
        confirmLabel={t("nav.delete")}
        busy={deleteCollection.isPending}
        error={deleteError}
        onConfirm={() => {
          if (!deleting) {
            return;
          }
          const id = deleting.id;
          deleteCollection.mutate(id, {
            onSuccess: () => {
              setDeleting(null);
              if (activeId === id) {
                navigate(allHref);
              }
            },
            onError: (cause) => setDeleteError(errorText(cause, t)),
          });
        }}
      />
    </section>
  );
}
