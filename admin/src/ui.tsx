import { useEffect, useRef, useState, type ReactNode } from "react";
import { demoParam, preview } from "./hub";

const days = (s: number) => {
  const d = Math.round(s / 86400);
  return `${d} ${d === 1 ? "day" : "days"}`;
};
export const ago = (s: number) =>
  s < 60 ? `${Math.max(1, Math.round(s))} sec ago` : s < 3600 ? `${Math.round(s / 60)} min ago` : s < 86400 ? `${Math.round(s / 3600)} hr ago` : `${days(s)} ago`;
export const span = (s = 0) => (s < 3600 ? `${Math.round(s / 60)} min` : s < 86400 ? `${Math.round(s / 3600)} hr` : days(s));
export const size = (b: number) => (b < 1024 * 1024 ? `${Math.max(1, Math.round(b / 1024))} KB` : `${(b / 1024 / 1024).toFixed(1)} MB`);
export const isVideo = (f: string) => /\.(mp4|webm)$/i.test(f);

export type Say = (text: string, err?: boolean) => void;

/** A button that needs a second click within 4 seconds. */
export function ConfirmButton({ className = "btn", label, confirm, onConfirm, disabled, title, ariaLabel }: { className?: string; label: React.ReactNode; confirm: string; onConfirm: () => void; disabled?: boolean; title?: string; ariaLabel?: string }) {
  const [armed, setArmed] = useState(false);
  useEffect(() => {
    if (!armed) return;
    const t = setTimeout(() => setArmed(false), 4000);
    return () => clearTimeout(t);
  }, [armed]);
  return (
    <button className={`${className} ${armed ? "armed" : ""}`} disabled={disabled} title={title} aria-label={armed ? undefined : ariaLabel} onClick={() => (armed ? (setArmed(false), onConfirm()) : setArmed(true))}>
      {armed ? confirm : label}
    </button>
  );
}

export function Seg<T extends string | number>({ label, value, options, onChange, cols }: { label: string; value: T; options: [T, string][]; onChange: (v: T) => void; cols?: number }) {
  return (
    <div className="field">
      <span>{label}</span>
      <div className={`seg ${cols ? "grid" : ""}`} role="radiogroup" aria-label={label} style={cols ? { gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` } : undefined}
        onKeyDown={(e) => {
          // Arrow keys move the choice, like any radio group.
          const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
          if (!step) return;
          e.preventDefault();
          const i = (options.findIndex(([v]) => v === value) + step + options.length) % options.length;
          onChange(options[i][0]);
          (e.currentTarget.children[i] as HTMLElement).focus();
        }}>
        {options.map(([v, text]) => (
          <button key={String(v)} role="radio" aria-checked={v === value} tabIndex={v === value ? 0 : -1} onClick={() => onChange(v)}>
            {text}
          </button>
        ))}
      </div>
    </div>
  );
}

export function Modal({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  const back = useRef(document.activeElement as HTMLElement | null); // read before the dialog takes focus
  useEffect(() => {
    ref.current?.showModal();
    ref.current?.querySelector<HTMLElement>("input, select, textarea")?.focus(); // start in the first field, not on Close
    return () => back.current?.focus(); // return to the button that opened it
  }, []);
  return (
    <dialog ref={ref} className="modal" onClose={onClose} onCancel={onClose} aria-label={title}>
      <div className="modal-head">
        <h2>{title}</h2>
        <button className="icon-btn" aria-label="Close" onClick={onClose}>
          <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg>
        </button>
      </div>
      {children}
    </dialog>
  );
}

/** A thumbnail of a library file, loaded through the app. */
export function Thumb({ name, file, className = "" }: { name: string; file: string; className?: string }) {
  const [url, setUrl] = useState("");
  useEffect(() => {
    let live = true;
    preview(name, file).then((u) => live && setUrl(u)).catch(() => {});
    return () => {
      live = false;
    };
  }, [name, file]);
  if (!url) return <div className={`thumb ${className}`} />;
  return isVideo(file) ? <video className={`thumb ${className}`} src={url} muted playsInline preload="metadata" /> : <img className={`thumb ${className}`} src={url} alt="" />;
}

export function PageGlyph() {
  return (
    <svg viewBox="0 0 24 24" width="28" height="28" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round">
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <path d="M3 8h18M7 12h6M7 15h10" />
    </svg>
  );
}

// Which folds are open, remembered while the app is open so each screen's panel opens the same way.
const foldState = new Map<string, boolean>();

/** A section of the details panel that collapses to one summary line. */
export function Fold({ id, title, summary, children, defaultOpen = false }: { id: string; title: string; summary?: ReactNode; children: ReactNode; defaultOpen?: boolean }) {
  const [open, setOpen] = useState(foldState.get(id) ?? (defaultOpen || demoParam("folds") !== null));
  const toggle = () => {
    foldState.set(id, !open);
    setOpen(!open);
  };
  return (
    <section className={`fold ${open ? "open" : ""}`} aria-label={title}>
      <button className="fold-head" aria-expanded={open} onClick={toggle}>
        <span className="fold-title">{title}</span>
        {!open && summary && <span className="fold-sum">{summary}</span>}
        <svg className="fold-chev" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M9 6l6 6-6 6" stroke="currentColor" strokeWidth="2" fill="none" strokeLinecap="round" strokeLinejoin="round" /></svg>
      </button>
      {open && <div className="fold-body">{children}</div>}
    </section>
  );
}

/** Closes a slide-over panel from its top corner on narrow windows. */
export function SheetClose({ onClose }: { onClose: () => void }) {
  return (
    <button className="icon-btn sheet-close" aria-label="Close details" onClick={onClose}>
      <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg>
    </button>
  );
}
