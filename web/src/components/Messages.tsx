import { Button, NonIdealState } from "@blueprintjs/core";
import { Error as ErrorIcon, Search } from "@blueprintjs/icons";
import { type ErrorComponentProps, Link, useRouter } from "@tanstack/react-router";

export function LoadError({ error }: ErrorComponentProps) {
  const router = useRouter();
  return (
    <NonIdealState
      icon={<ErrorIcon size={40} />}
      title="This page couldn't load"
      description={error instanceof Error ? error.message : undefined}
      action={<Button text="Try again" onClick={() => router.invalidate()} />}
    />
  );
}

export function NotFound() {
  return (
    <NonIdealState
      icon={<Search size={40} />}
      title="Page not found"
      action={<Link to="/">Go to the home page</Link>}
    />
  );
}
