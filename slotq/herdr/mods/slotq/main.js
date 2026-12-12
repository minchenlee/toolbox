// slotq: the machine's job queue as a side panel. A view of `slotq status --json`; actions run the slotq CLI.
// core.js, view.js and control.js are copies of herdr/shared/ in the slotq repo (npm run sync).

import { View, div, svg } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { theme } from "herdr";
import { Control } from "./control.js";
import { headline } from "./core.js";
import { pools, note, foot } from "./view.js";

export default class SlotqPanel extends View {
  init(_props, cx) {
    this.c = new Control();
    this.c.start(cx, { alert: true });
  }

  render() {
    const t = theme();
    const v = this.c.v;
    const paused = v.state === "paused";
    const n = note(v, t, this.c.ctx(false));
    const head = h_flex()
      .gap(10)
      .items_center()
      .child(div().text_color(t.foreground).child("slotq"))
      .child(
        div()
          .text_color(v.state === "disk" ? t.blocked : paused ? t.working : t.muted)
          .child(v.state === "disk" ? "paused: disk" : paused ? "paused" : headline(v)),
      )
      .child(div().flex_1())
      .when(v.state !== "error", (el) =>
        el.child(
          div()
            .id("toggle")
            .size(28)
            .rounded(6)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_color(t.muted)
            .hover((s) => s.bg(t.hover).text_color(t.foreground))
            .on_click((_e, cx) => this.c.toggle(cx))
            .child(svg(paused ? "mods/slotq/play.svg" : "mods/slotq/pause.svg").size(12)),
        ),
      );
    const body =
      v.state === "idle"
        ? div().flex_1().flex().items_center().justify_center().text_color(t.dim).child("Nothing runs or waits.")
        : div().flex_1().min_h(0).overflow_y_scrollbar().child(pools(v, t, this.c.ctx(false)));
    return v_flex()
      .id("root")
      .size_full()
      .bg(t.chrome)
      .border_l(1)
      .border_color(t.border)
      .text_size(13)
      .px(24)
      .pt(16)
      .pb(18)
      .gap(20)
      .child(head)
      .when(Boolean(n), (el) => el.child(n))
      .child(body)
      .when(Boolean(v.foot), (el) => el.child(foot(v, t)));
  }
}
