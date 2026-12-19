// Catching up a missed daily with a streak save (docs/streak-saves.md): the daily page offers
// yesterday, the catch-up is played unranked, the streak goes on with one save less and the
// calendar marks the day with 補.
//
// On a server and database of its own: the others run without saves (server.ts), since their
// seeded days are relative to today and a fixed first day of saves would change them over time.
import { rmSync } from 'node:fs';

import type { Page } from '@playwright/test';

import { build, CATCH_UP_KEY, saved } from '../board.ts';
import { CATCH_UP_DB_PATH, CATCH_UP_PORT, CATCH_UP_URL } from '../env.ts';
import { expect, test, visit } from '../fixtures.ts';
import { RUNGS, RUNGS_SOLUTION } from '../puzzles.ts';
import { CATCH_UP_PLAYER, catchUpSavesFrom, seedCatchUp } from '../seed.ts';
import { type Server, startServer } from '../server.ts';

const MS_PER_DAY = 86_400_000;

test.describe.configure({ mode: 'serial' });
test.use({ baseURL: CATCH_UP_URL });

let server: Server | undefined;

test.beforeAll(async () => {
  rmSync(CATCH_UP_DB_PATH, { force: true });
  const options = { port: CATCH_UP_PORT, dbPath: CATCH_UP_DB_PATH, admins: '' };
  // A first start creates the schema, the seed goes into it
  await (await startServer('catch-up-schema.log', options)).stop();
  seedCatchUp(CATCH_UP_DB_PATH);
  server = await startServer('catch-up.log', {
    ...options,
    env: { HASHI_SAVES_FROM: String(catchUpSavesFrom()) },
  });
});

test.afterAll(async () => {
  await server?.stop();
});

/** Yesterday's weekday, as the page names it. */
const yesterday = () =>
  new Date(Date.now() - MS_PER_DAY).toLocaleDateString('en-US', {
    weekday: 'long',
    timeZone: 'UTC',
  });

/** The streak tile of the account page, and its saves. */
async function expectStreak(page: Page, streak: number, marks: string) {
  await visit(page, '/account');
  const tile = page.getByTestId('streak-tile');
  await expect(tile).toContainText(String(streak));
  const saves = tile.getByTestId('save-marks');
  await expect(saves).toHaveText(marks);
  await expect(saves).toHaveAttribute('data-tooltip', /^Streak saves: \d of 2\./);
  return tile;
}

test('a missed daily is caught up with a save and the streak goes on', async ({
  page,
  context,
}) => {
  await context.addCookies([
    {
      name: 'hashi_session',
      value: CATCH_UP_PLAYER.session,
      url: CATCH_UP_URL,
      httpOnly: true,
      sameSite: 'Lax',
    },
  ]);
  const { streak } = CATCH_UP_PLAYER;
  await expectStreak(page, streak, '●●');

  // The offer beside today's daily, before it is started
  await visit(page, '/');
  const offer = page.getByTestId('catch-up-offer');
  await expect(offer.getByRole('heading', { name: `You missed ${yesterday()}` })).toBeVisible();
  await expect(offer).toContainText(`keep your ${streak}-day streak`);
  await expect(offer.getByTestId('save-marks')).toHaveText('●●');
  await offer.getByTestId('catch-up-link').click();

  // Unranked, yesterday's puzzle
  await expect(page).toHaveURL(/\/catch-up$/);
  const cover = page.getByTestId('catch-up-cover');
  await expect(cover.getByRole('heading', { name: `Catch up ${yesterday()}` })).toBeVisible();
  await expect(page.getByTestId('catch-up-badge')).toHaveText('補 Catch-up · unranked');
  await expect(page.getByText('No hints, checks or giving up in a catch-up.')).toBeVisible();
  await page.getByTestId('catch-up-start').click();
  await expect(page.getByTestId('catch-up-page')).toHaveAttribute('data-mode', 'Playing');
  await expect(page.locator('svg.board-svg').first().locator('g.island')).toHaveCount(
    RUNGS.islands.length,
  );
  // Saved apart from today's daily
  await expect.poll(async () => (await saved(page, CATCH_UP_KEY)).puzzle).toEqual(RUNGS);
  await expect(page.getByRole('button', { name: /^Hint/ })).toHaveCount(0);

  await build(page, CATCH_UP_KEY, RUNGS, RUNGS_SOLUTION);
  const done = page.getByTestId('catch-up-done');
  await expect(done.getByRole('heading', { name: /Streak kept!/ })).toBeVisible();
  await expect(done).toContainText(
    `${yesterday()} counts for your streak: ${streak + 1} days now.`,
  );
  await expect(done.getByTestId('save-marks')).toHaveText('●○');
  // Nothing about ranks
  await expect(done.getByText(/Rank \d+/)).toHaveCount(0);

  // The streak kept, one save less, 補 on yesterday
  const tile = await expectStreak(page, streak + 1, '●○');
  await expect(tile).toBeVisible();
  const caught = page.locator('[data-caught-up]');
  await expect(caught).toHaveCount(1);
  await expect(caught).toHaveText('補');
  const day = new Date(Date.now() - MS_PER_DAY).toISOString().slice(0, 10);
  await expect(caught).toHaveAttribute('data-date', day);
  await expect(caught).toHaveAttribute('data-tooltip', /· \d+:\d{2}\.\d{2} · caught up$/);
  // The best streak counts it too
  await expect(page.getByText('Best streak', { exact: true }).first().locator('..')).toContainText(
    String(streak + 1),
  );

  // Nothing more to catch up
  await visit(page, '/');
  await expect(page.getByTestId('catch-up-offer')).toHaveCount(0);
  await visit(page, '/catch-up');
  await expect(page.getByTestId('catch-up-nothing')).toBeVisible();
});
