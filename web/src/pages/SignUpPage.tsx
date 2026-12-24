import { Link, useSearch } from "@tanstack/react-router";
import { signUp } from "../api/auth";
import { AuthForm } from "../components/AuthForm";

// The API has the final say. Checking here too gives an answer without a request.
const MIN_LENGTH = 15;
const MAX_LENGTH = 128;

function checkPassword(password: string): string | undefined {
  // Counts characters like the API does: `length` would count an emoji twice.
  const length = [...password].length;
  if (length < MIN_LENGTH) return `Use at least ${MIN_LENGTH} characters. You have ${length}.`;
  if (length > MAX_LENGTH) return `Use at most ${MAX_LENGTH} characters. You have ${length}.`;
}

export function SignUpPage() {
  const { next } = useSearch({ from: "/guest/sign-up" });
  return (
    <AuthForm
      title="Create your account"
      submitText="Create account"
      submit={signUp}
      passwordKind="new-password"
      passwordHint={`At least ${MIN_LENGTH} characters. A few random words work well.`}
      checkPassword={checkPassword}
      next={next}
      footer={
        <>
          Already have an account?{" "}
          <Link to="/login" search={{ next }}>
            Log in
          </Link>
        </>
      }
    />
  );
}
