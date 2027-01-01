import { useEffect, useRef, type ReactNode } from "react";
import { useFont, useWidth, widthOf } from "./type";

/** The top of a screen's or a sheet's own page: its picture edge to edge, and its name cut out of the bottom of it. */
export function Stage({ name, label, left, right, children, kind = "" }: { name: string; label?: string; left: ReactNode; right?: ReactNode; children?: ReactNode; kind?: string }) {
  const [ref, width] = useWidth<HTMLDivElement>();
  const font = useFont();
  const head = useRef<HTMLHeadingElement>(null);
  useEffect(() => head.current?.focus({ preventScroll: true }), [name]);
  const size = Math.min((width * 0.93) / widthOf(name), width * 0.19, innerHeight * 0.34);
  return (
    <div ref={ref} className={`stage ${kind}`}>
      <div className="stage-picture">{children}</div>
      <nav className="notch left">{left}</nav>
      {right && <nav className="notch right">{right}</nav>}
      <h1 ref={head} tabIndex={-1} aria-label={label ?? name} style={{ fontSize: font && width ? size : 0 }}>{name}</h1>
    </div>
  );
}
