import { createContext, useContext, type ReactNode } from "react";

export type View = "now" | "day" | "library";
export const Places = createContext<{ view: View; go: (v: View) => void; message: () => void; settings: () => void }>({ view: "now", go: () => {}, message: () => {}, settings: () => {} });
const PLACES: [View, string][] = [["now", "Now"], ["day", "Day"], ["library", "Library"]];

/** The bottom of every view: one sentence that says how things are or what you're about to do, and the ways on from here. */
export function Foot({ say, tools, bad }: { say: ReactNode; tools?: ReactNode; bad?: boolean }) {
  const { view, go, message, settings } = useContext(Places);
  return (
    <footer className="foot">
      <p className={`say ${bad ? "bad" : ""}`}>{say}</p>
      <nav aria-label="Views">
        {PLACES.map(([v, name]) => <button key={v} aria-current={view === v ? "page" : undefined} onClick={() => go(v)}>{name}</button>)}
      </nav>
      <div className="tools">{tools}<button className="tool" onClick={message}>Put up a message</button><button className="tool" onClick={settings}>Settings</button></div>
    </footer>
  );
}
