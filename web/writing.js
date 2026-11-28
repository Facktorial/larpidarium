// The writing page of `larpidarium serve`: ideas (drafts), a chat with the writers, diffs, apply.
// Every write goes through the server, which keeps drafts in <game>/drafts/.
(() => {
  'use strict';

  const TEXT = {
    cs: {
      ideas: 'Otevřené nápady', done: 'Hotové a zamítnuté', newIdea: '+ Nový nápad', noIdeas: 'Zatím žádné.',
      newTitle: 'Nový nápad', title: 'Název nápadu', writer: 'Kdo píše', request: 'Co má udělat',
      requestHint: 'Např. „Dej bratru Tomášovi tajemství spojené s dopisem.“',
      copy: '1. Zkopírovat prompt', copied: 'Prompt je ve schránce. Vlož ho do chatu s AI (claude.ai apod.).',
      paste: '2. Sem vlož odpověď', save: 'Uložit odpověď', apply: 'Použít ve hře', applyAnyway: 'Přesto použít',
      reject: 'Zamítnout', reopen: 'Vrátit mezi nápady', status: { idea: 'nápad', applied: 'použito', rejected: 'zamítnuto' },
      errors: 'chyby', warnings: 'varování', before: 'teď', newProblems: 'Nové problémy:',
      files: 'Soubory', chat: 'Rozhovor', next: 'Pokračovat', stale: 've hře se mezitím změnil',
      kinds: { new: 'nový', changed: 'změna', removed: 'smazat' }, writers: 'Pisatelé', critics: 'Kritici',
      applied: 'Použito ve hře.', saved: 'Uloženo.', noFiles: 'Návrh zatím nemá žádné soubory.', author: 'Ty', pasted: 'Vložená odpověď', back: '← graf',
      ask: 'Zeptat se', asking: 'Pisatel píše… může to trvat pár minut.', orPaste: 'Nebo přes jiný chat:',
      emptyRequest: 'Napiš, co má pisatel udělat.', emptyReply: 'Vlož odpověď.',
    },
    en: {
      ideas: 'Open ideas', done: 'Applied and rejected', newIdea: '+ New idea', noIdeas: 'None yet.',
      newTitle: 'New idea', title: 'Idea title', writer: 'Writer', request: 'What should it do',
      requestHint: 'E.g. “Give brother Tomáš a secret tied to the letter.”',
      copy: '1. Copy prompt', copied: 'The prompt is on the clipboard. Paste it into a chat with an AI (claude.ai or similar).',
      paste: '2. Paste the answer here', save: 'Save answer', apply: 'Apply to the game', applyAnyway: 'Apply anyway',
      reject: 'Reject', reopen: 'Back to ideas', status: { idea: 'idea', applied: 'applied', rejected: 'rejected' },
      errors: 'errors', warnings: 'warnings', before: 'now', newProblems: 'New problems:',
      files: 'Files', chat: 'Conversation', next: 'Continue', stale: 'changed in the game since',
      kinds: { new: 'new', changed: 'changed', removed: 'remove' }, writers: 'Writers', critics: 'Critics',
      applied: 'Applied to the game.', saved: 'Saved.', noFiles: 'The draft has no files yet.', author: 'You', pasted: 'Pasted answer', back: '← graph',
      ask: 'Ask', asking: 'The writer is writing… this can take a few minutes.', orPaste: 'Or through another chat:',
      emptyRequest: 'Write what the writer should do.', emptyReply: 'Paste the answer.',
    },
  };
  let t = TEXT.en;
  let writers = [];
  let ai = { backend: 'none', models: [] };
  let selected = null;

  const el = (tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  const $ = (id) => document.getElementById(id);

  async function api(path, body) {
    const opts = body === undefined ? {} : {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-Larpidarium': '1' },
      body: JSON.stringify(body),
    };
    const res = await fetch(path, opts);
    let data;
    try { data = await res.json(); } catch { data = { ok: false, error: await res.text() }; }
    if (!data.ok) {
      const err = new Error(data.error || `HTTP ${res.status}`);
      err.data = data;
      throw err;
    }
    return data;
  }

  function writerSelect(chosen) {
    const sel = el('select');
    for (const [kind, label] of [['writer', t.writers], ['critic', t.critics]]) {
      const group = el('optgroup');
      group.label = label;
      for (const w of writers.filter((x) => x.kind === kind)) {
        const o = el('option', null, `${w.name} · ${w.description}`);
        o.value = w.id;
        if (w.id === chosen) o.selected = true;
        group.append(o);
      }
      if (group.children.length) sel.append(group);
    }
    return sel;
  }

  // The request → copy prompt → paste answer box, for a new idea (topic null) or a draft.
  function composer(topic, writer) {
    const box = el('div', 'w-box');
    let titleInput = null;
    if (!topic) {
      box.append(el('label', null, t.title));
      titleInput = el('input');
      box.append(titleInput);
    }
    box.append(el('label', null, t.writer));
    const sel = writerSelect(writer);
    box.append(sel);
    box.append(el('label', null, t.request));
    const request = el('textarea');
    request.placeholder = t.requestHint;
    box.append(request);
    const msg = el('div', 'w-msg');
    const askRow = el('div', 'w-row');
    const model = el('select');
    model.style.width = 'auto';
    for (const [id, name] of ai.models) {
      const o = el('option', null, name);
      o.value = id;
      model.append(o);
    }
    const ask = el('button', 'primary', t.ask);
    askRow.append(ask, model);
    const orPaste = el('p', 'hint', t.orPaste);
    const copy = el('button', null, t.copy);
    const pasteLabel = el('label', null, t.paste);
    const reply = el('textarea');
    reply.style.minHeight = '140px';
    const save = el('button', 'primary', t.save);
    const say = (text, err) => { msg.textContent = text; msg.className = err ? 'w-msg err' : 'w-msg'; };
    const title = () => (titleInput ? titleInput.value || request.value.slice(0, 60) : '');
    ask.addEventListener('click', async () => {
      if (!request.value.trim()) return say(t.emptyRequest, true);
      ask.disabled = true;
      say(t.asking);
      try {
        const { result } = await api('/api/ask', {
          writer: sel.value, topic, title: title(), request: request.value, model: model.value,
        });
        await refresh(result);
      } catch (e) {
        // An answer that could not be saved comes back; fix it in the paste box.
        if (e.data && e.data.answer) reply.value = e.data.answer;
        say(e.message, true);
      } finally {
        ask.disabled = false;
      }
    });
    copy.addEventListener('click', async () => {
      if (!request.value.trim()) return say(t.emptyRequest, true);
      try {
        const { prompt } = await api('/api/prompt', { writer: sel.value, topic, request: request.value });
        await navigator.clipboard.writeText(prompt);
        say(t.copied);
      } catch (e) { say(e.message, true); }
    });
    save.addEventListener('click', async () => {
      if (!reply.value.trim()) return say(t.emptyReply, true);
      const body = {
        title: title(),
        writer: sel.value, question: request.value, reply: reply.value,
      };
      try {
        const { result } = await api(topic ? `/api/drafts/${topic}/reply` : '/api/drafts', body);
        await refresh(result);
      } catch (e) { say(e.message, true); }
    });
    const row1 = el('div', 'w-row');
    row1.append(copy);
    const row2 = el('div', 'w-row');
    row2.append(save);
    if (ai.backend !== 'none') box.append(askRow, msg, orPaste);
    box.append(row1, pasteLabel, reply, row2);
    if (ai.backend === 'none') box.append(msg);
    return box;
  }

  function showNew() {
    selected = null;
    markActive();
    const main = $('w-main');
    main.replaceChildren(el('h2', null, t.newTitle), composer(null, writers[0]?.id));
  }

  function badges(r) {
    const b = el('div', 'w-badges');
    b.append(el('span', 'w-badge', t.status[r.meta.status]));
    const w = writers.find((x) => x.id === r.meta.writer);
    if (w || r.meta.writer) b.append(el('span', 'w-badge', w ? w.name : r.meta.writer));
    const o = r.outcome;
    b.append(el('span', o.errors ? 'w-badge bad' : 'w-badge', `${t.errors}: ${o.errors}`));
    const more = o.warnings > o.warnings_before;
    b.append(el('span', more ? 'w-badge warn' : 'w-badge', `${t.warnings}: ${o.warnings} (${t.before} ${o.warnings_before})`));
    return b;
  }

  function fileView(c) {
    const d = el('details', 'w-file');
    d.open = c.diff.length < 80;
    const kind = t.kinds[c.kind] || c.kind;
    d.append(el('summary', null, `${c.path} · ${kind}${c.stale ? ` · ⚠ ${t.stale}` : ''}`));
    const pre = el('div', 'w-diff');
    for (const line of c.diff) {
      pre.append(el('div', line.op === '+' ? 'add' : line.op === '-' ? 'del' : '', `${line.op} ${line.text}`));
    }
    d.append(pre);
    return d;
  }

  async function showDraft(topic) {
    selected = topic;
    markActive();
    const main = $('w-main');
    let r;
    try { ({ result: r } = await api(`/api/drafts/${topic}`)); } catch (e) {
      main.replaceChildren(el('p', 'w-msg err', e.message));
      return;
    }
    const parts = [el('h2', null, r.meta.title), badges(r)];
    if (r.outcome.new_problems.length) {
      parts.push(el('div', 'hint', t.newProblems));
      const ul = el('ul', 'w-problems');
      for (const p of r.outcome.new_problems) ul.append(el('li', null, p));
      parts.push(ul);
    }
    const msg = el('div', 'w-msg');
    const say = (text, err) => { msg.textContent = text; msg.className = err ? 'w-msg err' : 'w-msg'; };
    const actions = el('div', 'w-row');
    if (r.meta.status === 'idea') {
      const apply = el('button', 'primary', t.apply);
      apply.disabled = !r.changes.length || r.outcome.errors > 0;
      apply.addEventListener('click', async () => {
        const accept = apply.dataset.accept === '1';
        try {
          await api(`/api/drafts/${topic}/apply`, { accept_warnings: accept });
          await refresh(topic);
          say(t.applied);
        } catch (e) {
          say(e.message, true);
          if (/warning/.test(e.message)) { apply.textContent = t.applyAnyway; apply.dataset.accept = '1'; }
        }
      });
      const reject = el('button', null, t.reject);
      reject.addEventListener('click', () => setStatus(topic, 'rejected', say));
      actions.append(apply, reject);
    } else if (r.meta.status === 'rejected') {
      const reopen = el('button', null, t.reopen);
      reopen.addEventListener('click', () => setStatus(topic, 'idea', say));
      actions.append(reopen);
    }
    parts.push(actions, msg);
    parts.push(el('h3', null, t.files));
    if (!r.changes.length) parts.push(el('p', 'hint', t.noFiles));
    for (const c of r.changes) parts.push(fileView(c));
    if (r.chat.trim()) {
      parts.push(el('h3', null, t.chat), chatView(r.chat));
    }
    if (r.meta.status === 'idea') {
      parts.push(el('h3', null, t.next), composer(topic, r.meta.writer));
    }
    main.replaceChildren(...parts);
  }

  // chat.md: `## <who>` headings followed by what they said.
  function chatView(text) {
    const box = el('div', 'w-chat');
    for (const line of text.trim().split('\n')) {
      const who = line.match(/^<!-- turn: ([a-z0-9-]+) -->$/);
      if (who) {
        const w = writers.find((x) => x.id === who[1]);
        const name = who[1] === 'author' ? t.author : w ? w.name : who[1] === 'pasted' ? t.pasted : who[1];
        if (box.children.length) box.append(el('div', null, ' '));
        box.append(el('strong', null, name));
      } else if (line.trim()) {
        box.append(el('div', null, line));
      }
    }
    return box;
  }

  async function setStatus(topic, status, say) {
    try {
      await api(`/api/drafts/${topic}/status`, { status });
      await refresh(topic);
    } catch (e) { say(e.message, true); }
  }

  function markActive() {
    for (const li of document.querySelectorAll('.w-ideas li')) {
      li.classList.toggle('active', li.dataset.topic === selected);
    }
  }

  async function refresh(show) {
    const { result: list } = await api('/api/drafts');
    const open = $('w-ideas');
    const done = $('w-done');
    open.replaceChildren();
    done.replaceChildren();
    for (const d of list) {
      const li = el('li', d.status === 'idea' ? '' : 'done', d.title);
      li.dataset.topic = d.topic;
      const w = writers.find((x) => x.id === d.writer);
      li.append(el('span', 'w-sub', `${w ? w.name : d.writer} · ${t.status[d.status]}`));
      li.addEventListener('click', () => showDraft(d.topic));
      (d.status === 'idea' ? open : done).append(li);
    }
    if (!open.children.length) open.append(el('li', 'w-sub', t.noIdeas));
    $('w-done-h').classList.toggle('hidden', !done.children.length);
    if (show) await showDraft(show);
    else if (!selected) showNew();
    markActive();
  }

  async function start() {
    try {
      const data = await api('/api/writers');
      t = TEXT[data.language] || TEXT.en;
      document.documentElement.lang = data.language;
      writers = data.writers;
      ai = data.ai || ai;
      $('w-back').textContent = t.back;
      $('w-title').textContent = data.title || 'larpidarium';
      document.title = `${data.title} · ${t.ideas}`;
    } catch (e) {
      $('w-main').replaceChildren(el('p', 'w-msg err', e.message));
      return;
    }
    $('w-ideas-h').textContent = t.ideas;
    $('w-done-h').textContent = t.done;
    $('w-new').textContent = t.newIdea;
    $('w-new').addEventListener('click', showNew);
    await refresh(location.hash.slice(1) || null);
  }

  start();
})();
