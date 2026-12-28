import { Lock } from "lucide-react";
import type { ButtonHTMLAttributes, ReactNode } from "react";
import type { Risk } from "../api";

export function Button({ primary, className = "", ...p }: ButtonHTMLAttributes<HTMLButtonElement> & { primary?: boolean }) {
  const look = primary ? "bg-accent text-on-accent font-medium hover:opacity-90" : "bg-surface border border-line hover:bg-raise";
  return <button type="button" {...p} className={`h-8 rounded-lg px-3.5 whitespace-nowrap transition disabled:opacity-45 disabled:pointer-events-none ${look} ${className}`} />;
}

export function Segmented<T extends string>({ label, value, options, onChange, disabled }: {
  label: string; value: T; options: [T, string][]; onChange: (v: T) => void; disabled?: boolean;
}) {
  return (
    <div role="group" aria-label={label} className="flex h-8 rounded-lg bg-raise p-0.5">
      {options.map(([v, text]) => (
        <button key={v} type="button" disabled={disabled} aria-pressed={v === value} onClick={() => onChange(v)}
          className={`rounded-md px-3 transition disabled:opacity-50 ${v === value ? "bg-surface shadow-sm" : "text-muted hover:text-ink"}`}>{text}</button>
      ))}
    </div>
  );
}

export function Page({ title, sub, actions, children, footer }: {
  title: string; sub?: ReactNode; actions?: ReactNode; children: ReactNode; footer?: ReactNode;
}) {
  return (
    <div className="flex h-full flex-col">
      <header data-tauri-drag-region className="flex shrink-0 items-end justify-between gap-6 px-8 pt-10 pb-5">
        <div className="pointer-events-none min-w-0">
          <h1 className="text-[22px] leading-7 font-semibold tracking-tight">{title}</h1>
          {sub && <p className="mt-0.5 text-muted">{sub}</p>}
        </div>
        {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto px-8 pb-8">{children}</div>
      {footer && <footer className="flex shrink-0 items-center justify-between gap-4 border-t border-line bg-surface px-8 py-3">{footer}</footer>}
    </div>
  );
}

export const Card = ({ children, className = "" }: { children: ReactNode; className?: string }) => (
  <div className={`overflow-hidden rounded-xl border border-line bg-surface ${className}`}>{children}</div>
);

export const Notice = ({ children }: { children: ReactNode }) => (
  <p className="mb-4 rounded-lg bg-raise px-3.5 py-2.5 text-muted">{children}</p>
);

export const Empty = ({ title, children, action }: { title: string; children?: ReactNode; action?: ReactNode }) => (
  <div className="grid h-full min-h-60 place-content-center justify-items-center gap-1 text-center">
    <p className="text-[15px] font-medium">{title}</p>
    <p className="max-w-80 text-muted">{children}</p>
    {action && <div className="mt-4">{action}</div>}
  </div>
);

export const ViewOnly = () => <span className="shrink-0 rounded-md border border-line px-1.5 text-[11px] text-muted">View only</span>;

/** Stands where the checkbox would be, so a locked row doesn't look like a broken one. */
export const Locked = () => <span className="grid w-[15px] shrink-0 place-items-center text-muted"><Lock size={12} aria-hidden /></span>;

const RISK: Record<Risk, string> = { safe: "Safe", review: "Review", personal: "Personal" };
export const RiskTag = ({ risk }: { risk: Risk }) => (
  <span className={`rounded-md px-1.5 py-px text-[11px] ${risk === "safe" ? "bg-raise text-accent" : risk === "personal" ? "bg-raise text-note" : "bg-raise text-muted"}`}>{RISK[risk]}</span>
);
