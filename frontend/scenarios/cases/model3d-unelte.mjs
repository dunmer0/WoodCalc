// Fila Model 3D: uneltele de desenare și opțiunile lor, pe garajul din șablon.
import { click, key, menu, newGarage, openModel, opt } from "../steps.mjs";

export default [
  ["garaj nou", newGarage],
  ["fila model", openModel],
  ["stalp cu varf schimbat", async ({ page }) => {
    await key(page, "p");
    await opt(page, "Vârf").locator("input").fill("2");
    await opt(page, "Vârf").locator("input").press("Tab");
    await click(page, 0.2, 0.75);
  }],
  ["grinda la nivel", async ({ page }) => {
    await key(page, "g");
    await click(page, 0.25, 0.3);
    await click(page, 0.45, 0.3);
    await key(page, "Escape");
  }],
  ["bara articulata", async ({ page }) => {
    await key(page, "b");
    await opt(page, "articulată la capete").locator("input").check();
    await click(page, 0.3, 0.8);
    await click(page, 0.5, 0.85);
    await key(page, "Escape");
    await key(page, "Escape");
  }],
  ["anuleaza de doua ori", async ({ page }) => {
    await key(page, "Control+z");
    await key(page, "Control+z");
  }],
  ["copiere de doua ori cu legaturi", async ({ page }) => {
    await click(page, 0.347, 0.83, { button: "right" });
    await menu(page, "Selectează barele cu aceeași secțiune");
    await key(page, "d");
    await opt(page, "Copii").locator("input").fill("2");
    await opt(page, "leagă copiile cu bare").locator("input").check();
    await click(page, 0.4, 0.5);
    await click(page, 0.7, 0.5);
  }],
  ["oglindire cu original", async ({ page }) => {
    await key(page, "o");
    await opt(page, "păstrează originalul").locator("input").check();
    await click(page, 0.3, 0.6);
    await click(page, 0.6, 0.7);
  }],
  ["rotire cu unghi tastat", async ({ page }) => {
    await key(page, "t");
    await click(page, 0.5, 0.6);
    await page.keyboard.type("30");
    await page.keyboard.press("Enter");
  }],
  ["masurare pastrata", async ({ page }) => {
    await key(page, "Escape");
    await key(page, "q");
    await opt(page, "păstrează cota în model").locator("input").check();
    await click(page, 0.3, 0.7);
    await click(page, 0.6, 0.8);
    await key(page, "Escape");
  }],
  ["plan de lucru si pas", async ({ page }) => {
    await key(page, "Escape");
    await opt(page, "Plan de lucru").locator("select").first().selectOption("x");
    await opt(page, "Pas").locator("select").selectOption("0.5");
    await key(page, "b");
    await click(page, 0.35, 0.4);
    await click(page, 0.55, 0.6);
    await key(page, "Escape");
    await key(page, "Escape");
  }],
  ["incarcari afisate", async ({ page }) => {
    await opt(page, "Încărcări afișate").locator("select").selectOption({ index: 2 });
  }],
  ["meniul din dreapta", async ({ page }) => {
    await click(page, 0.5, 0.5, { button: "right" });
  }],
  ["rezultate si inapoi", async ({ page }) => {
    await key(page, "Escape");
    await page.locator(".ctx-back").click({ force: true }).catch(() => {});
    await page.locator("button, [role=tab]").filter({ hasText: /^Rezultate$/ }).first().click();
    await page.waitForTimeout(500);
    await openModel({ page });
  }],
];
