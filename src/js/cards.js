/* ==========================================================================
   Max Player – reusable HTML builders (cards, rails, tables, mosaics)
   ========================================================================== */

function metaHtml(item) {
  const parts = [];
  if (item.kind === 'audio') {
    if (item.artist) parts.push(item.artist);
    if (item.album) parts.push(item.album);
    if (!parts.length) parts.push('Audio');
  } else {
    if (item.ext) parts.push(String(item.ext).toUpperCase());
    if (item.year) parts.push(String(item.year));
    if (item.size) parts.push(fmtBytes(item.size));
    if (!parts.length) parts.push(item.kind === 'video' ? 'Video' : 'Media');
  }
  return parts.slice(0, 3).map((p) => `<span>${esc(p)}</span>`).join('<i></i>');
}

function cardHtml(item, listKey, index) {
  const dur = fmtDur(item.duration);
  const hue = hueFor(item.title || item.path);
  const resumable = item.resume && item.duration && item.duration > 0 && item.resume / item.duration < 0.97;
  const progress = resumable ? clamp((item.resume / item.duration) * 100, 0, 100) : 0;
  const cover = item.cover ? `<img class="cover" src="${esc(coverSrc(item.cover))}" alt="" loading="lazy" draggable="false">` : '';
  const fav = item.favorite ? `<span class="card-badge fav">${icon('heart')}Favourite</span>` : '';
  const badge = dur ? `<span class="card-badge duration">${dur}</span>` : '';
  const prog = progress > 0.5 ? `<div class="card-progress"><i style="width:${progress.toFixed(1)}%"></i></div>` : '';
  return `<article class="media-card ${item.kind === 'audio' ? 'audio' : ''}" data-action="play-item" data-list="${esc(listKey)}" data-index="${index}" data-id="${esc(item.id || '')}" data-ctx="item" tabindex="0" role="button" aria-label="Play ${esc(item.title)}">
    <div class="card-art" style="--hue:${hue}">
      <div class="art-fallback">${icon(item.kind === 'audio' ? 'music' : 'film')}<span class="art-letter">${esc(item.ext || (item.kind === 'audio' ? 'Audio' : 'Video'))}</span></div>
      ${cover}
      <div class="card-shade"></div>
      ${fav}${badge}
      <button class="card-more" data-action="item-menu" data-list="${esc(listKey)}" data-index="${index}" data-id="${esc(item.id || '')}" aria-label="More options">${icon('more')}</button>
      <span class="card-play">${icon('play')}</span>
      ${prog}
    </div>
    <div class="card-info">
      <div class="card-title">${esc(item.title || pathTitle(item.path))}</div>
      <div class="card-meta">${metaHtml(item)}</div>
      ${resumable ? `<div class="card-resume"><span>${item.kind === 'video' ? 'Resume at' : 'Last played at'} ${fmtTime(item.resume)}</span><span>${Math.round(progress)}%</span></div>` : ''}
    </div>
  </article>`;
}

function railSection(title, iconName, items, listKey, opts = {}) {
  if (!items.length) return '';
  S.lists[listKey] = items;
  const cls = `rail ${opts.wide ? 'wide' : ''}`;
  const cards = items.map((item, i) => cardHtml(item, listKey, i)).join('');
  const seeAll = opts.seeAll ? `<button class="btn btn-ghost btn-sm" data-action="nav" data-view="${esc(opts.seeAll)}"><span>See all</span>${icon('chevron-right', 'sm')}</button>` : '';
  return `<section class="section">
    <div class="section-head">
      <div><h2>${icon(iconName)}${esc(title)}</h2>${opts.sub ? `<p>${esc(opts.sub)}</p>` : ''}</div>
      <div class="section-tools">${seeAll}</div>
    </div>
    <div class="${cls}">${cards}</div>
  </section>`;
}

function emptyHtml({ iconName = 'sparkles', title, text = '', actions = '' }) {
  return `<div class="empty">
    <div class="empty-icon">${icon(iconName)}</div>
    <h3>${esc(title)}</h3>
    ${text ? `<p>${esc(text)}</p>` : ''}
    ${actions ? `<div class="empty-actions">${actions}</div>` : ''}
  </div>`;
}

function trackHeadHtml() {
  return `<div class="track-head"><div>#</div><div>Title</div><div>Album</div><div>Format</div><div style="text-align:right">Time</div><div></div></div>`;
}

/**
 * One row of the track table. Works for library items and synthetic path
 * items (playlist detail). `opts.actions` is extra HTML appended before the
 * favourite / more buttons. `opts.showFav` / `opts.showMore` toggle defaults.
 */
function trackRowHtml(item, idx, listKey, opts = {}) {
  const playing = isSamePath(S.player.path, item.path);
  const hue = hueFor(item.title || item.path);
  const cover = item.cover ? `<img src="${esc(coverSrc(item.cover))}" alt="" loading="lazy" draggable="false">` : '';
  const playAttrs = `data-action="play-item" data-list="${esc(listKey)}" data-index="${idx}"`;
  const favCls = item.favorite ? 'active' : '';
  const fav = opts.showFav && item.id
    ? `<button class="icon-btn sm plain heart-btn ${favCls}" data-action="toggle-fav" data-id="${esc(item.id)}" title="Favourite" aria-label="Toggle favourite">${icon('heart')}</button>`
    : '';
  const more = opts.showMore === false
    ? ''
    : `<button class="icon-btn sm plain" data-action="item-menu" data-list="${esc(listKey)}" data-index="${idx}" data-id="${esc(item.id || '')}" aria-label="More options">${icon('more')}</button>`;
  const num = opts.number !== false ? `<div class="track-num"><span>${idx + 1}</span><button class="row-play" ${playAttrs} aria-label="Play">${icon('play')}</button></div>` : '';
  return `<div class="track-row ${playing ? 'playing' : ''}" data-path="${esc(item.path)}" data-ctx="item" data-list="${esc(listKey)}" data-index="${idx}" data-id="${esc(item.id || '')}">
    ${num}
    <div class="track-main" ${playAttrs}>
      <div class="track-thumb" style="--hue:${hue}">${icon(item.kind === 'audio' ? 'music' : 'film')}${cover}</div>
      <div class="track-titles">
        <div class="track-title">${esc(item.title || pathTitle(item.path))}</div>
        <div class="track-sub">${esc(item.artist || (item.kind === 'audio' ? 'Unknown artist' : 'Video'))}</div>
      </div>
    </div>
    <div class="track-cell">${esc(item.album || '—')}</div>
    <div class="track-cell">${esc((item.ext || '').toUpperCase() || '—')}</div>
    <div class="track-dur">${fmtDur(item.duration) || '—'}</div>
    <div class="track-actions">${opts.actions || ''}${fav}${more}</div>
  </div>`;
}

/** Track table for the given items; registers S.lists[listKey]. */
function trackTableHtml(items, listKey, opts = {}) {
  S.lists[listKey] = items;
  const rows = items.map((item, i) => trackRowHtml(item, i, listKey, {
    showFav: opts.showFav !== false,
    showMore: opts.showMore !== false,
    number: opts.number !== false,
    actions: opts.actions ? opts.actions(item, i) : ''
  })).join('');
  return `<div class="track-table">${trackHeadHtml()}${rows}</div>`;
}

function mosaicHtml(items, single = false) {
  const tiles = (items || []).slice(0, 4);
  if (!tiles.length) {
    return `<div class="mosaic-tile single" style="--hue:${hueFor('playlist')}">${icon('playlist')}</div>`;
  }
  return tiles.map((item) => {
    const hue = hueFor(item.title || item.path || 'mosaic');
    const cover = item.cover ? `<img src="${esc(coverSrc(item.cover))}" alt="" loading="lazy" draggable="false">` : '';
    return `<div class="mosaic-tile ${single || tiles.length === 1 ? 'single' : ''}" style="--hue:${hue}">${icon(item.kind === 'audio' ? 'music' : 'film')}${cover}</div>`;
  }).join('');
}

/** Resolve playlist entries into track-like objects. */
function playlistItems(pl) {
  return (pl.items || []).map((path) => {
    const lib = itemByPath(path);
    if (lib) return lib;
    return {
      id: '',
      path,
      title: pathTitle(path),
      kind: 'video',
      ext: extOf(path),
      artist: null,
      album: null,
      cover: null,
      duration: null,
      favorite: false
    };
  });
}

function playlistCardHtml(pl, idx) {
  const items = playlistItems(pl);
  const firstFour = items.filter((i) => i.cover).slice(0, 4);
  return `<article class="playlist-card" data-action="open-playlist" data-id="${esc(pl.id)}" tabindex="0" role="button">
    <div class="playlist-mosaic">${mosaicHtml(firstFour.length ? firstFour : items)}</div>
    <h3>${esc(pl.name)}</h3>
    <p>${pl.items.length} ${pl.items.length === 1 ? 'item' : 'items'} · updated ${esc(fmtDate(pl.updatedAt))}</p>
    <button class="icon-btn sm plain playlist-more" data-action="playlist-menu" data-id="${esc(pl.id)}" aria-label="Playlist options">${icon('more')}</button>
  </article>`;
}

function engineName(id) {
  return id === 'vlc' ? 'VLC' : id === 'mpv' ? 'mpv' : (id || 'engine');
}
