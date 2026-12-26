// Gesturi folosite de mai multe scenarii.
export const tabBtn = (page, name) => page.locator("button, [role=tab]").filter({ hasText: new RegExp(`^${name}$`) }).first();

export async function newGarage({ page, settle }) {
  await page.locator("text=STRUCTURI 3D").locator("xpath=ancestor::*[1]").locator("button", { hasText: "+" }).click();
  await page.getByText("Garaj / copertină pe stâlpi").click();
  await settle();
}

export async function openModel({ page }) {
  await tabBtn(page, "Model 3D").click();
  await page.waitForTimeout(600);
}

/** Punct pe desenul 3D, în fracțiuni din lățimea și înălțimea lui */
export async function at(page, fx, fy) {
  const box = await page.locator(".vp canvas").first().boundingBox();
  return { x: box.x + box.width * fx, y: box.y + box.height * fy };
}
export async function click(page, fx, fy, opts = {}) {
  const p = await at(page, fx, fy);
  await page.mouse.move(p.x, p.y);
  await page.waitForTimeout(80);
  await page.mouse.click(p.x, p.y, opts);
  await page.waitForTimeout(150);
}
export async function drag(page, a, b) {
  const p = await at(page, ...a);
  const q = await at(page, ...b);
  await page.mouse.move(p.x, p.y);
  await page.mouse.down();
  await page.mouse.move((p.x + q.x) / 2, (p.y + q.y) / 2, { steps: 4 });
  await page.mouse.move(q.x, q.y, { steps: 4 });
  await page.mouse.up();
  await page.waitForTimeout(150);
}
/** Tastă trimisă paginii, nu unui câmp */
export async function key(page, k) {
  await page.evaluate(() => (document.activeElement instanceof HTMLElement ? document.activeElement.blur() : null));
  await page.keyboard.press(k);
  await page.waitForTimeout(200);
}
export const opt = (page, label) => page.locator(".over label, .status label, .props label").filter({ hasText: label }).first();
export async function menu(page, text) {
  await page.locator(".ctx [role=menuitem]").filter({ hasText: text }).first().click({ timeout: 4000 });
  await page.waitForTimeout(200);
}
