/** Mută elementul în altă parte a paginii (de ex. în bara de sus), cât timp există. */
export function portal(el: HTMLElement, target: string) {
  document.querySelector(target)?.append(el);
  return { destroy: () => el.remove() };
}
