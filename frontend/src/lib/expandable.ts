// Acțiune pentru figuri (scheme, elevații, desene): un buton „Mărește” deschide figura pe tot ecranul; Esc sau butonul o închid.
export function expandable(node: HTMLElement) {
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = "expand-btn small ghost";
  const set = (on: boolean) => {
    node.classList.toggle("expanded", on);
    btn.textContent = on ? "✕ Închide" : "⤢ Mărește";
    btn.setAttribute("aria-label", on ? "Închide vederea mărită" : "Mărește figura");
    document.body.classList.toggle("has-expanded", on);
  };
  const toggle = () => set(!node.classList.contains("expanded"));
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape" && node.classList.contains("expanded")) set(false);
  };
  btn.addEventListener("click", toggle);
  window.addEventListener("keydown", onKey);
  node.classList.add("expandable");
  node.prepend(btn);
  set(false);
  return {
    destroy() {
      window.removeEventListener("keydown", onKey);
      if (node.classList.contains("expanded")) document.body.classList.remove("has-expanded");
      btn.remove();
    },
  };
}
