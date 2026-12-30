/** Typed wrapper around the Libris JSON API. */

export interface ApiErrorBody {
  error: { code: string; message: string };
}

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;

  constructor(status: number, code: string, message: string) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
  }
}

export async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  const headers = new Headers(init.headers);
  headers.set("Accept", "application/json");
  if (init.method && init.method !== "GET") {
    headers.set("X-Libris-Request", "1");
  }

  const response = await fetch(path, { ...init, headers });
  if (!response.ok) {
    const body = (await response.json().catch(() => null)) as ApiErrorBody | null;
    throw new ApiError(
      response.status,
      body?.error.code ?? "http_error",
      body?.error.message ?? response.statusText,
    );
  }
  return (await response.json()) as T;
}

/** Send a write request whose success carries no body. */
async function send(
  path: string,
  method: "POST" | "PUT" | "DELETE",
  body?: unknown,
): Promise<void> {
  const headers: Record<string, string> = {
    Accept: "application/json",
    "X-Libris-Request": "1",
  };
  if (body !== undefined) {
    headers["Content-Type"] = "application/json";
  }
  const response = await fetch(path, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!response.ok) {
    const error = (await response.json().catch(() => null)) as ApiErrorBody | null;
    throw new ApiError(
      response.status,
      error?.error.code ?? "http_error",
      error?.error.message ?? response.statusText,
    );
  }
}

export interface ClientConfig {
  version: string;
  server_time: number;
  features: { ai: boolean; notes: boolean };
}

export interface Health {
  status: string;
  version: string;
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
}

export type ReadingStatus = "none" | "want" | "reading" | "finished";
export type BookSort = "recent" | "title" | "author" | "added";

export interface BookFilters {
  sort?: BookSort;
  status?: ReadingStatus;
  collection?: string;
  q?: string;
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
  updated_at: number;
}

export const api = {
  config: () => request<ClientConfig>("/api/config"),
  health: () => request<Health>("/api/health"),
  books: (filters: BookFilters = {}) => {
    const params = new URLSearchParams();
    if (filters.sort) params.set("sort", filters.sort);
    if (filters.status) params.set("status", filters.status);
    if (filters.collection) params.set("collection", filters.collection);
    if (filters.q) params.set("q", filters.q);
    const query = params.toString();
    return request<{ books: BookSummary[] }>(`/api/books${query ? `?${query}` : ""}`).then(
      (body) => body.books,
    );
  },
  book: (id: string) => request<BookDetail>(`/api/books/${id}`),
  updateBook: (id: string, patch: { status?: ReadingStatus; title?: string }) =>
    request<BookSummary>(`/api/books/${id}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(patch),
    }),
  collections: () =>
    request<{ collections: Collection[] }>("/api/collections").then((body) => body.collections),
  createCollection: (name: string) =>
    request<Collection>("/api/collections", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ name }),
    }),
  renameCollection: (id: string, name: string) =>
    request<Collection>(`/api/collections/${id}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ name }),
    }),
  deleteCollection: (id: string) => send(`/api/collections/${id}`, "DELETE"),
  addToCollection: (collectionId: string, bookId: string) =>
    send(`/api/collections/${collectionId}/books/${bookId}`, "PUT"),
  removeFromCollection: (collectionId: string, bookId: string) =>
    send(`/api/collections/${collectionId}/books/${bookId}`, "DELETE"),
  importBook: (file: File) =>
    request<BookSummary>(`/api/books?filename=${encodeURIComponent(file.name)}`, {
      method: "POST",
      headers: { "Content-Type": "application/epub+zip" },
      body: file,
    }),
  deleteBook: (id: string) =>
    fetch(`/api/books/${id}`, { method: "DELETE", headers: { "X-Libris-Request": "1" } }).then(
      (response) => {
        if (!response.ok) {
          throw new ApiError(response.status, "delete_failed", response.statusText);
        }
      },
    ),
  coverUrl: (id: string) => `/api/books/${id}/cover`,
  fileUrl: (id: string) => `/api/books/${id}/file`,
  progress: async (id: string): Promise<Progress | null> => {
    const response = await fetch(`/api/books/${id}/progress`, {
      headers: { Accept: "application/json" },
    });
    if (response.status === 204) {
      return null;
    }
    if (!response.ok) {
      throw new ApiError(response.status, "progress_failed", response.statusText);
    }
    return (await response.json()) as Progress;
  },
  annotations: (bookId: string) =>
    request<{ annotations: Annotation[] }>(`/api/books/${bookId}/annotations`).then(
      (body) => body.annotations,
    ),
  saveAnnotation: (annotation: Annotation) =>
    request<Annotation>(`/api/annotations/${annotation.id}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(annotation),
    }),
  deleteAnnotation: (id: string) =>
    fetch(`/api/annotations/${id}`, {
      method: "DELETE",
      headers: { "X-Libris-Request": "1" },
    }).then((response) => {
      if (!response.ok && response.status !== 404) {
        throw new ApiError(response.status, "delete_failed", response.statusText);
      }
    }),
  exportUrl: (bookId: string, format: "markdown" | "json") =>
    `/api/books/${bookId}/export?format=${format}`,
  search: (query: string) =>
    request<{ hits: SearchHit[] }>(`/api/search?q=${encodeURIComponent(query)}&limit=30`).then(
      (body) => body.hits,
    ),
  settings: () => request<UserSettings>("/api/settings"),
  saveSettings: (dailyGoalMinutes: number) =>
    request<UserSettings>("/api/settings", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ daily_goal_minutes: dailyGoalMinutes }),
    }),
  stats: (from: string, to: string) => request<ReadingStats>(`/api/stats?from=${from}&to=${to}`),
  saveSession: (session: ReadingSession) => send("/api/reading-sessions", "POST", session),
  saveProgress: (id: string, update: ProgressUpdate) =>
    request<Progress>(`/api/books/${id}/progress`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(update),
    }),
};
