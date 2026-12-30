import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import { useEffect, useRef, useState } from "react";
import { useSearchParams } from "react-router";
import type { BookSort } from "../api/client";
import { parseSort, SORT_OPTIONS } from "../lib/library";
import { AddBooksButton } from "../library/AddBooksButton";
import { Icon } from "./Icon";

/** Search, sort and import actions shown on the library views. */
export function LibraryActions() {
  const [params, setParams] = useSearchParams();
  const query = params.get("q") ?? "";
  const sort = parseSort(params.get("sort"));
  const input = useRef<HTMLInputElement>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        input.current?.focus();
        input.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const setQuery = (value: string) => {
    const next = new URLSearchParams(params);
    if (value) {
      next.set("q", value);
      // Search covers the whole library, so a collection or status filter
      // would make the results look narrower than they are.
      next.delete("collection");
      next.delete("status");
    } else {
      next.delete("q");
    }
    setParams(next, { replace: true });
  };

  const setSort = (value: BookSort) => {
    const next = new URLSearchParams(params);
    if (value === "recent") {
      next.delete("sort");
    } else {
      next.set("sort", value);
    }
    setParams(next, { replace: true });
  };

  return (
    <>
      <div className="search">
        <Icon name="search" size={15} />
        <input
          ref={input}
          className="search__input"
          type="search"
          value={query}
          placeholder="Search"
          aria-label="Search library"
          onChange={(event) => setQuery(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              setQuery("");
            }
          }}
        />
        {query && (
          <button
            type="button"
            className="search__clear"
            aria-label="Clear search"
            onClick={() => setQuery("")}
          >
            <Icon name="close" size={12} />
          </button>
        )}
      </div>

      <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild>
          <button type="button" className="icon-button" aria-label="Sort books" title="Sort">
            <Icon name="sort" size={16} />
          </button>
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content
            className="ui-menu"
            align="end"
            sideOffset={6}
            collisionPadding={12}
          >
            <DropdownMenu.Label className="ui-menu__label">Sort by</DropdownMenu.Label>
            <DropdownMenu.RadioGroup
              value={sort}
              onValueChange={(value) => setSort(value as BookSort)}
            >
              {SORT_OPTIONS.map((option) => (
                <DropdownMenu.RadioItem
                  key={option.value}
                  className="ui-menu__item"
                  value={option.value}
                >
                  {option.label}
                  <DropdownMenu.ItemIndicator className="ui-menu__indicator">
                    <Icon name="check" size={14} />
                  </DropdownMenu.ItemIndicator>
                </DropdownMenu.RadioItem>
              ))}
            </DropdownMenu.RadioGroup>
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>

      <AddBooksButton onError={setError} />

      {error && (
        <div className="toolbar__notice">
          <div className="notice notice--error" role="alert">
            <span>{error}</span>
            <button
              type="button"
              className="icon-button notice__close"
              aria-label="Dismiss"
              onClick={() => setError(null)}
            >
              <Icon name="close" size={12} />
            </button>
          </div>
        </div>
      )}
    </>
  );
}
