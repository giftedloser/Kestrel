import { useContext, useState, type ReactNode } from "react";
import { act, editScreen, type HubState, type Player } from "./hub";
import { clock, dayOf, DAYS, minutes, useTime, type Stretch } from "./schedule";
import { Foot } from "./Foot";
import { doing, kindOf, nameOf, quiet } from "./Now";
import { Stock, title, usePicture } from "./picture";
import { Field, LEAN } from "./relief";
import { ConfirmButton, each, type Say } from "./ui";

const pct = (m: number) => `${m / 14.4}%`;

/** A stretch that has already played, printed with its own picture. Frames run back from its end, so the latest is always whole. */
function Printed({ s, live, rise, sheer }: { s: Stretch; live: boolean; rise: number; sheer: boolean }) {
  const url = usePicture(s.content);
  return (
    <span className={`print ${live ? "live" : ""} ${url ? "" : "plain"}`} data-rise={rise} data-sheer={sheer || undefined} data-at={`${s.from} ${s.to}`}
      style={{ left: pct(s.from), width: live ? `max(0px, ${pct(s.to - s.from)} - ${rise * LEAN}px)` : pct(s.to - s.from), backgroundImage: url ? `url("${url}")` : undefined }} />
  );
}

/**
 * One screen's day as ruled lines. They rise a little for its main content and a lot for a time slot.
 * What has played carries its picture, what's on now is strong blue, what's coming is faint, and a screen that
 * went quiet lies flat from that moment.
 */
export function Strand({ p, all, at, day, high = 45, low = 16 }: { p: Player; all: string[]; at: number; day: number; high?: number; low?: number }) {
  const off = kindOf(p) === "offline";
  const seen = p.seen ? new Date(p.seen * 1000) : null;
  const end = !off ? at : seen && seen.toDateString() === new Date().toDateString() ? seen.getHours() * 60 + seen.getMinutes() : 0;
  const day_ = dayOf(p, day);
  return (
    <div className="strand-day" role="img" aria-label={`${nameOf(p)} today: ${day_.map((s) => `${title(s.content, all)} from ${clock(s.from)} to ${clock(s.to)}`).join(", ") || "nothing"}${off ? `. It ${quiet(p)}` : ""}`}>
      {day_.map((s, i) => {
        const on = !off && at >= s.from && at < s.to;
        const from = Math.max(s.from, end);
        const rise = s.slot ? high : low;
        // Raised things lean right, so the cut between played and coming is set back to land on the line for now.
        const back = on ? rise * LEAN : 0;
        const sheer = i > 0 && day_[i - 1].to === s.from;
        return (
          <span key={`${s.from} ${s.content}`} title={`${title(s.content, all)}, ${clock(s.from)} to ${clock(s.to)}`}>
            {s.from < end && <Printed s={{ ...s, to: Math.min(s.to, end) }} live={on} rise={rise} sheer={sheer} />}
            {!off && s.to > from && (
              <span className="coming" data-rise={rise} data-hot={on ? "true" : s.slot ? "soft" : ""} data-sheer={sheer || from > s.from || undefined} data-at={`${from} ${s.to}`} style={{ left: `calc(${pct(from)} - ${back}px)`, width: `calc(${pct(s.to - from)} + ${back}px)` }} />
            )}
          </span>
        );
      })}
      {off && <span className="went" data-clear="true" style={{ left: `min(${pct(end)}, 100% - 190px)` }}>{quiet(p).replace(/^./, (c) => c.toUpperCase())}</span>}
    </div>
  );
}

const TICKS = [3, 6, 9, 12, 15, 18, 21];
/** Hours along the top, and a line down through everything at the present minute. */
export function Hours({ at }: { at: number }) {
  return (
    <div className="hours" aria-hidden="true">
      <div>
        {TICKS.map((h) => <span key={h} style={{ left: pct(h * 60), visibility: Math.abs(h * 60 - at) < (innerWidth < 760 ? 170 : 75) ? "hidden" : undefined }}>{clock(h * 60)}</span>)}
        <b style={{ left: pct(at) }}>{clock(at).replace(/ .M$/, "")}</b>
      </div>
    </div>
  );
}
export const NowLine = ({ at }: { at: number }) => <div className="now-line" aria-hidden="true"><i style={{ left: pct(at) }} /></div>;

const LATEST = "*latest";
type When = "now" | "every day" | "weekdays" | "weekends" | (typeof DAYS)[number];
const WHEN: Record<string, number[]> = { "every day": [0, 1, 2, 3, 4, 5, 6], weekdays: [0, 1, 2, 3, 4], weekends: [5, 6] };
const LONG = ["Mondays", "Tuesdays", "Wednesdays", "Thursdays", "Fridays", "Saturdays", "Sundays"];

/** Pushing and scheduling, as one sentence with the blue words left for you. */
function Show({ hub, groups, say, refresh, start }: { hub: HubState; groups: string[]; say: Say; refresh: () => void; start: string }) {
  const [what, setWhat] = useState("");
  const [where, setWhere] = useState(start);
  const [when, setWhen] = useState<When>("now");
  const [from, setFrom] = useState("09:00");
  const [to, setTo] = useState("17:00");
  const [busy, setBusy] = useState(false);
  const targets = where === "*" ? hub.players : where.startsWith("g:") ? hub.players.filter((p) => p.group === where.slice(2)) : hub.players.filter((p) => p.host === where);
  const place = where === "*" ? "every screen" : where.startsWith("g:") ? where.slice(2) : targets[0] ? nameOf(targets[0]) : "";
  const thing = what === LATEST ? "the latest files" : title(what, hub.content);
  const ready = !!what && targets.length > 0 && !busy && (when === "now" || (!!from && !!to && from !== to));

  async function go() {
    setBusy(true);
    try {
      if (when !== "now" && what !== LATEST) {
        const days = WHEN[when] ?? [DAYS.indexOf(when)];
        await each(targets, nameOf, (p) => {
          if (p.schedule.length >= 24) return Promise.reject("It already has 24 time slots.");
          return editScreen(p.host, { schedule: [...p.schedule.map(({ release, ...s }) => s), { days, start: from, end: to, content: what }] });
        });
        say(`${thing} is on ${place} from ${clock(minutes(from))} to ${clock(minutes(to))}, ${WHEN[when] ? when : LONG[days[0]]}.`);
      } else if (where === "*" && what === LATEST) {
        const skipped = await act("push", "*").then((r) => (r as { skipped?: string[] } | null)?.skipped ?? []);
        say(`Sent the latest files to every screen.${skipped.length ? ` Skipped ${skipped.map((h) => nameOf(hub.players.find((p) => p.host === h) ?? { host: h } as Player)).join(", ")}, because what it shows is no longer in the library.` : ""}`);
      } else {
        await each(targets.filter((p) => what !== LATEST || p.content), nameOf, (p) => act("push", p.host, what === LATEST ? undefined : what));
        say(`${what === LATEST ? "Sent the latest files" : `Sent ${thing}`} to ${place}. Screens change within 30 seconds.`);
      }
      setWhat("");
      setWhen("now");
    } catch (e) {
      say(String(e), true);
    }
    setBusy(false);
    refresh();
  }

  return (
    <>
      Show{" "}
      <select className="word" aria-label="What to show" value={what} onChange={(e) => { setWhat(e.target.value); if (e.target.value === LATEST) setWhen("now"); }}>
        <option value="" disabled>{hub.content.length ? "something" : "nothing yet"}</option>
        {hub.content.map((c) => <option key={c} value={c}>{title(c, hub.content)}</option>)}
        {hub.content.length > 0 && <option value={LATEST}>the latest files</option>}
      </select>{" "}
      on{" "}
      <select className="word" aria-label="Where to show it" value={where} onChange={(e) => setWhere(e.target.value)}>
        <option value="*">every screen</option>
        {groups.length > 0 && <optgroup label="Groups">{groups.map((g) => <option key={g} value={`g:${g}`}>{g}</option>)}</optgroup>}
        <optgroup label="Screens">{hub.players.map((p) => <option key={p.host} value={p.host}>{nameOf(p)}</option>)}</optgroup>
      </select>{" "}
      {what !== LATEST && (
        <select className="word" aria-label="When to show it" value={when} onChange={(e) => setWhen(e.target.value as When)}>
          <option value="now">from now on</option>
          <option value="every day">every day</option>
          <option value="weekdays">on weekdays</option>
          <option value="weekends">on weekends</option>
          {DAYS.map((d, i) => <option key={d} value={d}>on {LONG[i]}</option>)}
        </select>
      )}
      {when !== "now" && what !== LATEST && (
        <> from <input className="word" type="time" aria-label="From" value={from} onChange={(e) => setFrom(e.target.value)} /> to <input className="word" type="time" aria-label="Until" value={to} onChange={(e) => setTo(e.target.value)} /></>
      )}{" "}
      {ready && (targets.length > 1
        ? <ConfirmButton className="btn primary go" label="Show it" confirm={`Yes, on ${targets.length} screens`} onConfirm={go} />
        : <button className="btn primary go" onClick={go}>Show it</button>)}
    </>
  );
}

/** Every screen's day, side by side. */
export function Day({ hub, lost, say, refresh, onOpen, onMenu, onRefreshGroup, start }: { hub: HubState; lost: boolean; say: Say; refresh: () => void; onOpen: (host: string) => void; onMenu: (e: React.MouseEvent, p: Player) => void; onRefreshGroup: (group: string) => void; start: string }) {
  const { at, day } = useTime();
  const { items } = useContext(Stock);
  const [over, setOver] = useState("");
  const groups = [...new Set(hub.players.map((p) => p.group).filter((g): g is string => !!g))].sort((a, b) => a.localeCompare(b));
  const loose = hub.players.filter((p) => !p.group);
  const sets: [string, Player[]][] = [...groups.map((g) => [g, hub.players.filter((p) => p.group === g)] as [string, Player[]]), ...(loose.length ? [["", loose] as [string, Player[]]] : [])];
  const pointed = hub.players.find((p) => p.host === over);
  const heading = (g: string): ReactNode => (
    <div className="set" key={`set ${g}`}>
      <h2 data-clear="true">{g || "On their own"}{g && <button className="link" aria-label={`Refresh ${g}`} onClick={() => onRefreshGroup(g)}>Refresh</button>}</h2>
    </div>
  );
  return (
    <main className="day" data-loaded={!!items}>
      <h1 className="unseen">Today on every screen</h1>
      {hub.players.length > 0 && <Hours at={at} />}
      <Field gap={5} className="strands">
        {sets.map(([g, members]) => [
          groups.length > 0 && heading(g),
          ...members.map((p) => (
            <div key={p.host} className={`strand ${kindOf(p)}`} onPointerEnter={() => setOver(p.host)} onPointerLeave={() => setOver("")} onContextMenu={(e) => onMenu(e, p)}>
              <button className="strand-name" data-clear="true" data-host={p.host} onClick={() => onOpen(p.host)}>{nameOf(p)}</button>
              <Strand p={p} all={hub.content} at={at} day={day} />
            </div>
          )),
        ])}
        {hub.players.length > 0 && <NowLine at={at} />}
      </Field>
      <Foot bad={lost} say={lost ? <>The hub isn't answering. <span className="quiet">Screens keep playing what they have.</span></> : hub.players.length ? <Show hub={hub} groups={groups} say={say} refresh={refresh} start={start} /> : "The day fills in when the first screen connects."}
        tools={<span className="aside">{pointed ? `${nameOf(pointed)} ${doing(pointed, hub.content, day, at)}.` : "Blue is on now. Faint blue is coming up."}</span>} />
    </main>
  );
}
