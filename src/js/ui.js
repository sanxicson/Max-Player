/* ==========================================================================
   Max Player – context menus, modals and dialogs
   ========================================================================== */

const UI = { menuEl: null, modalOpen: false, modalClose: null };

/* -------------------------------------------------------------------------- */
/* Context menu                                                                */
/* -------------------------------------------------------------------------- */

function closeMenu() {
  const m = $('#menu');
  if (m) { m.classList.add('hidden'); m.innerHTML = ''; }
  S.menuOpen = false;
  UI.menuEl = null;
}

function openMenu(x, y, items) {
  const m = $('#menu');
  if (!m) return;
  S.menuOpen = true;
  UI.menuEl = m;
  m.innerHTML = items.map((it) => {
    if (it.separator) return '<div class="menu-sep"></div>';
    const attrs = [
      `class="menu-item ${it.danger ? 'danger' : ''}"`,
      `data-menu-action="${esc(it.action || '')}"`,
      it.disabled ? 'disabled' : '',
      it.data ? Object.entries(it.data).map(([k, v]) => `data-${esc(k)}="${esc(v)}"`).join(' ') : ''
    ].filter(Boolean).join(' ');
    return `<button ${attrs}>${icon(it.icon || 'chevron-right')}<span>${esc(it.label)}</span>${it.shortcut ? `<span class="shortcut">${esc(it.shortcut)}</span>` : ''}</button>`;
  }).join('');
  m.classList.remove('hidden');
  const r = m.getBoundingClientRect();
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  let left = x;
  let top = y;
  if (left + r.width > vw - 8) left = Math.max(8, x - r.width);
  if (top + r.height > vh - 8) top = Math.max(8, y - r.height);
  m.style.left = `${Math.round(left)}px`;
  m.style.top = `${Math.round(top)}px`;
}

function openMenuAtEl(el, items) {
  const r = el.getBoundingClientRect();
  openMenu(r.left, r.bottom + 6, items);
}

function handleMenuClick(ev) {
  const btn = ev.target.closest('[data-menu-action]');
  if (!btn) return;
  const action = btn.dataset.menuAction;
  const data = { ...btn.dataset };
  const menu = $('#menu');
  const x = menu ? parseFloat(menu.style.left) || 0 : 0;
  const y = menu ? parseFloat(menu.style.top) || 0 : 0;
  closeMenu();
  if (!action) return;
  const fn = MENU_ACTIONS[action];
  if (fn) Promise.resolve(fn(data, { x, y })).catch((e) => errToast(e));
}

/* -------------------------------------------------------------------------- */
/* Modal                                                                       */
/* -------------------------------------------------------------------------- */

function closeModal() {
  const root = $('#modalRoot');
  if (root) root.innerHTML = '';
  UI.modalOpen = false;
  UI.modalClose = null;
  UI.modalCancel = null;
}

/** Esc pressed while a modal is open. Returns true when a modal was dismissed. */
function dismissModal() {
  if (!UI.modalOpen) return false;
  const cancel = UI.modalCancel;
  if (typeof cancel === 'function') cancel();
  else closeModal();
  return true;
}

/**
 * openModal({ title, text, icon, iconDanger, body, actions, wide, onMount })
 * body: HTML string placed after the title/text. actions: [{ label, cls, icon, onClick(close), keepOpen }]
 */
function openModal(opts) {
  const root = $('#modalRoot');
  if (!root) return;
  const actions = opts.actions || [{ label: 'Close', cls: 'btn btn-primary', onClick: closeModal }];
  const iconCls = opts.iconDanger ? 'modal-icon danger' : 'modal-icon';
  root.innerHTML = `<div class="modal-backdrop" data-modal-backdrop>
    <div class="modal ${opts.wide ? 'wide' : ''}" role="dialog" aria-modal="true" aria-label="${esc(opts.title || 'Dialog')}">
      ${opts.icon ? `<div class="${iconCls}">${icon(opts.icon)}</div>` : ''}
      <h2>${esc(opts.title || '')}</h2>
      ${opts.text ? `<p>${esc(opts.text)}</p>` : ''}
      ${opts.body || ''}
      <div class="modal-actions">${actions.map((a, i) => `<button class="btn ${a.cls || ''}" data-modal-action="${i}">${a.icon ? icon(a.icon) : ''}${esc(a.label)}</button>`).join('')}</div>
    </div>
  </div>`;

  UI.modalOpen = true;
  const backdrop = root.querySelector('[data-modal-backdrop]');
  const close = () => closeModal();

  const finish = (a, closeFn) => {
    try {
      const res = a.onClick ? a.onClick(closeFn) : undefined;
      if (res && typeof res.then === 'function') {
        res.catch((e) => errToast(e));
      }
    } catch (e) { errToast(e); }
  };

  root.querySelectorAll('[data-modal-action]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const a = actions[Number(btn.dataset.modalAction)];
      if (!a) return;
      if (a.keepOpen) { finish(a, close); return; }
      finish(a, close);
    });
  });

  backdrop.addEventListener('pointerdown', (ev) => {
    if (ev.target === backdrop) close();
  });

  if (opts.onMount) {
    try { opts.onMount(root.querySelector('.modal'), close); } catch (e) { errToast(e); }
  }
}

function confirmDialog(title, text, opts = {}) {
  return new Promise((resolve) => {
    let done = false;
    const end = (v) => { if (!done) { done = true; UI.modalCancel = null; resolve(v); } };
    openModal({
      title,
      text,
      icon: opts.icon || 'warning',
      iconDanger: opts.danger !== false,
      body: opts.body || '',
      actions: [
        { label: opts.cancelLabel || 'Cancel', cls: 'btn', onClick: (close) => { end(false); close(); } },
        { label: opts.confirmLabel || 'Confirm', cls: `btn ${opts.danger === false ? 'btn-primary' : 'btn-danger'}`, onClick: (close) => { end(true); close(); } }
      ]
    });
    UI.modalCancel = () => { end(false); closeModal(); };
    const root = $('#modalRoot');
    const obs = root && root.firstElementChild;
    if (obs) {
      obs.addEventListener('pointerdown', (ev) => { if (ev.target === obs) end(false); }, true);
    }
  });
}

function promptDialog(opts) {
  return new Promise((resolve) => {
    let done = false;
    const end = (v) => { if (!done) { done = true; UI.modalCancel = null; resolve(v); } };
    const body = `<div class="field">
        <label class="sheet-label" for="promptInput" style="display:block;margin-bottom:6px">${esc(opts.label || '')}</label>
        <input class="input" id="promptInput" type="text" value="${esc(opts.value || '')}" placeholder="${esc(opts.placeholder || '')}" spellcheck="false" autocomplete="off" style="width:100%">
      </div>`;
    openModal({
      title: opts.title,
      text: opts.text || '',
      icon: opts.icon || 'edit',
      body,
      actions: [
        { label: 'Cancel', cls: 'btn', onClick: (close) => { end(null); close(); } },
        { label: opts.confirmLabel || 'Save', cls: 'btn btn-primary', onClick: (close) => {
          const input = $('#promptInput');
          const v = input ? input.value.trim() : '';
          if (!v && opts.required !== false) { input && input.focus(); return; }
          end(v); close();
        } }
      ],
      onMount: (modal) => {
        const input = $('#promptInput', modal);
        if (!input) return;
        setTimeout(() => { input.focus(); input.select(); }, 30);
        input.addEventListener('keydown', (ev) => {
          if (ev.key === 'Enter') { ev.preventDefault(); const ok = modal.querySelector('[data-modal-action="1"]'); ok && ok.click(); }
        });
      }
    });
    UI.modalCancel = () => { end(null); closeModal(); };
    const root = $('#modalRoot');
    const bd = root && root.firstElementChild;
    if (bd) bd.addEventListener('pointerdown', (ev) => { if (ev.target === bd) end(null); }, true);
  });
}

/* -------------------------------------------------------------------------- */
/* Playlist chooser                                                            */
/* -------------------------------------------------------------------------- */

async function refreshPlaylists() {
  const list = await call('get_playlists', {}, { silent: true, fallback: null });
  if (Array.isArray(list)) { S.playlists = list; S.playlistsLoaded = true; }
  return S.playlists;
}

function choosePlaylistDialog(paths) {
  const list = S.playlists || [];
  const body = `<div class="choice-list" id="plChoices">
      ${list.map((p) => `<label class="choice"><input type="checkbox" value="${esc(p.id)}"><span>${esc(p.name)}</span><small>${p.items.length} ${p.items.length === 1 ? 'item' : 'items'}</small></label>`).join('')}
    </div>
    <div class="field">
      <label class="sheet-label" for="newPlName" style="display:block;margin-bottom:6px">Or create a new playlist</label>
      <input class="input" id="newPlName" type="text" placeholder="New playlist name" spellcheck="false" autocomplete="off" style="width:100%">
    </div>
    ${!list.length ? '<p class="hint">No playlists yet — type a name to create one.</p>' : ''}`;
  openModal({
    title: 'Add to playlist',
    text: `${paths.length} ${paths.length === 1 ? 'item' : 'items'} will be added to the selected playlists.`,
    icon: 'playlist',
    wide: true,
    body,
    actions: [
      { label: 'Cancel', cls: 'btn', onClick: (close) => close() },
      { label: 'Add', cls: 'btn btn-primary', icon: 'plus', onClick: async (close) => {
        const ids = $$('#plChoices input:checked').map((i) => i.value);
        const newName = ($('#newPlName') || {}).value ? $('#newPlName').value.trim() : '';
        let changed = false;
        for (const id of ids) {
          await call('add_to_playlist', { id, paths }, { silent: true });
          changed = true;
        }
        if (newName) {
          await call('create_playlist', { name: newName, paths }, { silent: true });
          changed = true;
        }
        close();
        if (changed) {
          await refreshPlaylists();
          showToast('Playlist updated', 'success');
          if (S.view === 'playlists') renderView(true);
        } else {
          showToast('Select a playlist or enter a name for a new one.', 'info');
        }
      } }
    ]
  });
}
