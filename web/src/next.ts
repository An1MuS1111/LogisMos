/**
 * Where to go after logging in. Anything that would leave this site is replaced by the home
 * page, so a crafted login link cannot send people to a fake one.
 */
export function safeNext(next: string | undefined, origin = window.location.origin): string {
  if (!next?.startsWith("/")) return "/";
  try {
    const url = new URL(next, origin);
    return url.origin === origin ? url.pathname + url.search + url.hash : "/";
  } catch {
    return "/";
  }
}
