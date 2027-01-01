/* ==========================================================================
   Max Player – Settings view
   ========================================================================== */

function swRow(key, title, desc) {
  const on = !!S.settings[key];
  return `<div class="setting-row">
    <div class="setting-text"><strong>${esc(title)}</strong><span>${esc(desc)}</span></div>
    <div class="setting-control"><label class="switch"><input type="checkbox" data-setting="${key}" data-type="bool" ${on ? 'checked' : ''} aria-label="${esc(title)}"><span class="slider"></span></label></div>
  </div>`;
}

function numRow(key, title, desc, opts = {}) {
  return `<div class="setting-row">
    <div class="setting-text"><strong>${esc(title)}</strong><span>${esc(desc)}</span></div>
    <div class="setting-control"><input class="input narrow" type="number" data-setting="${key}" data-type="number" value="${esc(S.settings[key])}" min="${opts.min ?? ''}" max="${opts.max ?? ''}" step="${opts.step ?? 1}" aria-label="${esc(title)}"></div>
  </div>`;
}

function textRow(key, title, desc, opts = {}) {
  const val = Array.isArray(S.settings[key]) ? S.settings[key].join(' ') : S.settings[key];
  return `<div class="setting-row">
    <div class="setting-text"><strong>${esc(title)}</strong><span>${esc(desc)}</span></div>
    <div class="setting-control"><input class="input ${opts.wide ? 'wide' : ''}" type="text" data-setting="${key}" data-type="${opts.list ? 'args' : 'text'}" value="${esc(val || '')}" placeholder="${esc(opts.placeholder || '')}" spellcheck="false" aria-label="${esc(title)}"></div>
  </div>`;
}

function selectRow(key, title, desc, options) {
  const cur = String(S.settings[key]);
  return `<div class="setting-row">
    <div class="setting-text"><strong>${esc(title)}</strong><span>${esc(desc)}</span></div>
    <div class="setting-control"><select class="input" data-setting="${key}" data-type="text" aria-label="${esc(title)}">
      ${options.map(([v, l]) => `<option value="${esc(v)}" ${cur === String(v) ? 'selected' : ''}>${esc(l)}</option>`).join('')}
    </select></div>
  </div>`;
}

function segRow(key, title, desc, options) {
  return `<div class="setting-row">
    <div class="setting-text"><strong>${esc(title)}</strong><span>${esc(desc)}</span></div>
    <div class="setting-control"><div class="segmented" role="group" aria-label="${esc(title)}">
      ${options.map(([v, l, ic]) => `<button class="${String(S.settings[key]) === String(v) ? 'active' : ''}" data-action="set-setting" data-key="${key}" data-value="${esc(v)}" data-type="text">${ic ? icon(ic) : ''}${esc(l)}</button>`).join('')}
    </div></div>
  </div>`;
}

const ACCENT_PRESETS = ['#7c5cff', '#33c3ff', '#3ddc97', '#ffb84d', '#ff5c8a', '#b47cff'];

function engineDetailHtml() {
  return (S.engines || []).map((e) => {
    const role = e.role === 'primary' ? 'Primary' : e.id === 'vlc' ? 'Automatic fallback' : esc(e.role || '');
    const ver = e.version ? esc(String(e.version).split(/\r?\n/)[0]) : '';
    return `<div class="engine-detail-row">
      <span class="engine-dot ${e.available ? 'on' : 'off'}"></span>
      <div class="ed-main">
        <strong>${esc(e.name || e.id)} <span class="pill accent">${role}</span>${e.bundled ? '<span class="pill">Bundled</span>' : (e.available ? '<span class="pill">System</span>' : '<span class="pill red">Not found</span>')}</strong>
        <small>${esc(e.description || '')}</small>
        <small>${ver ? `Version: ${ver}` : ''}${e.path ? `<br>${esc(e.path)}` : ''}</small>
      </div>
    </div>`;
  }).join('');
}

const SHORTCUTS = [
  ['Space', 'Play / pause'], ['← / →', 'Seek back / forward'], ['↑ / ↓', 'Volume up / down'],
  ['F', 'Toggle fullscreen'], ['M', 'Mute'], ['S', 'Screenshot'], ['N / P', 'Next / previous'],
  ['[ / ]', 'Decrease / increase speed'], [', / .', 'Previous / next frame (paused)'],
  ['B', 'Subtitles panel'], ['A', 'Audio track panel'], ['V', 'Video & tools panel'],
  ['C', 'Chapters panel'], ['Q', 'Queue panel'], ['R', 'Toggle shuffle'], ['L', 'Cycle repeat mode'],
  ['Esc', 'Close panel · exit fullscreen · stop'], ['Ctrl+K', 'Search library'], ['Ctrl+O', 'Open files']
];

function viewSettings() {
  const st = S.settings;
  const accent = normalizeHex(st.accent);
  const swatches = ACCENT_PRESETS.map((c) => `<button class="swatch ${accent === c ? 'active' : ''}" style="background:${c}" data-action="set-setting" data-key="accent" data-value="${c}" data-type="text" title="${c}" aria-label="Accent ${c}"></button>`).join('');
  const customSwatch = `<label class="swatch custom" title="Custom accent colour"><input type="color" data-setting="accent" data-type="text" value="${esc(accent)}" aria-label="Custom accent colour"></label>`;

  const paths = S.paths || {};
  const confText = S.confTab === 'input' ? S.inputConf : S.mpvConf;

  return `<div class="settings-shell">
    <div class="settings-card">
      <div class="settings-card-head"><span class="card-ico">${icon('palette')}</span><div><h3>Appearance</h3><p>Theme and accent colour</p></div></div>
      ${segRow('theme', 'Theme', 'Follow Windows or pick a side.', [['system', 'System', 'monitor'], ['dark', 'Dark', 'moon'], ['light', 'Light', 'sun']])}
      <div class="setting-row">
        <div class="setting-text"><strong>Accent colour</strong><span>Used for highlights, buttons and progress.</span></div>
        <div class="setting-control"><div class="swatches">${swatches}${customSwatch}</div></div>
      </div>
    </div>

    <div class="settings-card">
      <div class="settings-card-head"><span class="card-ico">${icon('layers')}</span><div><h3>Engines &amp; fallback</h3><p>mpv is primary; VLC is the safety net</p></div></div>
      ${segRow('enginePreference', 'Preferred engine', '“Auto” and “mpv” use mpv first. “VLC” always uses VLC.', [['auto', 'Auto', 'sparkles'], ['mpv', 'mpv', 'film'], ['vlc', 'VLC', 'disc']])}
      ${swRow('autoFallback', 'Automatic VLC fallback', 'If mpv cannot start, cannot open the media or crashes, VLC takes over from the same position.')}
      ${swRow('embeddedVideo', 'Embed mpv video in the window', 'Render video under the Max Player interface. Turn off to let mpv use its own window. Takes effect the next time mpv starts.')}
      ${swRow('embedVlc', 'Embed VLC video in the window', 'Experimental: embeds VLC’s video output in the player stage. Disable if VLC shows a separate window or renders oddly.')}
      ${swRow('showEngineBadge', 'Show active engine badge', 'Display which engine is currently playing.')}
      ${selectRow('hwdec', 'Hardware decoding (mpv)', 'How mpv decodes video. auto-safe is recommended; try d3d11va for native Direct3D 11 decoding.', [['auto-safe', 'Automatic (safe)'], ['auto', 'Automatic'], ['d3d11va', 'D3D11VA'], ['d3d11va-copy', 'D3D11VA (copy)'], ['dxva2', 'DXVA2'], ['dxva2-copy', 'DXVA2 (copy)'], ['none', 'Software only']])}
      ${selectRow('gpuApi', 'GPU rendering API (mpv)', 'API used by mpv’s gpu renderer. Changing this restarts the renderer on next launch.', [['auto', 'Automatic'], ['d3d11', 'Direct3D 11'], ['vulkan', 'Vulkan']])}
      ${textRow('extraMpvArgs', 'Extra mpv arguments', 'Appended to every mpv launch, e.g. --profile=gpu-hq --deband=yes. Takes effect when mpv restarts.', { wide: true, list: true, placeholder: '--deband=yes --video-sync=display-resample' })}
      ${textRow('extraVlcArgs', 'Extra VLC arguments', 'Appended to every VLC launch. Takes effect when VLC restarts.', { wide: true, list: true, placeholder: '--no-video-title-show' })}
    </div>

    <div class="settings-card">
      <div class="settings-card-head"><span class="card-ico">${icon('clock')}</span><div><h3>Playback &amp; resume</h3><p>Remember where you stopped</p></div></div>
      ${swRow('rememberPosition', 'Remember playback position', 'Continue videos from where you left off. Positions are stored per file.')}
      ${numRow('resumeMinSecs', 'Minimum position to remember', 'Videos watched for less than this are not offered as continue watching (seconds).', { min: 0, max: 600, step: 5 })}
      ${numRow('resumeEndMargin', 'Credit-roll threshold', 'Forget the position once the video is within this fraction of its end (0.90 = last 10%).', { min: 0.5, max: 0.999, step: 0.01 })}
      ${numRow('seekStepSecs', 'Arrow-key seek step', 'Seconds skipped by ← and → (the on-screen buttons always skip 10 seconds).', { min: 1, max: 120, step: 1 })}
      <div class="setting-row">
        <div class="setting-text"><strong>Screenshot folder</strong><span>Where mpv saves screenshots (S key). Leave empty to use Pictures\\Max Player.</span></div>
        <div class="setting-control">
          <button class="btn btn-sm" data-action="pick-screenshot-dir">${icon('folder')}Choose…</button>
          ${st.screenshotDir ? `<button class="btn btn-sm btn-ghost" data-action="clear-screenshot-dir">Clear</button>` : ''}
        </div>
      </div>
      <div class="hint" style="padding:0 0 8px">${esc(st.screenshotDir || paths.screenshotDir || 'Pictures\\Max Player')}</div>
      ${textRow('audioDevice', 'Audio output device', 'Optional mpv --audio-device value (e.g. wasapi/{…}). Leave empty for the system default.', { placeholder: 'Default audio output' })}
    </div>

    <div class="settings-card">
      <div class="settings-card-head"><span class="card-ico">${icon('subtitles')}</span><div><h3>Subtitles</h3><p>Automatic subtitle loading and styling</p></div></div>
      ${swRow('autoLoadSubtitles', 'Auto-load subtitles', 'mpv picks matching subtitle files and embedded tracks, preferring your languages.')}
      ${textRow('subtitleLanguage', 'Preferred subtitle languages', 'Comma-separated language codes, e.g. en,eng,english,nl,dut.', { placeholder: 'en,eng' })}
      ${numRow('subtitleFontSize', 'Subtitle font size', 'Relative size used by mpv’s subtitle renderer (36–72 is typical).', { min: 16, max: 120, step: 1 })}
      <div class="card-desc" style="margin:14px 0 0">Subtitle timing, audio sync, external subtitle files, audio/video tracks, aspect ratio, A-B loop and frame stepping are available from the <strong>player panels</strong> while a video is playing. Advanced mpv subtitle options (fonts, ASS styles, shadows) can be set in <strong>mpv.conf</strong> below.</div>
    </div>

    <div class="settings-card span-2">
      <div class="settings-card-head"><span class="card-ico">${icon('layers')}</span><div><h3>Playback engines</h3><p>Detected engines and versions</p></div>
        <div style="margin-left:auto"><button class="btn btn-sm" data-action="refresh-engines">${icon('refresh')}Refresh</button></div>
      </div>
      <div class="engine-detail">${engineDetailHtml()}</div>
      <p class="hint" style="margin-top:12px">Max Player bundles mpv and VLC with the installer and portable build so playback works out of the box. Both engines are started headless in the background and controlled through their official automation interfaces (mpv JSON IPC, VLC HTTP interface); the full mpv and VLC licences ship with the engines and are listed in the repository.</p>
    </div>

    <div class="settings-card span-2">
      <div class="settings-card-head"><span class="card-ico">${icon('keyboard')}</span><div><h3>mpv configuration</h3><p>Your mpv.conf and input.conf — every mpv option, filter, script and key binding</p></div></div>
      <div class="code-tabs">
        <button class="code-tab ${S.confTab === 'mpv' ? 'active' : ''}" data-action="conf-tab" data-tab="mpv">mpv.conf</button>
        <button class="code-tab ${S.confTab === 'input' ? 'active' : ''}" data-action="conf-tab" data-tab="input">input.conf</button>
        <span class="hint" style="margin-left:auto;align-self:center">${esc(S.confTab === 'input' ? paths.mpvInputConf || '' : paths.mpvConf || '')}</span>
      </div>
      <textarea class="code-area" id="confEditor" spellcheck="false" autocomplete="off" autocapitalize="off" wrap="off" aria-label="Configuration editor">${esc(confText)}</textarea>
      <div class="code-actions">
        <span class="saved-pill" id="confSaved">${icon('info', 'sm')}Loaded from disk</span>
        <div style="display:flex;gap:8px">
          <button class="btn btn-sm btn-ghost" data-action="conf-reload">${icon('refresh')}Reload</button>
          <button class="btn btn-sm" data-action="conf-reset">Reset defaults</button>
          <button class="btn btn-sm btn-primary" data-action="conf-save">${icon('check')}Save</button>
        </div>
      </div>
      <p class="hint" style="margin-top:10px">The file lives in <span class="mono">%APPDATA%\\MaxPlayer\\mpv</span> and is loaded via mpv’s <span class="mono">--config-dir</span>. Put custom scripts in <span class="mono">mpv/scripts</span>. Changes take effect the next time mpv launches (stop playback, then press play again). Max Player’s own command-line options (window embedding, IPC, hardware decoding, volume, speed) take precedence.</p>
    </div>

    <div class="settings-card span-2">
      <div class="settings-card-head"><span class="card-ico">${icon('keyboard')}</span><div><h3>Keyboard shortcuts</h3><p>Global shortcuts while the player is open</p></div></div>
      <div class="kbd-grid">${SHORTCUTS.map(([k, d]) => `<div class="kbd-row"><span>${esc(d)}</span><kbd>${esc(k)}</kbd></div>`).join('')}</div>
    </div>

    <div class="settings-card span-2">
      <div class="settings-card-head"><span class="card-ico">${icon('info')}</span><div><h3>About &amp; data</h3><p>Max Player ${esc(S.appVersion || '')}</p></div></div>
      <div class="setting-row">
        <div class="setting-text"><strong>Application data</strong><span class="mono">${esc(S.dataDir || paths.dataDir || '')}</span></div>
        <div class="setting-control"><button class="btn btn-sm" data-action="open-data-folder">${icon('folder')}Open folder</button></div>
      </div>
      <div class="setting-row">
        <div class="setting-text"><strong>Screenshots</strong><span class="mono">${esc(paths.screenshotDir || '')}</span></div>
        <div class="setting-control"><button class="btn btn-sm" data-action="open-screenshots-folder">${icon('camera')}Open folder</button></div>
      </div>
      <div class="setting-row">
        <div class="setting-text"><strong>Engine logs</strong><span class="mono">${esc(paths.logDir || '')}</span></div>
        <div class="setting-control"><button class="btn btn-sm" data-action="open-logs-folder">${icon('folder')}Open folder</button></div>
      </div>
      <div class="setting-row">
        <div class="setting-text"><strong>Settings files</strong><span>settings.json, library.json, playlists.json, resume.json and engine caches all live in the application data folder.</span></div>
        <div class="setting-control"><button class="btn btn-sm btn-danger" data-action="settings-reset">Reset settings</button></div>
      </div>
      <p class="hint" style="margin-top:12px">Max Player is built with Rust and Tauri. It is a native front-end for the mpv and VLC engines: media decoding, filters, shaders, scripts, network protocols and codec support are provided by those engines. Max Player is not affiliated with mpv, VideoLAN or Screenbox. Platform: ${esc(S.os || '')}.</p>
    </div>
  </div>`;
}
