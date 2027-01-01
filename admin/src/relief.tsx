import { useLayoutEffect, useRef, type ReactNode } from "react";

/**
 * The Kestrel field: ruled lines that rise over whatever sits on them. Inside a <Field>:
 *   data-rise="60"   lifts an element 60px. The lines climb its sides and it rides on top.
 *   data-hot="true"  turns the lines on top of it blue: this is live. "soft" is a fainter blue: this is coming up.
 *   data-sheer       no slope on the left, for something that carries straight on from what's beside it.
 *   data-clear       keeps the lines out from behind text.
 *   data-lift        on an ancestor: pointing at it or focusing it raises what's inside a little more.
 */
export const LEAN = 0.3; // raised things sit up and slightly right
const EDGE = 16; // how far out the lines start to climb on the left. The right side faces away, so it just drops.
const DROP = 1;
const ramp = (t: number) => (t <= 0 ? 0 : t >= 1 ? 1 : t * t * (3 - 2 * t));
const STEPS = [0, 0.12, 0.25, 0.38, 0.5, 0.62, 0.75, 0.88, 1];

type Slab = { el: HTMLElement; x: number; y: number; r: number; b: number; z: number; from: number; to: number; start: number; hot: string; edge: number };

function mount(root: HTMLElement, canvas: HTMLCanvasElement, gap: number) {
  const g = canvas.getContext("2d")!;
  let slabs: Slab[] = [];
  let clears: number[][] = [];
  let [w, h, dpr, frame] = [0, 0, 1, 0];
  let first = true;
  const still = matchMedia("(prefers-reduced-motion: reduce)");

  const place = (el: HTMLElement) => {
    let [x, y, at] = [0, 0, el as HTMLElement | null];
    while (at && at !== root) {
      x += at.offsetLeft;
      y += at.offsetTop;
      at = at.offsetParent as HTMLElement | null;
    }
    return { x, y, r: x + el.offsetWidth, b: y + el.offsetHeight };
  };
  const goal = (el: HTMLElement) => {
    const rise = Number(el.dataset.rise) || 0;
    return rise && el.closest("[data-lift]")?.matches(":hover, :focus-visible") ? rise + 12 : rise;
  };

  function measure() {
    dpr = Math.min(devicePixelRatio || 1, 2);
    w = root.clientWidth;
    h = root.clientHeight;
    const [cw, ch] = [Math.round(w * dpr), Math.round(h * dpr)];
    if (canvas.width !== cw || canvas.height !== ch) Object.assign(canvas, { width: cw, height: ch });
    const known = new Map(slabs.map((s) => [s.el, s]));
    const now = performance.now();
    slabs = [...root.querySelectorAll<HTMLElement>("[data-rise]")].map((el, i) => {
      const old = known.get(el);
      const to = goal(el);
      const hot = el.dataset.hot ?? "";
      const edge = "sheer" in el.dataset ? 0.01 : EDGE;
      if (old) return Object.assign(old, place(el), { hot, edge }, old.to !== to ? { from: old.z, to, start: now } : {});
      return { el, ...place(el), hot, edge, z: 0, from: 0, to, start: now + (first ? Math.min(i * 45, 500) : 0) };
    });
    first = false;
    clears = [...root.querySelectorAll<HTMLElement>('[data-clear="true"]')].map((el) => { const p = place(el); return [p.x, p.y, p.r - p.x, p.b - p.y]; });
    tick(true);
  }

  function retarget() {
    const now = performance.now();
    for (const s of slabs) {
      const to = goal(s.el);
      if (to !== s.to) Object.assign(s, { from: s.z, to, start: now });
    }
    tick(false);
  }

  function tick(all: boolean) {
    cancelAnimationFrame(frame);
    const step = (full: boolean) => {
      const now = performance.now();
      let [top, bottom, moving] = [Infinity, -Infinity, false];
      for (const s of slabs) {
        const t = still.matches ? 1 : Math.min(1, Math.max(0, now - s.start) / 420);
        const z = s.from + (s.to - s.from) * (1 - (1 - t) ** 4);
        if (t < 1) moving = true;
        if (z !== s.z || full) {
          top = Math.min(top, s.y - Math.max(z, s.z) - 4);
          bottom = Math.max(bottom, s.b + gap);
          s.z = z;
          s.el.style.transform = z ? `translate(${(z * LEAN).toFixed(2)}px, ${(-z).toFixed(2)}px)` : "";
        }
      }
      if (full) draw(0, h);
      else if (bottom > top) draw(Math.max(0, top), Math.min(h, bottom));
      if (moving) frame = requestAnimationFrame(() => step(false));
    };
    step(all);
  }

  /** Redraws the lines between two heights. Each line covers what's behind it, which is what makes the shapes solid. */
  function draw(from: number, until: number) {
    const css = getComputedStyle(root);
    const [bg, line, hot] = ["--bg", "--rule", "--blue"].map((n) => css.getPropertyValue(n).trim());
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.save();
    g.beginPath();
    g.rect(0, from, w, until - from);
    g.clip();
    g.fillStyle = bg;
    g.fillRect(0, from, w, until - from);
    g.lineJoin = "round";
    const reach = Math.max(0, ...slabs.map((s) => s.z));
    for (let y = Math.floor(from / gap) * gap + gap / 2; y < until + reach + gap; y += gap) {
      const on = slabs.filter((s) => s.z > 0.3 && y > s.y && y < s.b);
      if (!on.length) {
        if (y > until + 1) continue;
        g.fillStyle = bg;
        g.fillRect(0, y, w, Math.min(reach, h));
        g.fillStyle = line;
        g.fillRect(0, Math.round(y * dpr) / dpr, w, 1);
        continue;
      }
      const xs = new Set([-2, w + reach]);
      for (const s of on) { for (const t of STEPS) xs.add(s.x - s.edge + t * s.edge); xs.add(s.r).add(s.r + DROP); }
      const path = new Path2D();
      const body = new Path2D();
      let [begun, lastX, lastZ] = [false, 0, 0];
      const front = on.some((s) => y + gap >= s.b);
      for (const x of [...xs].sort((a, b) => a - b)) {
        const z = Math.max(0, ...on.map((s) => Math.min(ramp((x - s.x + s.edge) / s.edge), ramp((s.r + DROP - x) / DROP)) * s.z));
        const at = [x + z * LEAN, y - z] as const;
        if (!begun) path.moveTo(...at);
        else if (!front && x - lastX <= DROP && lastZ - z > 2) {
          // Only the frontmost line shows its drop. Behind it, the side is one straight edge down.
          path.lineTo(lastX + lastZ * LEAN, y - lastZ + gap);
          path.moveTo(...at);
          body.lineTo(lastX + lastZ * LEAN, y);
        } else path.lineTo(...at);
        if (begun) body.lineTo(...at);
        else body.moveTo(...at);
        [begun, lastX, lastZ] = [true, x, z];
      }
      body.lineTo(w + reach, y + reach);
      body.lineTo(-2, y + reach);
      g.fillStyle = bg;
      g.fill(body);
      g.strokeStyle = line;
      g.lineWidth = 1;
      g.stroke(path);
      for (const s of on) {
        if (s.hot !== "true" && s.hot !== "soft") continue;
        g.fillStyle = hot;
        g.globalAlpha = s.hot === "soft" ? 0.5 : 1;
        g.fillRect(s.x + s.z * LEAN, y - s.z - 1, s.r - s.x, s.hot === "soft" ? 1.5 : 2);
        g.globalAlpha = 1;
      }
    }
    g.fillStyle = bg;
    for (const [x, y, cw, ch] of clears) g.fillRect(x, y, cw, ch);
    g.restore();
  }

  const resized = new ResizeObserver(measure);
  resized.observe(root);
  const changed = new MutationObserver((list) => list.some((m) => m.type === "attributes" || m.target !== canvas) && measure());
  changed.observe(root, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["data-rise", "data-hot", "data-clear", "data-sheer", "data-at", "class"] });
  const themed = new MutationObserver(measure);
  themed.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  const dark = matchMedia("(prefers-color-scheme: dark)");
  dark.addEventListener("change", measure);
  const events = ["pointerover", "pointerout", "focusin", "focusout"] as const;
  for (const e of events) root.addEventListener(e, retarget);
  let alive = true;
  document.fonts.ready.then(() => alive && measure());
  return () => {
    alive = false;
    cancelAnimationFrame(frame);
    resized.disconnect();
    changed.disconnect();
    themed.disconnect();
    dark.removeEventListener("change", measure);
    for (const e of events) root.removeEventListener(e, retarget);
  };
}

export function Field({ children, className = "", gap = 9 }: { children?: ReactNode; className?: string; gap?: number }) {
  const root = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  useLayoutEffect(() => mount(root.current!, canvas.current!, gap), [gap]);
  return (
    <div ref={root} className={`relief ${className}`}>
      <canvas ref={canvas} aria-hidden="true" />
      {children}
    </div>
  );
}
