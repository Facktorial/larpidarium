// The site menu (graph · writing · print · guide) at the top of every larpidarium page.
// <script src="…/assets/nav.js" data-root="../" data-page="print"></script>: `data-root` is the way
// back to the site's root folder, `data-page` the menu entry to highlight. On the graph page the
// menu goes into #site-nav-slot (next to the tabs); elsewhere it is a bar at the top. It is
// hidden when printing. "Writing" shows only under `larpidarium serve`.
(() => {
  const me = document.currentScript;
  const root = me?.dataset.root ?? '';
  const page = me?.dataset.page ?? '';
  const words = (lang) => (lang === 'cs'
    ? { graph: 'Graf', writing: 'Psaní', print: 'Tisk', guide: 'Návod', menu: 'Menu webu' }
    : { graph: 'Graph', writing: 'Writing', print: 'Print', guide: 'Guide', menu: 'Site menu' });
  const t = words(window.LARP_GRAPH?.language ?? document.documentElement.lang);

  const style = document.createElement('style');
  style.textContent = `
    .site-nav { display: flex; gap: 4px; align-items: center; font: 14px/1.2 system-ui, sans-serif; }
    .site-nav a { padding: 6px 12px; border-radius: 6px; text-decoration: none; color: inherit; opacity: .75; }
    .site-nav a:hover { opacity: 1; background: rgba(127,127,127,.18); }
    .site-nav a.active { opacity: 1; font-weight: 600; background: rgba(127,127,127,.22); }
    .site-nav.bar { max-width: none; margin: 0; padding: 6px 14px; border-bottom: 1px solid rgba(127,127,127,.35);
      background: rgba(127,127,127,.08); }
    .site-nav .brand { font-weight: 700; margin-right: 8px; opacity: .6; }
    @media print { .site-nav { display: none !important; } }`;
  document.head.append(style);

  const nav = document.createElement('nav');
  nav.className = 'site-nav';
  nav.setAttribute('aria-label', t.menu);
  const link = (key, href) => {
    const a = document.createElement('a');
    a.href = href;
    a.textContent = t[key];
    a.dataset.key = key;
    if (key === page) {
      a.className = 'active';
      a.setAttribute('aria-current', 'page');
    }
    nav.append(a);
    return a;
  };
  link('graph', `${root}index.html`);
  const writing = link('writing', '/writing');
  writing.hidden = true;
  link('print', `${root}print.html`);
  link('guide', `${root}guide.html`);

  const slot = document.getElementById('site-nav-slot');
  if (slot) {
    slot.append(nav);
  } else {
    nav.classList.add('bar');
    const brand = document.createElement('span');
    brand.className = 'brand';
    brand.textContent = 'larpidarium';
    nav.prepend(brand);
    document.body.prepend(nav);
  }

  // Pages that learn the game's language later (the writing page) set <html lang>; follow it.
  new MutationObserver(() => {
    const w = words(document.documentElement.lang);
    for (const a of nav.querySelectorAll('a')) a.textContent = w[a.dataset.key];
    nav.setAttribute('aria-label', w.menu);
  }).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });

  // The writing page exists only on the local server.
  if (location.protocol.startsWith('http')) {
    fetch('/api/version').then((r) => { writing.hidden = !r.ok; }).catch(() => {});
  }
})();
