/**
 * Replays and Islands pages (presentation layer).
 *
 * <p>Both pages show the files the `bridgetap-replays` plugin keeps in its data folder. Managing the
 * files (rename, protect, import, delete) happens here; playing a replay or placing an island is a
 * request to the running game, which only works while a client with the plugin is open — the bar at
 * the top says whether one is.
 *
 * 回放与岛屿页（表现层）。
 *
 * <p>两页显示的都是 `bridgetap-replays` 插件数据目录里的文件。文件管理（改名、保护、导入、删除）在这里
 * 完成；播放回放、放置岛屿则是发给运行中游戏的请求，只有装了插件的客户端开着时才有效——顶部那一栏
 * 会说明当前有没有。
 */

import { t } from '../i18n.js';

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) {
    node.className = className;
  }
  if (text !== undefined) {
    node.textContent = text;
  }
  return node;
}

function button(label, className, onClick, title) {
  const node = el('button', 'ghost ghost--tiny' + (className ? ' ' + className : ''), label);
  node.type = 'button';
  if (title) {
    node.title = title;
  }
  node.addEventListener('click', (event) => {
    event.stopPropagation();
    onClick(node);
  });
  return node;
}

function formatDate(ms) {
  if (!ms) {
    return '';
  }
  const date = new Date(ms);
  const pad = (n) => String(n).padStart(2, '0');
  return date.getFullYear() + '-' + pad(date.getMonth() + 1) + '-' + pad(date.getDate())
    + ' ' + pad(date.getHours()) + ':' + pad(date.getMinutes());
}

function formatSize(bytes) {
  if (bytes >= 1048576) {
    return (bytes / 1048576).toFixed(1) + ' MB';
  }
  return Math.max(1, Math.round(bytes / 1024)) + ' KB';
}

/** The status line above the grid: is a game listening, and is it in a world. */
function gameChip(game) {
  const chip = el('span', 'chip media__game');
  const dot = el('span', 'dot');
  chip.append(dot);
  let key = 'media.game.none';
  if (game && game.running) {
    key = game.inWorld ? 'media.game.world' : 'media.game.menu';
    chip.classList.add(game.inWorld ? 'chip--ok' : 'chip--warn');
  } else {
    chip.classList.add('chip--ghost');
  }
  chip.append(el('span', '', t(key)));
  return chip;
}

/** Inline rename: the name becomes an input; Enter saves, Escape or blur cancels. */
function editableName(item, onRename) {
  const name = el('span', 'pcard__name media__name', item.name);
  name.title = item.name;
  return {
    node: name,
    edit() {
      const input = el('input', 'media__rename');
      input.value = item.name;
      input.maxLength = 80;
      let done = false;
      const finish = (save) => {
        if (done) {
          return;
        }
        done = true;
        const value = input.value.trim();
        input.replaceWith(name);
        if (save && value && value !== item.name) {
          onRename(value);
        }
      };
      input.addEventListener('keydown', (event) => {
        if (event.key === 'Enter') {
          finish(true);
        } else if (event.key === 'Escape') {
          finish(false);
        }
      });
      input.addEventListener('blur', () => finish(true));
      name.replaceWith(input);
      input.focus();
      input.select();
    }
  };
}

function replayCard(item, game, handlers) {
  const card = el('article', 'pcard media__card');
  const ok = String(item.status).toUpperCase() === 'SUCCESS';

  const head = el('div', 'pcard__head');
  const title = el('div', 'pcard__title');
  const name = editableName(item, (value) => handlers.rename(item, value));
  title.append(name.node);
  head.append(title);
  const star = button(item.protected ? '★' : '☆', 'media__star' + (item.protected ? ' is-on' : ''),
    () => handlers.protect(item, !item.protected), t(item.protected ? 'media.unprotect' : 'media.protect'));
  head.append(star);
  card.append(head);

  const stats = el('div', 'media__stats');
  if (item.status) {
    stats.append(el('span', 'pbadge ' + (ok ? 'media__badge--ok' : 'pbadge--bad'), ok ? t('media.success') : t('media.fail')));
  }
  if (typeof item.time === 'number') {
    stats.append(el('span', 'media__time', item.time.toFixed(2) + 's'));
  }
  if (item.jumps) {
    stats.append(el('span', 'pbadge pbadge--muted', t('media.jumps', item.jumps)));
  }
  if (item.imported) {
    stats.append(el('span', 'pbadge pbadge--muted', t('media.imported')));
  }
  card.append(stats);

  const meta = [item.server, formatDate(item.created || item.modified), formatSize(item.size)].filter(Boolean).join(' · ');
  card.append(el('p', 'pcard__desc media__meta', meta));

  const tools = el('div', 'media__tools');
  const live = game && game.inWorld;
  const play = button(t('media.play'), 'media__primary', () => handlers.request('play ' + item.file), t('media.playHint'));
  const here = button(t('media.playHere'), '', () => handlers.request('play-here ' + item.file), t('media.playHereHint'));
  play.disabled = !live;
  here.disabled = !live;
  tools.append(play, here);
  const sharing = handlers.sharing && handlers.sharing.has(item.file);
  const web = button(t(sharing ? 'media.sharing' : 'media.web'), '', () => handlers.webViewer(item), t('media.webHint'));
  web.disabled = !!sharing;
  tools.append(web);
  const share = button(t(sharing ? 'media.sharing' : 'media.share'), '', () => handlers.share(item), t('media.shareHint'));
  share.disabled = !!sharing;
  tools.append(share);
  const spacer = el('span', 'media__spacer');
  tools.append(spacer);
  tools.append(button(t('media.rename'), '', () => name.edit()));
  tools.append(button(t('media.show'), '', () => handlers.reveal(item)));
  tools.append(button(t('media.delete'), 'ghost--danger', () => handlers.remove(item)));
  card.append(tools);
  card.addEventListener('dblclick', () => {
    if (live) {
      handlers.request('play ' + item.file);
    }
  });
  return card;
}

function islandCard(item, game, handlers) {
  const card = el('article', 'pcard media__card');
  const head = el('div', 'pcard__head');
  const title = el('div', 'pcard__title');
  const name = editableName(item, (value) => handlers.rename(item, value));
  title.append(name.node);
  head.append(title);
  if (item.builtin) {
    head.append(el('span', 'pbadge pbadge--muted', t('media.builtin')));
  }
  card.append(head);
  card.append(el('p', 'pcard__desc media__meta', [formatDate(item.modified), formatSize(item.size)].filter(Boolean).join(' · ')));

  const tools = el('div', 'media__tools');
  const rotation = el('select', 'media__select');
  rotation.title = t('media.rotation');
  [0, 1, 2, 3].forEach((quarter) => {
    const option = el('option', '', (quarter * 90) + '°');
    option.value = String(quarter);
    rotation.append(option);
  });
  rotation.addEventListener('click', (event) => event.stopPropagation());
  const place = button(t('media.place'), 'media__primary', () => {
    handlers.request('island@' + rotation.value + ' ' + item.file);
  }, t('media.placeHint'));
  place.disabled = !(game && game.inWorld);
  tools.append(place, rotation);
  tools.append(el('span', 'media__spacer'));
  if (!item.builtin) {
    tools.append(button(t('media.rename'), '', () => name.edit()));
  }
  tools.append(button(t('media.show'), '', () => handlers.reveal(item)));
  if (!item.builtin) {
    tools.append(button(t('media.delete'), 'ghost--danger', () => handlers.remove(item)));
  }
  card.append(tools);
  return card;
}

/**
 * @param {HTMLElement} host
 * @param {'replay'|'island'} kind
 * @param {{installed:boolean, items:Array<object>}} data
 * @param {{running:boolean, inWorld:boolean}} game
 * @param {object} handlers request(command), rename(item,name), protect(item,on), remove(item),
 *   reveal(item?), webViewer(item), importFile(), filter (current search text), onFilter(text)
 */
export function renderMedia(host, kind, data, game, handlers) {
  host.replaceChildren();
  const page = el('div', 'plugins media');

  const bar = el('div', 'plugins__bar media__bar');
  const left = el('div', 'media__left');
  left.append(gameChip(game));
  if (kind === 'replay') {
    const search = el('input', 'media__search');
    search.type = 'search';
    search.placeholder = t('media.search');
    search.value = handlers.filter || '';
    search.addEventListener('input', () => handlers.onFilter(search.value));
    left.append(search);
  }
  bar.append(left);

  const actions = el('div', 'plugins__actions');
  const live = game && game.inWorld;
  if (kind === 'replay') {
    const rec = button(t('media.rec'), '', () => handlers.request('rec'), t('media.recHint'));
    const stop = button(t('media.stop'), '', () => handlers.request('stop'));
    rec.disabled = !live;
    stop.disabled = !(game && game.running);
    actions.append(rec, stop);
  } else {
    const clear = button(t('media.clear'), '', () => handlers.request('island-clear'), t('media.clearHint'));
    clear.disabled = !live;
    actions.append(clear);
  }
  actions.append(button(t('plugin.openFolder'), '', () => handlers.reveal(null)));
  actions.append(button(t('media.import'), '', () => handlers.importFile()));
  bar.append(actions);
  page.append(bar);

  if (!data.installed) {
    page.append(emptyBox(t('media.missing.title'), t('media.missing.desc')));
    host.append(page);
    return;
  }

  const query = (handlers.filter || '').trim().toLowerCase();
  const items = (data.items || []).filter((item) => !query
    || item.name.toLowerCase().includes(query)
    || String(item.server || '').toLowerCase().includes(query));

  if (!items.length) {
    page.append(kind === 'replay'
      ? emptyBox(t(query ? 'media.noMatch' : 'media.replays.empty'), query ? '' : t('media.replays.emptyDesc'))
      : emptyBox(t('media.islands.empty'), t('media.islands.emptyDesc')));
    host.append(page);
    return;
  }

  const grid = el('div', 'plugins__grid media__grid');
  for (const item of items) {
    grid.append(kind === 'replay' ? replayCard(item, game, handlers) : islandCard(item, game, handlers));
  }
  page.append(grid);
  if (!live) {
    page.append(el('p', 'plugins__hint media__foot', t('media.needGame')));
  }
  host.append(page);
}

function emptyBox(title, desc) {
  const box = el('div', 'plugins__empty');
  box.append(el('p', 'plugins__emptyTitle', title));
  if (desc) {
    box.append(el('p', 'plugins__emptyHint', desc));
  }
  return box;
}
