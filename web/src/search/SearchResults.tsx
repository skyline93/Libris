import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import type { SearchHit } from "../api/client";
import { BookCover } from "../library/BookCover";

interface SearchResultsProps {
  query: string;
  hits: SearchHit[];
  pending: boolean;
  failed: boolean;
}

/** Cross-book search results, grouped by book. */
export function SearchResults({ query, hits, pending, failed }: SearchResultsProps) {
  const { t } = useTranslation();
  if (pending) {
    return <p className="status">{t("search.searching")}</p>;
  }
  if (failed) {
    return <p className="status status--error">{t("search.failed")}</p>;
  }
  if (hits.length === 0) {
    return <p className="status">{t("search.noResults", { query })}</p>;
  }

  const groups = new Map<string, SearchHit[]>();
  for (const hit of hits) {
    const group = groups.get(hit.book_id) ?? [];
    group.push(hit);
    groups.set(hit.book_id, group);
  }

  return (
    <div className="search-results">
      <p className="search-results__summary">{t("search.resultsFor", { query })}</p>
      {Array.from(groups.values()).map((group) => {
        const first = group[0];
        if (!first) {
          return null;
        }
        return (
          <section key={first.book_id} className="search-group">
            <header className="search-group__header">
              <Link to={`/books/${first.book_id}`} className="search-group__book">
                <span className="search-group__cover">
                  <BookCover
                    compact
                    book={{
                      id: first.book_id,
                      title: first.book_title,
                      authors: first.book_authors,
                      cover_ext: first.cover_ext,
                    }}
                  />
                </span>
                <span className="search-group__text">
                  <span className="search-group__title">{first.book_title}</span>
                  <span className="search-group__author">{first.book_authors.join(", ")}</span>
                </span>
              </Link>
              <span className="search-group__count">
                {t("search.chapters", { count: group.length })}
              </span>
            </header>
            <ol>
              {group.map((hit) => {
                const from = `/library?q=${encodeURIComponent(query)}`;
                const to = `/books/${hit.book_id}/read?section=${encodeURIComponent(
                  hit.section_href,
                )}&match=${encodeURIComponent(hit.match_text)}&from=${encodeURIComponent(from)}`;
                return (
                  <li key={`${hit.book_id}:${hit.section_index}`}>
                    <Link className="search-hit" to={to}>
                      {hit.section_title && (
                        <span className="search-hit__chapter">{hit.section_title}</span>
                      )}
                      {/*
                        The server escapes every character of the snippet and adds only
                        the <mark> tags around matches.
                      */}
                      <p
                        className="search-hit__snippet"
                        // biome-ignore lint/security/noDangerouslySetInnerHtml: escaped server output
                        dangerouslySetInnerHTML={{ __html: hit.snippet }}
                      />
                    </Link>
                  </li>
                );
              })}
            </ol>
          </section>
        );
      })}
    </div>
  );
}
