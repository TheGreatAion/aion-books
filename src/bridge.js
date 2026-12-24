// How the interface talks to the rest of the app: window.aion, backed by the
// commands in src-tauri/src/commands.rs. (The Electron version provides its own
// window.aion from preload.js, and this file then leaves it alone.)
(function () {
  if (window.aion) return;
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;

  // Text cut in the middle of an emoji leaves half a character, which can't be
  // sent; it goes as "�" instead. A field that's set to undefined is cleared.
  const sendable = (_key, v) => (typeof v === 'string' ? v.toWellFormed() : v === undefined ? null : v);
  const call = (command, args) => invoke(command, args && JSON.parse(JSON.stringify(args, sendable)));
  const on = (event) => (fn) => listen(event, (e) => fn(e.payload));

  // Dropped files are handed over with a message, since only the app can see
  // where they are on disk (see src-tauri/src/drops.rs).
  let drops = 0;
  function importFiles(files) {
    const id = ++drops;
    window.chrome.webview.postMessageWithAdditionalObjects(`aionDrop ${id}`, Array.from(files));
    return call('library_import_drop', { id });
  }

  const base64 = (bytes) =>
    new Promise((resolve, reject) => {
      const r = new FileReader();
      r.onload = () => resolve(r.result.slice(r.result.indexOf(',') + 1));
      r.onerror = () => reject(r.error);
      r.readAsDataURL(new Blob([bytes]));
    });

  window.aion = {
    platform: 'win32',
    getLibrary: () => call('library_get'),
    importDialog: () => call('library_import_dialog'),
    importFolderDialog: () => call('library_import_folder_dialog'),
    importFiles,
    setOrder: (key, ids) => call('library_set_order', { key, ids }),

    updateBook: (id, patch) => call('book_update', { id, patch }),
    removeBook: (id) => call('book_remove', { id }),
    bookSize: (id) => call('book_size', { id }),
    readBook: async (id, start, end) => new Uint8Array(await call('book_read', { id, start, end })),
    showSource: (id) => call('book_show_source', { id }),
    setBookMeta: async (id, meta, cover) =>
      call('book_set_meta', { id, meta, cover: cover?.data?.length ? { type: cover.type, data: await base64(cover.data) } : null }),
    setCover: (id) => call('book_set_cover', { id }),
    restoreTitle: (id) => call('book_restore_title', { id }),
    tidyPlan: () => call('titles_plan'),
    tidyApply: (ids) => call('titles_apply', { ids }),
    seriesRename: (ids, name) => call('series_rename', { ids, name: name || '' }),
    seriesOrder: (ids) => call('series_order', { ids }),

    createShelf: (name) => call('shelf_create', { name: name || '' }),
    renameShelf: (id, name) => call('shelf_rename', { id, name: name || '' }),
    deleteShelf: (id) => call('shelf_delete', { id }),

    setSettings: (patch) => call('settings_set', { patch }),
    resetSettings: (scope) => call('settings_reset', { scope }),
    logReading: (id, ms, pages, locs) => call('stats_log', { id: id || '', ms, pages, locs }),
    getStats: () => call('stats_get'),

    fontCss: () => call('fonts_css'),
    customFontCss: () => call('fonts_custom_css'),
    addFonts: () => call('fonts_add_dialog'),
    removeFont: (family) => call('fonts_remove', { family }),

    chooseWatchFolder: () => call('watch_choose'),
    clearWatchFolder: () => call('watch_clear'),
    backup: () => call('backup_create'),
    restore: () => call('backup_restore'),
    pickLocation: () => call('location_pick'),
    setLocation: (folder, mode) => call('location_set', { folder, mode }),
    resetLocation: () => call('location_reset'),
    exportNotes: () => call('notes_export'),

    define: (word) => call('lookup_define', { word }),
    lookupWeb: (word) => call('lookup_web', { word }),
    lookupCharacter: (name, context) => call('lookup_character', { name, context: context || {} }),
    openWikipedia: (url) => call('lookup_open_wikipedia', { url }),

    updateStatus: () => call('update_get'),
    checkForUpdates: () => call('update_check'),
    installUpdate: () => call('update_install'),

    appInfo: () => call('app_info'),
    openDataFolder: () => call('app_open_data'),
    snapshot: async (r) => {
      const jpeg = await call('reader_snapshot', { x: r.x, y: r.y, width: r.width, height: r.height });
      return jpeg.byteLength ? new Uint8Array(jpeg) : null;
    },
    toggleFullscreen: async () => {
      document.documentElement.classList.toggle('is-fullscreen', await call('window_fullscreen'));
    },
    ready: () => call('app_ready'),

    onLibraryChanged: on('library:changed'),
    onSettingsChanged: on('settings:changed'),
    onUpdateStatus: on('update:status'),
    onAutoImport: on('import:auto'),
    onImportProgress: on('import:progress'),
    onOpenBook: on('library:open-book'),
  };

  // ---------- window buttons ----------
  const glyph = {
    minimize: '<path d="M0 5.5h10"/>',
    maximize: '<rect x=".5" y=".5" width="9" height="9" rx="1"/>',
    restore: '<rect x=".5" y="2.5" width="7" height="7" rx="1"/><path d="M2.5 2.5v-1a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-1"/>',
    close: '<path d="m.5.5 9 9m0-9-9 9"/>',
  };
  const svg = (name) => `<svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" aria-hidden="true">${glyph[name]}</svg>`;
  const buttons = document.createElement('div');
  buttons.className = 'win-buttons';
  buttons.innerHTML = [
    ['minimize', 'Minimize'],
    ['maximize', 'Maximize'],
    ['close', 'Close'],
  ]
    .map(([name, label]) => `<button data-win="${name}" aria-label="${label}" tabindex="-1">${svg(name)}</button>`)
    .join('');
  buttons.addEventListener('mousedown', (e) => e.preventDefault()); // the page keeps its focus
  buttons.addEventListener('click', (e) => {
    const button = e.target.closest('[data-win]')?.dataset.win;
    if (button) call('window_button', { button });
  });
  document.body.appendChild(buttons);
  // Maximized, the window fills the screen's work area.
  const middle = buttons.querySelector('[data-win="maximize"]');
  const showState = () => {
    const full = outerWidth >= screen.availWidth && outerHeight >= screen.availHeight;
    if (middle.dataset.full === String(full)) return;
    middle.dataset.full = full;
    middle.innerHTML = svg(full ? 'restore' : 'maximize');
    middle.setAttribute('aria-label', full ? 'Restore' : 'Maximize');
  };
  addEventListener('resize', showState);
  showState();

  // A right-click shows the app's own menus, not the browser's.
  addEventListener('contextmenu', (e) => e.preventDefault());
})();
