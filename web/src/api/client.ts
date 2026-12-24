/** A failed request. `code` is the API's stable error code, such as `email_taken`. */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message);
    this.name = "ApiError";
  }
}

/** Sends a request to our API. The browser adds the session cookie by itself. */
export async function request<T>(method: "GET" | "POST", path: string, body?: unknown): Promise<T> {
  let response: Response;
  try {
    response = await fetch(path, {
      method,
      headers: body === undefined ? undefined : { "content-type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch {
    throw unreachable(0);
  }

  if (response.ok) {
    return (response.status === 204 ? undefined : await response.json()) as T;
  }
  throw await toError(response);
}

async function toError(response: Response): Promise<ApiError> {
  const { status } = response;
  const body: unknown = await response.json().catch(() => null);

  // Every error of ours has this shape. Anything else came from a proxy in between.
  if (!isErrorBody(body)) return unreachable(status);

  if (status === 429) {
    const seconds = Number(response.headers.get("retry-after")) || 60;
    return new ApiError(status, body.error, `Too many attempts. Try again in ${seconds} seconds.`);
  }
  return new ApiError(status, body.error, sentence(body.message));
}

function isErrorBody(body: unknown): body is { error: string; message: string } {
  return (
    typeof body === "object" &&
    body !== null &&
    "error" in body &&
    typeof body.error === "string" &&
    "message" in body &&
    typeof body.message === "string"
  );
}

function unreachable(status: number): ApiError {
  return new ApiError(status, "unreachable", "Can't reach the Hermes server. Try again in a moment.");
}

/** The API writes messages like log lines: lowercase, without a full stop. */
function sentence(text: string): string {
  return `${text.charAt(0).toUpperCase()}${text.slice(1)}.`;
}
