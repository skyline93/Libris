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

export interface ClientConfig {
  version: string;
  server_time: number;
  features: { ai: boolean; notes: boolean };
}

export interface Health {
  status: string;
  version: string;
}

export const api = {
  config: () => request<ClientConfig>("/api/config"),
  health: () => request<Health>("/api/health"),
};
