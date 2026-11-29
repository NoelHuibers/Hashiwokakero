// The winter look: snow on the pages from the first of December to the sixth of January on the
// visitor's calendar, with a switch in the settings to turn it off. The page's script puts it on
// before the first paint and the WASM shows the switch, each by its own copy of the dates
// (THEME_SCRIPT in src/app.rs, `winter_season` in src/state/settings.rs): the days around both
// ends hold the two against each other.
import type { Page } from '@playwright/test';

import { expect, test, visit } from '../fixtures.ts';

// The other tests run with the look turned off (fixtures.ts)
test.use({ winter: true });

/** The visitor's calendar shows this day (the tests' time zone is UTC). */
const today = (page: Page, day: string) => page.clock.setFixedTime(new Date(`${day}T12:00:00Z`));

const openSettings = (page: Page) => page.getByRole('button', { name: 'Settings' }).click();
const winterSwitch = (page: Page) => page.getByRole('switch', { name: 'Winter look' });

/** The animation of the snow falling behind the page, `none` without the look. */
const snowfall = (page: Page) =>
  page.evaluate(() => getComputedStyle(document.body, '::before').animationName);

for (const [day, winter] of [
  ['2026-11-30', false],
  ['2026-12-01', true],
  ['2026-12-24', true],
  ['2027-01-06', true],
  ['2027-01-07', false],
  ['2027-07-15', false],
] as const) {
  test(`${day} is ${winter ? 'in' : 'out of'} season`, async ({ page }) => {
    await today(page, day);
    await visit(page, '/rules');
    const html = page.locator('html');
    await openSettings(page);
    await expect(page.getByRole('switch', { name: 'Sound effects' })).toBeVisible();
    if (winter) {
      await expect(html).toHaveClass(/\bwinter\b/);
      await expect(winterSwitch(page)).toHaveAttribute('aria-checked', 'true');
      expect(await snowfall(page)).toBe('snowfall');
    } else {
      await expect(html).not.toHaveClass(/\bwinter\b/);
      await expect(winterSwitch(page)).toHaveCount(0);
      expect(await snowfall(page)).toBe('none');
    }
  });
}

test('turned off it stays off after a reload, and comes back when turned on', async ({ page }) => {
  await today(page, '2026-12-24');
  await visit(page, '/rules');
  const html = page.locator('html');
  await expect(html).toHaveClass(/\bwinter\b/);
  await openSettings(page);
  await winterSwitch(page).click();
  await expect(html).not.toHaveClass(/\bwinter\b/);
  await expect(winterSwitch(page)).toHaveAttribute('aria-checked', 'false');
  expect(await snowfall(page)).toBe('none');

  await page.reload();
  await expect(html).toHaveAttribute('data-hydrated', '');
  await expect(html).not.toHaveClass(/\bwinter\b/);
  await openSettings(page);
  await expect(winterSwitch(page)).toHaveAttribute('aria-checked', 'false');
  await winterSwitch(page).click();
  await expect(html).toHaveClass(/\bwinter\b/);

  await page.reload();
  await expect(html).toHaveAttribute('data-hydrated', '');
  await expect(html).toHaveClass(/\bwinter\b/);
});

test('the islands lie under snow, in the night theme too', async ({ page }) => {
  await today(page, '2026-12-24');
  await visit(page, '/rules');
  // What the islands' grass is drawn in: the boards copy their islands from one sprite
  // (<use>), whose colours come down to them as inherited variables
  const grass = () =>
    page.evaluate(() => {
      const island = document.querySelector('.board-svg use');
      if (!island) throw new Error('no board on the page');
      const style = getComputedStyle(island);
      return style.getPropertyValue('--art-grass') || style.getPropertyValue('--px-grass');
    });
  expect(await grass()).toBe('#deebf5');
  await page.getByRole('button', { name: 'Toggle dark mode' }).click();
  await expect(page.locator('html')).toHaveClass(/\bdark\b/);
  expect(await grass()).toBe('#d3dfec');
  await openSettings(page);
  await winterSwitch(page).click();
  expect(await grass()).toBe('#4f8a46');
});
