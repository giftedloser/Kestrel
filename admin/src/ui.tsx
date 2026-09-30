import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { demoParam, pageUrl, preview, releasePreview, watchPreviews } from "./hub";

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
    <button type="button" className={`${className} ${armed ? "armed" : ""}`} disabled={disabled} title={title} aria-label={armed ? undefined : ariaLabel} onClick={() => (armed ? (setArmed(false), onConfirm()) : setArmed(true))}>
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
          <button type="button" key={String(v)} role="radio" aria-checked={v === value} tabIndex={v === value ? 0 : -1} onClick={() => onChange(v)}>
            {text}
          </button>
        ))}
      </div>
    </div>
  );
}

export function Modal({ title, onClose, children, wide }: { title: string; onClose: () => void; children: ReactNode; wide?: boolean }) {
  const ref = useRef<HTMLDialogElement>(null);
  const back = useRef(document.activeElement as HTMLElement | null); // read before the dialog takes focus
  useEffect(() => {
    ref.current?.showModal();
    ref.current?.querySelector<HTMLElement>("input, select, textarea")?.focus(); // start in the first field, not on Close
    return () => back.current?.focus(); // return to the button that opened it
  }, []);
  return (
    <dialog ref={ref} className={`modal ${wide ? "wide" : ""}`} onClose={onClose} onCancel={onClose} aria-label={title}>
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

export type MenuItem = { label: string; onClick: () => void; disabled?: boolean; danger?: boolean; confirm?: string } | "-";
export type MenuAt = { x: number; y: number; items: MenuItem[] };

/** A right-click menu at the pointer. Closes on a pick, a click elsewhere, Escape, or scrolling. */
export function ContextMenu({ at, onClose }: { at: MenuAt; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [armed, setArmed] = useState(-1);
  const [pos, setPos] = useState({ left: at.x, top: at.y });
  useLayoutEffect(() => {
    const r = ref.current!.getBoundingClientRect(); // keep it inside the window
    setPos({ left: Math.min(at.x, innerWidth - r.width - 8), top: Math.min(at.y, innerHeight - r.height - 8) });
    ref.current!.querySelector<HTMLElement>("button:not(:disabled)")?.focus();
  }, [at]);
  useEffect(() => {
    const away = (e: Event) => !ref.current?.contains(e.target as Node) && onClose();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") { e.stopPropagation(); onClose(); }
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      e.preventDefault();
      const all = [...ref.current!.querySelectorAll<HTMLElement>("button:not(:disabled)")];
      const i = all.indexOf(document.activeElement as HTMLElement);
      all[(i + (e.key === "ArrowDown" ? 1 : -1) + all.length) % all.length]?.focus();
    };
    addEventListener("pointerdown", away, true);
    addEventListener("keydown", key, true);
    addEventListener("scroll", onClose, true);
    addEventListener("resize", onClose);
    addEventListener("blur", onClose);
    return () => {
      removeEventListener("pointerdown", away, true);
      removeEventListener("keydown", key, true);
      removeEventListener("scroll", onClose, true);
      removeEventListener("resize", onClose);
      removeEventListener("blur", onClose);
    };
  }, [onClose]);
  return (
    <div ref={ref} className="menu" role="menu" style={pos} onContextMenu={(e) => e.preventDefault()}>
      {at.items.map((it, i) =>
        it === "-" ? (
          <hr key={i} />
        ) : (
          <button key={i} role="menuitem" className={`${it.danger ? "danger" : ""} ${armed === i ? "armed" : ""}`} disabled={it.disabled}
            onClick={() => (it.confirm && armed !== i ? setArmed(i) : (onClose(), it.onClick()))}>
            {armed === i ? it.confirm : it.label}
          </button>
        ),
      )}
    </div>
  );
}

/** Refresh mounted consumers after any edit to this content. */
export function usePreviewRevision(name?: string) {
  const [revision, setRevision] = useState(0);
  useEffect(() => name ? watchPreviews(name, () => setRevision((n) => n + 1)) : undefined, [name]);
  return revision;
}

/** A thumbnail of a library file, loaded through the app. */
export function Thumb({ name, file, className = "", play }: { name: string; file: string; className?: string; play?: boolean }) {
  const [url, setUrl] = useState("");
  const revision = usePreviewRevision(name);
  useEffect(() => {
    let live = true;
    setUrl("");
    const request = preview(name, file);
    request.then((u) => live && setUrl(u)).catch(() => {});
    return () => {
      live = false;
      releasePreview(name, file, request);
    };
  }, [name, file, revision]);
  if (!url) return <div className={`thumb ${className}`} />;
  return isVideo(file) ? <video className={`thumb ${className}`} src={url} muted playsInline preload="metadata" autoPlay={play} loop={play} /> : <img className={`thumb ${className}`} src={url} alt="" />;
}

/** A library web page drawn at 1920x1080 and scaled to fit. On a card it only runs while the card is on screen. */
export function PagePreview({ name, card }: { name: string; card?: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const [scale, setScale] = useState(0);
  const [shown, setShown] = useState(!card);
  const [src, setSrc] = useState("");
  const revision = usePreviewRevision(name);
  useEffect(() => {
    let live = true;
    let current = "";
    const refresh = () => pageUrl(name).then((url) => { if (live) { current = url; setSrc(url); } }, () => { if (live) setSrc(""); });
    setSrc("");
    refresh();
    // Check without the admin cookie, so an invalid read-only key is detectable.
    const check = async () => {
      if (!current || !shown || document.hidden) return;
      try {
        const response = await fetch(current, { credentials: "omit", cache: "no-store" });
        await response.body?.cancel();
        if (live && response.status === 401) refresh();
      } catch { /* A disconnected hub is retried on the next check. */ }
    };
    const timer = setInterval(check, 60000);
    const focus = () => refresh();
    addEventListener("focus", focus);
    return () => { live = false; clearInterval(timer); removeEventListener("focus", focus); };
  }, [name, revision, shown]);
  useEffect(() => {
    const el = box.current!;
    const ro = new ResizeObserver(([e]) => setScale(e.contentRect.width / 1920));
    ro.observe(el);
    const io = card ? new IntersectionObserver(([e]) => setShown(e.isIntersecting), { rootMargin: "200px" }) : null;
    io?.observe(el);
    return () => {
      ro.disconnect();
      io?.disconnect();
    };
  }, [card]);
  return (
    <div ref={box} className={`page-preview ${card ? "card" : ""}`}>
      {shown && scale > 0 && src && (
        <iframe src={src} sandbox="allow-scripts" title={`Preview of ${name}`} tabIndex={card ? -1 : 0} aria-hidden={card || undefined} style={{ transform: `scale(${scale})` }} />
      )}
    </div>
  );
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
