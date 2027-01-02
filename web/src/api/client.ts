/** Typed wrapper around the Libris JSON API. */

import type {
  Annotation,
  ApiErrorBody,
  ApiToken,
  AssistantSelection,
  AuthStatus,
  BookDetail,
  BookFilters,
  BookSummary,
  ClientConfig,
  Collection,
  CreatedApiToken,
  GroundedAnswer,
  Health,
  Progress,
  ProgressUpdate,
  ReadingSession,
  ReadingStats,
  ReadingStatus,
  SearchHit,
  TokenScope,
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

/** Broadcast a lost session so the auth gate can send the user to the login page. */
function notifyUnauthorized(path: string) {
  if (path.startsWith("/api/auth/")) {
    return;
  }
  window.dispatchEvent(new CustomEvent("libris:unauthorized"));
}

export async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  const headers = new Headers(init.headers);
  headers.set("Accept", "application/json");
  headers.set("X-Libris-Api", API_VERSION);
  if (init.method && init.method !== "GET") {
    headers.set("X-Libris-Request", "1");
  }

  const response = await fetch(path, { ...init, headers, credentials: "same-origin" });
  if (!response.ok) {
    if (response.status === 401) {
      notifyUnauthorized(path);
    }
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
    credentials: "same-origin",
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!response.ok) {
    if (response.status === 401) {
      notifyUnauthorized(path);
    }
    const error = (await response.json().catch(() => null)) as ApiErrorBody | null;
    throw new ApiError(
      response.status,
      error?.error.code ?? "http_error",
      error?.error.message ?? response.statusText,
    );
  }
}

/** Ask the assistant and wait for the final answer event. */
export async function askAssistant(
  bookId: string,
  question: string,
  selection?: AssistantSelection,
): Promise<GroundedAnswer> {
  const response = await fetch("/api/ai/chat", {
    method: "POST",
    credentials: "same-origin",
    headers: {
      Accept: "text/event-stream",
      "Content-Type": "application/json",
      "X-Libris-Api": API_VERSION,
      "X-Libris-Request": "1",
    },
    body: JSON.stringify({ book_id: bookId, question, selection: selection ?? null }),
  });
  if (!response.ok) {
    if (response.status === 401) {
      notifyUnauthorized("/api/ai/chat");
    }
    const body = (await response.json().catch(() => null)) as ApiErrorBody | null;
    throw new ApiError(
      response.status,
      body?.error.code ?? "http_error",
      body?.error.message ?? response.statusText,
    );
  }
  const body = await response.text();
  const answer = ssePayload(body, "answer");
  if (answer) {
    return JSON.parse(answer) as GroundedAnswer;
  }
  const error = ssePayload(body, "error");
  if (error) {
    const parsed = JSON.parse(error) as { code?: string; message?: string };
    throw new ApiError(
      502,
      parsed.code ?? "model_error",
      parsed.message ?? "The assistant failed.",
    );
  }
  throw new ApiError(502, "empty_stream", "The assistant sent no answer.");
}

function ssePayload(body: string, wanted: string): string | null {
  let event = "";
  for (const line of body.split("\n")) {
    if (line.startsWith("event:")) {
      event = line.slice("event:".length).trim();
    } else if (line.startsWith("data:") && event === wanted) {
      return line.slice("data:".length).trim();
    }
  }
  return null;
}

export const api = {
  authStatus: () => request<AuthStatus>("/api/auth/status"),
  login: (password: string) =>
    request<AuthStatus>("/api/auth/login", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ password }),
    }),
  setup: (code: string, password: string) =>
    request<AuthStatus>("/api/auth/setup", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ code, password }),
    }),
  logout: () => send("/api/auth/logout", "POST"),
  changePassword: (currentPassword: string, newPassword: string) =>
    send("/api/auth/password", "PUT", {
      current_password: currentPassword,
      new_password: newPassword,
    }),
  tokens: () => request<ApiToken[]>("/api/auth/tokens"),
  createToken: (name: string, scopes: TokenScope[]) =>
    request<CreatedApiToken>("/api/auth/tokens", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ name, scopes }),
    }),
  revokeToken: (id: string) => send(`/api/auth/tokens/${id}`, "DELETE"),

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
      credentials: "same-origin",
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
      credentials: "same-origin",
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
