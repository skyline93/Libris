import { Link } from "react-router";
import type { SearchHit } from "../api/client";

interface SearchResultsProps {
  query: string;
  hits: SearchHit[];
  pending: boolean;
  failed: boolean;
}

/** Cross-book search results, one entry per matching chapter. */
export function SearchResults({ query, hits, pending, failed }: SearchResultsProps) {
  if (pending) {
    return <p className="page__empty">Searching…</p>;
  }
  if (failed) {
    return <p className="page__error">Could not search the library.</p>;
  }
  if (hits.length === 0) {
    return <p className="page__empty">No results for “{query}”.</p>;
  }

  return (
    <ol className="search-results">
      {hits.map((hit) => (
        <li key={`${hit.book_id}:${hit.section_index}`} className="search-result">
          <Link
            className="search-result__link"
            to={`/book/${hit.book_id}?section=${encodeURIComponent(hit.section_href)}`}
          >
            <div className="search-result__meta">
              <span className="search-result__book">{hit.book_title}</span>
              {hit.section_title && (
                <span className="search-result__chapter">{hit.section_title}</span>
              )}
            </div>
            {/*
              The server escapes every character of the snippet and adds only
              the <mark> tags around matches.
            */}
            <p
              className="search-result__snippet"
              // biome-ignore lint/security/noDangerouslySetInnerHtml: escaped server output
              dangerouslySetInnerHTML={{ __html: hit.snippet }}
            />
          </Link>
        </li>
      ))}
    </ol>
  );
}
