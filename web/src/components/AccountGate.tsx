import type { ComponentChildren } from "preact";

/** Gate screen shown while the browser session is loading, missing, expired, or unreachable. */
export function AccountGate({
  eyebrow,
  title,
  children,
  role,
}: {
  eyebrow: string;
  title: string;
  children: ComponentChildren;
  role?: "status" | "alert";
}) {
  return (
    <main class="account-gate">
      <section class="deck-panel account-gate-panel" role={role}>
        <p class="eyebrow">{eyebrow}</p>
        <h1>{title}</h1>
        {children}
      </section>
      <footer className="cabinet-footer">Passkey и данные сессии не сохраняются в браузере.</footer>
    </main>
  );
}
