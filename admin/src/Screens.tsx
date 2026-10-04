import { useEffect, useRef, useState } from "react";
import { act, addScreen, demoParam, editScreen, hubUrl, requestScreenshot, screenshot, webCode, type Action, type HubState, type Player, type Settings, type Slot } from "./hub";
import { ago, ConfirmButton, ContextMenu, Fold, Modal, Seg, SheetClose, span, type MenuAt, type Say } from "./ui";

/** What kind of screen it is, from what its player reports: "Windows 1.0.0", "Android 1.0.0", "web". */
const device = (p: Player) => (p.player === "web" ? "Web browser" : p.player ? p.player.replace(/^app /, "App ") : p.seen ? "Chromium (older player)" : "Not connected yet");
const deviceKind = (p: Player) => (p.player === "web" ? "Web browser" : p.player?.replace(/ [\d.]+$/, "").replace(/^app$/, "") || "");

type Tone = "good" | "warn" | "bad" | "idle";
export function status(p: Player): { tone: Tone; label: string } {
  if (!p.online) return { tone: "bad", label: p.seen ? "Offline" : "Never checked in" };
  if (!p.release) return { tone: "idle", label: "No content" };
  return p.synced ? { tone: "good", label: "Showing latest" } : { tone: "warn", label: "Updating" };
}
const nameOf = (p: Player) => p.label || p.host;
const sideways = (s: Settings) => s.rotate === 90 || s.rotate === 270;
const DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const SHOT_FRESH = 15 * 60; // seconds a screenshot stands in for the live screen
const sameSlots = (a: Slot[], b: Slot[]) => JSON.stringify(a.map(({ release, ...r }) => r)) === JSON.stringify(b.map(({ release, ...r }) => r));

function Shot({ p, now, className = "" }: { p: Player; now: number; className?: string }) {
  const [url, setUrl] = useState("");
  const fresh = p.shot_at && now - p.shot_at < SHOT_FRESH ? p.shot_at : 0;
  useEffect(() => {
    let live = true;
    if (fresh) screenshot(p.host, fresh).then((u) => live && setUrl(u)).catch(() => live && setUrl(""));
    else setUrl("");
    return () => {
      live = false;
    };
  }, [p.host, fresh]);
  return url ? <img className={`shot ${className}`} src={url} alt={`What ${nameOf(p)} is showing`} /> : null;
}

function Screen({ p, now, selected, onSelect, onMenu }: { p: Player; now: number; selected: boolean; onSelect: () => void; onMenu: (e: React.MouseEvent) => void }) {
  const s = status(p);
  const showing = p.showing_content ?? p.content;
  const [venue, item] = showing?.includes("/") ? showing.split("/", 2) : ["", showing];
  return (
    <button className="screen" aria-pressed={selected} onClick={onSelect} onContextMenu={onMenu}>
      <div className={`glass-frame ${sideways(p.settings) ? "portrait" : ""}`}>
        <div className={`glass ${s.tone}`}>
          {!p.online ? (
            <span className="glass-empty">No signal</span>
          ) : !p.release ? (
            <span className="glass-empty">Waiting for content</span>
          ) : (
            <>
              <span className="glass-title">{item}</span>
              {venue && <span className="glass-sub">{venue}</span>}
            </>
          )}
          {p.online && <Shot p={p} now={now} />}
        </div>
      </div>
      <div className="card-body">
        <div className="caption">
          <span className="host-id mono">{p.host}</span>
          <span className={`state ${s.tone}`}>
            <i className="dot" />
            {s.label}
          </span>
        </div>
        <span className="host">{p.label || p.location || p.host}</span>
        <span className="caption-sub">{[deviceKind(p), p.label && p.location].filter(Boolean).join(", ") || "\u00a0"}</span>
      </div>
    </button>
  );
}

function GroupField({ value, onChange, groups }: { value: string; onChange: (v: string) => void; groups: string[] }) {
  return (
    <label className="field">
      <span>Group <em>optional, like the venue</em></span>
      <input value={value} onChange={(e) => onChange(e.target.value)} placeholder="Harbor Grill" maxLength={80} list="kestrel-groups" />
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
    if (!/^[A-Za-z0-9._-]{1,63}$/.test(h)) return setError("Enter the screen's hostname, like grill-menu-1. Letters, numbers, dots, dashes, and underscores only.");
    setBusy(true);
    try {
      await addScreen(h, label, location);
      if (group.trim()) await editScreen(h, { group });
      say(`Added ${label.trim() || h}. Push content to it now, and it shows up as soon as it checks in.`);
      onAdded(h);
      onClose();
    } catch (err) {
      setError(String(err));
      setBusy(false);
    }
  }

  return (
    <Modal title="Add screen" onClose={onClose}>
      <form className="modal-body" onSubmit={submit} noValidate>
        <p className="copy-sm muted">Screens add themselves the first time they check in. Add one here to set it up before it's plugged in.</p>
        <label className="field">
          <span>Hostname</span>
          <input value={host} onChange={(e) => { setHost(e.target.value); setError(""); }} placeholder="grill-menu-1" autoFocus spellCheck={false} />
        </label>
        <label className="field">
          <span>Name <em>optional</em></span>
          <input value={label} onChange={(e) => setLabel(e.target.value)} placeholder="Harbor Grill lunch board" maxLength={80} />
        </label>
        <GroupField value={group} onChange={setGroup} groups={groups} />
        <label className="field">
          <span>Location <em>optional</em></span>
          <input value={location} onChange={(e) => setLocation(e.target.value)} placeholder="Above the host stand" maxLength={80} />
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

function ScheduleEditor({ p, hub, say, refresh }: { p: Player; hub: HubState; say: Say; refresh: () => void }) {
  const [slots, setSlots] = useState<Slot[]>(p.schedule);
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
    try {
      await editScreen(p.host, { schedule: slots.map(({ release, ...s }) => s) });
      say(slots.length ? `Schedule saved. ${nameOf(p)} follows it from its next check-in.` : `Schedule cleared. ${nameOf(p)} shows its main content all day.`);
      refresh();
    } catch (e) {
      say(String(e), true);
    }
  }

  return (
    <Fold id="schedule" title="Schedule" summary={p.schedule.length ? `${p.schedule.length} time ${p.schedule.length === 1 ? "slot" : "slots"}` : "Main content all day"}>
      <div className="group">
      <p className="hint">{slots.length ? `Outside these times it shows ${p.content ?? "its main content"}. An end time before the start runs past midnight.` : "Show different content at different times, like breakfast until 11 on weekdays."}</p>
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
              {hub.content.map((c) => <option key={c} value={c}>{c}</option>)}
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
        <button className="btn primary" disabled={!dirty || !!problem} onClick={save}>Save schedule</button>
      </div>
      </div>
    </Fold>
  );
}

/** A link that plays this screen in any browser, for smart TVs with no player box. */
function WebPlayer({ p, say, refresh }: { p: Player; say: Say; refresh: () => void }) {
  const [copied, setCopied] = useState(false);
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
    <Fold id="web" title="Web player" summary={p.web_code ? "Link ready" : "For smart TVs with no player box"}>
      <div className="group">
      <p className="hint">Show this screen on a smart TV with no player box: open the link in the TV's web browser.</p>
      {link ? (
        <>
          <div className="copy-row">
            <code>{link}</code>
            <button className="btn sm" onClick={() => navigator.clipboard.writeText(link).then(() => setCopied(true), () => {})}>{copied ? "Copied" : "Copy"}</button>
          </div>
          <ConfirmButton className="link" label="Make a new link" confirm="Click again. The old link stops working." onConfirm={() => get(true)} />
        </>
      ) : (
        <button className="btn" onClick={() => get(false)}>Get web player link</button>
      )}
      </div>
    </Fold>
  );
}

function Detail({ p, hub, groups, run, refresh, say, open, onClose }: { p: Player; hub: HubState; groups: string[]; run: (a: Action, host: string, content?: string) => void; refresh: () => void; say: Say; open: boolean; onClose: () => void }) {
  const [choice, setChoice] = useState(p.content ?? "");
  const [editing, setEditing] = useState(false);
  const [label, setLabel] = useState(p.label ?? "");
  const [location, setLocation] = useState(p.location ?? "");
  const [group, setGroup] = useState(p.group ?? "");
  const [draft, setDraft] = useState<Settings>(p.settings);
  const contentBaseline = useRef(p.content ?? "");
  const settingsBaseline = useRef(p.settings);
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

  const s = status(p);
  const changed = choice && choice !== p.content;
  const prev = p.history?.[p.history.length - 1];
  const dirty = JSON.stringify(draft) !== JSON.stringify(p.settings);
  const intervalOk = Number.isInteger(draft.interval) && draft.interval >= 2 && draft.interval <= 3600;
  const peers = p.group ? hub.players.filter((x) => x.group === p.group && x.host !== p.host) : [];

  async function save(fields: Parameters<typeof editScreen>[1], done: string) {
    try {
      await editScreen(p.host, fields);
      say(done);
      setEditing(false);
      refresh();
    } catch (e) {
      say(String(e), true);
    }
  }

  async function copyToGroup() {
    try {
      const schedule = p.schedule.map(({ release, ...r }) => r);
      for (const x of peers) await editScreen(x.host, { settings: p.settings, schedule });
      say(`Copied ${nameOf(p)}'s display settings and schedule to ${peers.length} ${peers.length === 1 ? "screen" : "screens"} in ${p.group}.`);
      refresh();
    } catch (e) {
      say(String(e), true);
    }
  }

  async function snap() {
    try {
      await requestScreenshot(p.host);
      say(`Asked ${nameOf(p)} for a screenshot. It arrives within 30 seconds.`);
    } catch (e) {
      say(String(e), true);
    }
  }

  return (
    <aside className={`detail ${open ? "open" : ""}`} aria-label={`${nameOf(p)} details`}>
      <SheetClose onClose={onClose} />
      {editing ? (
        <form className="group" onSubmit={(e) => { e.preventDefault(); save({ label, location, group }, "Screen details saved."); }} onKeyDown={(e) => { if (e.key === "Escape") { e.stopPropagation(); setEditing(false); } }}>
          <label className="field">
            <span>Name</span>
            <input value={label} onChange={(e) => setLabel(e.target.value)} placeholder={p.host} maxLength={80} autoFocus />
          </label>
          <GroupField value={group} onChange={setGroup} groups={groups} />
          <label className="field">
            <span>Location</span>
            <input value={location} onChange={(e) => setLocation(e.target.value)} placeholder="Above the host stand" maxLength={80} />
          </label>
          <div className="row-actions">
            <button type="button" className="btn" onClick={() => setEditing(false)}>Cancel</button>
            <button className="btn primary">Save</button>
          </div>
        </form>
      ) : (
        <div className="detail-head">
          <span className="mono meta">{p.host}</span>
          <div className="detail-title">
            <h2>{nameOf(p)}</h2>
            <button className="link" onClick={() => { setLabel(p.label ?? ""); setLocation(p.location ?? ""); setGroup(p.group ?? ""); setEditing(true); }}>Edit</button>
          </div>
          {(p.location || p.group) && <p className="copy-sm muted">{[p.group, p.location].filter(Boolean).join(", ")}</p>}
          <span className={`state ${s.tone}`}>
            <i className="dot" />
            {s.label}
          </span>
        </div>
      )}

      <section className="group" aria-label="Screenshot">
        <div className={`glass-frame ${sideways(p.settings) ? "portrait" : ""}`}>
          <div className="glass cover">
            <span className="glass-empty">No recent screenshot</span>
            <Shot p={p} now={hub.now} />
          </div>
        </div>
        <div className="shot-row">
          <span className="hint">{p.shot_at ? `Screenshot from ${ago(hub.now - p.shot_at)}` : "Screens send a screenshot every 2 minutes."}</span>
          <button className="link" disabled={!p.online} onClick={snap}>Take screenshot</button>
        </div>
      </section>

      <dl className="facts">
        <dt>Showing</dt>
        <dd>{p.showing_content ?? p.content ?? "Nothing yet"}{p.showing_content && p.showing_content !== p.content ? " (scheduled)" : ""}</dd>
        <dt>Last check-in</dt>
        <dd>{p.seen ? ago(hub.now - p.seen) : "Never"}</dd>
        <dt>Up for</dt>
        <dd>{p.online ? span(p.uptime) : "Offline"}</dd>
        <dt>Address</dt>
        <dd className="mono">{p.ip ?? "Unknown"}</dd>
        <dt>Device</dt>
        <dd>{device(p)}</dd>
      </dl>

      <section className="group" aria-label="Content">
        <label className="field">
          <span>Main content</span>
          <select value={choice} onChange={(e) => setChoice(e.target.value)}>
            <option value="" disabled>{hub.content.length ? "Choose content" : "Add content in the library first"}</option>
            {hub.content.map((c) => <option key={c} value={c}>{c}</option>)}
          </select>
        </label>
        <button className="btn primary" disabled={!choice} onClick={() => run("push", p.host, choice)}>
          {changed ? "Push new content" : "Push latest files"}
        </button>
        <button className="btn" onClick={() => run("reload", p.host)}>Refresh screen</button>
      </section>

      <ScheduleEditor p={p} hub={hub} say={say} refresh={refresh} />

      <WebPlayer p={p} say={say} refresh={refresh} />

      <Fold id="display" title="Display" summary={`${({ 0: "Landscape", 90: "Portrait", 180: "Landscape flipped", 270: "Portrait flipped" })[p.settings.rotate]}, ${{ "1280x720": "720p", "1920x1080": "1080p", "2560x1440": "1440p", "3840x2160": "4K" }[p.settings.resolution]}, ${p.settings.fit}${p.settings.zoom !== 100 ? `, zoom ${p.settings.zoom}%` : ""}`}>
      <div className="group">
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
        <button className="btn primary" disabled={!dirty || !intervalOk} onClick={() => save({ settings: draft }, `Display settings saved. ${nameOf(p)} updates at its next check-in.`)}>
          Save display settings
        </button>
      </div>
      </Fold>

      <div className="group quiet">
        {peers.length > 0 && (
          <ConfirmButton className="btn ghost" label={`Copy display and schedule to the rest of ${p.group}`} confirm={`Click again to copy to ${peers.length} ${peers.length === 1 ? "screen" : "screens"}`} onConfirm={copyToGroup} disabled={dirty} title={dirty ? "Save display settings first." : ""} />
        )}
        <button className="btn ghost" disabled={!prev} onClick={() => run("rollback", p.host)}>
          {prev ? `Roll back to previous ${prev.content}` : "Nothing to roll back to"}
        </button>
        <ConfirmButton className="btn ghost danger" label="Remove screen" confirm="Click again to remove" onConfirm={() => run("forget", p.host)} />
      </div>
    </aside>
  );
}

function PushGroup({ group, members, hub, onClose, say, refresh }: { group: string; members: Player[]; hub: HubState; onClose: () => void; say: Say; refresh: () => void }) {
  const [content, setContent] = useState("");
  const [busy, setBusy] = useState(false);
  async function submit(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    try {
      for (const p of members) {
        if (content || p.content) await act("push", p.host, content || undefined);
      }
      say(`Pushed ${content || "the latest files"} to ${group}. Screens pick it up within 30 seconds.`);
      refresh();
      onClose();
    } catch (err) {
      say(String(err), true);
      setBusy(false);
    }
  }
  return (
    <Modal title={`Push to ${group}`} onClose={onClose}>
      <form className="modal-body" onSubmit={submit}>
        <p className="copy-sm muted">Sends to all {members.length} screens in {group}.</p>
        <label className="field">
          <span>Content</span>
          <select value={content} onChange={(e) => setContent(e.target.value)}>
            <option value="">Keep each screen's content and push the latest files</option>
            {hub.content.map((c) => <option key={c} value={c}>Show {c} on every screen</option>)}
          </select>
        </label>
        <div className="modal-actions">
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button className="btn primary" disabled={busy}>{busy ? "Pushing…" : "Push to group"}</button>
        </div>
      </form>
    </Modal>
  );
}

type Filter = "all" | "attention" | "offline" | "updating";
const isUpdating = (p: Player) => p.online && !!p.release && !p.synced;
const needsAttention = (p: Player) => !p.online || !p.release || (p.online && !p.synced) || !!p.override;

/** Shown until the basics are done: something in the library, a screen, and content on a screen. */
function GetStarted({ hub, onLibrary, onAdd }: { hub: HubState; onLibrary: () => void; onAdd: () => void }) {
  const steps = [
    { done: hub.content.length > 0, title: "Add content", text: "Upload images, videos, or a PDF menu, or make a message slide.", action: <button className="btn sm" onClick={onLibrary}>Open the library</button> },
    { done: hub.players.length > 0, title: "Connect a screen", text: "Install a player and enter the hub address and token, or add a screen for a smart TV's browser.", action: <button className="btn sm" onClick={onAdd}>Add screen</button> },
    { done: hub.players.some((p) => p.release), title: "Push content to it", text: "Select the screen, choose its main content, and push.", action: null },
  ];
  if (steps.every((s) => s.done)) return null;
  return (
    <section className="get-started" aria-label="Get started">
      <h2>Get started</h2>
      <ol>
        {steps.map((s, i) => (
          <li key={s.title} className={s.done ? "done" : ""}>
            <span className="step-num" aria-hidden="true">{s.done ? "✓" : i + 1}</span>
            <div>
              <b>{s.title}</b>
              <p className="copy-sm muted">{s.text}</p>
            </div>
            {!s.done && s.action}
          </li>
        ))}
      </ol>
    </section>
  );
}

export function Screens({ hub, refresh, say, onLibrary }: { hub: HubState; refresh: () => void; say: Say; onLibrary: () => void }) {
  const [selected, setSelected] = useState(demoParam("select") ?? hub.players[0]?.host ?? "");
  const [sheet, setSheet] = useState(false);
  const [filter, setFilter] = useState<Filter>("all");
  const [query, setQuery] = useState("");
  const search = useRef<HTMLInputElement>(null);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const typing = (e.target as HTMLElement).closest?.("input, textarea, select");
      if (e.key === "/" && !typing) {
        e.preventDefault();
        search.current?.focus();
      }
      if (e.key === "Escape") setSheet(false);
    };
    addEventListener("keydown", onKey);
    return () => removeEventListener("keydown", onKey);
  }, []);
  const [adding, setAdding] = useState(demoParam("open") === "add");
  const [pushing, setPushing] = useState(demoParam("open") === "push" ? demoParam("group") ?? "" : "");
  const [menu, setMenu] = useState<MenuAt | null>(null);

  function openMenu(e: React.MouseEvent, p: Player) {
    e.preventDefault();
    setSelected(p.host);
    const prev = p.history?.[p.history.length - 1];
    setMenu({ x: e.clientX, y: e.clientY, items: [
      { label: "Push latest files", onClick: () => run("push", p.host), disabled: !p.content },
      { label: "Refresh screen", onClick: () => run("reload", p.host) },
      { label: "Take screenshot", onClick: () => requestScreenshot(p.host).then(() => say(`Asked ${nameOf(p)} for a screenshot. It arrives within 30 seconds.`), (err) => say(String(err), true)), disabled: !p.online },
      ...(p.group ? [{ label: `Push to ${p.group}…`, onClick: () => setPushing(p.group!) }] : []),
      "-",
      { label: prev ? `Roll back to ${prev.content}` : "Nothing to roll back to", onClick: () => run("rollback", p.host), disabled: !prev },
      { label: "Remove screen", onClick: () => run("forget", p.host), danger: true, confirm: "Click again to remove" },
    ] });
  }

  async function run(action: Action, host: string, content?: string) {
    try {
      await act(action, host, content);
      const p = hub.players.find((x) => x.host === host);
      const who = host === "*" ? "every screen" : p ? nameOf(p) : host;
      say(
        action === "push" ? `Pushed to ${who}. Screens pick it up within 30 seconds.`
        : action === "reload" ? `Refresh sent to ${who}.`
        : action === "rollback" ? `Rolled back ${who}.`
        : `Removed ${who}. It comes back if it checks in again.`,
      );
      if (action === "forget") setSelected("");
    } catch (e) {
      say(String(e), true);
    }
    refresh();
  }

  async function refreshGroup(members: Player[], group: string) {
    try {
      for (const p of members) await act("reload", p.host);
      say(`Refresh sent to ${group}.`);
    } catch (e) {
      say(String(e), true);
    }
    refresh();
  }

  const groups = [...new Set(hub.players.map((p) => p.group).filter((g): g is string => !!g))].sort((a, b) => a.localeCompare(b));
  const q = query.trim().toLowerCase();
  const shown = hub.players.filter(
    (p) =>
      (filter === "all" || (filter === "attention" && needsAttention(p)) || (filter === "offline" && !p.online) || (filter === "updating" && isUpdating(p))) &&
      (!q || [p.host, p.label, p.group, p.location, p.content, p.showing_content].some((v) => v?.toLowerCase().includes(q))),
  );
  const sections: [string, Player[]][] = groups.map((g) => [g, shown.filter((p) => p.group === g)] as [string, Player[]]).filter(([, m]) => m.length);
  const loose = shown.filter((p) => !p.group);
  if (loose.length) sections.push([groups.length ? "Not in a group" : "", loose]);
  const current = hub.players.find((p) => p.host === selected);
  const online = hub.players.filter((p) => p.online).length;
  const updating = hub.players.filter(isUpdating).length;
  const offline = hub.players.length - online;

  return (
    <>
      <GetStarted hub={hub} onLibrary={onLibrary} onAdd={() => setAdding(true)} />
      <div className="toolbar">
        <div className="filters" role="group" aria-label="Show">
          {([
            ["all", "All", hub.players.length],
            ["attention", "Needs attention", hub.players.filter(needsAttention).length],
            ["offline", "Offline", offline],
            ["updating", "Updating", updating],
          ] as [Filter, string, number][]).map(([f, label, n]) => (
            <button key={f} className="chip" aria-pressed={filter === f} onClick={() => setFilter(f)}>
              {label} <span className="num">{n}</span>
            </button>
          ))}
          <input ref={search} className="search" type="search" value={query} onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === "Escape" && query && (e.stopPropagation(), setQuery(""))} placeholder="Search screens" aria-label="Search screens" title="Press / to search" />
        </div>
        <div className="bar-actions">
          <button className="btn" onClick={() => setAdding(true)}>Add screen</button>
          <ConfirmButton label="Refresh all" confirm="Click again to refresh all" onConfirm={() => run("reload", "*")} disabled={!hub.players.length} />
          <ConfirmButton className="btn primary" label="Push to all" confirm="Click again to push to all" onConfirm={() => run("push", "*")} disabled={!hub.players.length} />
        </div>
      </div>

      <div className="layout">
        <section aria-label="Screens">
          {hub.players.length > 0 && shown.length === 0 ? (
            <div className="empty">
              <h2>No screens match</h2>
              <p className="copy-sm muted">{filter !== "all" ? "Nothing needs your attention right now." : "Try a different search."}</p>
              <div><button className="btn" onClick={() => { setFilter("all"); setQuery(""); }}>Show all screens</button></div>
            </div>
          ) : hub.players.length === 0 ? (
            <div className="empty">
              <h2>No screens yet</h2>
              <p className="copy-sm muted">Screens appear here the first time they check in. You can also add one before it's plugged in.</p>
              <div><button className="btn primary" onClick={() => setAdding(true)}>Add screen</button></div>
            </div>
          ) : (
            sections.map(([group, members]) => (
              <div className="section" key={group || "all"}>
                {group && (
                  <div className="section-head">
                    <div>
                      <h2>{group}</h2>
                      <p className="copy-sm muted">
                        {members.length} {members.length === 1 ? "screen" : "screens"}, {members.filter((m) => m.online).length} online
                      </p>
                    </div>
                    {group !== "Not in a group" && (
                      <div className="bar-actions">
                        <button className="btn sm" onClick={() => refreshGroup(members, group)}>Refresh group</button>
                        <button className="btn sm" onClick={() => setPushing(group)}>Push to group</button>
                      </div>
                    )}
                  </div>
                )}
                <div className="wall">
                  {members.map((p) => (
                    <Screen key={p.host} p={p} now={hub.now} selected={p.host === selected} onSelect={() => { setSelected(p.host); setSheet(true); }} onMenu={(e) => openMenu(e, p)} />
                  ))}
                </div>
              </div>
            ))
          )}
        </section>
        {current ? (
          <Detail key={current.host} p={current} hub={hub} groups={groups} run={run} refresh={refresh} say={say} open={sheet} onClose={() => setSheet(false)} />
        ) : (
          <aside className="detail placeholder">
            <p className="copy-sm muted">Select a screen to change its content, schedule, display, or details.</p>
          </aside>
        )}
      </div>
      {sheet && <div className="sheet-backdrop" onClick={() => setSheet(false)} aria-hidden="true" />}
      {menu && <ContextMenu at={menu} onClose={() => setMenu(null)} />}
      {adding && <AddScreen groups={groups} onClose={() => setAdding(false)} onAdded={(h) => { setSelected(h); refresh(); }} say={say} />}
      {pushing && <PushGroup group={pushing} members={hub.players.filter((p) => p.group === pushing)} hub={hub} onClose={() => setPushing("")} say={say} refresh={refresh} />}
    </>
  );
}
