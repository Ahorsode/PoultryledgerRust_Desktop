import { ChevronRight, Home } from "lucide-react";

/** The web's `Breadcrumbs`: the home icon, then each step. */
export function Breadcrumbs({ items, onHome }: { items: { label: string; onClick?: () => void }[]; onHome: () => void }) {
  return (
    <nav aria-label="Breadcrumb" className="mb-6 flex flex-wrap items-center gap-x-3 gap-y-1 text-lg font-medium text-fg-2">
      <button type="button" onClick={onHome} className="group flex items-center gap-1 transition-colors hover:text-fg">
        <Home className="h-5 w-5 transition-transform" aria-label="Dashboard" />
      </button>
      {items.map((item, index) => (
        <span key={index} className="contents">
          <ChevronRight className="h-5 w-5 text-fg-3" aria-hidden="true" />
          {item.onClick ? (
            <button type="button" onClick={item.onClick} className="transition-colors hover:text-fg">
              {item.label}
            </button>
          ) : (
            <span aria-current="page" className="font-semibold text-fg">
              {item.label}
            </span>
          )}
        </span>
      ))}
    </nav>
  );
}
