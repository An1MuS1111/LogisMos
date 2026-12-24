import type { QueryClient } from "@tanstack/react-query";
import {
  createRootRouteWithContext,
  createRoute,
  createRouter,
  Outlet,
  redirect,
  type RouterHistory,
} from "@tanstack/react-router";
import { meQuery } from "./api/auth";
import { AppLayout } from "./components/AppLayout";
import { LoadError, NotFound } from "./components/Messages";
import { HomePage } from "./pages/HomePage";
import { LoginPage } from "./pages/LoginPage";
import { SignUpPage } from "./pages/SignUpPage";

const rootRoute = createRootRouteWithContext<{ queryClient: QueryClient }>()({
  component: Outlet,
});

/** Pages for people who are not logged in. Everyone else is sent home. */
const guestRoute = createRoute({
  getParentRoute: () => rootRoute,
  id: "guest",
  validateSearch: (search: Record<string, unknown>): { next?: string } =>
    typeof search.next === "string" ? { next: search.next } : {},
  beforeLoad: async ({ context }) => {
    if (await context.queryClient.fetchQuery(meQuery)) throw redirect({ to: "/" });
  },
});

/**
 * Pages that need a login. This only decides what to show: the API checks every request itself.
 */
const appRoute = createRoute({
  getParentRoute: () => rootRoute,
  id: "app",
  beforeLoad: async ({ context, location }) => {
    if (!(await context.queryClient.fetchQuery(meQuery))) {
      throw redirect({ to: "/login", search: nextSearch(location.href) });
    }
  },
  component: AppLayout,
});

/** Remembers the current page for after the login. */
function nextSearch(href: string): { next?: string } {
  return href === "/" ? {} : { next: href };
}

const routeTree = rootRoute.addChildren([
  guestRoute.addChildren([
    createRoute({ getParentRoute: () => guestRoute, path: "/login", component: LoginPage }),
    createRoute({ getParentRoute: () => guestRoute, path: "/sign-up", component: SignUpPage }),
  ]),
  appRoute.addChildren([
    createRoute({ getParentRoute: () => appRoute, path: "/", component: HomePage }),
  ]),
]);

export const createAppRouter = (queryClient: QueryClient, history?: RouterHistory) =>
  createRouter({
    routeTree,
    history,
    context: { queryClient },
    defaultErrorComponent: LoadError,
    defaultNotFoundComponent: NotFound,
  });

declare module "@tanstack/react-router" {
  interface Register {
    router: ReturnType<typeof createAppRouter>;
  }
}
