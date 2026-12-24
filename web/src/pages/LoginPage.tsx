import { Link, useSearch } from "@tanstack/react-router";
import { logIn } from "../api/auth";
import { AuthForm } from "../components/AuthForm";

export function LoginPage() {
  const { next } = useSearch({ from: "/guest/login" });
  return (
    <AuthForm
      title="Log in"
      submitText="Log in"
      submit={logIn}
      passwordKind="current-password"
      next={next}
      footer={
        <>
          New to Hermes?{" "}
          <Link to="/sign-up" search={{ next }}>
            Create an account
          </Link>
        </>
      }
    />
  );
}
