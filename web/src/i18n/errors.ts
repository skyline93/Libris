import type { TFunction } from "i18next";
import { ApiError } from "../api/client";

const CODE_KEYS: Record<string, string> = {
  invalid_goal: "errors.invalidGoal",
  invalid_epub: "errors.invalidEpub",
  invalid_name: "errors.invalidName",
  invalid_id: "errors.invalidId",
  invalid_sort: "errors.invalidSort",
  invalid_annotation: "errors.invalidAnnotation",
  invalid_day: "errors.invalidDay",
  invalid_format: "errors.invalidFormat",
  invalid_range: "errors.invalidRange",
  invalid_seconds: "errors.invalidSeconds",
  invalid_status: "errors.invalidStatus",
  not_found: "errors.notFound",
  stale_write: "errors.staleWrite",
  body_error: "errors.bodyError",
  http_error: "errors.httpError",
  progress_failed: "errors.progressFailed",
  delete_failed: "errors.deleteFailed",
};

/** A localized primary message for an API or network failure. */
export function errorText(cause: unknown, t: TFunction): string {
  if (cause instanceof ApiError) {
    const key = CODE_KEYS[cause.code];
    return key ? t(key) : t("errors.generic");
  }
  if (cause instanceof TypeError) {
    return t("errors.couldNotReach");
  }
  return t("errors.generic");
}
