// What both mods do: read the queue every few seconds, post notifications once, and run the CLI for actions.
// This file is copied into each mod folder by `npm run sync`; edit it in herdr/shared/.

import { exec, home, run, notify, shared, setShared, settings, closeOverlay } from "herdr";
import { Feed, POLL_MS, model, alerts } from "./core.js";

const SEEN = "slotq.notified";

export class Control {
  constructor() {
    this.feed = new Feed();
    this.hover = null;
    this.confirm = null;
    this.busy = false;
    this.v = model(this.feed);
    this.shown = "";
  }

  /** Starts reading now and every POLL_MS. `alert`: this copy posts notifications. `overlay`: this copy is a popup. */
  start(cx, { alert, overlay = null }) {
    this.alert = alert;
    this.overlay = overlay;
    this.tick(cx);
    cx.timer.every(POLL_MS, (cx) => this.tick(cx));
  }

  tick(cx) {
    if (this.busy) return;
    this.busy = true;
    cx.spawn(async (cx) => {
      try {
        await this.feed.read(exec, home());
        this.v = model(this.feed);
        if (this.alert) this.post();
      } finally {
        this.busy = false;
      }
      // Redraw only when what shows changed: every redraw repaints the whole window.
      const now = JSON.stringify(this.v);
      if (now !== this.shown) {
        this.shown = now;
        cx.notify();
      }
    });
  }

  post() {
    const before = Array.isArray(shared(SEEN)) ? shared(SEEN) : [];
    const { posts, seen } = alerts(this.v, before);
    for (const n of posts) notify(n);
    if (seen.length !== before.length || seen.some((k, i) => k !== before[i])) setShared(SEEN, seen);
  }

  mono() {
    return settings()?.font_family || null;
  }

  ctx(compact) {
    return { mono: this.mono(), compact, hover: this.hover, confirm: this.confirm, act: (w, r, cx) => this.act(w, r, cx) };
  }

  act(what, r, cx) {
    if (what === "focus") {
      if (!r.terminal) return;
      run("pane.focus", { terminal: r.terminal });
      // From a popup: close it so it doesn't cover the agent you jumped to.
      if (this.overlay) closeOverlay(this.overlay);
      return;
    }
    if (what === "hover" || what === "unhover") {
      const next = what === "hover" ? r.id : this.hover === r.id ? null : this.hover;
      if (next !== this.hover) {
        this.hover = next;
        cx.notify();
      }
      return;
    }
    if (what === "ask") this.confirm = r.id;
    if (what === "no") this.confirm = null;
    if (what === "yes") {
      this.confirm = null;
      this.cli(cx, ["cancel", r.id]);
    }
    cx.notify();
  }

  /** Pause or resume new jobs. */
  toggle(cx) {
    this.cli(cx, [this.v.state === "paused" ? "resume" : "pause"]);
  }

  cli(cx, args) {
    cx.spawn(async (cx) => {
      let r = null;
      try {
        r = await this.feed.slotq(exec, home(), args);
      } catch {
        r = null;
      }
      if (!r || r.code !== 0) {
        notify({ title: `slotq ${args[0]} failed`, body: (r?.stderr || "slotq not found").trim().split("\n")[0], level: "error" });
      }
      this.tick(cx);
    });
  }
}
