// slotq-bar: the machine's job queue as one line at the bottom; a click opens the queue as a popup.
// A view of `slotq status --json`; actions run the slotq CLI.
// core.js, view.js and control.js are copies of herdr/shared/ in the slotq repo (npm run sync).

import { View, div, svg } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { theme, props, openOverlay } from "herdr";
import { Control } from "./control.js";
import { headline, errorText } from "./core.js";
import { pools, note, foot } from "./view.js";

// The popup's parts in px: header, footer, two rules and the body's padding; then each pool's
// head and the gap after it, each job (two lines), each pool's reason line, and a note.
const FRAME = 52 + 40 + 2 + 28;
const POOL = 20 + 24;
const JOB = 48;
const WHY = 18;
const NOTE = 60;

/** Tall enough for every pool and job, up to 640 px; the list scrolls past that. */
export function popupHeight(v) {
  const jobs = v.pools.reduce((a, p) => a + p.rows.length, 0);
  const whys = v.pools.filter((p) => p.why).length;
  const extra = v.state === "busy" ? 0 : NOTE;
  return Math.max(220, Math.min(640, FRAME + extra + v.pools.length * POOL + jobs * JOB + whys * WHY));
}

export default class SlotqBar extends View {
  init(_props, cx) {
    // A popup: opened from the bar, or by a key (`mod.open:slotq-bar`), which gives no props but an overlay id.
    const p = props() ?? {};
    this.popup = Boolean(p.popup || p.overlay);
    this.c = new Control();
    // The bar posts notifications; a popup is a second copy and stays quiet.
    this.c.start(cx, { alert: !this.popup, overlay: p.overlay ?? null });
  }

  open() {
    const v = this.c.v;
    openOverlay({ mod: "slotq-bar", kind: "popup", width: 460, height: popupHeight(v), props: { popup: true } });
  }

  render() {
    return this.popup ? this.list() : this.bar();
  }

  bar() {
    const t = theme();
    const v = this.c.v;
    const parts =
      v.state === "error"
        ? [div().text_color(t.muted).child(errorText(v.error).title)]
        : [
            ...(v.state === "disk" ? [div().text_color(t.blocked).child("paused: disk")] : []),
            ...(v.state === "paused" ? [div().text_color(t.working).child("paused")] : []),
            ...v.pools.map((p) =>
              h_flex()
                .child(`${p.name} ${p.used}/${p.slots}`)
                .when(p.waiting > 0, (el) => el.child(div().text_color(t.dim).child(` +${p.waiting}`))),
            ),
            ...[v.foot?.cpu, v.foot?.mem].filter(Boolean).map((s) => div().text_color(t.dim).child(s)),
          ];
    return h_flex()
      .id("root")
      .size_full()
      .px(16)
      .items_center()
      .bg(t.chrome)
      .border_t(1)
      .border_color(t.border)
      .text_size(12)
      .text_color(t.muted)
      .child(div().flex_1())
      .child(
        h_flex()
          .id("open")
          .gap(16)
          .items_center()
          .cursor_pointer()
          .hover((s) => s.text_color(t.foreground))
          .on_click(() => this.open())
          .child(div().text_color(t.foreground).child("slotq"))
          .children(parts),
      );
  }

  // The popup: a header with the state and the pause button, every pool (even idle ones, so the
  // slots are visible), and the machine pinned at the bottom with how to close.
  list() {
    const t = theme();
    const v = this.c.v;
    const paused = v.state === "paused";
    const ctx = this.c.ctx(false);
    const n = note(v, t, ctx);
    const rule = () => div().h(1).flex_none().bg(t.border);
    const state = v.state === "disk" ? "paused: disk" : paused ? "paused" : headline(v);
    const tone = v.state === "disk" ? t.blocked : paused ? t.working : v.state === "busy" ? t.foreground : t.dim;
    const head = h_flex()
      .flex_none()
      .h(52)
      .px(20)
      .gap(10)
      .items_center()
      .child(div().text_size(14).font_weight(600).text_color(t.foreground).child("slotq"))
      .when(Boolean(state), (el) =>
        el.child(h_flex().gap(6).items_center().child(div().size(6).rounded(3).bg(tone)).child(div().text_color(t.muted).child(state))),
      )
      .child(div().flex_1())
      .when(v.state !== "error", (el) =>
        el.child(
          h_flex()
            .id("toggle")
            .h(26)
            .px(10)
            .gap(6)
            .rounded(13)
            .items_center()
            .border(1)
            .border_color(t.border)
            .text_size(12)
            .cursor_pointer()
            .text_color(t.muted)
            .hover((s) => s.bg(t.hover).text_color(t.foreground))
            .on_click((_e, cx) => this.c.toggle(cx))
            .child(svg(paused ? "mods/slotq-bar/play.svg" : "mods/slotq-bar/pause.svg").size(10))
            .child(paused ? "Resume" : "Pause"),
        ),
      );
    const body = v_flex()
      .flex_1()
      .min_h(0)
      .px(20)
      .pt(16)
      .pb(12)
      .gap(16)
      .when(Boolean(n), (el) => el.child(n))
      .when(v.state === "idle", (el) => el.child(div().text_color(t.dim).child("Nothing runs or waits.")))
      .when(v.pools.length > 0, (el) => el.child(div().flex_1().min_h(0).overflow_y_scrollbar().child(pools(v, t, ctx))));
    const end = h_flex()
      .flex_none()
      .h(40)
      .px(20)
      .gap(14)
      .items_center()
      .text_size(12)
      .child(foot(v, t) ?? div())
      .child(div().flex_1())
      .child(div().text_color(t.dim).child("esc to close"));
    return v_flex()
      .id("root")
      .size_full()
      .bg(t.popover)
      .text_size(13)
      .child(head)
      .child(rule())
      .child(body)
      .child(rule())
      .child(end);
  }
}
