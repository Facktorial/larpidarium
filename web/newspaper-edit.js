// Newspaper editor: under `larpidarium serve`, each issue on newspaper.html gets an Edit button and
// the page a New issue button. Saving writes newspaper/<id>.toml (comments on kept parts stay);
// pictures can be uploaded into the game's images/ folder. Does nothing on a static site.
(() => {
  if (!location.protocol.startsWith('http')) return;
  const HEADERS = { 'Content-Type': 'application/json', 'X-Larpidarium': '1' };
  let data = null;
  let t = null;

  const WORDS = {
    cs: {
      edit: '✎ Upravit', newIssue: '+ Nové vydání', issue: 'Vydání', file: 'Soubor (id)',
      title: 'Název novin', titleHint: 'Tištěný titulek nemá háčky a čárky: „Hlas: Podhradi“',
      header: 'Záhlaví dalších stran', date: 'Datum', number: 'Číslo (prázdné = další v pořadí)',
      segment: 'Kdy se rozdává', before: 'před hrou', location: 'Místo vydání', slogan: 'Heslo',
      price: 'Cena', articles: 'Články', article: 'Článek', headline: 'Titulek', kind: 'Druh',
      news: 'zpráva', rumor: 'drb', ad: 'inzerát', lead: 'hlavní článek (titulek přes celou stranu)',
      author: 'Autor', text: 'Text', textHint: 'Odstavce oddělte prázdným řádkem; [[id]] se nahradí jménem.',
      image: 'Obrázek', noImage: '— bez obrázku —', upload: 'Nahrát…', uploading: 'Nahrávám…',
      caption: 'Popisek', addArticle: '+ Článek', save: 'Uložit', cancel: 'Zrušit',
      remove: 'Smazat vydání', confirmRemove: (id) => `Opravdu smazat vydání ${id}? Soubor newspaper/${id}.toml zmizí.`,
      up: 'Nahoru', down: 'Dolů', drop: 'Odebrat článek',
      saved: (e, w) => `Uloženo. Hra má ${e} chyb a ${w} varování.`, failed: 'Nepovedlo se: ',
    },
    en: {
      edit: '✎ Edit', newIssue: '+ New issue', issue: 'Issue', file: 'File (id)',
      title: 'Paper name', titleHint: 'The printed masthead has no accents: "Hlas: Podhradi"',
      header: 'Header on later pages', date: 'Date', number: 'Number (empty = next in order)',
      segment: 'Handed out', before: 'before the game', location: 'Place', slogan: 'Motto',
      price: 'Price', articles: 'Articles', article: 'Article', headline: 'Headline', kind: 'Kind',
      news: 'news', rumor: 'rumor', ad: 'ad', lead: 'lead story (headline across the page)',
      author: 'Byline', text: 'Text', textHint: 'Separate paragraphs with a blank line; [[id]] becomes a name.',
      image: 'Picture', noImage: '— no picture —', upload: 'Upload…', uploading: 'Uploading…',
      caption: 'Caption', addArticle: '+ Article', save: 'Save', cancel: 'Cancel',
      remove: 'Delete issue', confirmRemove: (id) => `Delete issue ${id}? The file newspaper/${id}.toml goes away.`,
      up: 'Up', down: 'Down', drop: 'Remove article',
      saved: (e, w) => `Saved. The game has ${e} error(s) and ${w} warning(s).`, failed: 'It failed: ',
    },
  };

  const el = (tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  /** Lowercase ASCII with dashes: "Krypta v noci.JPG" → "krypta-v-noci". */
  const slug = (s) => s.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase()
    .replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '');

  const style = el('style');
  style.textContent = `
    .ne-bar { max-width: 980px; margin: 10px auto 0; display: flex; justify-content: flex-end; }
    .ne-btn { font: 13px system-ui, sans-serif; padding: 5px 12px; border-radius: 5px; border: 1px solid #8a8478;
      background: #f4f1ea; color: #1d1b18; cursor: pointer; }
    .ne-btn:hover { background: #e6e1d6; }
    .ne-btn.primary { background: #3e5c7a; color: #fff; border-color: #3e5c7a; }
    .ne-btn.danger { color: #9b2c2c; border-color: #c99; }
    .when .ne-btn { float: right; text-transform: none; letter-spacing: 0; margin-top: -4px; }
    .ne-shade { position: fixed; inset: 0; background: rgba(0,0,0,.45); z-index: 1000; overflow: auto; }
    .ne-form { max-width: 820px; margin: 30px auto; background: #fbf8f1; color: #1d1b18; border-radius: 8px;
      padding: 20px 24px; font: 14px/1.4 system-ui, sans-serif; box-shadow: 0 8px 30px rgba(0,0,0,.35); }
    .ne-form h2 { margin: 0 0 12px; font-size: 20px; }
    .ne-form h3 { margin: 18px 0 8px; font-size: 13px; text-transform: uppercase; letter-spacing: .06em; color: #6b665d; }
    .ne-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 8px 14px; }
    .ne-form label { display: block; font-size: 12px; color: #6b665d; }
    .ne-form label.wide { grid-column: 1 / -1; }
    .ne-form input[type=text], .ne-form input[type=number], .ne-form select, .ne-form textarea {
      display: block; width: 100%; box-sizing: border-box; margin-top: 2px; padding: 5px 7px;
      font: 14px system-ui, sans-serif; border: 1px solid #c9c2b4; border-radius: 4px; background: #fff; color: #1d1b18; }
    .ne-form textarea { font-family: Georgia, serif; min-height: 120px; resize: vertical; }
    .ne-form .hint { font-size: 12px; color: #8a8478; margin: 2px 0 0; }
    .ne-card { border: 1px solid #d8d1c3; border-radius: 6px; padding: 10px 12px; margin: 0 0 10px; background: #fff; }
    .ne-card-head { display: flex; gap: 6px; align-items: center; margin-bottom: 6px; }
    .ne-card-head strong { flex: 1; }
    .ne-check { display: flex !important; gap: 6px; align-items: center; color: #1d1b18 !important; font-size: 13px !important; }
    .ne-foot { display: flex; gap: 8px; margin-top: 16px; }
    .ne-foot .grow { flex: 1; }
    .ne-error { color: #9b2c2c; white-space: pre-wrap; }
    .ne-img { display: flex; gap: 6px; align-items: end; }
    .ne-img select { flex: 1; }
    @media print { .ne-bar, .ne-btn, .ne-shade { display: none !important; } }`;
  document.head.append(style);

  fetch('/api/issues').then((r) => (r.ok ? r.json() : null)).then((d) => {
    if (!d?.ok) return;
    data = d;
    t = WORDS[d.language] ?? WORDS.en;
    const bar = el('div', 'ne-bar');
    const add = el('button', 'ne-btn', t.newIssue);
    add.addEventListener('click', () => openForm(null));
    bar.append(add);
    const nav = document.querySelector('nav.site-nav');
    if (nav) nav.after(bar);
    else document.body.prepend(bar);
    for (const section of document.querySelectorAll('section.issue')) {
      const issue = data.issues.find((i) => i.id === section.id);
      if (!issue) continue;
      const b = el('button', 'ne-btn', t.edit);
      b.addEventListener('click', () => openForm(issue));
      (section.querySelector('.when') ?? section).prepend(b);
    }
  }).catch(() => {});

  function field(label, value, { wide = false, type = 'text', hint = '' } = {}) {
    const l = el('label', wide ? 'wide' : null, label);
    const input = el('input');
    input.type = type;
    input.value = value ?? '';
    l.append(input);
    if (hint) l.append(el('p', 'hint', hint));
    return [l, input];
  }

  function select(label, value, options) {
    const l = el('label', null, label);
    const s = el('select');
    for (const [v, text] of options) {
      const o = el('option', null, text);
      o.value = v;
      s.append(o);
    }
    s.value = value ?? '';
    l.append(s);
    return [l, s];
  }

  function openForm(issue) {
    const creating = !issue;
    const shade = el('div', 'ne-shade');
    const form = el('form', 'ne-form');
    form.noValidate = true;
    shade.append(form);
    form.append(el('h2', null, creating ? t.newIssue.replace('+ ', '') : `${t.issue}: ${issue.id}`));

    const grid = el('div', 'ne-grid');
    const [titleL, title] = field(t.title, issue?.title, { wide: true, hint: t.titleHint });
    let file = null;
    if (creating) {
      const [fileL, fileInput] = field(t.file, '', { wide: true });
      file = fileInput;
      title.addEventListener('input', () => {
        if (!file.dataset.touched) file.value = slug(title.value);
      });
      file.addEventListener('input', () => { file.dataset.touched = '1'; });
      grid.append(titleL, fileL);
    } else {
      grid.append(titleL);
    }
    const [headerL, header] = field(t.header, issue?.header);
    const [dateL, date] = field(t.date, issue?.date);
    const [numberL, number] = field(t.number, issue?.number ?? '', { type: 'number' });
    const [segL, segment] = select(t.segment, issue?.segment,
      [['', t.before], ...data.segments.map((s) => [s.id, s.name])]);
    const [locL, location_] = field(t.location, issue?.location);
    const [priceL, price] = field(t.price, issue?.price);
    const [sloganL, slogan] = field(t.slogan, issue?.slogan, { wide: true });
    grid.append(headerL, dateL, numberL, segL, locL, priceL, sloganL);
    form.append(grid, el('h3', null, t.articles));

    const list = el('div');
    form.append(list);
    const cards = [];
    const redraw = () => {
      list.replaceChildren(...cards.map((c) => c.node));
      cards.forEach((c, i) => { c.title.textContent = `${t.article} ${i + 1}`; });
    };
    const addCard = (a, from) => {
      const card = { from, fromHeadline: a?.headline ?? null };
      const node = el('div', 'ne-card');
      const head = el('div', 'ne-card-head');
      card.title = el('strong');
      const up = el('button', 'ne-btn', '↑');
      up.type = 'button';
      up.title = t.up;
      const down = el('button', 'ne-btn', '↓');
      down.type = 'button';
      down.title = t.down;
      const drop = el('button', 'ne-btn danger', '✕');
      drop.type = 'button';
      drop.title = t.drop;
      const move = (by) => {
        const i = cards.indexOf(card);
        const j = i + by;
        if (j < 0 || j >= cards.length) return;
        [cards[i], cards[j]] = [cards[j], cards[i]];
        redraw();
      };
      up.addEventListener('click', () => move(-1));
      down.addEventListener('click', () => move(1));
      drop.addEventListener('click', () => { cards.splice(cards.indexOf(card), 1); redraw(); });
      head.append(card.title, up, down, drop);

      const g = el('div', 'ne-grid');
      const [hl, headline] = field(t.headline, a?.headline, { wide: true });
      const [kl, kind] = select(t.kind, a?.kind ?? 'news', [['news', t.news], ['rumor', t.rumor], ['ad', t.ad]]);
      const [al, author] = field(t.author, a?.author);
      const leadL = el('label', 'ne-check wide');
      const lead = el('input');
      lead.type = 'checkbox';
      lead.checked = !!a?.lead;
      leadL.append(lead, t.lead);
      const tl = el('label', 'wide', t.text);
      const text = el('textarea');
      text.value = a?.text ?? '';
      tl.append(text, el('p', 'hint', t.textHint));

      const il = el('label', null, t.image);
      const row = el('div', 'ne-img');
      const image = el('select');
      const fill = (value) => {
        image.replaceChildren();
        for (const [v, label] of [['', t.noImage], ...data.images.map((p) => [p, p.replace('images/', '')])]) {
          const o = el('option', null, label);
          o.value = v;
          image.append(o);
        }
        image.value = value;
      };
      fill(a?.image ?? '');
      card.refill = () => fill(image.value);
      const pick = el('input');
      pick.type = 'file';
      pick.accept = 'image/png,image/jpeg';
      pick.hidden = true;
      const upload = el('button', 'ne-btn', t.upload);
      upload.type = 'button';
      upload.addEventListener('click', () => pick.click());
      pick.addEventListener('change', async () => {
        const f = pick.files?.[0];
        if (!f) return;
        const dot = f.name.lastIndexOf('.');
        // The type the browser read from the file decides the extension, not the old name.
        const ext = f.type === 'image/png' ? 'png' : 'jpg';
        const name = `${slug(dot > 0 ? f.name.slice(0, dot) : f.name) || 'obrazek'}.${ext}`;
        upload.disabled = true;
        upload.textContent = t.uploading;
        try {
          const r = await fetch(`/api/image?name=${encodeURIComponent(name)}`, {
            method: 'POST', headers: { 'X-Larpidarium': '1', 'Content-Type': f.type || 'application/octet-stream' }, body: f,
          });
          const answer = r.headers.get('content-type')?.includes('json') ? await r.json() : { error: await r.text() };
          if (!answer.ok) throw new Error(answer.error ?? `HTTP ${r.status}`);
          if (!data.images.includes(answer.path)) data.images.push(answer.path);
          data.images.sort();
          for (const c of cards) c.refill();
          image.value = answer.path;
        } catch (e) {
          alert(t.failed + e.message);
        } finally {
          upload.disabled = false;
          upload.textContent = t.upload;
          pick.value = '';
        }
      });
      row.append(image, upload, pick);
      il.append(row);
      const [cl, caption] = field(t.caption, a?.caption);
      g.append(hl, kl, al, leadL, tl, il, cl);
      node.append(head, g);
      card.node = node;
      card.read = () => ({
        from: card.from, from_headline: card.fromHeadline, headline: headline.value, text: text.value,
        kind: kind.value, author: author.value, lead: lead.checked, image: image.value, caption: caption.value,
      });
      cards.push(card);
    };
    (issue?.articles ?? []).forEach((a, i) => addCard(a, i));
    if (creating) addCard(null, null);
    redraw();

    const addArticle = el('button', 'ne-btn', t.addArticle);
    addArticle.type = 'button';
    addArticle.addEventListener('click', () => { addCard(null, null); redraw(); });
    form.append(addArticle);

    const error = el('p', 'ne-error');
    const foot = el('div', 'ne-foot');
    const save = el('button', 'ne-btn primary', t.save);
    save.type = 'submit';
    const cancel = el('button', 'ne-btn', t.cancel);
    cancel.type = 'button';
    cancel.addEventListener('click', () => shade.remove());
    foot.append(save, cancel, el('span', 'grow'));
    if (!creating) {
      const remove = el('button', 'ne-btn danger', t.remove);
      remove.type = 'button';
      remove.addEventListener('click', async () => {
        if (!confirm(t.confirmRemove(issue.id))) return;
        await send('/api/issue/delete', { id: issue.id }, error);
      });
      foot.append(remove);
    }
    form.append(error, foot);
    form.addEventListener('submit', async (e) => {
      e.preventDefault();
      const n = number.value.trim();
      await send('/api/issue', {
        id: creating ? file.value.trim() : issue.id, create: creating, version: issue?.version ?? '',
        title: title.value, header: header.value, date: date.value,
        number: n === '' ? null : Number(n), segment: segment.value, location: location_.value,
        slogan: slogan.value, price: price.value, articles: cards.map((c) => c.read()),
      }, error);
    });
    // Only Save submits: Enter in a one-line field must not save half-done work, and a click
    // beside the form must not throw it away.
    form.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && e.target instanceof HTMLInputElement) e.preventDefault();
    });
    document.body.append(shade);
    title.focus();
  }

  async function send(url, body, error) {
    error.textContent = '';
    try {
      const r = await fetch(url, { method: 'POST', headers: HEADERS, body: JSON.stringify(body) });
      const answer = r.headers.get('content-type')?.includes('json') ? await r.json() : { error: await r.text() };
      if (!answer.ok) {
        error.textContent = t.failed + (answer.error ?? `HTTP ${r.status}`);
        return;
      }
      if (answer.errors || answer.warnings) alert(t.saved(answer.errors, answer.warnings));
      location.reload();
    } catch (e) {
      error.textContent = t.failed + e.message;
    }
  }
})();
