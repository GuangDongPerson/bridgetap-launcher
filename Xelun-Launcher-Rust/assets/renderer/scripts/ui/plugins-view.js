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

import { t, localised } from '../i18n.js';
import { createSwitchControl } from './switch-control.js';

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
    // The name is the one thing a card must never hide, so the full string also rides on `title`:
    // a very long name still gets ellipsised in the grid, and hovering answers it without a click.
    // 名称是卡片绝不能藏的东西，所以完整字符串也挂在 `title` 上：超长名字在网格里仍会省略，
    // 但悬停就能读到，不必点进去。
    const name = el('span', 'pcard__name', plugin.name);
    name.title = plugin.name;
    title.append(name);
    if (plugin.version) {
      title.append(el('span', 'pcard__version', 'v' + plugin.version));
    }
    const tools = el('div', 'pcard__tools');
    tools.append(menuControl(() => handlers.onOpen(plugin.id)));
    tools.append(createSwitchControl(
      plugin.enabled,
      (on) => handlers.onToggle(plugin.id, on),
      { stopPropagation: true }
    ));
    head.append(title, tools);
    card.append(head);

    // What the plugin actually does. It used to live only in the descriptor, so the grid showed a
    // name and two grey dots and the only way to learn anything was to open the plugin and read the
    // settings. Two lines are the summary; the detail page repeats it unclamped.
    //
    // `localised()` rather than `String(...)`: since spec §10.6 a descriptor may write the
    // introduction as a locale map, and `String({ "zh-CN": …, "en": … })` paints `[object Object]`.
    // The resolution chain lives in `i18n.js` so the card and the detail page cannot disagree.
    // 插件到底做什么。它原先只存在于描述符里，于是网格上只有一个名字和两个灰点，想知道任何事都得先
    // 点进去读设置。两行是摘要；详情页把它不截断地再说一遍。
    //
    // 用 `localised()` 而不是 `String(...)`：从规范 §10.6 起描述符可以把介绍写成语言映射，而
    // `String({ "zh-CN": …, "en": … })` 印出来的是 `[object Object]`。解析链住在 `i18n.js` 里，
    // 所以卡片与详情页不可能各说各话。
    const description = localised(plugin.description).trim();
    if (description) {
      const blurb = el('p', 'pcard__desc', description);
      blurb.title = description;
      card.append(blurb);
    }

    const badges = el('div', 'pcard__badges');
    if (plugin.broken) {
      badges.append(el('span', 'pbadge pbadge--bad', t('plugin.broken')));
    } else {
      badges.append(clientRow(plugin.clients));
      // The JDK badge appears only above the baseline. Java 8 is what nearly every plugin is, and a
      // "needs ≥8" line on every card is noise that trains people to stop reading badges.
      // JDK 徽标只在高于基准时出现。Java 8 是几乎所有插件的实际情况，每张卡片都挂一行"需要 ≥8"只是噪音，
      // 会把人训练成不再看徽标。
      const javaVersion = Number(plugin.javaVersion) || 8;
      if (javaVersion > 8) {
        const badge = el('span', 'pbadge pbadge--java', t('plugin.java.requires', javaVersion));
        badge.dataset.badge = 'java';
        badges.append(badge);
      }
    }
    card.append(badges);

    // A required prerequisite that is missing or switched off. Not a gate — injection still happens,
    // because the launcher cannot know which part of that prerequisite the plugin relies on. The
    // marker exists so "I turned that off yesterday" and "it broke by itself" look different.
    // 必要前置缺失或被关掉。不是门禁——注入照旧，因为启动器不知道插件依赖那个前置的哪一部分。标记的
    // 意义是让"我昨天把它关了"和"它自己坏了"看起来不一样。
    if (plugin.dependencyWarning) {
      card.classList.add('has-dep-warning');
      const mark = el('span', 'pcard__depMark');
      mark.textContent = '!';
      mark.title = t('plugin.dep.warningTitle');
      mark.setAttribute('aria-label', t('plugin.dep.warningTitle'));
      card.append(mark);
    }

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
/**
 * Flip one card in place instead of rebuilding the grid.
 *
 * <p>`renderPluginGrid` starts with `host.replaceChildren()`, so a toggle used to throw away every
 * card and build new ones — and a freshly created `.switch` is born at its final `aria-checked`,
 * which means the CSS transition has no start state to animate from. That is the whole reason the
 * plugin page's switches snapped while the settings page's slid.
 *
 * <p>Returns false when the card is gone, so the caller can fall back to a full reload.
 *
 * 就地翻转一张卡，不重建网格。
 *
 * <p>`renderPluginGrid` 开头是 `replaceChildren()`，所以以前每拨一次开关都会丢掉全部卡片重新建 ——
 * 新建出来的 `.switch` 一出生就是终态 `aria-checked`，CSS 过渡没有起点可动。插件页开关"啪"一下
 * 就位、设置页却会滑，根因就在这里。
 *
 * <p>找不到卡片时返回 false，调用方据此退回整页刷新。
 */
export function patchToggle(host, id, on) {
  if (!host) return false;
  const card = host.querySelector(`.pcard[data-id="${id}"]`);
  if (!card) return false;
  card.classList.toggle('is-off', !on);
  const sw = card.querySelector('.switch');
  if (sw) sw.setAttribute('aria-checked', on ? 'true' : 'false');
  return true;
}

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
  // number down. The description does belong here, whole: the tile clamps it to two lines, so this is
  // where the sentence the author wrote gets to finish.
  // 这一页不放徒章也不放路径：支持哪个客户端是插件的属性，在全览格上看一次就够了；
  // 它装在磁盘哪儿，没人会在调小一个数值之前去读。描述属于这里，而且是完整的：格子上截到两行，
  // 所以作者写的那句话是在这一页读完的。
  if (plugin.broken) {
    const warn = el('div', 'pdetail__warn');
    warn.append(el('p', '', plugin.error));
    host.append(warn);
    return;
  }

  /*
   * Stacked, both cards full width: what the plugin *is* first, what you can *change* beneath it.
   * It was two columns for one build, and the left one - a paragraph plus two chips - turned into a
   * full-height card with three lines of text at the top and nothing under them. Stacked, the
   * description uses the whole line and the page reads in the order the content actually has.
   *
   * The settings card is created unconditionally. Its empty state is a box *inside* it, not a
   * missing card: a settings page without a settings area looks like a build that failed to render
   * one, and that is exactly how this page looked for every plugin declaring no fields.
   *
   * 堆叠，两张卡都通栏：先说这个插件是什么，下面再说能改什么。上一版是两栏，而左栏——一段话加
   * 两个芯——变成了一张撑满高度、上面三行字、下面什么都没有的卡。堆起来之后，描述占满整行，
   * 页面从上往下读的顺序就和内容本身的顺序一致了。
   *
   * 设置卡无条件建出来。空态是它**里面**的一个框，不是“少了一张卡”：一个没有设置区的设置页
   * 看起来就像渲染失败，而这正是之前所有“未声明字段”的插件页的样子。
   */
  const layout = el('div', 'plugin-settings-layout');

  const about = el('section', 'settings-section-card');
  about.append(el('h3', 'settings-section-title', t('plugin.aboutTitle')));
  const blurb = localised(plugin.description).trim();
  about.append(blurb
    ? el('p', 'settings-description', blurb)
    : el('p', 'settings-description settings-description--muted', t('plugin.noDescription')));

  // Prerequisites, one row per level, each present only when its list is non-empty. Names only, no
  // version constraints: the constraint is display-only, and printing it would suggest it decides
  // something.
  // 前置，每级一行，只在对应列表非空时出现。只列名字、不列版本约束：约束只用于展示，
  // 印出来会让人以为它决定了什么。
  const dependency = dependencyPanel(plugin);
  about.append(dependency || el('p', 'settings-description settings-description--muted', t('plugin.dep.none')));

  layout.append(about);

  // The section is a slot: the app fills it from *this* plugin's field table. Which table that is
  // is decided by the descriptor - the built-in agent gets BridgeTap's, anything else gets whatever
  // its own `settings` array declares. `hasConfig` is computed in the main process so the two sides
  // cannot disagree about whether a section exists at all.
  // 这一段是插槽：app 用这个插件自己的字段表把它填上。是哪张表由描述符决定——内置 agent 拿
  // BridgeTap 那张，其他插件拿它自己 `settings` 数组声明的那张。`hasConfig` 在主进程算好，
  // 两边就不会对“到底有没有设置区”各有一套说法。
  const config = el('section', 'settings-section-card');
  config.append(el('h3', 'settings-section-title', t('plugin.configTitle')));
  const body = el('div', 'pdetail__config');
  body.id = 'pluginConfigBody';
  config.append(body);
  layout.append(config);

  host.append(layout);
}

/* ── Dependencies · 前置 ─────────────────────────────────── */

/**
 * The two prerequisite rows on a plugin's detail page.
 *
 * <p>Each entry carries `installed` and `enabled`, resolved in the main process against the same
 * listing the gate uses — so a name here and a decision there can never disagree. The state suffix
 * is only shown when it is not the boring case: an installed, enabled prerequisite gets a name and
 * nothing else.
 *
 * 插件详情页上的两行前置。
 *
 * <p>每一项都带 `installed` / `enabled`，由主进程用门禁所用的同一份列举解析出来——所以这里的名字和
 * 那里的判定不可能互相矛盾。状态后缀只在不是"正常"那种时出现：已安装、已启用的前置只留一个名字。
 */
function dependencyPanel(plugin) {
  const required = Object.entries((plugin.requires && plugin.requires.required) || {});
  const recommended = Object.entries((plugin.requires && plugin.requires.recommended) || {});
  if (!required.length && !recommended.length) {
    return null;
  }

  const section = el('section', 'settings-dep-group');
  if (required.length) {
    section.append(dependencyRow('plugin.dep.section.required', required));
  }
  if (recommended.length) {
    section.append(dependencyRow('plugin.dep.section.recommended', recommended));
  }
  return section;
}

function dependencyRow(labelKey, entries) {
  const row = el('div', 'deprow');
  row.append(el('span', 'deprow__label', t(labelKey)));
  const list = el('div', 'deprow__list');

  for (const [id, info] of entries) {
    const installed = info && info.installed === true;
    const enabled = installed && info && info.enabled === true;
    const item = el('span', 'depitem' + (installed ? '' : ' is-missing') + (installed && !enabled ? ' is-off' : ''));
    item.append(el('span', 'depitem__name', (info && info.name) || id));
    if (!installed) {
      item.append(el('span', 'depitem__state', t('plugin.dep.notInstalled')));
    } else if (!enabled) {
      item.append(el('span', 'depitem__state', t('plugin.dep.disabled')));
    }
    list.append(item);
  }

  row.append(list);
  return row;
}

/**
 * Turn a refusal from the host into the sentence the user needs.
 *
 * <p>The host answers with a `code` and the raw facts; the copy lives here. `cascade-failed` is the
 * only one that has to describe a second failure inside the first, and it stops at one level on
 * purpose — a toast that narrates a three-deep chain is a toast nobody reads.
 *
 * 把宿主的一次拒绝翻成用户需要的那句话。
 *
 * <p>宿主给一个 `code` 和原始事实，文案在这里。`cascade-failed` 是唯一需要在第一个失败里描述第二个
 * 失败的分支，而它刻意只展开一层——一条叙述三层链条的 toast，是没人会读的 toast。
 */
export function refusalText(result) {
  const code = (result && result.code) || '';
  if (code === 'missing-required') {
    return t('plugin.dep.missingRequired', joinNames(result.missing));
  }
  if (code === 'launcher-too-old') {
    return t('plugin.launcher.tooOld', result.need || '', result.have || '');
  }
  if (code === 'cycle') {
    return t('plugin.dep.cycle');
  }
  if (code === 'cascade-failed') {
    let inner;
    if (result.detail === 'missing-required') {
      inner = t('plugin.dep.missingRequired', joinNames(result.missing));
    } else if (result.detail === 'launcher-too-old') {
      inner = t('plugin.launcher.tooOld', result.need || '', result.have || '');
    } else if (result.detail === 'cycle') {
      inner = t('plugin.dep.cycle');
    } else {
      inner = t('plugin.dep.failed');
    }
    return t('plugin.dep.cascadeFailed', result.dependency || '', inner);
  }
  return '';
}

/**
 * Join missing names for a toast: up to three, then a count.
 *
 * <p>Four names in one line push the actionable part off the edge; "and one more" says the same thing
 * in less room. The separator comes from the language pack because it is punctuation, not a joining
 * rule.
 *
 * 为一条 toast 拼接缺失的名字：三个以内全列，超过就带个数。
 *
 * <p>一行里塞四个名字会把可操作的部分挤出边缘；"还有一个"用更少的地方说了同一件事。分隔符走语言包，
 * 因为它是标点，不是拼接规则。
 */
/**
 * The toast for a missing recommended prerequisite, or an empty string when there is nothing to say.
 *
 * <p>No truncation here, unlike the required case: a recommendation is an offer, and "and three
 * more" turns an offer into a chore. In practice a plugin recommends one thing.
 *
 * 推荐前置缺失时的那条 toast，没什么可说时返回空串。
 *
 * <p>这里不像必要前置那样截断：推荐是一种建议，而"还有三个"会把建议变成差事。实际上一个插件通常
 * 只推荐一个东西。
 */
export function recommendedNotice(result) {
  const names = ((result && result.missingRecommended) || []).filter(Boolean);
  if (!names.length) {
    return "";
  }
  return t("plugin.dep.missingRecommended", names.join(t("plugin.dep.separator")));
}

function joinNames(names) {
  const list = Array.isArray(names) ? names.filter(Boolean) : [];
  if (!list.length) {
    return '';
  }
  if (list.length <= 3) {
    return list.join(t('plugin.dep.separator'));
  }
  return t('plugin.dep.missingRequiredMore', list.slice(0, 3).join(t('plugin.dep.separator')), list.length);
}
