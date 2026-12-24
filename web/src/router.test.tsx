// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, RouterProvider } from "@tanstack/react-router";
import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { type Me, setMe } from "./api/auth";
import { createAppRouter } from "./router";

const ME: Me = { user_id: "u", email: "rafi@x.com", tenant_id: "t", role: "owner" };

/** Opens the app at `path`, with the API saying who is logged in. */
function open(path: string, me: Me | null) {
  vi.stubGlobal("scrollTo", () => {});
  vi.stubGlobal("fetch", async () =>
    me
      ? Response.json(me)
      : Response.json({ error: "not_logged_in", message: "please log in" }, { status: 401 }),
  );

  const queryClient = new QueryClient();
  const router = createAppRouter(queryClient, createMemoryHistory({ initialEntries: [path] }));
  render(
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  return { queryClient, router };
}

const loginPage = () => screen.findByRole("heading", { name: "Log in" });

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

test("asks for a login, then remembers where you were going", async () => {
  const { router } = open("/?tab=a", null);
  await loginPage();
  expect(router.state.location.search).toEqual({ next: "/?tab=a" });
});

test("shows the login page when the session ends", async () => {
  const { queryClient, router } = open("/", ME);
  await screen.findByText("rafi@x.com");

  act(() => setMe(queryClient, null));
  await loginPage();
  expect(router.state.location.href).toBe("/login");
});

test("keeps logged-in users off the login page", async () => {
  const { router } = open("/login", ME);
  await screen.findByText("rafi@x.com");
  expect(router.state.location.pathname).toBe("/");
});
