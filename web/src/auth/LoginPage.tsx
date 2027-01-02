/** Password login and the one-time first-run setup form. */

import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Navigate, useLocation, useNavigate } from "react-router";
import { ApiError, api } from "../api/client";
import { useAuthStatus } from "./AuthGate";
import { markAuthenticated } from "./session";

interface LocationState {
  from?: string;
}

export function LoginPage() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const location = useLocation();
  const queryClient = useQueryClient();
  const status = useAuthStatus();
  const [password, setPassword] = useState("");
  const [confirmation, setConfirmation] = useState("");
  const [code, setCode] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const from = (location.state as LocationState | null)?.from ?? "/library";
  const initialized = status.data?.initialized ?? true;

  useEffect(() => {
    if (status.data?.authenticated) {
      navigate(from, { replace: true });
    }
  }, [status.data?.authenticated, from, navigate]);

  if (status.data?.authenticated) {
    return <Navigate to={from} replace />;
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    if (!initialized && password !== confirmation) {
      setError(t("auth.passwordMismatch"));
      return;
    }
    setBusy(true);
    try {
      if (initialized) {
        await api.login(password);
      } else {
        await api.setup(code, password);
      }
      markAuthenticated();
      await queryClient.invalidateQueries();
      navigate(from, { replace: true });
    } catch (cause) {
      setError(messageFor(cause, t));
    } finally {
      setBusy(false);
    }
  }

  const offline = status.isError;

  return (
    <main className="auth-page">
      <form className="auth-card" onSubmit={submit}>
        <h1 className="auth-card__title">Libris</h1>
        <p className="auth-card__lede">
          {initialized ? t("auth.signInLede") : t("auth.setupLede")}
        </p>

        {offline && <p className="auth-card__notice">{t("auth.unreachable")}</p>}

        {!initialized && (
          <label className="auth-field">
            <span>{t("auth.setupCode")}</span>
            <input
              autoComplete="one-time-code"
              // biome-ignore lint/a11y/noAutofocus: the setup code is the only field a user opens this page to fill
              autoFocus
              value={code}
              onChange={(event) => setCode(event.target.value)}
              required
            />
          </label>
        )}

        <label className="auth-field">
          <span>{initialized ? t("auth.password") : t("auth.newPassword")}</span>
          <input
            type="password"
            autoComplete={initialized ? "current-password" : "new-password"}
            // biome-ignore lint/a11y/noAutofocus: signing in is the only task on this page
            autoFocus={initialized}
            value={password}
            onChange={(event) => setPassword(event.target.value)}
            required
            minLength={initialized ? undefined : 8}
          />
        </label>

        {!initialized && (
          <label className="auth-field">
            <span>{t("auth.confirmPassword")}</span>
            <input
              type="password"
              autoComplete="new-password"
              value={confirmation}
              onChange={(event) => setConfirmation(event.target.value)}
              required
              minLength={8}
            />
          </label>
        )}

        {error && <p className="auth-card__error">{error}</p>}

        <button type="submit" className="button--primary auth-card__submit" disabled={busy}>
          {busy ? t("auth.working") : initialized ? t("auth.signIn") : t("auth.setPassword")}
        </button>
      </form>
    </main>
  );
}

function messageFor(cause: unknown, t: (key: string) => string): string {
  if (cause instanceof ApiError) {
    switch (cause.code) {
      case "invalid_credentials":
        return t("auth.wrongPassword");
      case "too_many_attempts":
        return t("auth.tooManyAttempts");
      case "setup_invalid":
        return t("auth.wrongCode");
      case "setup_expired":
        return t("auth.expiredCode");
      case "password_too_short":
        return t("auth.passwordTooShort");
      default:
        return cause.message;
    }
  }
  return t("auth.unreachable");
}
