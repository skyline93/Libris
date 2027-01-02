/** Wire shapes returned by the Libris JSON API. */

export interface ApiErrorBody {
  error: { code: string; message: string };
}

export interface ClientConfig {
  version: string;
  server_time: number;
  canonical_origin: string | null;
  /** Version of the JSON API this server speaks. */
  api_version: number;
  /** Oldest client API version the server still accepts. */
  min_client_version: number;
  features: { ai: boolean; notes: boolean };
}

export interface Health {
  version: string;
  status: string;
}

export type ReadingStatus = "none" | "want" | "reading" | "finished";
export type BookSort = "recent" | "title" | "author" | "added";

export interface BookFilters {
  sort?: BookSort;
  status?: ReadingStatus;
  collection?: string;
  q?: string;
}

export interface BookSummary {
  id: string;
  title: string;
  sort_title: string;
  authors: string[];
  status: ReadingStatus;
  cover_ext: string | null;
  added_at: number;
  last_opened_at: number | null;
  updated_at: number;
  reader_overrides: Record<string, unknown> | null;
}

export interface Collection {
  id: string;
  name: string;
  sort_order: number;
  created_at: number;
  updated_at: number;
  book_ids: string[];
}

export interface TocItem {
  label: string;
  href: string | null;
  depth: number;
}

export interface BookDetail extends BookSummary {
  format: string;
  file_size: number;
  file_hash: string;
  language: string | null;
  publisher: string | null;
  published_at: string | null;
  description: string | null;
  toc: TocItem[];
  section_count: number;
}

export interface Progress {
  cfi: string;
  section_href: string | null;
  fraction: number;
  time_spent_sec: number;
  last_opened_at: number;
  updated_at: number;
}

export interface ProgressUpdate {
  cfi: string;
  section_href: string | null;
  fraction: number;
  time_spent_sec: number;
  updated_at: number;
}

export type AnnotationKind = "bookmark" | "highlight";
export type HighlightColor = "yellow" | "green" | "blue" | "pink" | "purple" | "underline";

export interface Annotation {
  id: string;
  book_id: string;
  kind: AnnotationKind;
  color: HighlightColor | null;
  cfi: string;
  section_href: string | null;
  fraction: number;
  text: string;
  prefix: string | null;
  suffix: string | null;
  note: string | null;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
}

export interface SearchHit {
  book_id: string;
  book_title: string;
  book_authors: string[];
  cover_ext: string | null;
  section_index: number;
  section_href: string;
  section_title: string;
  snippet: string;
  match_text: string;
  /** Passage containing the match; empty while a book is still being re-indexed. */
  passage_id: string;
}

export interface ReadingSession {
  id: string;
  book_id: string;
  day: string;
  seconds: number;
}

export interface ReadingStatsDay {
  day: string;
  seconds: number;
}

export interface ReadingStats {
  days: ReadingStatsDay[];
  total_seconds: number;
}

export interface UserSettings {
  daily_goal_minutes: number;
  /** Default reader appearance, or null when never changed. */
  reader: Record<string, unknown> | null;
  updated_at: number;
}

/** The subset of a book needed to draw its cover. */
export interface CoverBook {
  id: string;
  title: string;
  authors: string[];
  cover_ext: string | null;
}

export interface AuthStatus {
  initialized: boolean;
  authenticated: boolean;
}

export type TokenScope = "read" | "write" | "ai" | "mcp";

export interface ApiToken {
  id: string;
  name: string;
  scopes: TokenScope[];
  created_at: number;
  last_used_at: number | null;
  revoked_at: number | null;
}

export interface CreatedApiToken extends ApiToken {
  token: string;
}

export interface AnswerClaim {
  claim: string;
  quote: string;
  passage_id: string;
  section_index: number;
  section_href: string;
  uri: string;
  https_uri: string | null;
}

export interface AnswerRefusal {
  reason: "no_evidence" | "insufficient_evidence" | "outside_scope" | "unclear_question";
  message: string;
}

export interface GroundedAnswer {
  book_id: string;
  question: string;
  through_section: number | null;
  claims: AnswerClaim[];
  refusal: AnswerRefusal | null;
}

export interface AssistantSelection {
  section_href: string | null;
  text: string;
  cfi: string | null;
}
