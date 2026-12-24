import { Button, Menu, MenuDivider, MenuItem, OverlayToaster, PopoverNext, Tag } from "@blueprintjs/core";
import { CaretDown, Console, Database, Home, LogOut } from "@blueprintjs/icons";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, Outlet, useRouter } from "@tanstack/react-router";
import { type ReactNode, useEffect } from "react";
import { logOut, type Me, meQuery, setMe } from "../api/auth";
import styles from "./AppLayout.module.css";
import { Logo } from "./Logo";

/** The frame around every page that needs a login. */
export function AppLayout() {
  const { data: me } = useQuery(meQuery);
  const router = useRouter();

  // The session ended while the page was open. The route's own check then leads to the login
  // page. Redirecting from here would loop: this stays visible until the new page is ready.
  useEffect(() => {
    if (!me) void router.invalidate();
  }, [me, router]);

  if (!me) return null;

  return (
    <div className={styles.layout}>
      <header className={styles.logo}>
        <Logo />
      </header>

      <nav className={styles.nav} aria-label="Main">
        <Link to="/" className={styles.link} activeProps={{ className: styles.active }}>
          <Home />
          Home
        </Link>
        <Upcoming icon={<Database />} text="Catalog" />
        <Upcoming icon={<Console />} text="SQL editor" />
      </nav>

      <div className={styles.account}>
        <AccountMenu me={me} />
      </div>

      <main className={styles.main}>
        <Outlet />
      </main>
    </div>
  );
}

/** A page that does not exist yet. */
function Upcoming({ icon, text }: { icon: ReactNode; text: string }) {
  return (
    <span className={styles.upcoming}>
      {icon}
      {text}
      <Tag minimal className={styles.tag}>
        Soon
      </Tag>
    </span>
  );
}

const toaster = OverlayToaster.create({ position: "top" });

function AccountMenu({ me }: { me: Me }) {
  const queryClient = useQueryClient();
  const { mutate, isPending } = useMutation({
    mutationFn: logOut,
    onSuccess: () => setMe(queryClient, null),
    // Staying on the page matters here: the session still works.
    onError: async (error) =>
      (await toaster).show({ intent: "danger", message: `You're still logged in. ${error.message}` }),
  });

  return (
    <PopoverNext
      fill
      // Not `Popover`: that one is misplaced under React 19.
      placement="top-start"
      arrow={false}
      animation="minimal"
      content={
        <Menu>
          <MenuDivider title={`Role: ${me.role}`} />
          <MenuItem icon={<LogOut />} text="Log out" onClick={() => mutate()} />
        </Menu>
      }
    >
      <Button
        variant="minimal"
        size="large"
        fill
        alignText="start"
        ellipsizeText
        className={styles.accountButton}
        icon={<span className={styles.avatar}>{me.email.charAt(0).toUpperCase()}</span>}
        endIcon={<CaretDown />}
        text={me.email}
        loading={isPending}
      />
    </PopoverNext>
  );
}
