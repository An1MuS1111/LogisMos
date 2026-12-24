import { queryOptions, type QueryClient } from "@tanstack/react-query";
import { ApiError, request } from "./client";

export interface Me {
  user_id: string;
  email: string;
  tenant_id: string;
  role: "owner" | "admin" | "editor" | "viewer";
}

export interface Credentials {
  email: string;
  password: string;
}

/** Who is logged in, or `null`. */
export const meQuery = queryOptions({
  queryKey: ["me"],
  queryFn: async (): Promise<Me | null> => {
    try {
      return await request<Me>("GET", "/api/me");
    } catch (error) {
      if (isLoggedOut(error)) return null;
      throw error;
    }
  },
  staleTime: 60_000,
});

export const logIn = (credentials: Credentials) =>
  request<Me>("POST", "/api/auth/login", credentials);

export async function signUp(credentials: Credentials): Promise<Me> {
  await request("POST", "/api/auth/sign-up", credentials);
  return logIn(credentials);
}

export const logOut = () => request<void>("POST", "/api/auth/logout");

export function isLoggedOut(error: unknown): boolean {
  return error instanceof ApiError && error.code === "not_logged_in";
}

/** Switches user, forgetting everything loaded for the previous one. */
export function setMe(queryClient: QueryClient, me: Me | null) {
  queryClient.setQueryData(meQuery.queryKey, me);
  queryClient.removeQueries({ predicate: (query) => query.queryKey[0] !== meQuery.queryKey[0] });
}
