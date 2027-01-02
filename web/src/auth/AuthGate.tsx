/**
 * Keeps unauthenticated visitors on the login page without breaking offline
 * reading: an unreachable server falls back to the last known sign-in state.
 */

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useEffect } from "react";
import { Navigate, useLocation } from "react-router";
import { api } from "../api/client";
import { markAuthenticated, wasAuthenticated } from "./session";

export function useAuthStatus() {
  return useQuery({
    queryKey: ["auth"],
    queryFn: api.authStatus,
    staleTime: 0,
    retry: 1,
  });
}

export function AuthGate({ children }: { children: ReactNode }) {
  const location = useLocation();
  const queryClient = useQueryClient();
  const status = useAuthStatus();

  useEffect(() => {
    const onUnauthorized = () => {
      void queryClient.invalidateQueries({ queryKey: ["auth"] });
    };
    window.addEventListener("libris:unauthorized", onUnauthorized);
    return () => window.removeEventListener("libris:unauthorized", onUnauthorized);
  }, [queryClient]);

  useEffect(() => {
    if (status.data?.authenticated) {
      markAuthenticated();
    }
  }, [status.data]);

  if (status.isPending) {
    return <div className="auth-loading" aria-busy="true" />;
  }

  if (status.data) {
    if (status.data.authenticated) {
      return <>{children}</>;
    }
    return (
      <Navigate to="/login" replace state={{ from: `${location.pathname}${location.search}` }} />
    );
  }

  // The server did not answer. Cached books stay readable, but a browser that
  // never signed in has nothing to show.
  if (wasAuthenticated()) {
    return <>{children}</>;
  }
  return <Navigate to="/login" replace />;
}
