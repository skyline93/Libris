/** Remembered sign-in state, so an offline launch can still open cached books. */

const STORAGE_KEY = "libris.authenticated";

export function wasAuthenticated(): boolean {
  try {
    return window.localStorage.getItem(STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

export function markAuthenticated(): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, "1");
  } catch {
    // Private browsing can refuse storage; the session still works online.
  }
}

export function forgetAuthenticated(): void {
  try {
    window.localStorage.removeItem(STORAGE_KEY);
  } catch {
    // Nothing to clear.
  }
}
