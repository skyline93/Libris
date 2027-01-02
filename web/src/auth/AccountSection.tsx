/** Account settings: password, sign-out and bearer tokens for MCP/CLI use. */

import * as Dialog from "@radix-ui/react-dialog";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { ApiError, api } from "../api/client";
import type { CreatedApiToken, TokenScope } from "../api/types";
import { forgetAuthenticated } from "../auth/session";

const SCOPES: TokenScope[] = ["read", "write", "ai", "mcp"];

export function AccountSection() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const [logoutError, setLogoutError] = useState<string | null>(null);

  const logout = useMutation({
    mutationFn: api.logout,
    onSuccess: async () => {
      forgetAuthenticated();
      queryClient.clear();
      await navigate("/login", { replace: true });
    },
    onError: () => setLogoutError(t("auth.logoutFailed")),
  });

  return (
    <>
      <section className="list__group">
        <h2 className="list__heading">{t("auth.account")}</h2>
        <div className="list__box">
          <div className="list__row">
            <span className="list__label">{t("auth.password")}</span>
            <span className="list__value">
              <ChangePasswordForm />
            </span>
          </div>
          <div className="list__row">
            <span className="list__label">{t("auth.session")}</span>
            <span className="list__value">
              <button
                type="button"
                className="button--plain"
                disabled={logout.isPending}
                onClick={() => logout.mutate()}
              >
                {t("auth.signOut")}
              </button>
            </span>
          </div>
          {logoutError && <p className="list__error">{logoutError}</p>}
        </div>
      </section>
      <TokensSection />
    </>
  );
}

function ChangePasswordForm() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const [open, setOpen] = useState(false);
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  const [error, setError] = useState<string | null>(null);

  const change = useMutation({
    mutationFn: () => api.changePassword(current, next),
    onSuccess: async () => {
      forgetAuthenticated();
      queryClient.clear();
      await navigate("/login", { replace: true });
    },
    onError: (cause) => {
      setError(
        cause instanceof ApiError && cause.code === "invalid_credentials"
          ? t("auth.wrongPassword")
          : cause instanceof ApiError && cause.code === "password_too_short"
            ? t("auth.passwordTooShort")
            : t("auth.changePasswordFailed"),
      );
    },
  });

  function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    change.mutate();
  }

  return (
    <Dialog.Root open={open} onOpenChange={setOpen}>
      <Dialog.Trigger asChild>
        <button type="button" className="button--plain">
          {t("common.change")}
        </button>
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Overlay className="ui-dialog__overlay" />
        <Dialog.Content className="ui-dialog__content">
          <Dialog.Title className="ui-dialog__title">{t("auth.changePassword")}</Dialog.Title>
          <form className="auth-form" onSubmit={submit}>
            <label className="auth-field">
              <span>{t("auth.currentPassword")}</span>
              <input
                type="password"
                autoComplete="current-password"
                value={current}
                onChange={(event) => setCurrent(event.target.value)}
                required
              />
            </label>
            <label className="auth-field">
              <span>{t("auth.newPassword")}</span>
              <input
                type="password"
                autoComplete="new-password"
                minLength={8}
                value={next}
                onChange={(event) => setNext(event.target.value)}
                required
              />
            </label>
            {error && <p className="auth-card__error">{error}</p>}
            <div className="auth-form__actions">
              <Dialog.Close asChild>
                <button type="button" className="button">
                  {t("common.cancel")}
                </button>
              </Dialog.Close>
              <button type="submit" className="button--primary" disabled={change.isPending}>
                {t("common.save")}
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

function TokensSection() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const tokens = useQuery({ queryKey: ["auth", "tokens"], queryFn: api.tokens });
  const [name, setName] = useState("");
  const [scopes, setScopes] = useState<TokenScope[]>(["read"]);
  const [created, setCreated] = useState<CreatedApiToken | null>(null);
  const [error, setError] = useState<string | null>(null);

  const create = useMutation({
    mutationFn: () => api.createToken(name, scopes),
    onSuccess: async (token) => {
      setCreated(token);
      setName("");
      await queryClient.invalidateQueries({ queryKey: ["auth", "tokens"] });
    },
    onError: () => setError(t("auth.tokenCreateFailed")),
  });

  const revoke = useMutation({
    mutationFn: api.revokeToken,
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: ["auth", "tokens"] });
    },
  });

  function toggleScope(scope: TokenScope) {
    setScopes((current) =>
      current.includes(scope) ? current.filter((item) => item !== scope) : [...current, scope],
    );
  }

  function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    create.mutate();
  }

  return (
    <section className="list__group">
      <h2 className="list__heading">{t("auth.tokens")}</h2>
      <div className="list__box">
        <p className="list__hint">{t("auth.tokensHint")}</p>
        {(tokens.data ?? []).map((token) => (
          <div className="list__row" key={token.id}>
            <span className="list__label">
              {token.name}
              <span className="list__meta">{token.scopes.join(" · ")}</span>
            </span>
            <span className="list__value">
              {token.revoked_at ? (
                t("auth.tokenRevoked")
              ) : (
                <button
                  type="button"
                  className="button--plain"
                  disabled={revoke.isPending}
                  onClick={() => revoke.mutate(token.id)}
                >
                  {t("auth.revoke")}
                </button>
              )}
            </span>
          </div>
        ))}
        <form className="auth-token-form" onSubmit={submit}>
          <label className="auth-field">
            <span>{t("auth.tokenName")}</span>
            <input
              value={name}
              onChange={(event) => setName(event.target.value)}
              placeholder={t("auth.tokenNamePlaceholder")}
              required
            />
          </label>
          <fieldset className="auth-scopes">
            <legend>{t("auth.scopes")}</legend>
            {SCOPES.map((scope) => (
              <label key={scope} className="auth-scope">
                <input
                  type="checkbox"
                  checked={scopes.includes(scope)}
                  onChange={() => toggleScope(scope)}
                />
                <span>{t(`auth.scope.${scope}`)}</span>
              </label>
            ))}
          </fieldset>
          {created && (
            <p className="auth-token-secret">
              {t("auth.tokenCreatedOnce")}
              <code>{created.token}</code>
            </p>
          )}
          {error && <p className="auth-card__error">{error}</p>}
          <button
            type="submit"
            className="button"
            disabled={create.isPending || scopes.length === 0}
          >
            {t("auth.createToken")}
          </button>
        </form>
      </div>
    </section>
  );
}
