import type { Player, Slot } from "./hub";
import { useEffect, useState } from "react";

export const DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
export const minutes = (t: string) => Number(t.slice(0, 2)) * 60 + Number(t.slice(3));
export const clock = (m: number) => `${Math.floor(m / 60) % 12 || 12}${m % 60 ? `:${String(m % 60).padStart(2, "0")}` : ""} ${m % 1440 < 720 ? "AM" : "PM"}`;
const ofDay = (d: Date) => d.getHours() * 60 + d.getMinutes();
/** Kestrel counts days from Monday. */
export const weekday = (d: Date) => (d.getDay() + 6) % 7;

/** The time, kept current to half a minute. */
export function useTime() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const t = setInterval(() => setNow(new Date()), 30000);
    return () => clearInterval(t);
  }, []);
  return { at: ofDay(now), day: weekday(now), now };
}

/** A stretch of one day with one thing on. `slot` is set when it comes from the schedule. */
export type Stretch = { from: number; to: number; content: string; slot: boolean };

const covers = (s: Slot, day: number, m: number) => {
  const [a, b] = [minutes(s.start), minutes(s.end)];
  return a < b ? s.days.includes(day) && m >= a && m < b : (s.days.includes(day) && m >= a) || (s.days.includes((day + 6) % 7) && m < b);
};

/** What a screen shows through a day, in order. The first matching time slot wins, and its main content fills the rest. */
export function dayOf(p: Player, day: number): Stretch[] {
  const cuts = [...new Set([0, 1440, ...p.schedule.flatMap((s) => [minutes(s.start), minutes(s.end)])])].sort((a, b) => a - b);
  const out: Stretch[] = [];
  for (let i = 0; i + 1 < cuts.length; i++) {
    const slot = p.schedule.find((s) => covers(s, day, cuts[i]));
    const next = { from: cuts[i], to: cuts[i + 1], content: slot?.content ?? (p.release ? p.content ?? "" : ""), slot: !!slot };
    const last = out[out.length - 1];
    if (last && last.content === next.content && last.slot === next.slot) last.to = next.to;
    else out.push(next);
  }
  return out.filter((s) => s.content);
}

/** What's on at this minute, when it ends, and what follows. `next` is missing when nothing changes for a day. */
export function outlook(p: Player, day: number, at: number): { now?: Stretch; until?: number; next?: Stretch } {
  const ahead = [...dayOf(p, day), ...dayOf(p, (day + 1) % 7).map((s) => ({ ...s, from: s.from + 1440, to: s.to + 1440 }))];
  const i = ahead.findIndex((s) => at >= s.from && at < s.to);
  const now = ahead[i];
  const next = ahead.slice(i + 1).find((s) => !now || s.content !== now.content);
  return next && next.from <= at + 1440 ? { now, until: next.from % 1440, next } : { now };
}
