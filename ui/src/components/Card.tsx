// The web's components/ui/Card.tsx: a surface with a hairline and a title.

import type { ReactNode } from "react";

export function Card({ title, icon, children }: { title: string; icon?: ReactNode; children: ReactNode }) {
  return (
    <section aria-label={title} className="rounded-xl border border-fg/[0.08] bg-card">
      <h2 className="flex items-center gap-2 p-5 pb-0 text-base font-semibold text-fg">
        {icon}
        {title}
      </h2>
      <div className="p-5 pt-3">{children}</div>
    </section>
  );
}

/** Loading and error lines shared by the pages that read their own data. */
export function PageState({ error }: { error: string | null }) {
  return error ? (
    <div className="rounded-lg border border-neg/40 bg-card p-4 text-sm text-neg">{error}</div>
  ) : (
    <p className="text-fg-3">Loading…</p>
  );
}
