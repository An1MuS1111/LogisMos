import { afterEach, expect, test, vi } from "vitest";
import { ApiError, request } from "./client";

function reply(status: number, body: string | null, headers?: HeadersInit) {
  vi.stubGlobal("fetch", async () => new Response(body, { status, headers }));
}

const failure = () => request("POST", "/api/x", {}).catch((error: unknown) => error);

afterEach(() => vi.unstubAllGlobals());

test("returns the body, or nothing for 204", async () => {
  reply(200, '{"a":1}');
  expect(await request("GET", "/api/x")).toEqual({ a: 1 });
  reply(204, null);
  expect(await request("POST", "/api/x")).toBeUndefined();
});

test("keeps the API's error code and makes the message readable", async () => {
  reply(409, '{"error":"email_taken","message":"this email is already registered"}');
  expect(await failure()).toEqual(
    new ApiError(409, "email_taken", "This email is already registered."),
  );
});

test("says how long to wait when rate limited", async () => {
  reply(429, '{"error":"too_many_requests","message":"slow down"}', { "retry-after": "5" });
  expect(await failure()).toMatchObject({ message: "Too many attempts. Try again in 5 seconds." });
});

test("anything that is not our API counts as unreachable", async () => {
  for (const body of ["", "<html>Bad gateway</html>", "null", '{"error":1}']) {
    reply(502, body);
    expect(await failure()).toMatchObject({ code: "unreachable" });
  }
  vi.stubGlobal("fetch", async () => {
    throw new TypeError("Failed to fetch");
  });
  expect(await failure()).toMatchObject({ code: "unreachable" });
});
