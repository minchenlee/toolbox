// The queue as GPUI elements, shared by the panel (slotq) and the bar's popup (slotq-bar).
// This file is copied into each mod folder by `npm run sync`; edit it in herdr/shared/.
//
// Minimal by design: grey type, one hairline, colour only for trouble (theme `working` for late, `blocked` for disk).

import { div } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { errorText } from "./core.js";

/**
 * ctx: { mono, compact, hover, confirm, act(what, row, cx) }
 *   what: "focus" (open the job's tab), "hover", "unhover", "ask" (show the cancel question), "yes", "no".
 */
export function pools(v, t, ctx) {
  return v_flex().gap(ctx.compact ? 12 : 24).children(v.pools.map((p) => pool(p, t, ctx)));
}

function pool(p, t, ctx) {
  const head = ctx.compact
    ? h_flex().text_size(11).text_color(t.muted).child(div().child(p.name.toUpperCase())).child(div().flex_1()).child(`${p.used}/${p.slots}`)
    : h_flex()
        .gap(10)
        .items_center()
        .child(div().text_color(t.foreground).child(p.name))
        .child(dots(p, t))
        .child(div().flex_1())
        .child(div().text_color(t.muted).child(`${p.used}/${p.slots}`));
  return v_flex()
    .id(`pool-${p.name}`)
    .gap(ctx.compact ? 0 : 2)
    .child(head)
    .children(p.rows.map((r) => row(r, t, ctx)))
    .when(Boolean(p.why), (el) => el.child(div().pt(2).text_size(11.5).text_color(t.dim).child(p.why ?? "")));
}

function dots(p, t) {
  const n = Math.min(p.slots, 12);
  return h_flex()
    .gap(4)
    .children(Array.from({ length: n }, (_, i) => (i < p.used ? div().size(5).rounded(3).bg(t.foreground) : div().size(5).rounded(3).border(1).border_color(t.dim))));
}

function row(r, t, ctx) {
  const waiting = r.kind === "wait";
  const asking = ctx.confirm === r.id;
  const hovered = ctx.hover === r.id;
  const time = div()
    .flex_none()
    .text_color(r.overdue ? t.working : waiting ? t.dim : t.muted)
    .child(waiting ? `waiting ${r.time}` : r.time);
  // Running: a filled dot (amber when late). Waiting: an empty ring.
  const mark = div()
    .id(`mark-${r.id}`)
    .size(7)
    .flex_none()
    .rounded(4)
    .when(waiting, (el) => el.border(1).border_color(t.dim))
    .when(!waiting, (el) => el.bg(r.overdue ? t.working : t.foreground));
  const use = [r.mem, r.cpu].filter(Boolean).join(" · ");
  const cancel = div()
    .id(`cancel-${r.id}`)
    .flex_none()
    .px(4)
    .text_color(t.dim)
    .cursor_pointer()
    .hover((s) => s.text_color(t.foreground))
    .on_click((_e, cx) => {
      cx.stop_propagation?.();
      ctx.act("ask", r, cx);
    })
    .child("×");
  const mono = (el) => (ctx.mono ? el.font_family(ctx.mono) : el);

  const base = (ctx.compact ? h_flex().gap(12).py(5) : v_flex().gap(2).py(5))
    .id(`job-${r.id}`)
    .rounded(6)
    .on_hover((h, cx) => ctx.act(h ? "hover" : "unhover", r, cx))
    .when(Boolean(r.terminal), (el) => el.cursor_pointer().on_click((_e, cx) => ctx.act("focus", r, cx)));

  if (asking) {
    return h_flex()
      .id(`job-${r.id}`)
      .gap(12)
      .py(5)
      .items_center()
      .child(div().flex_1().truncate().text_color(t.foreground).child(`Cancel ${r.who}?`))
      .child(div().id(`yes-${r.id}`).cursor_pointer().text_color(t.blocked).on_click((_e, cx) => ctx.act("yes", r, cx)).child("Cancel job"))
      .child(div().id(`no-${r.id}`).cursor_pointer().text_color(t.muted).on_click((_e, cx) => ctx.act("no", r, cx)).child("Keep"));
  }

  if (ctx.compact) {
    return base
      .items_center()
      .child(mark)
      .child(div().w(120).flex_none().truncate().text_color(waiting ? t.muted : t.foreground).child(r.who))
      .child(mono(div().flex_1().truncate().text_size(11.5).text_color(waiting ? t.dim : t.muted)).child(r.cmd))
      .child(div().w(76).flex_none().truncate().text_size(11.5).text_color(t.dim).child(use))
      .child(time.w(waiting ? 84 : 40))
      .child(hovered ? cancel : div().w(16).flex_none());
  }
  return base
    .child(
      h_flex()
        .gap(12)
        .items_center()
        .child(h_flex().flex_1().min_w(0).gap(10).items_center().child(mark).child(div().flex_1().truncate().text_color(waiting ? t.muted : t.foreground).child(r.who)))
        .child(time)
        .child(hovered ? cancel : div().w(16).flex_none()),
    )
    .child(
      h_flex()
        .gap(12)
        .pl(17)
        .child(mono(div().flex_1().truncate().text_size(11.5).text_color(waiting ? t.dim : t.muted)).child(r.cmd))
        .when(Boolean(use), (el) => el.child(div().flex_none().text_size(11.5).text_color(t.dim).child(use)))
        .child(div().w(16).flex_none()),
    );
}

/** A line under the header when the queue is not simply running. */
export function note(v, t, ctx) {
  if (v.state === "error") {
    const e = errorText(v.error);
    return v_flex()
      .gap(4)
      .child(div().text_color(t.foreground).child(e.title))
      .when(Boolean(e.body), (el) => el.child(div().text_color(t.muted).text_size(12).child(e.body)));
  }
  if (v.state === "disk") {
    return v_flex()
      .gap(2)
      .text_color(t.muted)
      .child(h_flex().gap(4).child(div().text_color(t.blocked).child(`${(v.disk.free ?? 0).toFixed(1)} GiB`)).child(`free, floor is ${v.disk.floor} GiB.`))
      .child(div().child("No new job starts. Running jobs go on."))
      .child(div().child("The queue starts again by itself."));
  }
  if (v.state === "paused") {
    return div().text_color(t.muted).child("Paused. Running jobs go on; new ones wait.");
  }
  if (v.problems.length) {
    return v_flex()
      .gap(2)
      .text_size(12)
      .child(div().text_color(t.working).child(`slotq-config: ${v.problems.length === 1 ? "1 problem" : `${v.problems.length} problems`}`))
      .children(v.problems.slice(0, 3).map((p) => div().text_color(t.muted).child(p)));
  }
  return null;
}

/** The machine in one quiet line: cpu, memory, disk. */
export function foot(v, t) {
  if (!v.foot) return null;
  const f = v.foot;
  return h_flex()
    .gap(14)
    .text_size(12)
    .text_color(t.muted)
    .when(Boolean(f.cpu), (el) => el.child(f.cpu))
    .when(Boolean(f.mem), (el) => el.child(f.mem))
    .when(Boolean(f.disk), (el) => el.child(div().text_color(f.lowDisk ? t.blocked : t.muted).child(f.disk)));
}
