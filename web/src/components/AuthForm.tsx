import { Button, Callout, FormGroup, InputGroup } from "@blueprintjs/core";
import { EyeOff, EyeOpen } from "@blueprintjs/icons";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useRouter } from "@tanstack/react-router";
import { type FormEvent, type ReactNode, useState } from "react";
import { type Credentials, type Me, setMe } from "../api/auth";
import { safeNext } from "../next";
import styles from "./AuthForm.module.css";
import { Logo } from "./Logo";
import { ProductPreview } from "./ProductPreview";

interface Props {
  title: string;
  submitText: string;
  submit: (credentials: Credentials) => Promise<Me>;
  /** Tells password managers whether to fill in a password or suggest one. */
  passwordKind: "current-password" | "new-password";
  passwordHint?: string;
  /** Returns what is wrong with a password, if anything. */
  checkPassword?: (password: string) => string | undefined;
  /** The page to show afterwards. */
  next?: string;
  footer: ReactNode;
}

/** The email and password form behind both the login and the sign-up page. */
export function AuthForm(props: Props) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [isVisible, setIsVisible] = useState(false);
  const [passwordError, setPasswordError] = useState<string>();
  const queryClient = useQueryClient();
  const router = useRouter();

  const mutation = useMutation({
    mutationFn: props.submit,
    onSuccess: (me) => {
      setMe(queryClient, me);
      router.history.push(safeNext(props.next));
    },
  });

  const onSubmit = (event: FormEvent) => {
    event.preventDefault();
    const error = props.checkPassword?.(password);
    setPasswordError(error);
    if (!error) mutation.mutate({ email, password });
  };

  return (
    <div className={styles.page}>
      <main className={styles.formSide}>
        <Logo />

        <form className={styles.form} onSubmit={onSubmit}>
          <h1 className={styles.title}>{props.title}</h1>

          {mutation.error && (
            <Callout className={styles.error} intent="danger" role="alert">
              {mutation.error.message}
            </Callout>
          )}

          <FormGroup label="Email" labelFor="email">
            <InputGroup
              id="email"
              type="email"
              autoComplete="username"
              size="large"
              autoFocus
              required
              value={email}
              onValueChange={setEmail}
            />
          </FormGroup>

          <FormGroup
            label="Password"
            labelFor="password"
            helperText={<span id="password-help">{passwordError ?? props.passwordHint}</span>}
            intent={passwordError ? "danger" : "none"}
          >
            <InputGroup
              id="password"
              type={isVisible ? "text" : "password"}
              autoComplete={props.passwordKind}
              aria-describedby="password-help"
              aria-invalid={passwordError !== undefined}
              intent={passwordError ? "danger" : "none"}
              size="large"
              required
              value={password}
              onValueChange={(value) => {
                setPassword(value);
                setPasswordError(undefined);
              }}
              rightElement={
                <Button
                  variant="minimal"
                  icon={isVisible ? <EyeOff /> : <EyeOpen />}
                  aria-label={isVisible ? "Hide password" : "Show password"}
                  onClick={() => setIsVisible(!isVisible)}
                />
              }
            />
          </FormGroup>

          <Button
            type="submit"
            intent="primary"
            size="large"
            fill
            loading={mutation.isPending}
            text={props.submitText}
          />

          <p className={styles.footer}>{props.footer}</p>
        </form>
      </main>

      <aside className={styles.previewSide}>
        <p className={styles.pitch}>Turn a CSV file into a table you can query with SQL.</p>
        <ProductPreview />
      </aside>
    </div>
  );
}
