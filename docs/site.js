// Everything on the site apart from the turning pages (book.js).
(function () {
  const root = document.documentElement;
  const $ = (id) => document.getElementById(id);
  const all = (sel, fn) => document.querySelectorAll(sel).forEach(fn);
  const press = (sel, on) => all(sel, (b) => b.setAttribute('aria-pressed', String(on(b))));

  const plain = (el) => el.textContent.replace(/\u00ad/g, ''); // without the soft hyphens

  // Words in the text that work as buttons answer to the keyboard like buttons.
  all('span[role="button"]', (s) =>
    s.addEventListener('keydown', (e) => {
      if (e.key !== 'Enter' && e.key !== ' ') return;
      e.preventDefault();
      s.click();
    })
  );

  // ---------- papers ----------
  // Picking one changes the paper, the cloth and the app's pictures, and is remembered.
  const dark = matchMedia('(prefers-color-scheme: dark)');
  const paper = () => root.dataset.paper || (dark.matches ? 'dusk' : 'linen');
  function showPaper() {
    const p = paper();
    press('button[data-paper]', (b) => b.dataset.paper === p);
    // Without a pick, the browser already shows the right pictures.
    if (root.dataset.paper) {
      all('picture[data-shot]', (pic) => {
        const set = `img/${pic.dataset.shot}-${p}-640.jpg 640w, img/${pic.dataset.shot}-${p}-1280.jpg 1280w`;
        pic.querySelectorAll('source').forEach((s) => (s.srcset = set));
        const img = pic.querySelector('img');
        img.srcset = set;
        img.src = `img/${pic.dataset.shot}-${p}-1280.jpg`;
      });
    }
    all('meta[name="theme-color"]', (m) => (m.content = getComputedStyle(root).getPropertyValue('--cloth').trim()));
  }
  all('button[data-paper]', (b) =>
    b.addEventListener('click', () => {
      root.classList.add('changing');
      root.dataset.paper = b.dataset.paper;
      try { localStorage.setItem('paper', b.dataset.paper); } catch (e) {}
      showPaper();
      setTimeout(() => root.classList.remove('changing'), 550);
    })
  );
  dark.addEventListener('change', showPaper);
  showPaper();

  // ---------- mark a passage ----------
  let color = 'ochre';
  const marks = []; // the marked sentences, newest first
  all('#marking .s[data-color]', (s) => marks.push(s));
  function listMarks() {
    const list = $('commonplace');
    list.textContent = '';
    if (!marks.length) {
      const li = document.createElement('li');
      li.className = 'none';
      li.textContent = 'Nothing marked yet.';
      list.append(li);
    }
    marks.slice(0, 3).forEach((s) => {
      const li = document.createElement('li');
      li.dataset.color = s.dataset.color;
      li.textContent = plain(s);
      list.append(li);
    });
    if (marks.length > 3) {
      const li = document.createElement('li');
      li.className = 'none';
      li.textContent = `and ${marks.length - 3} more`;
      list.append(li);
    }
  }
  function mark(s) {
    const i = marks.indexOf(s);
    if (i >= 0) marks.splice(i, 1);
    // The same color takes a mark off; another color changes it.
    if (s.dataset.color === color) delete s.dataset.color;
    else {
      s.dataset.color = color;
      marks.unshift(s);
    }
    s.setAttribute('aria-pressed', String(!!s.dataset.color));
    listMarks();
  }
  all('#marking .s', (s) => s.addEventListener('click', () => mark(s)));
  all('[data-mark]', (b) =>
    b.addEventListener('click', () => {
      color = b.dataset.mark;
      press('[data-mark]', (x) => x === b);
    })
  );
  listMarks();

  // ---------- who is this? ----------
  const bingley = $('who').innerHTML;
  all('[data-who]', (b) =>
    b.addEventListener('click', () => {
      const name = b.dataset.who;
      press('[data-who]', (x) => x === b);
      $('who').innerHTML = name === 'Bingley' ? bingley : `<h3>${name}</h3><p>“${name}” hasn’t come up before this page. They may be new, or known by another name.</p>`;
    })
  );

  // ---------- read aloud ----------
  const synth = window.speechSynthesis;
  const speak = $('speak');
  const sentences = [...document.querySelectorAll('#aloud .said')];
  let silent = false; // the voice failed, so follow along without it
  let reading = 0; // bumped at every start and stop, so an old reading knows to end
  function stop() {
    reading++;
    synth?.cancel();
    sentences.forEach((s) => s.classList.remove('now'));
    speak.setAttribute('aria-pressed', 'false');
    speak.lastElementChild.textContent = 'Read this page to me';
  }
  function read(i, id) {
    if (id !== reading) return;
    sentences.forEach((s, k) => s.classList.toggle('now', k === i));
    if (i >= sentences.length) return stop();
    const text = plain(sentences[i]);
    const next = () => read(i + 1, id);
    const voices = synth?.getVoices().filter((v) => /^en/i.test(v.lang)) || [];
    // No voices in this browser: follow along at a reading pace, without the sound.
    if (silent || !voices.length) return setTimeout(next, text.length * 58);
    const u = new SpeechSynthesisUtterance(text);
    u.voice = voices.find((v) => v.default) || voices[0];
    u.lang = u.voice.lang;
    u.onend = next;
    u.onerror = () => {
      if (id !== reading) return;
      silent = true;
      read(i, id);
    };
    synth.speak(u);
  }
  synth?.getVoices(); // some browsers only start loading them when first asked
  speak.addEventListener('click', () => {
    const was = speak.getAttribute('aria-pressed') === 'true';
    stop();
    if (was) return;
    speak.setAttribute('aria-pressed', 'true');
    speak.lastElementChild.textContent = 'Stop reading';
    read(0, reading);
  });
  $('book').addEventListener('turned', () => speak.getAttribute('aria-pressed') === 'true' && !speak.closest('.page').classList.contains('on') && stop());
  addEventListener('pagehide', stop);

  // ---------- paper and type ----------
  let size = 0;
  all('[data-face]', (b) =>
    b.addEventListener('click', () => {
      $('typeset').style.fontFamily = `'${b.dataset.face}', serif`;
      press('[data-face]', (x) => x === b);
    })
  );
  all('[data-size]', (b) =>
    b.addEventListener('click', () => {
      size = Math.max(-2, Math.min(2, size + +b.dataset.size));
      $('typeset').style.fontSize = `${1 + size * 0.09}em`;
      all('[data-size]', (x) => (x.disabled = size === 2 * +x.dataset.size));
    })
  );

  // ---------- formats, and the app's pictures ----------
  all('[data-format]', (b) =>
    b.addEventListener('click', () => {
      press('[data-format]', (x) => x === b);
      all('.format', (f) => f.classList.toggle('on', f.id === `format-${b.dataset.format}`));
    })
  );
  all('[data-view]', (b) =>
    b.addEventListener('click', () => {
      press('[data-view]', (x) => x === b);
      all('.window picture', (p) => p.classList.toggle('on', p.dataset.shot === b.dataset.view));
    })
  );

  // ---------- downloads ----------
  // Point each download button straight at the newest build for it: the installer
  // for Windows, the AppImage for Linux (the .deb a click away). On Linux, Linux comes first.
  const onLinux = /linux/i.test(navigator.userAgentData?.platform || navigator.platform || '') && !/android/i.test(navigator.userAgent);
  if (onLinux) {
    all('[data-os]', (a) => {
      const linux = a.dataset.os === 'linux';
      a.classList.toggle('alt', !linux);
      a.style.order = linux ? -1 : 0;
    });
  }
  fetch('https://api.github.com/repos/TheGreatAion/aion-books/releases/latest')
    .then((r) => (r.ok ? r.json() : null))
    .then((rel) => {
      const find = (re) => rel && (rel.assets || []).find((a) => re.test(a.name));
      const point = (sel, asset) => asset && all(sel, (a) => (a.href = asset.browser_download_url));
      point('[data-os="windows"]', find(/\.exe$/i));
      point('[data-os="linux"]', find(/\.AppImage$/i));
      point('[data-deb]', find(/\.deb$/i));
      if (rel?.tag_name) $('version').textContent = `Version ${rel.tag_name.replace(/^v/, '')}, for Windows 10 and 11, and Linux.`;
    })
    .catch(() => {});
})();
