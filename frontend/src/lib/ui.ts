// MiraclePay shared UI helpers — Waves 154/157/197 (DESIGN.md principle 7:
// one pattern per state). Plain functions used by the JS-rendered
// dashboard markup, which cannot use .astro components.

/** Single status→badge taxonomy (design-audit/05 §4). Every page must
 *  use this instead of hand-rolled mappings. Colour is never the only
 *  signal: the label is always rendered as text. */
const BADGES: Record<string, { cls: string; label: string }> = {
  succeeded: { cls: "badge-success", label: "Succeeded" },
  completed: { cls: "badge-success", label: "Completed" },
  paid: { cls: "badge-success", label: "Paid" },
  active: { cls: "badge-success", label: "Active" },
  delivered: { cls: "badge-success", label: "Delivered" },
  verified: { cls: "badge-success", label: "Verified" },
  pending: { cls: "badge-pending", label: "Pending" },
  processing: { cls: "badge-pending", label: "Processing" },
  submitted: { cls: "badge-pending", label: "Submitted" },
  trialing: { cls: "badge-pending", label: "Trialing" },
  queued: { cls: "badge-pending", label: "Queued" },
  failed: { cls: "badge-failed", label: "Failed" },
  expired: { cls: "badge-failed", label: "Expired" },
  rejected: { cls: "badge-failed", label: "Rejected" },
  suspended: { cls: "badge-failed", label: "Suspended" },
  refunded: { cls: "badge-info", label: "Refunded" },
  partially_refunded: { cls: "badge-info", label: "Partially refunded" },
  cancelled: { cls: "badge", label: "Cancelled" },
  canceled: { cls: "badge", label: "Cancelled" },
  draft: { cls: "badge", label: "Draft" },
  disabled: { cls: "badge", label: "Disabled" },
  open: { cls: "badge-pending", label: "Open" },
  sent: { cls: "badge-info", label: "Sent" },
  issued: { cls: "badge-pending", label: "Issued" },
  overdue: { cls: "badge-failed", label: "Overdue" },
  void: { cls: "badge", label: "Void" },
  retrying: { cls: "badge-pending", label: "Retrying" },
  dead_letter: { cls: "badge-failed", label: "Dead letter" },
  deadletter: { cls: "badge-failed", label: "Dead letter" },
  voided: { cls: "badge", label: "Void" },
  resolved: { cls: "badge-success", label: "Resolved" },
  opened: { cls: "badge-pending", label: "Opened" },
  under_review: { cls: "badge-info", label: "Under review" },
  won: { cls: "badge-success", label: "Won" },
  lost: { cls: "badge-failed", label: "Lost" },
  closed: { cls: "badge", label: "Closed" },
  on_hold: { cls: "badge-pending", label: "On hold" },
  unmatched: { cls: "badge", label: "Unmatched" },
  not_payment: { cls: "badge", label: "Not a payment" },
  duplicate: { cls: "badge-info", label: "Duplicate" },
  probable: { cls: "badge-pending", label: "Probable match" },
};

export function statusBadge(status: string): string {
  const b = BADGES[status] ?? { cls: "badge", label: status.replaceAll("_", " ") };
  return `<span class="badge ${b.cls}">${b.label}</span>`;
}

/** Toast — the one home for success feedback. Auto-dismisses after
 *  5s; the timer pauses while hovered/focused, and a close button
 *  dismisses immediately (F21). */
export function toast(message: string, kind: "success" | "error" = "success"): void {
  const region = document.getElementById("toast-region");
  if (!region) return;
  const el = document.createElement("div");
  el.className = kind === "error" ? "toast toast-error" : "toast";
  const text = document.createElement("span");
  text.className = "toast-text";
  text.textContent = message;
  const close = document.createElement("button");
  close.type = "button";
  close.className = "toast-close";
  close.setAttribute("aria-label", "Dismiss notification");
  close.textContent = "×";
  el.append(text, close);
  region.appendChild(el);
  let timer = window.setTimeout(() => el.remove(), 5000);
  const pause = () => window.clearTimeout(timer);
  const resume = () => {
    window.clearTimeout(timer);
    timer = window.setTimeout(() => el.remove(), 5000);
  };
  el.addEventListener("mouseenter", pause);
  el.addEventListener("mouseleave", resume);
  el.addEventListener("focusin", pause);
  el.addEventListener("focusout", resume);
  close.addEventListener("click", () => el.remove());
}

/** Busy button: disable + spinner + busy label while an async action
 *  runs; always restores. Use instead of ad-hoc label juggling. */
export async function withBusy<T>(
  btn: HTMLButtonElement,
  busyLabel: string,
  fn: () => Promise<T>,
): Promise<T> {
  const original = btn.innerHTML;
  btn.disabled = true;
  btn.innerHTML = "";
  const spin = document.createElement("span");
  spin.className = "spinner";
  btn.append(spin, document.createTextNode(busyLabel));
  try {
    return await fn();
  } finally {
    btn.disabled = false;
    btn.innerHTML = original;
  }
}

/** Skeleton block shown after a 150ms delay (avoids flash on warm
 *  loads). Returns a cancel function; call the returned `done()`
 *  when real content renders. */
export function skeletonAfter(container: HTMLElement, rows = 3): () => void {
  const timer = window.setTimeout(() => {
    const wrap = document.createElement("div");
    wrap.className = "stack";
    wrap.dataset.skeleton = "1";
    wrap.setAttribute("aria-hidden", "true");
    for (let i = 0; i < rows; i++) {
      const s = document.createElement("div");
      s.className = "skeleton";
      s.style.height = "2.5rem";
      wrap.appendChild(s);
    }
    container.appendChild(wrap);
  }, 150);
  return () => {
    window.clearTimeout(timer);
    container.querySelector("[data-skeleton]")?.remove();
  };
}

/** Copy text with feedback (recipient numbers, links, keys). */
export async function copyText(text: string, btn?: HTMLButtonElement): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    toast("Copied to clipboard.");
    if (btn) {
      const original = btn.textContent;
      btn.textContent = "Copied ✓";
      window.setTimeout(() => (btn.textContent = original), 1600);
    }
  } catch {
    toast("Copy failed — select the text manually.", "error");
  }
}

/** Confirm dialog (native <dialog>) replacing window.confirm. */
export function confirmAction(
  message: string,
  confirmLabel = "Confirm",
  danger = true,
): Promise<boolean> {
  return new Promise((resolve) => {
    const dlg = document.createElement("dialog");
    dlg.className = "mp-dialog";
    const p = document.createElement("p");
    p.textContent = message;
    const row = document.createElement("div");
    row.className = "row";
    row.style.justifyContent = "flex-end";
    const cancel = document.createElement("button");
    cancel.className = "btn btn-ghost";
    cancel.textContent = "Cancel";
    const ok = document.createElement("button");
    ok.className = danger ? "btn btn-danger" : "btn";
    ok.textContent = confirmLabel;
    cancel.addEventListener("click", () => { dlg.close(); resolve(false); });
    ok.addEventListener("click", () => { dlg.close(); resolve(true); });
    dlg.addEventListener("cancel", () => resolve(false));
    row.append(cancel, ok);
    dlg.append(p, row);
    document.body.appendChild(dlg);
    dlg.showModal();
    // Focus the safe choice: Enter must not confirm destruction.
    cancel.focus();
  });
}

/** Field-level error: sets aria-invalid + a .field-error under the input. */
export function fieldError(input: HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement, message: string): void {
  input.setAttribute("aria-invalid", "true");
  const id = `${input.id || input.name}-error`;
  let el = document.getElementById(id);
  if (!el) {
    el = document.createElement("p");
    el.className = "field-error";
    el.id = id;
    input.insertAdjacentElement("afterend", el);
  }
  el.textContent = message;
  input.setAttribute("aria-describedby", id);
}
export function clearFieldError(input: HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement): void {
  input.removeAttribute("aria-invalid");
  document.getElementById(`${input.id || input.name}-error`)?.remove();
}

/** Scroll helper gated on reduced motion (design-audit/08). */
export function scrollToEl(el: Element): void {
  const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  el.scrollIntoView({ behavior: reduce ? "auto" : "smooth", block: "center" });
}

/** WCAG relative luminance + contrast for a #rrggbb colour. */
export function luminanceOf(hex: string): number {
  const n = parseInt(hex.replace('#', ''), 16);
  const f = (v: number): number => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * f((n >> 16) & 255) + 0.7152 * f((n >> 8) & 255) + 0.0722 * f(n & 255);
}

export function contrastRatio(hexA: string, hexB: string): number {
  const [hi, lo] = [luminanceOf(hexA), luminanceOf(hexB)].sort((a, b) => b - a);
  return (hi + 0.05) / (lo + 0.05);
}

export interface BrandAccent {
  /** Merchant colour, as supplied (#rrggbb). */
  color: string;
  /** Button text colour that passes WCAG AA on `color`. */
  onColor: "white" | "black";
  /** Hover background: color-mix away from the text colour, so
   * hover contrast is always >= the resting contrast. */
  hover: string;
}

/**
 * Merchant brand accent gate (Wave 187, hardened Wave D1 F3).
 * The payer submit button text is --text-body (0.9375rem/600) =
 * normal text, so it needs >= 4.5:1 — the old >= 3:1 white-only
 * gate admitted colours that failed AA, and overwriting the global
 * --color-brand broke dark mode (navy link text at 1.61:1).
 * Now: pick black or white text, whichever passes 4.5:1 (one of
 * them always does: max ratio >= sqrt(21) ~= 4.58), derive hover
 * with color-mix, and let callers set only the --merchant-* vars
 * that style the submit button. Platform brand tokens — links,
 * focus rings, borders — are never overwritten, in either mode.
 * Returns null for a missing/malformed colour -> platform default.
 */
export function brandAccent(hex: string | null | undefined): BrandAccent | null {
  if (!hex || !/^#[0-9a-fA-F]{6}$/.test(hex)) return null;
  const lum = luminanceOf(hex);
  const whiteRatio = 1.05 / (lum + 0.05); // white luminance = 1
  const blackRatio = (lum + 0.05) / 0.05; // black luminance = 0
  const onColor = whiteRatio >= blackRatio ? "white" : "black";
  if (Math.max(whiteRatio, blackRatio) < 4.5) return null;
  // Darken behind white text, lighten behind black text.
  const hover = `color-mix(in srgb, ${hex} 85%, ${onColor === "white" ? "black" : "white"})`;
  return { color: hex, onColor, hover };
}

/** Apply a gated merchant accent to the payer submit button vars. */
export function applyBrandAccent(accent: BrandAccent): void {
  const root = document.documentElement.style;
  root.setProperty("--merchant-brand", accent.color);
  root.setProperty("--merchant-on-brand", accent.onColor);
  root.setProperty("--merchant-brand-hover", accent.hover);
}
