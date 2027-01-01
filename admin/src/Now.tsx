import { useEffect, useMemo, useRef, useState } from "react";
import type { HubState, Player } from "./hub";
import { clock, outlook, useTime } from "./schedule";
import { title, usePicture, useShot } from "./picture";
import { LEAD, setRows, useFont, useWidth, widthOf } from "./type";
import { Foot } from "./Foot";

export type Kind = "live" | "updating" | "empty" | "offline";
export const kindOf = (p: Player): Kind => (!p.online ? "offline" : !p.release ? "empty" : p.synced ? "live" : "updating");
export const nameOf = (p: Player) => p.label || p.host;

/** When a screen went quiet, said the way a person would. */
export function quiet(p: Player) {
  if (!p.seen) return "hasn't connected yet";
  const [d, today] = [new Date(p.seen * 1000), new Date()];
  const time = clock(d.getHours() * 60 + d.getMinutes());
  if (d.toDateString() === today.toDateString()) return `went quiet at ${time}`;
  today.setDate(today.getDate() - 1);
  return d.toDateString() === today.toDateString() ? `went quiet yesterday at ${time}` : `went quiet on ${d.toLocaleDateString([], { month: "long", day: "numeric" })}`;
}

/** One line on what a screen is doing. */
export function doing(p: Player, all: string[], day: number, at: number) {
  const kind = kindOf(p);
  if (kind === "offline") return quiet(p);
  if (kind === "empty") return "has nothing to show yet";
  if (kind === "updating") return `is changing to ${title(p.content ?? "", all)}`;
  const { now, until } = outlook(p, day, at);
  const on = p.showing_content ?? now?.content ?? p.content ?? "";
  return `shows ${title(on, all)}${until !== undefined && now?.content === on ? ` until ${clock(until)}` : ""}`;
}

function Name({ p, hub, size, onOpen, onMenu, onOver }: { p: Player; hub: HubState; size: number; onOpen: () => void; onMenu: (e: React.MouseEvent) => void; onOver: (on: boolean) => void }) {
  const kind = kindOf(p);
  const { at, day } = useTime();
  const shot = useShot(p, hub.now);
  const picture = usePicture(p.showing_content ?? p.content);
  const fill = kind === "live" ? shot || picture : "";
  return (
    <button className={`name ${kind} ${fill ? "filled" : ""}`} data-host={p.host} onClick={onOpen} onContextMenu={onMenu} aria-label={`${nameOf(p)} ${doing(p, hub.content, day, at)}`}
      onPointerEnter={() => onOver(true)} onPointerLeave={() => onOver(false)} onFocus={(e) => e.currentTarget.matches(":focus-visible") && onOver(true)} onBlur={() => onOver(false)}
      style={{ fontSize: size, backgroundImage: fill ? `url("${fill}")` : undefined }}>{nameOf(p)}</button>
  );
}

const words = ["No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten", "Eleven", "Twelve"];
export const count = (n: number, first = false) => { const w = words[n] ?? String(n); return first ? w : w.toLowerCase(); };

/** Every screen's name, as big as the window allows, with what it's showing inside the letters. */
export function Now({ hub, lost, onOpen, onMenu, onAdd, onAddContent, onRefreshAll }: { hub: HubState; lost: boolean; onOpen: (host: string) => void; onMenu: (e: React.MouseEvent, p: Player) => void; onAdd: () => void; onAddContent: () => void; onRefreshAll: React.ReactNode }) {
  const [only, setOnly] = useState<Kind | "">("");
  const [group, setGroup] = useState("");
  const [query, setQuery] = useState("");
  const [over, setOver] = useState("");
  const search = useRef<HTMLInputElement>(null);
  const { at, day } = useTime();
  const font = useFont();
  const [wall, width] = useWidth<HTMLDivElement>();
  const [tall, setTall] = useState(innerHeight);
  useEffect(() => {
    const size = () => setTall(innerHeight);
    const key = (e: KeyboardEvent) => {
      if (e.key !== "/" || (e.target as HTMLElement).closest?.("input, textarea, select, dialog")) return;
      e.preventDefault();
      search.current?.focus();
    };
    addEventListener("resize", size);
    addEventListener("keydown", key);
    return () => { removeEventListener("resize", size); removeEventListener("keydown", key); };
  }, []);

  const groups = useMemo(() => [...new Set(hub.players.map((p) => p.group).filter((g): g is string => !!g))].sort((a, b) => a.localeCompare(b)), [hub.players]);
  const q = query.trim().toLowerCase();
  const order = [...hub.players].sort((a, b) => (a.group ?? "\uffff").localeCompare(b.group ?? "\uffff"));
  const shown = order.filter((p) => (!only || kindOf(p) === only) && (!group || p.group === group) && (!q || [p.host, p.label, p.group, p.location, p.content, p.showing_content].some((v) => v?.toLowerCase().includes(q))));
  const names = shown.length ? shown.map(nameOf) : [q ? query.trim() : hub.players.length ? "Nobody" : "No screens"];
  const key = names.join("\n");
  const rows = useMemo(() => setRows(names.map(widthOf), width, Math.max(160, tall - 178), width < 620 ? 40 : 46), [key, width, tall, font]);
  const n = (k: Kind) => hub.players.filter((p) => kindOf(p) === k);
  const pointed = shown.find((p) => p.host === over);

  const states = ([["live", "live"], ["updating", "changing"], ["empty", "waiting for something to show"]] as [Kind, string][]).filter(([k]) => n(k).length);
  const off = n("offline");
  const toggle = (k: Kind) => setOnly(only === k ? "" : k);
  const sentence = lost ? <>The hub isn't answering. <span className="quiet">Screens keep playing what they have.</span></>
    : pointed ? <>{nameOf(pointed)} {doing(pointed, hub.content, day, at)}.</>
    : !hub.players.length ? (hub.content.length ? <>Plug in a screen, or <button className="word" onClick={onAdd}>add one by name</button>.</> : <>Start by <button className="word" onClick={onAddContent}>adding something to show</button>.</>)
    : !shown.length ? <>{q ? "No screen matches that." : "No screens like that right now."} <button className="word" onClick={() => { setOnly(""); setGroup(""); setQuery(""); }}>Show them all</button></>
    : (
      <>
        {states.map(([k, word], i) => (
          <span key={k}>{i > 0 && (i === states.length - 1 && !off.length ? " and " : ", ")}<button className="word" aria-pressed={only === k} onClick={() => toggle(k)}>{count(n(k).length, i === 0)}{i === 0 ? (n(k).length === 1 ? " screen" : " screens") : ""}</button> {word}</span>
        ))}
        {off.length > 0 && <>{states.length > 0 && ", "}<button className="word bad" aria-pressed={only === "offline"} onClick={() => toggle("offline")}>{off.length === 1 ? nameOf(off[0]) : `${count(off.length, !states.length)}${states.length ? "" : " screens"}`}</button> {off.length === 1 ? quiet(off[0]) : "offline"}</>}.
      </>
    );

  return (
    <main className="now">
      <div ref={wall} className={`names ${pointed ? "pointing" : ""} ${shown.length ? "" : "vacant"}`}>
        {font && rows.map((r) => (
          <div key={r.from} className="names-row" style={{ height: shown.length ? r.size * LEAD + r.air : undefined, justifyContent: r.full && r.to - r.from > 1 ? "space-between" : "flex-start", gap: r.full ? 0 : r.size * 0.25 }}>
            {shown.length ? shown.slice(r.from, r.to).map((p) => (
              <Name key={p.host} p={p} hub={hub} size={r.size} onOpen={() => onOpen(p.host)} onMenu={(e) => onMenu(e, p)} onOver={(on) => setOver(on ? p.host : "")} />
            )) : <span className="name offline" style={{ fontSize: r.size }} aria-hidden="true">{names[0]}</span>}
          </div>
        ))}
      </div>
      <Foot say={sentence} bad={lost} tools={hub.players.length > 0 && (
        <>
          <input ref={search} className="find" type="search" value={query} onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === "Escape" && query && (e.stopPropagation(), setQuery(""))} placeholder="Find a screen" aria-label="Find a screen" title="Press / to search" />
          {groups.length > 0 && (
            <select className="tool" aria-label="Group" value={group} onChange={(e) => setGroup(e.target.value)}>
              <option value="">Every group</option>
              {groups.map((g) => <option key={g} value={g}>{g}</option>)}
            </select>
          )}
          <button className="tool" onClick={onAdd}>Add a screen</button>
          {onRefreshAll}
        </>
      )} />
    </main>
  );
}
