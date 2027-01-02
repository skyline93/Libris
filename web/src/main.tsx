import { registerSW } from "virtual:pwa-register";
import * as Tooltip from "@radix-ui/react-tooltip";
import { PersistQueryClientProvider } from "@tanstack/react-query-persist-client";
import "./i18n";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { RouterProvider } from "react-router";
import { queryClient, SEVEN_DAYS, shouldPersistQueryKey } from "./api/queryClient";
import { router } from "./router";
import { enforceCanonicalOrigin } from "./store/canonicalOrigin";
import { syncClock } from "./store/clock";
import { startOutbox } from "./store/outbox";
import { persister } from "./store/persister";
import { loadPins, requestPersistentStorage } from "./store/pins";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/controls.css";
import "./styles/auth.css";
import "./styles/assistant.css";
import "./styles/overlays.css";
import "./styles/shell.css";
import "./styles/sidebar.css";
import "./styles/shelf.css";
import "./styles/search-results.css";
import "./styles/reading.css";
import "./styles/goal-editor.css";
import "./styles/book.css";
import "./styles/reader.css";
import "./styles/reader-panels.css";
import "./styles/reader-selection.css";
import "./styles/offline.css";

registerSW({
  immediate: true,
  // The client is rebuilt outside the browser, so check for a new service
  // worker whenever the app comes back into view instead of waiting for the
  // browser's own update schedule.
  onRegisteredSW(_url, registration) {
    if (!registration) {
      return;
    }
    const check = () => {
      if (document.visibilityState === "visible") {
        void registration.update();
      }
    };
    document.addEventListener("visibilitychange", check);
    window.addEventListener("focus", check);
  },
});
void syncClock();
void loadPins();
requestPersistentStorage();
// Start replaying only once the canonical-origin check has settled, so a page
// opened on an alternate hostname does not write from the wrong origin.
void enforceCanonicalOrigin().then(() => {
  startOutbox();
});

const container = document.getElementById("root");
if (!container) {
  throw new Error("missing #root element");
}

createRoot(container).render(
  <StrictMode>
    <PersistQueryClientProvider
      client={queryClient}
      persistOptions={{
        persister,
        maxAge: SEVEN_DAYS,
        buster: "v1",
        dehydrateOptions: {
          shouldDehydrateQuery: (query) =>
            query.state.status === "success" && shouldPersistQueryKey(query.queryKey),
        },
      }}
    >
      <Tooltip.Provider delayDuration={300}>
        <RouterProvider router={router} />
      </Tooltip.Provider>
    </PersistQueryClientProvider>
  </StrictMode>,
);
