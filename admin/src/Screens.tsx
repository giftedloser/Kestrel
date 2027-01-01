import { useEffect, useRef, useState, type ReactNode } from "react";
import { act, addScreen, demoParam, editScreen, hubUrl, requestScreenshot, webCode, type Action, type HubState, type Player, type Settings, type Slot } from "./hub";
import { clock, DAYS, minutes, outlook, useTime } from "./schedule";
import { Day, Hours, NowLine, Strand } from "./Day";
import type { View } from "./Foot";
import { kindOf, nameOf, Now, quiet } from "./Now";
import { freshShot, title, usePicture, useShot } from "./picture";
import { Field } from "./relief";
import { Stage } from "./Stage";
import { ago, ConfirmButton, ContextMenu, CopyButton, each, Modal, Seg, span, type MenuAt, type Say } from "./ui";

/** What kind of screen it is, from what its player reports: "Windows 1.0.0", "Android 1.0.0", "web". */
const device = (p: Player) => (p.player === "web" ? "Web browser" : p.player ? p.player.replace(/^app /, "App ") : p.seen ? "Chromium (older player)" : "Not connected yet");

const sideways = (s: Settings) => s.rotate === 90 || s.rotate === 270;
const sameSlots = (a: Slot[], b: Slot[]) => JSON.stringify(a.map(({ release, ...r }) => r)) === JSON.stringify(b.map(({ release, ...r }) => r));

function GroupField({ value, onChange, groups }: { value: string; onChange: (v: string) => void; groups: string[] }) {
  return (
    <label className="field">
      <span>Group <em>optional, like the floor it's on</em></span>
      <input value={value} onChange={(e) => onChange(e.target.value)} placeholder="Ground floor" maxLength={80} list="kestrel-groups" />
      <datalist id="kestrel-groups">
        {groups.map((g) => <option key={g} value={g} />)}
      </datalist>
    </label>
  );
}

function AddScreen({ groups, onClose, onAdded, say }: { groups: string[]; onClose: () => void; onAdded: (host: string) => void; say: Say }) {
  const [host, setHost] = useState("");
  const [label, setLabel] = useState("");
  const [location, setLocation] = useState("");
  const [group, setGroup] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    const h = host.trim();
    if (!/^[A-Za-z0-9._-]{1,63}$/.test(h)) return setError("Enter the screen's hostname, like lobby-1. Letters, numbers, dots, dashes, and underscores only.");
    setBusy(true);
    try {
      await addScreen(h, label, location, group);
      say(`Added ${label.trim() || h}. Send it something to show now, and it appears as soon as the screen connects.`);
      onAdded(h);
      onClose();
    } catch (err) {
      setError(String(err));
      setBusy(false);
    }
  }

  return (
    <Modal title="Add a screen" onClose={onClose}>
      <form className="modal-body" onSubmit={submit} noValidate>
        <p className="copy-sm muted">Screens add themselves the first time they check in. Add one here to set it up before it's plugged in.</p>
        <label className="field">
          <span>Hostname</span>
          <input value={host} onChange={(e) => { setHost(e.target.value); setError(""); }} placeholder="lobby-1" autoFocus spellCheck={false} />
        </label>
        <label className="field">
          <span>Name <em>optional</em></span>
          <input value={label} onChange={(e) => setLabel(e.target.value)} placeholder="Long wall" maxLength={80} />
        </label>
        <GroupField value={group} onChange={setGroup} groups={groups} />
        <label className="field">
          <span>Location <em>optional</em></span>
          <input value={location} onChange={(e) => setLocation(e.target.value)} placeholder="Opposite the lifts" maxLength={80} />
        </label>
        {error && <p className="error" role="alert">{error}</p>}
        <div className="modal-actions">
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button className="btn primary" disabled={busy}>{busy ? "Adding…" : "Add screen"}</button>
        </div>
      </form>
    </Modal>
  );
}

/** The week as a field: a row per day, 24 hours across, and a raised block wherever something is scheduled. */
function Week({ slots, main }: { slots: Slot[]; main?: string }) {
  const { at, day: today } = useTime();
  const blocks: { slot: number; from: number; to: number; day: number; rows: number }[] = [];
  slots.forEach((s, slot) => {
    const [start, end] = [minutes(s.start), minutes(s.end)];
    // A slot that runs past midnight finishes on the next day's row.
    const parts: [number[], number, number][] = start < end ? [[s.days, start, end]] : [[s.days, start, 1440], [s.days.map((d) => (d + 1) % 7), 0, end]];
    for (const [days, from, to] of parts) {
      if (to <= from) continue;
      for (let d = 0; d < 7; d++) {
        if (!days.includes(d)) continue;
        let rows = 1;
        while (days.includes(d + rows)) rows++;
        blocks.push({ slot, from, to, day: d, rows });
        d += rows;
      }
    }
  });
  const covers = (b: (typeof blocks)[number]) => today >= b.day && today < b.day + b.rows && at >= b.from && at < b.to;
  const live = Math.min(...blocks.filter(covers).map((b) => b.slot), Infinity);
  const summary = slots.map((s) => `${s.days.map((d) => DAYS[d]).join(", ")}, ${clock(minutes(s.start))} to ${clock(minutes(s.end))}: ${s.content ? title(s.content) : "nothing chosen"}`).join(". ");
  return (
    <div className="week" role="img" aria-label={summary || `${main ?? "Main content"} all day, every day`}>
      <div className="week-days">{DAYS.map((d, i) => <span key={d} className={i === today ? "today" : ""}>{d}</span>)}</div>
      <Field gap={7} className="week-field">
        {[...blocks].reverse().map((b, i) => (
          <div key={i} className={`slot-block ${b.slot === live && covers(b) ? "now" : ""}`} title={`${slots[b.slot].content ? title(slots[b.slot].content) : "Nothing chosen"}, ${clock(minutes(slots[b.slot].start))} to ${clock(minutes(slots[b.slot].end))}`}
            style={{ left: `${b.from / 14.4}%`, width: `${(b.to - b.from) / 14.4}%`, top: 34 + b.day * 28, height: b.rows * 28 }}>
            <span className="face" data-rise={22} data-hot={b.slot === live && covers(b)} />
            <span className="block-name" data-clear="true">{slots[b.slot].content ? title(slots[b.slot].content) : "Nothing chosen"}</span>
          </div>
        ))}
        <i className="week-now" style={{ left: `${at / 14.4}%` }}><i style={{ top: today * 28 + 14 }} /></i>
      </Field>
      <div className="week-hours" aria-hidden="true">{["12 AM", "6 AM", "Noon", "6 PM", "12 AM"].map((h, i) => <span key={i}>{h}</span>)}</div>
    </div>
  );
}

function ScheduleEditor({ p, hub, say, refresh }: { p: Player; hub: HubState; say: Say; refresh: () => void }) {
  const [slots, setSlots] = useState<Slot[]>(p.schedule);
  const [busy, setBusy] = useState(false);
  const slotBaseline = useRef(p.schedule);
  useEffect(() => {
    const previous = slotBaseline.current;
    slotBaseline.current = p.schedule;
    setSlots((current) => sameSlots(current, previous) ? p.schedule : current);
  }, [p.host, JSON.stringify(p.schedule)]);
  const dirty = !sameSlots(slots, p.schedule);
  const problem = slots.map((s) => (!s.days.length ? "Pick at least one day." : !s.content ? "Choose what to show." : s.start === s.end ? "Start and end can't match." : "")).find(Boolean);
  const update = (i: number, change: Partial<Slot>) => setSlots(slots.map((s, j) => (j === i ? { ...s, ...change } : s)));

  async function save() {
    setBusy(true);
    try {
      await editScreen(p.host, { schedule: slots.map(({ release, ...s }) => s) });
      say(slots.length ? `Schedule saved. ${nameOf(p)} follows it from its next check-in.` : `Schedule cleared. ${nameOf(p)} shows its main content all day.`);
      refresh();
    } catch (e) {
      say(String(e), true);
    }
    setBusy(false);
  }

  return (
    <Part title="Schedule" hint={slots.length ? `Outside these times it shows ${p.content ? title(p.content, hub.content) : "its main content"}. An end time before the start runs past midnight.` : "Show different content at different times, like something quieter after 6 on weekdays."}>
      <Week slots={slots} main={p.content} />
      {slots.map((s, i) => (
        <div className="slot" key={i}>
          <div className="days" role="group" aria-label="Days">
            {DAYS.map((d, n) => (
              <button key={d} aria-pressed={s.days.includes(n)} aria-label={d} onClick={() => update(i, { days: s.days.includes(n) ? s.days.filter((x) => x !== n) : [...s.days, n].sort() })}>
                {d.slice(0, 2)}
              </button>
            ))}
          </div>
          <div className="slot-times">
            <input type="time" aria-label="Start" value={s.start} onChange={(e) => update(i, { start: e.target.value })} />
            <span className="muted">to</span>
            <input type="time" aria-label="End" value={s.end} onChange={(e) => update(i, { end: e.target.value })} />
          </div>
          <div className="slot-times">
            <select aria-label="Content" value={s.content} onChange={(e) => update(i, { content: e.target.value })}>
              <option value="" disabled>Choose content</option>
              {hub.content.map((c) => <option key={c} value={c}>{title(c, hub.content)}</option>)}
            </select>
            <button className="icon-btn" aria-label="Remove time slot" onClick={() => setSlots(slots.filter((_, j) => j !== i))}>
              <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg>
            </button>
          </div>
        </div>
      ))}
      {problem && <p className="error">{problem}</p>}
      <div className="row-actions start">
        <button className="btn" disabled={slots.length >= 24} onClick={() => setSlots([...slots, { days: [0, 1, 2, 3, 4, 5, 6], start: "06:00", end: "11:00", content: "" }])}>Add time slot</button>
        <button className="btn primary" disabled={!dirty || !!problem || busy} onClick={save}>{busy ? "Saving…" : "Save schedule"}</button>
      </div>
    </Part>
  );
}

/** A titled part of a screen's page: what it is on the left, the controls on the right. */
function Part({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <section className="part" aria-label={title}>
      <div className="part-head">
        <h2>{title}</h2>
        {hint && <p>{hint}</p>}
      </div>
      <div className="part-body">{children}</div>
    </section>
  );
}

/** A link that plays this screen in any browser, for smart TVs with no player box. */
function WebPlayer({ p, say, refresh }: { p: Player; say: Say; refresh: () => void }) {
  const link = p.web_code ? `${hubUrl}/p/${p.web_code}` : "";
  const get = async (reset: boolean) => {
    try {
      await webCode(p.host, reset);
      say(reset ? "Made a new web player link. The old one stops working." : "Web player link ready.");
      refresh();
    } catch (e) {
      say(String(e), true);
    }
  };
  return (
    <Part title="Web player" hint="Show this screen on a smart TV with no player box: open the link in the TV's web browser.">
      {link ? (
        <>
          <div className="copy-row">
            <code>{link}</code>
            <CopyButton text={link} />
          </div>
          <ConfirmButton className="link" label="Make a new link" confirm="Click again. The old link stops working." onConfirm={() => get(true)} />
        </>
      ) : (
        <div><button className="btn" onClick={() => get(false)}>Get web player link</button></div>
      )}
    </Part>
  );
}

/** One screen with the whole window: what's on it, its day, and everything you can change about it. */
function Room({ p, hub, groups, run, snap, refresh, say, onClose, onStep }: { p: Player; hub: HubState; groups: string[]; run: (a: Action, host: string, content?: string) => Promise<void>; snap: (p: Player) => void; refresh: () => void; say: Say; onClose: () => void; onStep?: (by: number) => void }) {
  const [choice, setChoice] = useState(p.content ?? "");
  const [label, setLabel] = useState(p.label ?? "");
  const [location, setLocation] = useState(p.location ?? "");
  const [group, setGroup] = useState(p.group ?? "");
  const [draft, setDraft] = useState<Settings>(p.settings);
  const contentBaseline = useRef(p.content ?? "");
  const settingsBaseline = useRef(p.settings);
  const detailsBaseline = useRef([p.label ?? "", p.location ?? "", p.group ?? ""]);
  useEffect(() => {
    const previous = contentBaseline.current;
    contentBaseline.current = p.content ?? "";
    setChoice((current) => current === previous ? p.content ?? "" : current);
  }, [p.host, p.content]);
  useEffect(() => {
    const previous = settingsBaseline.current;
    settingsBaseline.current = p.settings;
    setDraft((current) => JSON.stringify(current) === JSON.stringify(previous) ? p.settings : current);
  }, [p.host, JSON.stringify(p.settings)]);
  useEffect(() => {
    const [l, o, g] = detailsBaseline.current;
    detailsBaseline.current = [p.label ?? "", p.location ?? "", p.group ?? ""];
    setLabel((x) => x === l ? p.label ?? "" : x);
    setLocation((x) => x === o ? p.location ?? "" : x);
    setGroup((x) => x === g ? p.group ?? "" : x);
  }, [p.label, p.location, p.group]);

  const { at, day } = useTime();
  const kind = kindOf(p);
  const [pushing, setPushing] = useState(false);
  const shot = useShot(p, hub.now);
  const picture = usePicture(p.showing_content ?? p.content);
  const image = kind === "live" || kind === "updating" ? shot || picture : "";
  const changed = !!choice && choice !== p.content;
  const prev = p.history?.[p.history.length - 1];
  const dirty = JSON.stringify(draft) !== JSON.stringify(p.settings);
  const renamed = label !== (p.label ?? "") || location !== (p.location ?? "") || group !== (p.group ?? "");
  const intervalOk = Number.isInteger(draft.interval) && draft.interval >= 2 && draft.interval <= 3600;
  const peers = p.group ? hub.players.filter((x) => x.group === p.group && x.host !== p.host) : [];
  const read = (c: string) => title(c, hub.content);

  async function save(fields: Parameters<typeof editScreen>[1], done: string) {
    try {
      await editScreen(p.host, fields);
      say(done);
      refresh();
    } catch (e) {
      say(String(e), true);
    }
  }

  async function copyToGroup() {
    try {
      const schedule = p.schedule.map(({ release, ...r }) => r);
      await each(peers, nameOf, (x) => editScreen(x.host, { settings: p.settings, schedule }));
      say(`Copied ${nameOf(p)}'s display settings and schedule to ${peers.length} ${peers.length === 1 ? "screen" : "screens"} in ${p.group}.`);
    } catch (e) {
      say(String(e), true);
    }
  }

  // The sentence under the picture. Its blue words are the screen's main content, which is the part you change here.
  const main = (
    <select className="word" aria-label="Main content" value={choice} onChange={(e) => setChoice(e.target.value)}>
      <option value="" disabled>{hub.content.length ? "something" : "nothing in the library yet"}</option>
      {hub.content.map((c) => <option key={c} value={c}>{read(c)}</option>)}
    </select>
  );
  const view = outlook(p, day, at);
  const part = (s?: { content: string; slot: boolean }) => (!s ? null : s.slot ? <b>{read(s.content)}</b> : main);
  const named = view.now && !view.now.slot || view.next && !view.next.slot;
  const sentence = !p.content ? <>Show {main}</>
    : kind === "offline" ? <><span className="bad">{quiet(p).replace(/^./, (c) => c.toUpperCase())}.</span> It was showing {main}</>
    : kind === "updating" ? <>Changing to {main}</>
    : view.now && view.next ? <>{part(view.now)} until {clock(view.until!)}, then {part(view.next)}{!named && <>. Otherwise {main}</>}</>
    : view.now?.slot ? <>{part(view.now)} all day. Otherwise {main}</> : <>{main} all day</>;

  return (
    <main className="room">
      <Stage name={nameOf(p)} kind={`${kind} ${sideways(p.settings) ? "tall" : ""} ${image ? "" : "bare"}`}
        left={<button onClick={onClose}>Every screen</button>}
        right={<>
          <button onClick={() => run("reload", p.host)}>Refresh</button>
          <button disabled={!p.online} onClick={() => snap(p)}>New picture</button>
          {onStep && <><button onClick={() => onStep(-1)}>Previous</button><button onClick={() => onStep(1)}>Next</button></>}
        </>}>
        {image ? <img src={image} alt={`What ${nameOf(p)} is showing`} /> : null}
      </Stage>

      <div className="room-day">
        <Field gap={6} className="strands big">
          <div className={`strand ${kind}`}><Strand p={p} all={hub.content} at={at} day={day} high={58} low={22} /></div>
          <NowLine at={at} />
        </Field>
        <Hours at={at} />
      </div>

      <div className="room-say">
        <p className="say">{sentence}{" "}
          {changed && <button className="btn primary go" disabled={pushing} onClick={() => { setPushing(true); run("push", p.host, choice).finally(() => setPushing(false)); }}>{pushing ? "Sending…" : "Show it"}</button>}
        </p>
        <p className="aside">
          {freshShot(p, hub.now) ? `Picture from ${ago(hub.now - p.shot_at!)}. ` : p.online && p.release ? "No recent picture. Screens send one every 2 minutes. " : ""}
          {p.content && !changed && <button className="link" disabled={pushing} onClick={() => { setPushing(true); run("push", p.host, p.content).finally(() => setPushing(false)); }}>{pushing ? "Sending…" : "Send the latest files"}</button>}
          {changed && <button className="link" onClick={() => setChoice(p.content ?? "")}>Leave it as it was</button>}
        </p>
      </div>

      <ScheduleEditor p={p} hub={hub} say={say} refresh={refresh} />

      <Part title="Display" hint="How content sits on the TV. The screen picks up changes at its next check-in.">
        {p.override && <p className="notice">Someone changed the display settings on the screen itself. Those win until they choose Use hub settings on the screen.</p>}
        <Seg label="Orientation" cols={2} value={draft.rotate} onChange={(rotate) => setDraft({ ...draft, rotate })} options={[[0, "Landscape"], [90, "Portrait"], [180, "Landscape flipped"], [270, "Portrait flipped"]]} />
        <Seg label="Resolution" value={draft.resolution} onChange={(resolution) => setDraft({ ...draft, resolution })} options={[["1280x720", "720p"], ["1920x1080", "1080p"], ["2560x1440", "1440p"], ["3840x2160", "4K"]]} />
        <p className="hint">1080p suits most screens. Pi screens switch the TV output to match. Windows screens only change the page size.</p>
        <Seg label="Fit" value={draft.fit} onChange={(fit) => setDraft({ ...draft, fit })} options={[["fit", "Fit"], ["fill", "Fill"], ["stretch", "Stretch"]]} />
        <p className="hint">Fit shows everything. Fill covers the screen and may crop. Stretch may distort.</p>
        <label className="field">
          <span>Zoom <b className="num">{draft.zoom}%</b></span>
          <input type="range" min={50} max={150} step={1} value={draft.zoom} onChange={(e) => setDraft({ ...draft, zoom: Number(e.target.value) })} />
        </label>
        <p className="hint">If the TV cuts off the edges, lower the zoom until everything fits.</p>
        <label className="check">
          <input type="checkbox" checked={draft.loop} onChange={(e) => setDraft({ ...draft, loop: e.target.checked })} />
          Loop playlists and videos
        </label>
        <label className="field">
          <span>Seconds per image</span>
          <input type="number" min={2} max={3600} step={1} value={draft.interval} onChange={(e) => setDraft({ ...draft, interval: Number(e.target.value) })} />
        </label>
        {!intervalOk && <p className="error">Use a whole number from 2 to 3600.</p>}
        <div><button className="btn primary" disabled={!dirty || !intervalOk} onClick={() => save({ settings: draft }, `Display settings saved. ${nameOf(p)} updates at its next check-in.`)}>
          Save display settings
        </button></div>
      </Part>

      <Part title="About" hint="The name is what you see everywhere in Kestrel. Only the hostname ties it to the real screen.">
        <form className="about" onSubmit={(e) => { e.preventDefault(); save({ label, location, group }, "Screen details saved."); }}>
          <label className="field">
            <span>Name</span>
            <input value={label} onChange={(e) => setLabel(e.target.value)} placeholder={p.host} maxLength={80} />
          </label>
          <GroupField value={group} onChange={setGroup} groups={groups} />
          <label className="field">
            <span>Location</span>
            <input value={location} onChange={(e) => setLocation(e.target.value)} placeholder="Opposite the lifts" maxLength={80} />
          </label>
          <div><button className="btn primary" disabled={!renamed}>Save details</button></div>
        </form>
        <dl className="facts">
          <div><dt>Hostname</dt><dd>{p.host}</dd></div>
          <div><dt>Address</dt><dd>{p.ip ?? "Unknown"}</dd></div>
          <div><dt>Device</dt><dd>{device(p)}</dd></div>
          <div><dt>Last check-in</dt><dd>{p.seen ? ago(hub.now - p.seen) : "Never"}</dd></div>
          {p.online && !!p.uptime && <div><dt>Running for</dt><dd>{span(p.uptime)}</dd></div>}
        </dl>
      </Part>

      <WebPlayer p={p} say={say} refresh={refresh} />

      <Part title="Undo and remove" hint="A removed screen comes back if it checks in again.">
        <div className="row-actions start">
          <button className="btn" disabled={!prev} onClick={() => run("rollback", p.host)}>
            {prev ? `Go back to ${read(prev.content)}` : "Nothing to go back to"}
          </button>
          {peers.length > 0 && (
            <ConfirmButton className="btn" label={`Copy display and schedule to the rest of ${p.group}`} confirm={`Click again to copy to ${peers.length} ${peers.length === 1 ? "screen" : "screens"}`} onConfirm={copyToGroup} disabled={dirty} title={dirty ? "Save display settings first." : ""} />
          )}
          <ConfirmButton className="btn danger" label="Remove this screen" confirm="Click again to remove" onConfirm={() => run("forget", p.host)} />
        </div>
      </Part>
    </main>
  );
}

/** The two ways of looking at every screen, and a page for each one. */
export function Screens({ view, hub, lost, refresh, say, onAddContent }: { view: Exclude<View, "library">; hub: HubState; lost: boolean; refresh: () => void; say: Say; onAddContent: () => void }) {
  const [open, setOpen] = useState(demoParam("select") ?? "");
  const back = useRef({ host: "", top: 0 });
  const [adding, setAdding] = useState(demoParam("open") === "add");
  const [menu, setMenu] = useState<MenuAt | null>(null);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !(e.target as HTMLElement).closest?.("input, textarea, select, dialog") && !document.querySelector("dialog[open]")) close();
    };
    addEventListener("keydown", onKey);
    return () => removeEventListener("keydown", onKey);
  }, []);
  // Opening a screen gives it the window. Coming back lands on the same name.
  function show(host: string) {
    if (!open) back.current = { host, top: scrollY };
    else back.current.host = host;
    setOpen(host);
    scrollTo(0, 0);
  }
  function close() {
    setOpen("");
    requestAnimationFrame(() => {
      if (!back.current.host) return;
      scrollTo(0, back.current.top);
      document.querySelector<HTMLElement>(`[data-host="${CSS.escape(back.current.host)}"]`)?.focus({ preventScroll: true });
      back.current.host = "";
    });
  }

  const snap = (p: Player) => requestScreenshot(p.host).then(() => say(`Asked ${nameOf(p)} for a new picture. It arrives within 30 seconds.`), (err) => say(String(err), true));

  function openMenu(e: React.MouseEvent, p: Player) {
    e.preventDefault();
    const prev = p.history?.[p.history.length - 1];
    // The Menu key and Shift+F10 report no pointer, so the menu opens on the name itself.
    const box = e.currentTarget.getBoundingClientRect();
    const keyed = !e.clientX && !e.clientY;
    setMenu({ x: keyed ? box.left + 12 : e.clientX, y: keyed ? box.top + 24 : e.clientY, items: [
      { label: "Open", onClick: () => show(p.host) },
      { label: "Send the latest files", onClick: () => run("push", p.host), disabled: !p.content },
      { label: "Refresh", onClick: () => run("reload", p.host) },
      { label: "Get a new picture", onClick: () => snap(p), disabled: !p.online },
      ...(p.group ? [{ label: `Refresh all of ${p.group}`, onClick: () => refreshGroup(p.group!) }] : []),
      "-",
      { label: prev ? `Go back to ${title(prev.content, hub.content)}` : "Nothing to go back to", onClick: () => run("rollback", p.host), disabled: !prev },
      { label: "Remove this screen", onClick: () => run("forget", p.host), danger: true, confirm: "Click again to remove" },
    ] });
  }

  async function run(action: Action, host: string, content?: string) {
    try {
      await act(action, host, content);
      const p = hub.players.find((x) => x.host === host);
      const who = host === "*" ? "every screen" : p ? nameOf(p) : host;
      say(
        action === "push" ? `Sent ${content ? title(content, hub.content) : "the latest files"} to ${who}. It changes within 30 seconds.`
        : action === "reload" ? `Refresh sent to ${who}.`
        : action === "rollback" ? `${who} is going back to what it showed before.`
        : `Removed ${who}. It comes back if it checks in again.`,
      );
      if (action === "forget") setOpen("");
    } catch (e) {
      say(String(e), true);
    }
    refresh();
  }

  async function refreshGroup(group: string) {
    try {
      await each(hub.players.filter((p) => p.group === group), nameOf, (p) => act("reload", p.host));
      say(`Refresh sent to ${group}.`);
    } catch (e) {
      say(String(e), true);
    }
    refresh();
  }

  const groups = [...new Set(hub.players.map((p) => p.group).filter((g): g is string => !!g))].sort((a, b) => a.localeCompare(b));
  const order = [...hub.players].sort((a, b) => (a.group ?? "\uffff").localeCompare(b.group ?? "\uffff"));
  const current = hub.players.find((p) => p.host === open);
  const step = (by: number) => show(order[(order.findIndex((p) => p.host === open) + by + order.length) % order.length].host);
  return (
    <>
      {current ? <Room key={current.host} p={current} hub={hub} groups={groups} run={run} snap={snap} refresh={refresh} say={say} onClose={close} onStep={order.length > 1 ? step : undefined} />
        : view === "day" ? <Day hub={hub} lost={lost} say={say} refresh={refresh} onOpen={show} onMenu={openMenu} onRefreshGroup={refreshGroup} start={demoParam("where") ?? "*"} />
        : <Now hub={hub} lost={lost} onOpen={show} onMenu={openMenu} onAdd={() => setAdding(true)} onAddContent={onAddContent} onRefreshAll={<ConfirmButton className="tool" label="Refresh all" confirm="Click again to refresh all" onConfirm={() => run("reload", "*")} />} />}
      {menu && <ContextMenu at={menu} onClose={() => setMenu(null)} />}
      {adding && <AddScreen groups={groups} onClose={() => setAdding(false)} onAdded={() => refresh()} say={say} />}
    </>
  );
}
