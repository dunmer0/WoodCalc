// Fila Model 3D: meniul din dreapta, panoul de proprietăți, ascundere, tabel, pe garajul din șablon.
import { click, key, menu, newGarage, openModel } from "../steps.mjs";

const prop = (page, label) => page.locator(".props label").filter({ hasText: label }).first();

export default [
  ["garaj nou", newGarage],
  ["fila model", openModel],
  ["bara aleasa din meniu", async ({ page }) => {
    await click(page, 0.347, 0.83, { button: "right" });
    await menu(page, "Selectează barele cu aceeași secțiune");
  }],
  ["o singura bara", async ({ page }) => {
    await click(page, 0.347, 0.83);
  }],
  ["sectiune si capete schimbate", async ({ page }) => {
    await prop(page, "Secțiune").locator("select").selectOption({ index: 0 }, { timeout: 4000 });
    await page.locator(".props select").filter({ hasText: "articulată" }).first().selectOption({ index: 0 }, { timeout: 4000 });
  }],
  ["imparte la mijloc", async ({ page }) => {
    await click(page, 0.347, 0.83, { button: "right" });
    await menu(page, "Împarte la mijloc");
  }],
  ["reazem pe nodul nou", async ({ page }) => {
    await page.locator(".props select").first().selectOption({ index: 1 }).catch(() => {});
  }],
  ["ascunde si arata tot", async ({ page }) => {
    await click(page, 0.347, 0.83, { button: "right" });
    await menu(page, "Ascunde");
    await key(page, "Shift+H");
  }],
  ["sterge bara", async ({ page }) => {
    await click(page, 0.347, 0.83, { button: "right" });
    await menu(page, "Șterge");
  }],
  ["anuleaza si reface", async ({ page }) => {
    await key(page, "Control+z");
    await key(page, "Control+z");
    await key(page, "Control+y");
  }],
  ["verificarea modelului", async ({ page }) => {
    await page.locator(".status button.state").click();
  }],
  ["date si inapoi", async ({ page }) => {
    await page.locator("button, [role=tab]").filter({ hasText: /^Date$/ }).first().click();
    await page.waitForTimeout(500);
    await openModel({ page });
  }],
];
