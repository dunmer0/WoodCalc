// Explicația care apare la trecerea cu mouse-ul (sau la focus): numele comenzii, tasta și un rând de text.
export type Tip = { label: string; key?: string; hint?: string; /** Unde apare față de buton */ side?: "right" | "bottom" | "top" };

let box: HTMLDivElement | null = null;
let owner: HTMLElement | null = null;
let timer: ReturnType<typeof setTimeout> | undefined;

function show(el: HTMLElement, t: Tip) {
  if (!el.isConnected) return;
  if (!box) {
    box = document.createElement("div");
    box.className = "cmd-tip";
    box.setAttribute("role", "tooltip");
    document.body.append(box);
  }
  const head = document.createElement("div");
  const name = document.createElement("strong");
  name.textContent = t.label;
  head.append(name);
  if (t.key) {
    const k = document.createElement("kbd");
    k.textContent = t.key;
    head.append(k);
  }
  box.replaceChildren(head);
  if (t.hint) {
    const h = document.createElement("div");
    h.textContent = t.hint;
    box.append(h);
  }
  box.style.display = "block";
  owner = el;
  const r = el.getBoundingClientRect(), b = box.getBoundingClientRect(), gap = 8;
  const side = t.side ?? "bottom";
  let x = side === "right" ? r.right + gap : r.left + r.width / 2 - b.width / 2;
  let y = side === "right" ? r.top + r.height / 2 - b.height / 2 : side === "top" ? r.top - b.height - gap : r.bottom + gap;
  x = Math.min(Math.max(8, x), innerWidth - b.width - 8);
  y = Math.min(Math.max(8, y), innerHeight - b.height - 8);
  box.style.left = `${x}px`;
  box.style.top = `${y}px`;
}

function hide(el: HTMLElement) {
  clearTimeout(timer);
  if (owner !== el || !box) return;
  box.style.display = "none";
  owner = null;
}

export function tip(el: HTMLElement, t: Tip | null) {
  let cur = t;
  const enter = () => {
    clearTimeout(timer);
    // când o explicație e deja pe ecran, următoarea apare imediat
    if (cur) timer = setTimeout(() => cur && show(el, cur), owner ? 0 : 250);
  };
  const focus = () => { if (cur && el.matches(":focus-visible")) show(el, cur); };
  const leave = () => hide(el);
  el.addEventListener("pointerenter", enter);
  el.addEventListener("pointerleave", leave);
  el.addEventListener("pointerdown", leave);
  el.addEventListener("focus", focus);
  el.addEventListener("blur", leave);
  return {
    update(n: Tip | null) { cur = n; if (!n) hide(el); },
    destroy() {
      hide(el);
      el.removeEventListener("pointerenter", enter);
      el.removeEventListener("pointerleave", leave);
      el.removeEventListener("pointerdown", leave);
      el.removeEventListener("focus", focus);
      el.removeEventListener("blur", leave);
    },
  };
}
