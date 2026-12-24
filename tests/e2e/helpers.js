// Launches the real app against a throwaway library, preloaded with the test books.
// The app is built with its test hooks first (npm run build:test), and driven
// through its web view's debugging port.
const { chromium } = require('@playwright/test');
const { spawn } = require('child_process');
const fs = require('fs');
const net = require('net');
const os = require('os');
const path = require('path');
const { OUT } = require('../fixtures/make-fixtures');

const EXE = path.join(__dirname, '../../src-tauri/target/debug/aionbooks.exe');
const book = (name) => path.join(OUT, name);
const ALL_BOOKS = ['pear-tree.epub', 'hedge-path.epub', 'single-file.epub', 'point-sized.epub'];
const pause = (ms) => new Promise((r) => setTimeout(r, ms));

const freePort = () =>
  new Promise((resolve, reject) => {
    const s = net.createServer().once('error', reject);
    s.listen(0, '127.0.0.1', () => {
      const { port } = s.address();
      s.close(() => resolve(port));
    });
  });

// Starts the app and connects to its window.
async function start(args, dataDir) {
  const port = await freePort();
  const child = spawn(EXE, args, {
    env: { ...process.env, AION_DATA_DIR: dataDir, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` },
    stdio: ['ignore', 'ignore', 'inherit'],
  });
  const ended = new Promise((r) => child.once('exit', r));
  let page = null;
  let browser = null;
  for (const until = Date.now() + 30000; !page; await pause(100)) {
    if (child.exitCode != null) throw new Error(`AionBooks closed as it started (${child.exitCode})`);
    if (Date.now() > until) {
      child.kill();
      throw new Error('AionBooks didn’t open');
    }
    browser ||= await chromium.connectOverCDP(`http://127.0.0.1:${port}`).catch(() => null);
    page = browser?.contexts()[0]?.pages().find((p) => p.url().includes('tauri.localhost')) || null;
  }
  const call = (command, args) => page.evaluate(([c, a]) => window.__TAURI__.core.invoke(c, a), [command, args]);

  const app = {
    // The window's bounds, in screen-independent pixels; pass any of x and y, width and height to change them.
    bounds: (b = {}) => call('test_window', b),
    // What the next file dialogs answer, instead of being shown.
    answerDialogs: (paths) => call('test_answer', { paths }),
    async close() {
      await call('window_button', { button: 'close' }).catch(() => {}); // as someone would, so it saves
      if ((await Promise.race([ended, pause(8000).then(() => 'open')])) === 'open') child.kill();
      await browser.close().catch(() => {});
    },
  };
  return { app, page };
}

async function launch({ books = ALL_BOOKS, dataDir } = {}) {
  dataDir = dataDir || fs.mkdtempSync(path.join(os.tmpdir(), 'aion-e2e-'));
  const { app, page } = await start(books.map(book), dataDir); // book paths on the command line are imported, like "Open with"
  await page.waitForFunction((n) => window.UI?.State?.books?.length >= n, books.length, { timeout: 30000 });
  // Opening books from the command line opens the last one; start from the library.
  await page.waitForTimeout(500);
  await toLibrary(page);
  // Most tests work with the whole shelf (the app opens on Home).
  await page.locator('#nav [data-view="all"]').click();
  return { app, page, dataDir };
}

async function toLibrary(page) {
  for (let i = 0; i < 3; i++) {
    const inReader = await page.evaluate(() => document.querySelector('#reader').classList.contains('is-active'));
    if (!inReader) return;
    await page.keyboard.press('Escape');
    await page.waitForTimeout(400);
  }
}

const probe = (page) => page.evaluate(() => window.Reader.probe());

async function openBook(page, title) {
  const id = await page.evaluate((t) => window.UI.State.books.find((b) => b.title.startsWith(t)).id, title);
  await page.evaluate((id) => window.Reader.open(id), id);
  await page.waitForFunction(() => window.Reader.probe().open, null, { timeout: 30000 });
  await page.waitForTimeout(500);
}

async function waitForMeasured(page) {
  await page.waitForFunction(() => window.Reader.probe().measured, null, { timeout: 60000 });
}

// The frame of the book page that contains a selector (book pages live in iframes).
async function bookFrame(page, selector) {
  for (const f of page.frames()) {
    if (f === page.mainFrame()) continue;
    if (await f.$(selector).catch(() => null)) return f;
  }
  return null;
}

module.exports = { launch, toLibrary, probe, openBook, waitForMeasured, bookFrame, ALL_BOOKS };
