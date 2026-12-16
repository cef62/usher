// @vitest-environment happy-dom
import { afterEach, expect, test } from "vitest";
import { click, key, mount } from "../test/dom";
import type { BtRow, Row } from "../types";
import { RoleList } from "./RoleList";

const row = (p: Partial<Row> = {}): Row => ({
  key: "k", name: "QC35", rank: 1, connected: true, active: false, neverUse: false, lastSeen: 1, canForget: false, ...p,
});
const bt = (p: Partial<BtRow> = {}): BtRow => ({ battery: null, action: null, busy: null, error: null, ...p });
let asked: [string, string][] = [];
const list = (r: Row, b?: BtRow) => (
  <RoleList
    role="output" rows={[r]} now={1} send={async () => true} bluetooth={b ? { k: b } : {}}
    btAction={async (action, key) => (asked.push([action, key]), true)}
  />
);
const show = (r: Row, b?: BtRow) => mount(list(r, b)).root;
const menu = (root: Element) => {
  click(root.querySelector(".more")!);
  return [...root.querySelectorAll('[role="menuitem"]')];
};
const texts = (els: Element[]) => els.map((e) => e.textContent);

afterEach(() => { asked = []; document.body.innerHTML = ""; });

test("a connected Bluetooth row shows its badge, low in the warning style", () => {
  const battery = { main: 80, left: null, right: null, case: null };
  const ok = show(row(), bt({ battery })).querySelector(".badge")!;
  expect([ok.textContent, ok.className]).toEqual(["80%", "badge"]);
  const low = show(row(), bt({ battery: { ...battery, main: 12 } })).querySelector(".badge")!;
  expect([low.textContent, low.className]).toEqual(["12%", "badge low"]);
});

test("the menu offers Connect for a disconnected paired row and sends the row's key", () => {
  const items = menu(show(row({ connected: false }), bt({ action: "connect" })));
  expect(texts(items)).toEqual(["Connect", "Move up", "Move down", "Never use"]);
  click(items[0]!);
  expect(asked).toEqual([["connect", "k"]]);
  expect(document.querySelector('[aria-live="polite"]')?.textContent).toBe("Connecting QC35…");
});

test("the menu offers Disconnect for a connected row", () => {
  const items = menu(show(row(), bt({ action: "disconnect" })));
  click(items[0]!);
  expect(asked).toEqual([["disconnect", "k"]]);
});

test("a busy row shows Connecting… and its menu has no Connect", () => {
  const root = show(row({ connected: false }), bt({ action: "connect", busy: "connect" }));
  expect(texts([...root.querySelectorAll(".seen")])).toEqual(["Connecting…"]);
  expect(texts(menu(root))).toEqual(["Move up", "Move down", "Never use"]);
});

test("a row error shows under the row as an alert", () => {
  const root = show(row({ connected: false }), bt({ error: "Couldn't connect QC35" }));
  expect(root.querySelector('li [role="alert"]')?.textContent).toBe("Couldn't connect QC35");
});

test("rows with no bluetooth entry render as before", () => {
  const root = show(row());
  expect(root.querySelector(".badge, .seen, [role=alert]")).toBeNull();
  expect(texts(menu(root))).toEqual(["Move up", "Move down", "Never use"]);
});

test("an open menu keeps the focus when its Bluetooth item goes or changes", () => {
  const { root, rerender } = mount(list(row(), bt({ action: "disconnect" })));
  menu(root);
  expect(document.activeElement?.textContent).toBe("Disconnect");
  rerender(list(row(), bt({ action: "connect" })));
  expect(document.activeElement?.getAttribute("role")).toBe("menu");
  rerender(list(row(), bt({ action: "disconnect" })));
  key(document.activeElement!, "ArrowDown");
  expect(document.activeElement?.textContent).toBe("Disconnect");
  rerender(list(row(), bt()));
  expect(document.activeElement?.getAttribute("role")).toBe("menu");
});

test("a busy row drops its badge, so the name keeps its room", () => {
  const battery = { main: null, left: 80, right: 75, case: 40 };
  expect(show(row(), bt({ battery, busy: "disconnect" })).querySelector(".badge")).toBeNull();
});

test("a second Connect changes the live region again", () => {
  const root = show(row({ connected: false }), bt({ action: "connect" }));
  const said = () => root.querySelector('[aria-live="polite"]')!.textContent;
  click(menu(root)[0]!);
  const first = said();
  click(menu(root)[0]!);
  expect(said()).not.toBe(first);
  expect(said()!.trim()).toBe(first);
});
