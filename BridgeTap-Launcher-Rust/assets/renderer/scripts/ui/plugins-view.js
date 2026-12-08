/**
 * Plugins page (presentation layer).
 *
 * <p>Two surfaces, two functions: the grid of cards on the Plugins tab, and the full page a card
 * opens. The card carries only what fits on one line of a tile — name, version, supported clients,
 * the switch, and the button that leads to the settings page. Everything else lives on that page.
 *
 * 插件页（表现层）。
 *
 * <p>两块表面、两个函数：插件页上的网格，以及点开格子后进入的整页。格子上只放一个方块容得下的
 * 东西——名字、版本、支持的客户端、开关，以及通往设置页的按钮。其余内容都在那一页里。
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

/**
 * Fixed display order for the client marks.
 *
 * <p>Not the order the descriptor happens to list them in: two plugins declaring the same pair must
 * not disagree about which icon comes first, and "blc then lc" is the order the launcher uses
 * everywhere else.
 *
 * 客户端图标的固定顺序。
 *
 * <p>不是描述符碰巧写的顺序：声明同一对客户端的两个插件不该在图标先后上不一致，而"先 blc 后 lc"
 * 是这个启动器别处一直在用的顺序。
 */
const CLIENT_ORDER = ['blc', 'lc'];

/**
 * Official logo bitmaps, the same files the device cards use.
 *
 * <p>Drawn places wanted an icon and these already exist at 84px with a transparent background
 * (`scripts/make-client-icons.py` regenerates them). Redrawing them was the mistake: a hand-drawn
 * stand-in is recognisable as "not the real mark" at any size, and it goes stale the moment a client
 * updates its branding. Same source, same scaling rules as `card__icon--image`, so the two surfaces
 * cannot drift apart.
 *
 * 官方 logo 位图，和设备卡片用的是同一批文件。
 *
 * <p>缺图标的地方本来就有：84px、透明底，`scripts/make-client-icons.py` 负责重新生成。自己画是错的：
 * 手绘替身在任何一个尺寸下都能看出"不是那个标"，而且客户端一换品牌就过时。同一份源、同一套缩放
 * 规则（与 `card__icon--image` 一致），两处表面才不会各走各的。
 */
const CLIENT_LOGO = {
  blc: { name: 'Badlion', src: 'assets/badlion.png' },
  lc: { name: 'Lunar', src: 'assets/lunar.png' }
};

/**
 * One client mark: the official bitmap, at badge size.
 *
 * <p>`title` and `aria-label` carry the name, so the icon does not have to. The image itself gets an
 * empty `alt` for the same reason it does on the device card — the name is already announced.
 *
 * 一个客户端标记：官方位图，徽章尺寸。
 *
 * <p>名字放在 `title` 和 `aria-label` 里，图标本身不必承担。图片的 `alt` 留空，理由与设备卡片相同：
 * 名字已经被念出来了。
 */
function clientMark(client) {
  const logo = CLIENT_LOGO[client];
  const name = (logo && logo.name) || client.toUpperCase();
  const mark = el('span', 'pclient pclient--' + client);
  mark.title = name;
  mark.setAttribute('role', 'img');
  mark.setAttribute('aria-label', name);
  if (!logo) {
    mark.classList.add('pclient--text');
    mark.textContent = client.toUpperCase();
    return mark;
  }
  const img = document.createElement('img');
  img.src = logo.src;
  img.alt = '';
  img.draggable = false;
  mark.append(img);
  return mark;
}

/**
 * "Supported clients: [blc] [lunar]" — the label, then the marks in fixed order.
 *
 * “支持客户端：[blc] [lunar]”——先文案，再按固定顺序排图标。
 */
function clientRow(clients) {
  const row = el('div', 'pclients');
  row.append(el('span', 'pclients__label', t('plugin.clients.label')));
  const known = CLIENT_ORDER.filter((client) => clients.includes(client));
  const extra = clients.filter((client) => !CLIENT_ORDER.includes(client));
  for (const client of known.concat(extra)) {
    row.append(clientMark(client));
  }
  if (!known.length && !extra.length) {
    row.append(el('span', 'pclients__any', t('plugin.anyClient')));
  }
  return row;
}

/**
 * One switch, same markup the settings page uses so it looks like the same control.
 *
 * 一个开关，和设置页同一套结构，看起来就是同一个控件。
 */
function switchControl(on, onChange) {
  const button = el('button', 'switch');
  button.type = 'button';
  button.setAttribute('role', 'switch');
  button.setAttribute('aria-checked', on ? 'true' : 'false');
  button.append(el('span', 'switch__knob'));
  button.addEventListener('click', (event) => {
    // The card itself is clickable (opens the settings page); the switch must not also do that
    // 卡片本身可点（进设置页），开关不该顺手把它也点了
    event.stopPropagation();
    const next = button.getAttribute('aria-checked') !== 'true';
    button.setAttribute('aria-checked', next ? 'true' : 'false');
    onChange(next);
  });
  return button;
}

/**
 * The three-bar button that leads to a plugin's settings page.
 *
 * <p>Three spans rather than an inline SVG: it inherits the button's colour on hover for free, and
 * there is nothing to keep in sync with an icon set.
 *
 * 通往插件设置页的三条杠按钮。
 *
 * <p>用三个 span 而不是内联 SVG：悬停时颜色自动跟着按钮走，也没什么要和图标集同步的。
 */
function menuControl(onOpen) {
  const button = el('button', 'pcard__menu');
  button.type = 'button';
  button.title = t('plugin.settings');
  button.setAttribute('aria-label', t('plugin.settings'));
  for (let i = 0; i < 3; i += 1) {
    button.append(el('span', 'pcard__menuLine'));
  }
  button.addEventListener('click', (event) => {
    event.stopPropagation();
    onOpen();
  });
  return button;
}

/**
 * Draw the grid.
 *
 * @param {HTMLElement} host
 * @param {object[]} plugins
 * @param {{onToggle:(id:string,on:boolean)=>void, onOpen:(id:string)=>void}} handlers
 */
export function renderPluginGrid(host, plugins, handlers) {
  host.replaceChildren();
  if (!plugins.length) {
    const empty = el('div', 'plugins__empty');
    empty.append(el('p', 'plugins__emptyTitle', t('plugin.empty')));
    empty.append(el('p', 'plugins__emptyHint', t('plugin.emptyHint')));
    host.append(empty);
    return;
  }
  for (const plugin of plugins) {
    const card = el('div', 'pcard' + (plugin.enabled ? '' : ' is-off') + (plugin.broken ? ' is-broken' : ''));
    card.dataset.id = plugin.id;
    card.tabIndex = 0;
    card.setAttribute('role', 'button');
    card.addEventListener('click', () => handlers.onOpen(plugin.id));
    card.addEventListener('keydown', (event) => {
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        handlers.onOpen(plugin.id);
      }
    });

    const head = el('div', 'pcard__head');
    const title = el('div', 'pcard__title');
    title.append(el('span', 'pcard__name', plugin.name));
    if (plugin.version) {
      title.append(el('span', 'pcard__version', 'v' + plugin.version));
    }
    const tools = el('div', 'pcard__tools');
    tools.append(menuControl(() => handlers.onOpen(plugin.id)));
    tools.append(switchControl(plugin.enabled, (on) => handlers.onToggle(plugin.id, on)));
    head.append(title, tools);
    card.append(head);

    const badges = el('div', 'pcard__badges');
    if (plugin.broken) {
      badges.append(el('span', 'pbadge pbadge--bad', t('plugin.broken')));
    } else {
      badges.append(clientRow(plugin.clients));
    }
    card.append(badges);
    host.append(card);
  }
}

/* ── settings page · 设置页（二级） ───────────────────────── */

/**
 * Draw the whole page for one plugin.
 *
 * @param {HTMLElement} host
 * @param {object} plugin
 * @param {{onBack:()=>void, onOpenFolder:(id:string)=>void, onRemove:(id:string)=>void}} handlers
 */
export function renderPluginDetailPage(host, plugin, handlers) {
  host.replaceChildren();
  host.dataset.id = plugin.id;

  const bar = el('div', 'pdetail__bar');
  const back = el('button', 'ghost ghost--tiny', t('plugin.back'));
  back.type = 'button';
  back.addEventListener('click', handlers.onBack);
  bar.append(back);
  const actions = el('div', 'pdetail__actions');
  const folder = el('button', 'ghost ghost--tiny', t('plugin.openFolder'));
  folder.type = 'button';
  folder.addEventListener('click', () => handlers.onOpenFolder(plugin.id));
  const remove = el('button', 'ghost ghost--tiny ghost--danger', t('plugin.remove'));
  remove.type = 'button';
  remove.addEventListener('click', () => handlers.onRemove(plugin.id));
  actions.append(folder, remove);
  bar.append(actions);
  host.append(bar);

  // No badges and no path on this page: what it supports is a property of the plugin, shown once on
  // the overview tile, and where it sits on disk is not something anyone reads before turning a
  // number down. Only the description of a broken plugin is worth the space here.
  // 这一页不放徽章也不放路径：支持哪个客户端是插件的属性，在全览格上看一次就够了；
  // 它装在磁盘哪儿，没人会在调小一个数值之前去读。这里只留失效插件的原因。
  if (plugin.broken) {
    const warn = el('div', 'pdetail__warn');
    warn.append(el('p', '', plugin.error));
    host.append(warn);
    return;
  }

  // The section is a slot: the app fills it from *this* plugin's field table. Which table that is
  // is decided by the descriptor — the built-in agent gets BridgeTap's, anything else gets whatever
  // its own `settings` array declares. `hasConfig` is computed in the main process so the two sides
  // cannot disagree about whether a section exists at all.
  // 这一段是插槽：app 用**这个插件自己**的字段表把它填上。是哪张表由描述符决定——内置 agent 拿
  // BridgeTap 那张，其他插件拿它自己 `settings` 声明的那张。`hasConfig` 在主进程算好，
  // 两边就不会对"到底有没有设置区"各有一套说法。
  if (plugin.hasConfig) {
    const section = el('section', 'pdetail__section pdetail__section--panel');
    section.append(el('h3', 'pdetail__sectionTitle', t('plugin.configTitle')));
    const body = el('div', 'pdetail__config');
    body.id = 'pluginConfigBody';
    section.append(body);
    host.append(section);
  }
}
