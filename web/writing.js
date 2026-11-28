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
      round: 'Kolo (volitelné)', roundHint: 'Po prvním pisateli se postupně vystřídají tito:', add: 'Přidat',
      times: (n) => `${n}× dokola`,
      roundWriting: (name, k, n) => `Kolo: píše ${name} (${k}/${n})… může to trvat pár minut.`,
      roundNext: (name, rest) => `Kolo: na řadě je ${name}${rest ? `, potom ${rest}` : ''}.`,
      roundTurn: '(další tah kola: pokračuj podle zadání a předchozích tahů)',
      oneRound: 'Jiné kolo ještě běží; počkej, až doběhne, nebo ho zastav.',
      stop: 'Zastavit po tomto tahu', stopping: 'Zastaví se po tomto tahu.', endRound: 'Ukončit kolo',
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
      round: 'Round (optional)', roundHint: 'After the first writer, these take turns:', add: 'Add',
      times: (n) => `${n}× over`,
      roundWriting: (name, k, n) => `Round: ${name} is writing (${k}/${n})… this can take a few minutes.`,
      roundNext: (name, rest) => `Round: ${name} is next${rest ? `, then ${rest}` : ''}.`,
      roundTurn: '(next turn of the round: continue from the request and the turns above)',
      oneRound: 'Another round is still running; wait for it or stop it.',
      stop: 'Stop after this turn', stopping: 'It stops after this turn.', endRound: 'End the round',
    },
  };
  let t = TEXT.en;
  let writers = [];
  let ai = { backend: 'none', models: [] };
  let selected = null;
  let roundNote = '';
  // A round in progress: writers still to answer on `topic`. `running` while the page asks them.
  let round = null;
  // Drafts with an answer being asked for right now (outside a round's own loop).
  const asking = new Set();
  const MAX_TURNS = 12;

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

  const nameOf = (id) => (writers.find((x) => x.id === id) || { name: id }).name;

  // Redraws the list, and the round's draft only if the author is still looking at it.
  async function refreshFor(topic) {
    await drawList();
    if (selected === topic) await showDraft(topic);
  }

  // Asks the writers of `round` one after another, showing each answer as it comes.
  async function runRound() {
    const r = round;
    if (!r || r.running) return;
    r.running = true;
    r.stop = false;
    r.error = null;
    try {
      while (round === r && r.queue.length && !r.stop) {
        await refreshFor(r.topic);
        if (round !== r || r.stop) break;
        try {
          await api('/api/ask', { writer: r.queue[0], topic: r.topic, title: '', request: roundNote, model: r.model });
          r.queue.shift();
          r.done += 1;
        } catch (e) {
          r.error = e.message;
          r.answer = e.data && e.data.answer;
          break;
        }
      }
    } catch (e) {
      r.error = e.message;
    } finally {
      r.running = false;
      if (round === r && !r.queue.length) round = null;
    }
    await refreshFor(r.topic).catch(() => {});
  }

  // The box for a round in progress on `topic`: progress and Stop while asking; otherwise who is
  // next (the composer below is set up for them).
  function roundBox() {
    const box = el('div', 'w-box');
    const msg = el('div', 'w-msg');
    if (round.running) {
      msg.textContent = t.roundWriting(nameOf(round.queue[0]), round.done + 1, round.done + round.queue.length);
      const stop = el('button', null, t.stop);
      stop.disabled = round.stop;
      stop.addEventListener('click', () => { round.stop = true; stop.disabled = true; msg.textContent = t.stopping; });
      const row = el('div', 'w-row');
      row.append(stop);
      box.append(msg, row);
      return box;
    }
    msg.textContent = t.roundNext(nameOf(round.queue[0]), round.queue.slice(1).map(nameOf).join(', '));
    const end = el('button', null, t.endRound);
    end.addEventListener('click', () => { const tp = round.topic; round = null; refresh(tp); });
    const row = el('div', 'w-row');
    row.append(end);
    box.append(msg, row);
    if (round.error) box.append(el('div', 'w-msg err', round.error));
    return box;
  }

  // The request → copy prompt → paste answer box, for a new idea (topic null) or a draft.
  function composer(topic, writer) {
    const myRound = round && round.topic === topic && topic !== null ? round : null;
    const inRound = myRound !== null;
    const box = el('div', 'w-box');
    let titleInput = null;
    if (!topic) {
      box.append(el('label', null, t.title));
      titleInput = el('input');
      box.append(titleInput);
    }
    box.append(el('label', null, t.writer));
    const sel = writerSelect(inRound ? round.queue[0] : writer);
    box.append(sel);
    box.append(el('label', null, t.request));
    const request = el('textarea');
    request.placeholder = t.requestHint;
    if (inRound) request.value = roundNote;
    box.append(request);
    // Who takes turns after the first writer, and how many times over.
    const extra = [];
    const roundSetup = el('div');
    const rounds = el('select');
    if (!inRound) {
      roundSetup.append(el('label', null, t.round), el('div', 'hint', t.roundHint));
      const chips = el('div', 'w-badges');
      const drawChips = () => chips.replaceChildren(...extra.map((id, n) => {
        const chip = el('span', 'w-badge', `${nameOf(id)} ✕`);
        chip.style.cursor = 'pointer';
        chip.addEventListener('click', () => { extra.splice(n, 1); drawChips(); });
        return chip;
      }));
      const pick = writerSelect(null);
      pick.style.width = 'auto';
      const add = el('button', null, t.add);
      add.addEventListener('click', () => { if (extra.length < MAX_TURNS - 1) extra.push(pick.value); drawChips(); });
      rounds.style.width = 'auto';
      for (const n of [1, 2, 3]) {
        const o = el('option', null, t.times(n));
        o.value = String(n);
        rounds.append(o);
      }
      const row = el('div', 'w-row');
      row.append(pick, add, rounds);
      roundSetup.append(row, chips);
      box.append(roundSetup);
    }
    // The writers after this turn, in order.
    const plan = () => {
      if (inRound || !extra.length) return [];
      const all = [];
      for (let n = 0; n < Number(rounds.value); n += 1) all.push(sel.value, ...extra);
      return all.slice(1, MAX_TURNS);
    };
    const msg = el('div', 'w-msg');
    const askRow = el('div', 'w-row');
    const model = el('select');
    model.style.width = 'auto';
    for (const [id, name] of ai.models) {
      const o = el('option', null, name);
      o.value = id;
      if (inRound && round.model === id) o.selected = true;
      model.append(o);
    }
    const ask = el('button', 'primary', t.ask);
    askRow.append(ask, model);
    const orPaste = el('p', 'hint', t.orPaste);
    const copy = el('button', null, t.copy);
    const pasteLabel = el('label', null, t.paste);
    const reply = el('textarea');
    reply.style.minHeight = '140px';
    if (inRound && round.answer) reply.value = round.answer;
    const save = el('button', 'primary', t.save);
    const say = (text, err) => { msg.textContent = text; msg.className = err ? 'w-msg err' : 'w-msg'; };
    const title = () => (titleInput ? titleInput.value || request.value.slice(0, 60) : '');
    // After a turn of `topic` was saved: start, advance or finish the round.
    // Only this composer's own round changes: it may have been ended meanwhile.
    const turnSaved = (savedTopic, rest, viaAsk) => {
      if (inRound) {
        if (round !== myRound) return;
        myRound.queue.shift();
        myRound.done += 1;
        myRound.answer = null;
        myRound.error = null;
        if (viaAsk) myRound.model = model.value;
        if (!myRound.queue.length) round = null;
      } else if (rest.length) {
        round = { topic: savedTopic, queue: rest, done: 1, model: model.value };
      }
    };
    // One round runs at a time.
    const otherRunning = () => round && round.running && round.topic !== topic;
    ask.addEventListener('click', async () => {
      if (!request.value.trim()) return say(t.emptyRequest, true);
      const rest = plan();
      if (rest.length && otherRunning()) return say(t.oneRound, true);
      ask.disabled = true;
      if (topic) asking.add(topic);
      say(t.asking);
      try {
        const { result } = await api('/api/ask', {
          writer: sel.value, topic, title: title(), request: request.value, model: model.value,
        });
        asking.delete(topic);
        turnSaved(result, rest, true);
        if (round && round.topic === result && !round.running) {
          selected = result;
          await runRound();
        } else {
          await refresh(result);
        }
      } catch (e) {
        // An answer that could not be saved comes back; fix it in the paste box.
        if (e.data && e.data.answer) reply.value = e.data.answer;
        say(e.message, true);
      } finally {
        asking.delete(topic);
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
      const rest = plan();
      if (rest.length && otherRunning()) return say(t.oneRound, true);
      save.disabled = true;
      const body = {
        title: title(),
        writer: sel.value, question: request.value, reply: reply.value,
      };
      try {
        const { result } = await api(topic ? `/api/drafts/${topic}/reply` : '/api/drafts', body);
        turnSaved(result, rest, false);
        await refresh(result);
      } catch (e) { say(e.message, true); } finally { save.disabled = false; }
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
      const busy = asking.has(topic) || (round && round.topic === topic && round.running);
      apply.disabled = busy || !r.changes.length || r.outcome.errors > 0;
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
      reject.disabled = busy;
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
      parts.push(el('h3', null, t.next));
      if (round && round.topic === topic) parts.push(roundBox());
      if (!(round && round.topic === topic && round.running)) parts.push(composer(topic, r.meta.writer));
    } else if (round && round.topic === topic) {
      round = null;
    }
    main.replaceChildren(...parts);
  }

  // chat.md: `## <who>` headings followed by what they said.
  function chatView(text) {
    const box = el('div', 'w-chat');
    // The round's standard request is shown as a short note (it is one paragraph in chat.md).
    const shown = roundNote ? text.split(roundNote).join(t.roundTurn) : text;
    for (const line of shown.trim().split('\n')) {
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
    await drawList();
    if (show) await showDraft(show);
    else if (!selected) showNew();
    markActive();
  }

  // The sidebar: open ideas, and applied or rejected drafts.
  async function drawList() {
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
    markActive();
  }

  async function start() {
    try {
      const data = await api('/api/writers');
      t = TEXT[data.language] || TEXT.en;
      document.documentElement.lang = data.language;
      writers = data.writers;
      ai = data.ai || ai;
      roundNote = data.round_note || '';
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
