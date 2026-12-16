import type { Battery, BtRow, Paused, Row } from "../types";

export const READ_ONLY = "Changes are not saved: state.json is from a newer usher or could not be read.";

export const pausedText = (p: Paused) => `usher paused auto-switch: ${p.name} kept taking ${p.role}`;

export function lastSeen(ts: number | null, now: number): string {
  if (ts === null) return "";
  const min = Math.floor((now - ts) / 60_000);
  if (min < 1) return "last seen just now";
  if (min < 60) return `last seen ${min} min`;
  const h = Math.floor(min / 60);
  return h < 24 ? `last seen ${h} h` : `last seen ${Math.floor(h / 24)} d`;
}

export function batteryText(b: Battery): { text: string; low: boolean } | null {
  const buds = ([["L", b.left], ["R", b.right], ["case", b.case]] as const).filter(([, v]) => v !== null);
  const text = buds.length > 0 ? buds.map(([name, v]) => `${name} ${v}`).join(" · ") : b.main !== null ? `${b.main}%` : null;
  const shown = buds.length > 0 ? buds.map(([, v]) => v) : [b.main];
  return text === null ? null : { text, low: shown.some((v) => v !== null && v <= 20) };
}

export const busyText = (bt: BtRow | null) =>
  bt?.busy ? (bt.busy === "connect" ? "Connecting…" : "Disconnecting…") : null;

export function rowLabel(row: Row, count: number, now: number, bt: BtRow | null = null): string {
  const battery = bt?.battery && batteryText(bt.battery);
  return [
    row.name,
    row.rank === null ? "not ranked" : `${row.rank} of ${count}`,
    row.active && "active",
    !row.connected && "disconnected",
    !row.connected && lastSeen(row.lastSeen, now),
    row.neverUse && "never use",
    battery && `battery ${battery.text}`,
    busyText(bt),
  ].filter(Boolean).join(", ");
}

export const movedText = (name: string, position: number, count: number) =>
  `Moved ${name} to position ${position} of ${count}.`;
