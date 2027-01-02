/** Typed wrapper around the Libris JSON API. */

import type {
  Annotation,
  ApiErrorBody,
  BookDetail,
  BookFilters,
  BookSummary,
  ClientConfig,
  Collection,
  Health,
  Progress,
  ProgressUpdate,
  ReadingSession,
  ReadingStats,
  ReadingStatus,
  SearchHit,
  UserSettings,
} from "./types";

export type * from "./types";

/** Version this client speaks; the server rejects versions it does not know. */
const API_VERSION = "1";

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
  headers.set("X-Libris-Api", API_VERSION);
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
    "X-Libris-Api": API_VERSION,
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

export const api = {
  config: () => request<ClientConfig>("/api/config"),
  health: () => request<Health>("/api/health"),

  books: (filters: BookFilters = {}) => {
    const params = new URLSearchParams();
    if (filters.sort) {
      params.set("sort", filters.sort);
    }
    if (filters.status) {
      params.set("status", filters.status);
    }
    if (filters.collection) {
      params.set("collection", filters.collection);
    }
    if (filters.q) {
      params.set("q", filters.q);
    }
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
  importBook: (file: File) =>
    request<BookSummary>(`/api/books?filename=${encodeURIComponent(file.name)}`, {
      method: "POST",
      headers: { "Content-Type": "application/epub+zip" },
      body: file,
    }),
  deleteBook: (id: string) => send(`/api/books/${id}`, "DELETE"),
  coverUrl: (id: string) => `/api/books/${id}/cover`,
  fileUrl: (id: string) => `/api/books/${id}/file`,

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

  progress: async (id: string): Promise<Progress | null> => {
    const response = await fetch(`/api/books/${id}/progress`, {
      headers: { Accept: "application/json", "X-Libris-Api": API_VERSION },
    });
    if (response.status === 204) {
      return null;
    }
    if (!response.ok) {
      throw new ApiError(response.status, "progress_failed", response.statusText);
    }
    return (await response.json()) as Progress;
  },
  saveProgress: (id: string, update: ProgressUpdate) =>
    request<Progress>(`/api/books/${id}/progress`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(update),
    }),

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
      headers: { "X-Libris-Request": "1", "X-Libris-Api": API_VERSION },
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
};
