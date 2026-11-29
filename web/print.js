// The print page: every printable page of the game, and (under `larpidarium serve`) a button that
// makes the PDFs like `larpidarium pdf`.
(() => {
  const G = window.LARP_GRAPH;
  if (!G) {
    // Under `serve` a game that cannot be read at all comes without data, only its problems.
    const main = document.querySelector('.p-main');
    const pre = document.createElement('pre');
    pre.className = 'p-error';
    pre.textContent = (window.LARP_PROBLEMS ?? ['The game cannot be read.']).join('\n');
    main.replaceChildren(pre);
    return;
  }
  const cs = G.language === 'cs';
  const t = cs ? {
    title: 'Tisk', pdf: 'PDF', make: 'Vytvořit PDF', texOnly: 'jen soubory .tex (bez tectonicu)',
    working: 'Vytvářím… (poprvé tectonic stahuje balíčky LaTeXu, může to trvat několik minut)',
    done: (n, out) => `Hotovo: ${n} soubor(ů) v ${out}`, failed: 'Nepovedlo se:',
    staticHint: 'PDF vytvoříte příkazem', staticServe: 'nebo tlačítkem na této stránce v',
    pages: 'Stránky k tisku', players: 'Hráčské postavy', organizers: 'Organizátoři a CP',
    rooms: 'Místnosti', factions: 'Frakce', profiles: 'Profily postav (spoilery)',
    other: 'Ostatní', packing: 'Balicí seznam', handouts: 'Kartičky k vystřižení', newspaper: 'Noviny',
    sheet: 'list', none: 'Nic k tisku.', notes: 'Upozornění',
  } : {
    title: 'Print', pdf: 'PDF', make: 'Create PDFs', texOnly: 'only .tex files (no tectonic)',
    working: 'Working… (the first run downloads LaTeX packages for tectonic; it can take minutes)',
    done: (n, out) => `Done: ${n} file(s) in ${out}`, failed: 'It failed:',
    staticHint: 'Create the PDFs with', staticServe: 'or with the button on this page under',
    pages: 'Pages to print', players: 'Player characters', organizers: 'Organizers and NPCs',
    rooms: 'Rooms', factions: 'Factions', profiles: 'Character profiles (spoilers)',
    other: 'Other', packing: 'Packing list', handouts: 'Handouts to cut out', newspaper: 'Newspaper',
    sheet: 'sheet', none: 'Nothing to print.', notes: 'Notes',
  };
  const $ = (id) => document.getElementById(id);
  const el = (tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  const link = (href, text) => {
    const a = el('a', null, text);
    a.href = href;
    return a;
  };

  document.documentElement.lang = G.language;
  document.title = `${t.title} · ${G.title} · larpidarium`;
  $('game-title').textContent = G.title;
  $('title').textContent = t.title;

  // ---------- printable pages ----------
  const enc = encodeURIComponent;
  const list = (items) => {
    const ul = el('ul', 'p-list');
    for (const [href, name, sub] of items) {
      const li = el('li');
      li.append(link(href, name));
      if (sub) li.append(' ', el('span', 'p-sub', sub));
      ul.append(li);
    }
    return ul;
  };
  const byName = (a, b) => a.name.localeCompare(b.name, G.language);
  const people = G.owners.filter((o) => o.kind === 'person').sort(byName);
  const groups = [
    [t.players, people.filter((o) => o.role === 'player').map((o) => [`players/${enc(o.id)}.html`, o.name])],
    [t.organizers, people.filter((o) => o.role !== 'player')
      .map((o) => [`organizers/${enc(o.id)}.html`, o.name, o.role === 'npc' ? 'NPC' : ''])],
    [t.rooms, G.owners.filter((o) => o.kind === 'room').sort(byName).map((o) => [`organizers/${enc(o.id)}.html`, o.name])],
    [t.factions, G.owners.filter((o) => o.kind === 'faction').sort(byName).map((o) => [`organizers/${enc(o.id)}.html`, o.name])],
    [t.profiles, people.map((o) => [`profiles/${enc(o.id)}.html`, o.name])],
    [t.other, [
      ['packing.html', t.packing], ['handouts.html', t.handouts],
      // Under `serve` the newspaper page also starts a first issue; a static site has none to show.
      ...(G.issues ? [['newspaper.html', `${t.newspaper} (${G.issues})`]]
        : window.LARP_EDIT ? [['newspaper.html', t.newspaper]] : []),
    ]],
  ].filter(([, items]) => items.length);
  const pages = $('pages');
  pages.append(el('h2', null, t.pages));
  const box = el('div', 'p-box');
  for (const [name, items] of groups) box.append(el('h3', null, name), list(items));
  pages.append(box);

  // ---------- PDFs ----------
  const pdf = $('pdf');
  pdf.append(el('h2', null, t.pdf));
  const pbox = el('div', 'p-box');
  pdf.append(pbox);
  const staticHint = () => {
    const p = el('p');
    p.append(`${t.staticHint} `, el('code', null, `larpidarium pdf <${cs ? 'hra' : 'game'}>`), ` ${t.staticServe} `,
      el('code', null, 'larpidarium serve'), '.');
    pbox.replaceChildren(p);
  };
  staticHint();
  if (!location.protocol.startsWith('http')) return;

  fetch('/api/version').then((r) => { if (r.ok) serverControls(); }).catch(() => {});

  function serverControls() {
    const button = el('button', null, t.make);
    const tex = el('input');
    tex.type = 'checkbox';
    const texLabel = el('label');
    texLabel.append(tex, ` ${t.texOnly}`);
    const status = el('p', 'p-status');
    const result = el('div');
    const actions = el('div', 'p-actions');
    actions.append(button, texLabel);
    pbox.replaceChildren(actions, status, result);
    button.addEventListener('click', async () => {
      button.disabled = true;
      status.textContent = t.working;
      result.replaceChildren();
      try {
        const r = await fetch('/api/pdf', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json', 'X-Larpidarium': '1' },
          body: JSON.stringify({ tex_only: tex.checked }),
        });
        if (!(r.headers.get('content-type') ?? '').includes('json')) {
          status.textContent = t.failed;
          result.append(el('pre', 'p-error', await r.text()));
          return;
        }
        const answer = await r.json();
        if (!answer.ok) {
          status.textContent = t.failed;
          result.append(el('pre', 'p-error', answer.error));
          return;
        }
        status.textContent = t.done(answer.files.length, answer.out);
        // The documents with everything first, then the sheets one by one.
        const files = [...answer.files].sort((a, b) =>
          (!a.startsWith('_') - !b.startsWith('_')) || a.localeCompare(b));
        result.append(list(files.map((f) => [`/pdf/${f.split('/').map(enc).join('/')}`, f])));
        if (answer.notes.length) {
          result.append(el('h3', null, t.notes));
          for (const n of answer.notes) result.append(el('p', 'p-sub', n));
        }
      } catch (e) {
        status.textContent = t.failed;
        result.append(el('pre', 'p-error', String(e)));
      } finally {
        button.disabled = false;
      }
    });
  }
})();
