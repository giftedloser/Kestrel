import { useState } from "react";
import { clearAlert, demoParam, sendAlert, type HubState, type Level } from "./hub";
import { ago, ConfirmButton, Modal, Seg, type Say } from "./ui";

const LEVELS: [Level, string][] = [["emergency", "Emergency"], ["warning", "Notice"], ["info", "Info"]];

/** Puts one message over every screen, or one group's screens, until someone clears it. */
export function AlertComposer({ hub, onClose, refresh, say }: { hub: HubState; onClose: () => void; refresh: () => void; say: Say }) {
  const groups = [...new Set(hub.players.map((p) => p.group).filter((g): g is string => !!g))].sort((a, b) => a.localeCompare(b));
  const staged = demoParam("open") === "alert"; // guide screenshots only
  const [title, setTitle] = useState(staged ? "Please leave the building" : "");
  const [text, setText] = useState(staged ? "Use the nearest exit. Do not use the elevators." : "");
  const [level, setLevel] = useState<Level>("emergency");
  const [group, setGroup] = useState("");
  const [error, setError] = useState("");
  const count = group ? hub.players.filter((p) => p.group === group).length : hub.players.length;

  async function show() {
    if (!title.trim()) return setError("Add a headline.");
    try {
      await sendAlert({ title, text, level, group });
      say(`Message sent to ${group || "every screen"}. Screens show it within 30 seconds.`);
      refresh();
      onClose();
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <Modal title="Message on screens" onClose={onClose}>
      <div className="modal-body">
        <p className="copy-sm muted">The message covers whatever is playing until you clear it. Screens that are offline show it as soon as they reconnect.</p>
        <Seg label="Type" value={level} onChange={setLevel} options={LEVELS} />
        <label className="field">
          <span>Headline</span>
          <input value={title} onChange={(e) => { setTitle(e.target.value); setError(""); }} placeholder="Please leave the building" maxLength={80} />
        </label>
        <label className="field">
          <span>Details <em>optional</em></span>
          <textarea rows={3} value={text} onChange={(e) => setText(e.target.value)} placeholder="Use the nearest exit. Do not use the elevators." maxLength={300} />
        </label>
        <label className="field">
          <span>Show on</span>
          <select value={group} onChange={(e) => setGroup(e.target.value)}>
            <option value="">Every screen</option>
            {groups.map((g) => <option key={g} value={g}>{g}</option>)}
          </select>
        </label>
        <div className={`alert-sample ${level}`}>
          <span className="tag">{LEVELS.find(([l]) => l === level)![1].toUpperCase()}</span>
          <b>{title || "Headline"}</b>
          {text && <span>{text}</span>}
        </div>
        {error && <p className="error" role="alert">{error}</p>}
        <div className="modal-actions">
          <button className="btn" onClick={onClose}>Cancel</button>
          <ConfirmButton className="btn danger-fill" label={`Show on ${count} ${count === 1 ? "screen" : "screens"}`} confirm="Click again to show it" onConfirm={show} disabled={!count} />
        </div>
      </div>
    </Modal>
  );
}

/** The bar across the admin app while a message is up. */
export function AlertBanner({ hub, refresh, say }: { hub: HubState; refresh: () => void; say: Say }) {
  const a = hub.alert;
  if (!a) return null;
  return (
    <div className={`alert-banner ${a.level}`} role="status">
      <div>
        <b>{a.group ? `Showing on ${a.group}` : "Showing on every screen"}: {a.title}</b>
        <span>Sent {ago(hub.now - a.at)}</span>
      </div>
      <ConfirmButton className="btn sm" label="Clear message" confirm="Click again to clear" onConfirm={async () => {
        try {
          await clearAlert();
          say("Message cleared. Screens go back to their content within 30 seconds.");
          refresh();
        } catch (e) {
          say(String(e), true);
        }
      }} />
    </div>
  );
}
