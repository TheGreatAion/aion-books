<h1 align="center">AionBooks</h1>

<p align="center">
  <em>An e-book reader and library for Windows and Linux:<br>EPUB, Kindle (MOBI / AZW3), PDF, comics (CBZ) and FB2.</em>
</p>

<p align="center">
  <a href="https://github.com/TheGreatAion/aion-books/releases/latest"><b>Download for Windows or Linux</b></a>
  &nbsp;·&nbsp;
  <a href="https://thegreataion.github.io/aion-books/">Website</a>
  &nbsp;·&nbsp;
  <a href="#features">Features</a>
  &nbsp;·&nbsp;
  <a href="#building-from-source">Build from source</a>
</p>

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/library-dusk.png"><img src="docs/screenshots/library.png" alt="The AionBooks e-book library on Windows: the book you're reading featured at the top, the other books on your nightstand beneath it, and rows of books below" width="860"></picture>
</p>

AionBooks keeps your books in one library and gives you a place to read them. The pages look like
paper, a few painted plants (ivy, grapes, lemons) grow in the margins, and the buttons stay out of
your way while you read.

It opens **EPUB, Kindle (MOBI and AZW3), PDF, comic book (CBZ) and FictionBook (FB2)** files, sorts
them into series and shelves, and works offline: no account, no subscription, no tracking.

## Download

Everything is on the [latest release](https://github.com/TheGreatAion/aion-books/releases/latest) page.

### Windows 10 and 11

1. Grab **`AionBooks-Setup-x.y.z.exe`**.
2. Run it. Windows may say the publisher is unknown (the installer isn't code-signed). Choose
   **More info → Run anyway**.
3. Drop some books onto the window and start reading: EPUB, Kindle (MOBI, AZW3), PDF, comics (CBZ) or FictionBook (FB2).

### Linux

- **AppImage** (`AionBooks-x.y.z.AppImage`) runs on most distributions. Make it executable and run it:

  ```
  chmod +x AionBooks-x.y.z.AppImage
  ./AionBooks-x.y.z.AppImage
  ```

  AppImages need FUSE 2. If it won't start, install it (`sudo apt install libfuse2t64` on Ubuntu 24.04
  and newer, `libfuse2` on older releases and Debian, `fuse-libs` on Fedora).
- **.deb** (`AionBooks-x.y.z.deb`) for Ubuntu, Debian, Linux Mint and the like. It adds AionBooks to your
  app menu and to **Open with** for book files:

  ```
  sudo apt install ./AionBooks-x.y.z.deb
  ```

  On Ubuntu 24.04 and newer, the .deb is the better choice: Ubuntu's security settings can stop
  AppImages built on Electron from starting.

Read aloud uses your system's speech voices through speech-dispatcher. If it finds none, install them
with `sudo apt install speech-dispatcher espeak-ng` (or your distribution's equivalent).

### Updates

The Windows installer and the AppImage keep themselves up to date: new versions download in the
background and install the next time you restart. The .deb doesn't update itself; install the newer
.deb over it.

## Supported formats

| Format | Extensions | Notes |
| --- | --- | --- |
| EPUB | `.epub` | Reflowable and fixed-layout EPUB 2 and 3 |
| Kindle | `.mobi`, `.azw3`, `.azw`, `.prc` | Books without DRM |
| PDF | `.pdf` | Pages shown as they were printed |
| Comics | `.cbz` | A page at a time, or two side by side |
| FictionBook | `.fb2`, `.fbz` | Common for Russian-language books; plain or zipped |

Books bought from a store with DRM (copy protection) can't be opened, the same as with any reader
that isn't the store's own.

## Features

### Your library
- **Shelves, favorites and series.** Books in a series are shown in reading order, with any gaps marked where
  they fall, and when you finish one, the next is waiting for you.
- **Series, your way:** a series written into a book’s own file shows by itself. Put any other book in a series
  from its menu, or choose several and set them at once, then rename, renumber or drag them into order.
- **Continue reading:** your current book up front, with every other book in progress beneath it.
- **Star ratings**, search, and sorting, including your own order, arranged by dragging books around.
- **Custom covers**, editable titles and authors.
- **Tidy titles:** ISBNs, Kindle tags and repeated series numbers come off titles. Older books can be reviewed in Settings, and every original title can be restored.
- **Choose several books** with Ctrl- or Shift-click to shelve, finish, favorite or remove them together. Removing shows **Undo** instead of asking first. Arrow keys move around the shelf.
- **A watched folder:** save a book into it and it appears in your library on its own.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/series-dusk.png"><img src="docs/screenshots/series.png" alt="A book series in AionBooks: the books you have in reading order, with the ones you're missing marked where they fall" width="860"></picture>
</p>

### Reading
- **EPUB, Kindle (MOBI / AZW3), PDF, comics (CBZ) and FictionBook (FB2)**, all in the same reader.
- **A page curl** as you turn, and **page edges** either side that show how far through the book you are.
- **Single page, two-page spread, or continuous scroll**, with a choice of typefaces, or add your own
  `.ttf`, `.otf`, `.woff` or `.woff2` fonts.
- **Search inside the book**, **footnote pop-ups**, and a **dictionary** for any word you select.
- **Who is this?** Select a character's name to see where they were first mentioned and where you last saw
  them, from the pages you've already read, and from the earlier books in the series. It only ever looks
  back, so it can't spoil anything. Wikipedia is there too, if you ask, with a warning that it may.
- **Read aloud** with the voices already on your computer, following along sentence by sentence.
- **Highlights, notes and bookmarks**, exportable to Markdown.
- **Time left** in the chapter and the book, learned from how fast you read, or pages left, or
  just the percentage.
- Three papers (**Linen**, **Parchment** and **Dusk**), plus spacing, margins and size controls.
- **Dusk when your computer is dark**, if you like: it follows your system’s light and dark mode.
- **Back to where you were:** after a jump to the contents, a search result, a footnote or a bookmark, one click takes you back. Dragging the progress bar shows which chapter you’d land in.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/reader-dusk.png"><img src="docs/screenshots/reader.png" alt="Reading an EPUB in AionBooks: a two-page spread on the Linen paper, with running heads, page numbers, the pages left in the chapter and marks where chapters begin" width="860"></picture>
</p>

### Your commonplace book
Every passage you've highlighted, from every book, gathered on one page with your notes beside them:
searchable, sorted by book or by date, with one at random at the top. Click a passage to open the book
right there.

### Your reading
Its own page in the sidebar: a year in books, month by month (what you finished, how long each took and
how you rated it), plus time spent reading, streaks, pages turned, a fourteen-day chart, your most-read books, and a daily
reading goal that fills a ring in the sidebar.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/stats-dusk.png"><img src="docs/screenshots/stats.png" alt="Your reading: time spent reading, current streak, books finished, pages turned, a 14-day chart and the books you spent the most time with" width="860"></picture>
</p>

### Your data stays yours
- Everything lives in one folder on your computer. **Back up and restore** the whole library (books,
  progress, highlights, shelves and fonts) as a single file.
- Put the library in a **OneDrive or Dropbox** folder to share it, and your reading progress, between computers.
- No accounts and no tracking. The only times AionBooks goes online are when you look up a word
  (via [Wiktionary](https://en.wiktionary.org)) or a character on Wikipedia, and when it checks GitHub for updates, which you can
  turn off in Settings.

<p align="center">
  <img src="docs/screenshots/library-parchment.png" alt="The AionBooks home page on the Parchment paper" width="860">
</p>

## Questions

**Is AionBooks free?** Yes: free and open source, under the GPL v3 license. No ads, no account, no
in-app purchases.

**Can it read Kindle books?** Kindle files (MOBI, AZW3) without DRM, yes. Books still locked to
Amazon's apps can't be opened.

**Does it work offline?** Completely. It only goes online when you look up a word or a character,
and to check for updates, each of which you can turn off or not use.

**Does it run on Linux?** Yes: an AppImage for most distributions and a .deb for Ubuntu, Debian and the
like. See [Download](#linux).

**Is there a Mac version?** Not yet. AionBooks is built on Electron, so it's possible later.

**Where are my books kept?** In one folder on your computer (`%APPDATA%\AionBooks` on Windows,
`~/.config/AionBooks` on Linux), which you can move (to a OneDrive or Dropbox folder, say) to share
your library and reading progress between computers.

## Keyboard shortcuts

| Where    | Keys                              | Does                          |
| -------- | --------------------------------- | ----------------------------- |
| Library  | <kbd>Ctrl</kbd>+<kbd>O</kbd>      | Add books                     |
| Library  | <kbd>Ctrl</kbd>+<kbd>F</kbd> or <kbd>/</kbd> | Search your library |
| Anywhere | <kbd>Ctrl</kbd>+<kbd>,</kbd>      | Settings                      |
| Anywhere | <kbd>?</kbd>                      | Show these shortcuts          |
| Reader   | <kbd>←</kbd> <kbd>→</kbd>, <kbd>PgUp</kbd> <kbd>PgDn</kbd>, <kbd>Space</kbd>, mouse wheel | Turn pages |
| Reader   | <kbd>Ctrl</kbd>+<kbd>F</kbd>      | Search this book              |
| Reader   | <kbd>R</kbd>                      | Read aloud: play or pause    |
| Reader   | <kbd>T</kbd>                      | Contents & notes              |
| Reader   | <kbd>B</kbd>                      | Bookmark this page            |
| Reader   | <kbd>Ctrl</kbd>+<kbd>+</kbd> / <kbd>Ctrl</kbd>+<kbd>−</kbd> | Text size  |
| Reader   | <kbd>F11</kbd>                    | Full screen                   |
| Reader   | <kbd>Esc</kbd>                    | Close a panel, then back to the library |

## Building from source

You'll need [Node.js](https://nodejs.org) 20 or newer.

```
git clone https://github.com/TheGreatAion/aion-books.git
cd aion-books
npm install
npm start
```

| Command           | What it does                                                        |
| ----------------- | ------------------------------------------------------------------- |
| `npm start`       | Run the app from source                                             |
| `npm test`        | Run every test: JavaScript, Rust and the app itself (Windows)       |
| `npm run pack`    | Build an unpacked copy → `release/win-unpacked/AionBooks.exe`      |
| `npm run dist`    | Build the installer → `release/AionBooks-Setup-x.y.z.exe`          |
| `npm run pack:linux` | On Linux: build an unpacked copy → `release/linux-unpacked/aionbooks` |
| `npm run dist:linux` | On Linux: build the AppImage and .deb → `release/AionBooks-x.y.z.AppImage`, `.deb` |
| `npm run release` | Test and build the Tauri version, and publish it as a GitHub release (needs `gh auth login`) |
| `npm run start:tauri` | Run the Tauri version from source (Windows)                     |
| `npm run test:rust` | Run the Rust unit tests                                          |
| `npm run dist:tauri` | Build the Tauri installer → `src-tauri/target/release/bundle/nsis/` |

The Tauri version, in `src-tauri`, needs [Rust](https://rustup.rs) and the Visual Studio C++ build tools.
It shares the interface in `src` with the Electron version, and `npm test` runs the app tests against it.

Close any running copy before building, because it locks `release/win-unpacked`.

To publish a new version: bump `version` in `package.json`, write what's new in
`release-notes/<version>.md`, commit and push, then run `npm run release`. It runs the tests, builds
the Tauri installer for Windows and publishes it with the notes. Installed copies pick the new version
up automatically.

### How it's put together

| Path                     | What's there                                                              |
| ------------------------ | ------------------------------------------------------------------------- |
| `main.js`                | The window, library storage, importing, watched folder, backups, sync, updates |
| `preload.js`             | The bridge between the app window and the main process                    |
| `lib/`                   | EPUB metadata (including series), book formats, the JSON store, bundled and custom fonts |
| `src/library.js`         | Shelves, the book grid, details, ratings, drag-to-reorder                 |
| `src/reader.js`, `src/reader-extras.js` | The reader: styling, controls, highlights, search, read aloud, footnotes, time left |
| `src/vendor/foliate-js/` | The book engine, [foliate-js](https://github.com/johnfactotum/foliate-js) (MIT), included unmodified |
| `tests/`                 | Unit tests, and app tests that drive the real app against generated sample books |
| `src/settings.js`        | Settings, the Your reading page, and the shortcuts list                    |
| `src/who.js`             | Who is this? Where you've met a character before                         |
| `src/journal.js`         | The commonplace book and the reading timeline                             |
| `src/page-curl.js`       | The page curl                                                             |
| `src/painted.js`         | The painted botanical artwork, drawn as SVG                               |
| `src/styles.css`         | Everything visual                                                         |

By default your library is stored in `%APPDATA%\AionBooks` (`~/.config/AionBooks` on Linux). **Settings → Your data → Library location**
can move it.

## Thanks

Books are laid out by [foliate-js](https://github.com/johnfactotum/foliate-js) by John Factotum,
the engine behind the [Foliate](https://johnfactotum.github.io/foliate/) reader.

## License

[GPL v3](LICENSE) © TheGreatAion. If you share a version built from this code, its source has to be
open under the same license.

The Aion name and logo are not covered by that license. See [Name and logo](TRADEMARKS.md).
