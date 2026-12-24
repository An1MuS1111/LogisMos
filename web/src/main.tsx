import "@fontsource-variable/inter";
import "@fontsource-variable/jetbrains-mono";
import "normalize.css";
import "@blueprintjs/core/lib/css/blueprint.css";
import "./main.css";

import { Classes } from "@blueprintjs/core";
import { MutationCache, QueryCache, QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { RouterProvider } from "@tanstack/react-router";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { isLoggedOut, setMe } from "./api/auth";
import { ApiError } from "./api/client";
import { createAppRouter } from "./router";

// A session can end at any time. Whichever request notices, the user gets the login page.
const onError = (error: unknown) => {
  if (isLoggedOut(error)) setMe(queryClient, null);
};

const queryClient: QueryClient = new QueryClient({
  queryCache: new QueryCache({ onError }),
  mutationCache: new MutationCache({ onError }),
  defaultOptions: {
    queries: {
      // Asking again does not help when the server understood the request and said no.
      retry: (failures, error) =>
        failures < 2 && !(error instanceof ApiError && error.status >= 400 && error.status < 500),
    },
  },
});
const router = createAppRouter(queryClient);

// On the body, so menus and dialogs that Blueprint renders there are dark too.
document.body.classList.add(Classes.DARK);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router} />
    </QueryClientProvider>
  </StrictMode>,
);
