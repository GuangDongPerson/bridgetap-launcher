/**
 * Settings page (presentation layer).
 *
 * Does exactly two things: draw the fields/values given by the main process into controls, and hand user edits back as-is.
 * It knows nothing about properties files, paths or validation rules — those live in main/settings.js.
 *
 * 设置页（表现层）。
 *
 * 只做两件事：把主进程给的 fields/values 画成控件，把用户改动原样交回去。
 * 不认识 properties 文件、不认识 path、不认识校验规则——那些都在 main/settings.js。
 */

import { t, fieldText, optionText, locale, locales, requestedLocale, localised } from '../i18n.js';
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

function row(field) {
  const wrap = el('div', 'srow');
  wrap.dataset.key = field.key;
  const text = el('div', 'srow__text');
  text.append(el('span', 'srow__label', fieldText(field, 'label')));
  const hint = fieldText(field, 'hint');
  if (hint) {
    text.append(el('span', 'srow__hint', hint));
  }
  const control = el('div', 'srow__ctl');
  wrap.append(text, control);
  return { wrap, control };
}

function segmentedControl(field, value, onChange) {
  const group = el('div', 'choices');
  const current = String(value);
  for (const option of field.options) {
    const item = el('button', 'choices__item' + (String(option.value) === current ? ' is-active' : ''), optionText(option));
    item.type = 'button';
    item.dataset.value = String(option.value);
    item.addEventListener('click', () => {
      for (const sibling of group.children) {
        sibling.classList.toggle('is-active', sibling === item);
      }
      onChange(String(option.value));
    });
    group.append(item);
  }
  return group;
}

function selectControl(field, value, onChange) {
  const select = el('select', 'select');
  const current = String(value);
  for (const option of field.options) {
    const node = el('option', '', optionText(option));
    node.value = String(option.value);
    if (String(option.value) === current) {
      node.selected = true;
    }
    select.append(node);
  }
  select.addEventListener('change', () => onChange(select.value));
  return select;
}

function rangeControl(field, value, onChange) {
  const wrap = el('div', 'range');
  const input = el('input', 'range__input');
  const step = field.step || 1;
  // Show integers for integer steps, otherwise "log keep lines" would read 800.00
  // 整数步长就显示整数，不然 "日志保留行数" 会写成 800.00
  const format = (raw) => (step >= 1 ? String(Math.round(Number(raw))) : Number(raw).toFixed(2));
  input.type = 'range';
  input.min = String(field.min);
  input.max = String(field.max);
  input.step = String(step);
  input.value = String(value);
  const readout = el('span', 'range__value', format(value));
  input.addEventListener('input', () => {
    readout.textContent = format(input.value);
  });
  input.addEventListener('change', () => onChange(input.value));
  wrap.append(input, readout);
  return wrap;
}

/**
 * Action row: a button that opens a panel instead of editing a value.
 *
 * <p>Nothing is stored for these rows, so no value is ever handed back — pressing the button only
 * reports the row itself and lets app.js decide what to open.
 *
 * 动作行：只负责打开一个面板的按钮，不编辑任何值。
 *
 * <p>这类行不存值，所以永远不回报数值——按下按钮只把这一行本身交出去，由 app.js 决定打开什么。
 */
/**
 * The button (or buttons) an `action` row offers.
 *
 * <p>Most rows offer one. `modPath` offers two — reveal the file, or point the launcher at a
 * different one — and they belong together, so the row renders them side by side instead of the page
 * growing a second row that says almost the same thing. The extra ones are declared in the field
 * table (`extraActions`), in the same shape as the primary, and come first: "open" then "relocate".
 *
 * 动作行提供的按钮。
 *
 * <p>多数行只有一个。`modPath` 有两个——在目录里选中这个文件，或者把启动器指到另一个文件——它们该在
 * 一起，所以这一行把它们并排画出来，而不是让页面多出一行几乎同义的东西。附加按钮在字段表里声明
 * （`extraActions`），形状与主按钮相同，排在前面："打开"然后是"重新定位"。
 */
function actionControl(field, onAction) {
  const extra = Array.isArray(field.extraActions) ? field.extraActions : [];
  if (!extra.length) {
    const button = el('button', 'ghost ghost--tiny', t(field.actionLabelKey || field.labelKey));
    button.type = 'button';
    button.dataset.action = field.action || field.key;
    button.addEventListener('click', () => onAction(field, button));
    return button;
  }
  const wrap = el('div', 'btnrow');
  for (const action of extra) {
    const button = el('button', 'ghost ghost--tiny', t(action.labelKey));
    button.type = 'button';
    button.dataset.action = action.action;
    button.addEventListener('click', () => onAction(field, button));
    wrap.append(button);
  }
  const primary = el('button', 'ghost ghost--tiny', t(field.actionLabelKey || field.labelKey));
  primary.type = 'button';
  primary.dataset.action = field.action || field.key;
  primary.addEventListener('click', () => onAction(field, primary));
  wrap.append(primary);
  return wrap;
}

function numberControl(field, value, onChange) {
  const wrap = el('div', 'num');
  const input = el('input', 'num__input');
  input.type = 'number';
  if (field.min !== undefined) input.min = String(field.min);
  if (field.max !== undefined) input.max = String(field.max);
  const step = field.step || 1;
  input.step = String(step);
  input.value = String(value);
  // The box snaps to the field's own step, not to whole numbers: `hudXPercent` declares 0.1, so
  // rounding it to an integer threw away the digit the joystick had just written and left the box
  // showing 0 for a HUD sitting at 0.6 %. Decimals are read off the step, so an integer row stays an
  // integer row and a 0.01 row keeps two decimals.
  // 输入框按字段自己的步长取整，而不是一律凑整：`hudXPercent` 声明的步长是 0.1，凑整会把摇杆刚写进去的
  // 那一位小数扔掉，HUD 明明在 0.6% 框里却显示 0。小数位数从步长读出来，于是整数行还是整数行，
  // 0.01 的行保留两位。
  const decimals = step >= 1 ? 0 : String(step).split('.')[1].length;
  const commit = () => {
    const next = Number(input.value);
    if (!Number.isFinite(next)) {
      input.value = String(value);
      return;
    }
    const min = field.min ?? -Infinity;
    const max = field.max ?? Infinity;
    const snapped = Number((Math.round(next / step) * step).toFixed(decimals));
    const clamped = Math.min(max, Math.max(min, snapped));
    // One decimal place means one decimal place is *shown*: 61 arrives as "61.0", not "61", so the
    // column reads as a column of percentages instead of a mix of integers and decimals.
    // 保留一位小数就要**显示**一位：61 到手是 "61.0" 而不是 "61"，这样那一列才像一列百分比，而不是
    // 整数和小数混在一起。
    input.value = decimals > 0 ? clamped.toFixed(decimals) : String(clamped);
    onChange(clamped);
  };
  input.addEventListener('change', commit);
  input.addEventListener('blur', commit);
  wrap.append(input);
  // `unitKey` is the rule; a literal `unit` is still honoured for rows that carry a symbol with no
  // words in it. Anything that reads as a word has to be a key, or the settings page would keep
  // saying "t"/"%" in a language that does not use them.
  // `unitKey` 是正解；只有纯符号的行才允许继续用字面量 `unit`。凡是要读成"字"的都得是键，
  // 否则换到不用 t / % 的语言时设置页还是那两个字。
  const unit = field.unitKey ? t(field.unitKey) : field.unit;
  if (unit) {
    wrap.append(el('span', 'num__unit', unit));
  }
  return wrap;
}

/**
 * Single-line text box: edit one word in the line text (Gain / No Gain).
 *
 * <p>The placeholder is the default value: leave the box empty and the agent naturally falls back to
 * Gain / No Gain, so the user does not need to know "what the default is" — just leave it blank.
 * The brackets are added by the display layer; this only collects the word itself.
 *
 * 单行文本框：改行文里的一个词（Gain / No Gain）。
 *
 * <p>占位符就是默认值：框里空着，agent 那边自然回落到 Gain / No Gain，所以用户不用知道
 * 「默认值是什么」，只要不填就行。方括号由显示层加，这里只收词本身。
 */
function textControl(field, value, onChange) {
  const wrap = el('div', 'num num--text');
  const input = el('input', 'num__input text__input');
  input.type = 'text';
  input.spellcheck = false;
  input.maxLength = field.maxLength || 24;
  // Same rule as units: the grey hint inside the box is a sentence, so it comes from the pack.
  // 与单位同一条规则：输入框里的灰字是一句话，来自语言包。
  input.placeholder = field.placeholderKey
    ? t(field.placeholderKey)
    : localised(field.placeholder);
  const current = value === undefined || value === null ? '' : String(value);
  input.value = current;
  const commit = () => {
    const next = input.value.trim();
    if (next === current) {
      return;
    }
    input.value = next;
    onChange(next);
  };
  input.addEventListener('change', commit);
  input.addEventListener('blur', commit);
  wrap.append(input);
  return wrap;
}

/**
 * The 16 colour codes of the 1.8.9 chat bar; hex values are taken from what the game actually shows
 * (§0-§f is a fixed legacy palette, not a generic 8-bit colour set).
 *
 * 1.8.9 聊天栏的 16 个颜色码，十六进制按游戏里实际显示的值取
 * （§0-§f 是一套固定的老版调色板，不是 8bit 通用色）。
 */
const MC_PALETTE = {
  '0': { hex: '#000000' },
  '1': { hex: '#0000AA' },
  '2': { hex: '#00AA00' },
  '3': { hex: '#00AAAA' },
  '4': { hex: '#AA0000' },
  '5': { hex: '#AA00AA' },
  '6': { hex: '#FFAA00' },
  '7': { hex: '#AAAAAA' },
  '8': { hex: '#555555' },
  '9': { hex: '#5555FF' },
  a: { hex: '#55FF55' },
  b: { hex: '#55FFFF' },
  c: { hex: '#FF5555' },
  d: { hex: '#FF55FF' },
  e: { hex: '#FFFF55' },
  f: { hex: '#FFFFFF' }
};

const COLOR_ORDER = ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', 'b', 'c', 'd', 'e', 'f'];

/**
 * Section collapse state: the settings page is fully repainted on every change, so the state has to be kept outside.
 *
 * 分区折叠状态：设置页每次改动都会整块重画，状态得放在外面记着。
 */
let colorsExpanded = false;

/**
 * Colour names live in the language pack (`color.0` … `color.f`); this only fills in the name.
 *
 * 颜色名在语言包里（`color.0` … `color.f`），这里只补上名字。
 */
function paletteOf(code) {
  const key = String(code).toLowerCase();
  const entry = MC_PALETTE[key] || MC_PALETTE.f;
  return { hex: entry.hex, name: t('color.' + (MC_PALETTE[key] ? key : 'f')) };
}

/**
 * A small square filled with the corresponding colour.
 *
 * 一个填满对应颜色的小方块。
 */
function swatchNode(code, size, onClick) {
  const info = paletteOf(code);
  const node = size === 'dot' ? el('span', 'colorset__dot') : el('button', 'swatch');
  if (size !== 'dot') {
    node.type = 'button';
  }
  node.style.setProperty('--sw', info.hex);
  node.dataset.code = code;
  if (onClick) {
    node.addEventListener('click', onClick);
  }
  return node;
}

/**
 * Eight swatches per row, two rows hold all 16 colours.
 *
 * 8 个色块一行，两行放下 16 色。
 */
function swatchGrid(field, value, onChange) {
  const grid = el('div', 'swatches');
  const current = String(value).toLowerCase();
  for (const code of COLOR_ORDER) {
    const info = paletteOf(code);
    const active = code === current;
    const node = swatchNode(code, 'block', () => {
      for (const sibling of grid.children) {
        const on = sibling === node;
        sibling.classList.toggle('is-active', on);
        sibling.setAttribute('aria-pressed', on ? 'true' : 'false');
      }
      onChange(code);
    });
    node.classList.toggle('is-active', active);
    node.setAttribute('aria-pressed', active ? 'true' : 'false');
    node.title = info.name + ' (§' + code + ')';
    node.setAttribute('aria-label', info.name + ' §' + code);
    grid.append(node);
  }
  return grid;
}

/**
 * Text colour section: collapsed by default; click the "edit" in the header to expand.
 *
 * 文本颜色分区：默认收起，点头部「编辑」展开。
 */
function colorSection(fields, values, onChange) {
  const section = el('section', 'colorset');
  const head = el('div', 'colorset__head');

  const info = el('div', 'colorset__info');
  info.append(el('span', 'colorset__title', t('colors.section.title')));

  const preview = el('div', 'colorset__preview');
  for (const field of fields) {
    const dot = swatchNode(values ? values[field.key] : 'f', 'dot');
    // The tooltip used to read `field.label`, which these rows never carry (they point at a key), so
    // it rendered "undefined：黑". Both halves and the separator come from the pack now.
    // 这个提示原先读的是 `field.label`，而这些行从来没有这个字段（它们只挂键），于是渲染成
    // 「undefined：黑」。现在两半和分隔符都来自语言包。
    dot.title = t('colors.preview.title',
      field.labelArg ? t(field.labelArg) : fieldText(field, 'label'),
      paletteOf(dot.dataset.code).name);
    preview.append(dot);
  }

  const toggle = el('button', 'ghost ghost--tiny', t(colorsExpanded ? 'colors.section.collapse' : 'colors.section.expand'));
  toggle.type = 'button';
  toggle.addEventListener('click', () => {
    colorsExpanded = !colorsExpanded;
    // Toggle visibility only, do not repaint the whole page — a repaint would lose the scroll position
    // 只切显示，不重画整页——重画会丢滚动位置
    body.hidden = !colorsExpanded;
    toggle.textContent = t(colorsExpanded ? 'colors.section.collapse' : 'colors.section.expand');
    if (colorsExpanded) {
      // Bring the content into the viewport after expanding: the panel itself is the scroll container, so without scrolling the lower half is invisible
      // 展开后把内容带进视口：面板本身是滚动容器，不滚的话下面那半截看不见
      body.scrollIntoView({ block: 'nearest' });
    }
  });

  head.append(info, preview, toggle);

  const body = el('div', 'colorset__body');
  body.hidden = !colorsExpanded;
  for (const field of fields) {
    const block = el('div', 'crow');
    block.dataset.key = field.key;
    const line = el('div', 'crow__head');
    // Same resolution as the tooltip above: `fieldText` follows labelArg → labelKey → label, and it
    // takes a locale map for `label` without painting `[object Object]`. `String(field.label …)`
    // here is the one place that would, and it used to be the only reason these rows had to keep a
    // plain string. Keeping the two in step is what makes a plugin-declared colour row possible.
    // 与上面的提示同一套解析：`fieldText` 按 labelArg → labelKey → label 走，`label` 是语言映射时也不会
    // 印出 `[object Object]`。这里的 `String(field.label …)` 是唯一会印出来的写法，也正是这些行一直
    // 只能写纯字符串的原因。两者保持一致，插件自己声明的配色行才有可能。
    const name = fieldText(field, 'label') || String(field.key);
    line.append(el('span', 'crow__label', name));
    const code = String((values && values[field.key]) || 'f').toLowerCase();
    line.append(el('span', 'crow__code', '§' + code + ' · ' + paletteOf(code).name));
    block.append(line, swatchGrid(field, code, (next) => {
      const label = line.lastChild;
      label.textContent = '§' + next + ' · ' + paletteOf(next).name;
      onChange(field.key, next);
    }));
    body.append(block);
  }

  section.append(head, body);
  return section;
}

/**
 * Draw the mod settings.
 *
 * 画模组设置。
 * @param {HTMLElement} host
 * @param {Array} fields field table from the main process · 主进程给的字段表
 * @param {Record<string,string>} values
 * @param {(key:string, value:unknown)=>void} onChange
 * @param {(field:object, trigger:HTMLElement)=>void} [onAction] Called by `action` rows · `action` 行按下时回调
 */
export function renderModSettings(host, fields, values, onChange, onAction) {
  host.replaceChildren();
  // Colour items get their own section; the main list no longer lays out 8 dropdowns
  // 颜色项单独一个分区，主列表里不再铺 8 个下拉
  const colorFields = fields.filter((field) => String(field.key).startsWith('color.'));
  const plainFields = fields.filter((field) => !String(field.key).startsWith('color.'));
  for (const field of plainFields) {
    const { wrap, control } = row(field);
    const value = values ? values[field.key] : undefined;
    if (field.type === 'action') {
      control.append(actionControl(field, (rowField, trigger) => {
        if (onAction) {
          onAction(rowField, trigger);
        }
      }));
    } else if (field.type === 'switch') {
      control.append(createSwitchControl(value, (next) => onChange(field.key, next)));
    } else if (field.type === 'segmented') {
      control.append(segmentedControl(field, value, (next) => onChange(field.key, next)));
    } else if (field.type === 'select') {
      control.append(selectControl(field, value, (next) => onChange(field.key, next)));
    } else if (field.type === 'text') {
      control.append(textControl(field, value, (next) => onChange(field.key, next)));
    } else if (field.type === 'range') {
      control.append(rangeControl(field, value, (next) => onChange(field.key, next)));
    } else {
      control.append(numberControl(field, value, (next) => onChange(field.key, next)));
    }
    host.append(wrap);
  }
  if (colorFields.length) {
    host.append(colorSection(colorFields, values, onChange));
  }
}

/**
 * Draw the injector settings.
 *
 * <p>The mod config file used to have a row here, left over from before BridgeTap was split into a
 * launcher and a plugin: pointing that file somewhere else is a property of the plugin, so the row
 * moved to the plugin's own page (it is an `action` row in the field table, `modPath`). The folder
 * shortcut below still needs to know whether the file has been located, hence `modPath` in `state`.
 *
 * 画注入器设置。
 *
 * <p>"模组配置文件"原来在这里有一行，是 BridgeTap 拆成启动器 + 插件之前的遗留：把那个文件指到别处是
 * 插件自己的属性，所以这一行搬到了插件页（字段表里的 `action` 行，`modPath`）。下面那条目录快捷入口
 * 现在只剩"日志目录"——"模组配置"也跟着搬过去了，所以 `state.modPath` 在这个函数里已经不再被读取。
 * @param {HTMLElement} host
 * @param {{logLines:number, showLogTab:boolean, theme:{mode:string}, modPath:string|null, version:string,
 *          autoInject:boolean, autoInjectDelaySec:number, launchOnStartup:boolean,
 *          mcpEnabled:boolean, mcpAddress:string, mcpPort:number}} state
 * @param {{onLogLines:(n:number)=>void, onShowLogTab:(on:boolean)=>void, onTheme:(mode:string)=>void,
 *          onOpenFolder:(which:string)=>void, onAutoInject:(on:boolean)=>void,
 *          onAutoInjectDelay:(seconds:number)=>void, onLaunchOnStartup:(on:boolean)=>void,
 *          onMcpEnabled:(on:boolean)=>void, onMcpAddress:(address:string)=>void,
 *          onMcpPort:(port:number)=>void}} actions
 */
export function renderAppSettings(host, state, actions) {
  host.replaceChildren();

  // UI language: put it on top — changing it reloads the whole page, so at the bottom it is easy to miss
  // 界面语言：放在最上面——换语言要整页重载，放下面容易找不到
  const langRow = row({ key: 'appLanguage', labelKey: 'injector.language.label' });
  const known = state.locales && state.locales.length ? state.locales : locales();
  const activeName = (known.find((item) => item.code === locale()) || {}).name || '';
  // Append the effective language after Auto, otherwise "Auto" does not show which language is in use
  // Auto 后面带上实际生效的语言，不然选「自动」看不出现在是哪门
  const languageOptions = [
    { value: 'auto', label: activeName ? t('lang.auto') + ' · ' + activeName : t('lang.auto') },
    ...known.map((item) => ({ value: item.code, label: item.name }))
  ];
  langRow.control.append(selectControl(
    { options: languageOptions },
    state.appLanguage || requestedLocale(),
    (next) => actions.onLanguage(next)
  ));
  host.append(langRow.wrap);

  // Theme
  // 主题
  const themeRow = row({ key: 'theme', labelKey: 'injector.theme.label' });
  themeRow.control.append(segmentedControl(
    { options: [
      { value: 'auto', labelKey: 'injector.theme.auto' },
      { value: 'light', labelKey: 'injector.theme.light' },
      { value: 'dark', labelKey: 'injector.theme.dark' }
    ] },
    state.theme.mode,
    actions.onTheme
  ));
  host.append(themeRow.wrap);

  // Log line count
  // 日志行数
  const logRow = row({ key: 'logLines', labelKey: 'injector.logLines.label' });
  logRow.control.append(rangeControl(
    { min: 200, max: 3000, step: 100 },
    state.logLines,
    actions.onLogLines
  ));
  host.append(logRow.wrap);

  // The log segment on the bar above. A launcher setting, not a BridgeTap one: the bar belongs to
  // this window, so the switch that decides what is on it sits with the other choices about this
  // window — including the line cap right above it. Folding it in or out is animated by the shell.
  // 上方那一栏里的日志分段。它是启动器的设置、不是 BridgeTap 的：那一栏属于这个窗口，所以决定栏里有
  // 什么的开关和这个窗口的其它选择放在一起——包括它正上方那个行数上限。收放由外框做动画。
  const logTabRow = row({
    key: 'showLogTab',
    labelKey: 'injector.showLogTab.label',
    hintKey: 'injector.showLogTab.hint'
  });
  logTabRow.control.append(createSwitchControl(
    state.showLogTab ? 'true' : 'false',
    (next) => actions.onShowLogTab(next)
  ));
  host.append(logTabRow.wrap);

  // Launch at startup
  // 开机自启
  const startupRow = row({ key: 'launchOnStartup', labelKey: 'injector.launchOnStartup.label' });
  startupRow.control.append(createSwitchControl(
    state.launchOnStartup ? 'true' : 'false',
    (next) => actions.onLaunchOnStartup(next)
  ));
  host.append(startupRow.wrap);

  // What the close button does. Two choices, no third: hiding to a tray that does not exist is not a
  // behaviour, it is a bug, and the host already falls back to quitting when the icon is missing.
  // 关闭按钮做什么。只有两个选择，没有第三种：藏到一个不存在的托盘里不是一种行为，是个 bug，而宿主
  // 在图标缺失时本来就退回退出。
  const closeRow = row({ key: 'closeAction', labelKey: 'injector.closeAction.label' });
  closeRow.control.append(segmentedControl(
    { options: [
      { value: 'tray', labelKey: 'injector.closeAction.tray' },
      { value: 'quit', labelKey: 'injector.closeAction.quit' }
    ] },
    state.closeAction,
    actions.onCloseAction
  ));
  host.append(closeRow.wrap);

  // Auto update check (a manual entry sits on the right)
  // 自动检查更新（右边留一个手动入口）
  const updateRow = row({ key: 'autoUpdateCheck', labelKey: 'injector.autoUpdate.label' });
  const checkBtn = el('button', 'ghost ghost--tiny', t('injector.autoUpdate.check'));
  checkBtn.type = 'button';
  checkBtn.addEventListener('click', () => actions.onCheckUpdate(checkBtn));
  updateRow.control.append(checkBtn, createSwitchControl(
    state.autoUpdateCheck ? 'true' : 'false',
    (next) => actions.onAutoUpdate(next)
  ));
  host.append(updateRow.wrap);

  // Check updates via mirror (only meaningful when direct access fails, hence no extra explanatory text)
  // 走镜像查更新（只在直连不通时才有意义，所以没有额外说明文字）
  const mirrorRow = row({ key: 'useMirrorCheck', labelKey: 'injector.mirrorCheck.label' });
  mirrorRow.control.append(createSwitchControl(
    state.useMirrorCheck ? 'true' : 'false',
    (next) => actions.onMirrorCheck(next)
  ));
  host.append(mirrorRow.wrap);

  // Discord Rich Presence. One switch and nothing else: which application the card belongs to is a
  // property of this build, not of the user's machine, so there is nothing here to fill in.
  // Discord 状态显示。只有一个开关，别的什么都没有：卡片属于哪个应用是这个构建的固有属性，不是
  // 用户机器上的配置，所以这里没有任何要填的东西。
  const presenceRow = row({ key: 'discordPresence', labelKey: 'injector.discordPresence.label' });
  presenceRow.control.append(createSwitchControl(
    state.discordPresence ? 'true' : 'false',
    (next) => actions.onDiscordPresence(next)
  ));
  host.append(presenceRow.wrap);

  // MCP Server: off by default because it exposes local plugin/config operations to an AI agent.
  // The listener address and port are editable whether the service is currently on or off, so the
  // user can prepare a non-default endpoint before the first start.
  // MCP 服务：默认关闭，因为它会把本机插件与配置操作暴露给 AI Agent。监听地址和端口在开关关闭时
  // 也可编辑，方便用户先配置端点再开启。
  const mcpRow = row({
    key: 'mcpEnabled',
    labelKey: 'injector.mcpEnabled.label',
    hintKey: 'injector.mcpEnabled.hint'
  });
  mcpRow.control.append(createSwitchControl(
    state.mcpEnabled ? 'true' : 'false',
    (next) => actions.onMcpEnabled(next)
  ));
  host.append(mcpRow.wrap);

  const mcpAddressRow = row({
    key: 'mcpAddress',
    labelKey: 'injector.mcpAddress.label',
    hintKey: 'injector.mcpAddress.hint'
  });
  mcpAddressRow.control.append(textControl(
    { maxLength: 253 },
    state.mcpAddress,
    (next) => actions.onMcpAddress(next)
  ));
  host.append(mcpAddressRow.wrap);

  const mcpPortRow = row({
    key: 'mcpPort',
    labelKey: 'injector.mcpPort.label'
  });
  mcpPortRow.control.append(numberControl(
    { min: 1, max: 65535, step: 1 },
    state.mcpPort,
    (next) => actions.onMcpPort(Number(next))
  ));
  host.append(mcpPortRow.wrap);

  // Auto inject
  // 自动注入
  const injectRow = row({ key: 'autoInject', labelKey: 'injector.autoInject.label' });
  injectRow.control.append(createSwitchControl(
    state.autoInject ? 'true' : 'false',
    (next) => actions.onAutoInject(next)
  ));
  host.append(injectRow.wrap);

  // Wait duration
  // 等待时长
  const delayRow = row({
    key: 'autoInjectDelaySec',
    labelKey: 'injector.autoInjectDelay.label'
  });
  delayRow.control.append(numberControl(
    { min: 1, max: 120, step: 1, unit: t('injector.autoInjectDelay.unit') },
    state.autoInjectDelaySec,
    (next) => actions.onAutoInjectDelay(Number(next))
  ));
  host.append(delayRow.wrap);

  // Directory shortcuts
  // 目录快捷入口
  const openRow = row({ key: 'folders', labelKey: 'injector.folders.label', hintKey: 'injector.folders.hint' });
  // Only the log folder. "Mod config" used to sit here as well and it was a leftover: that file is
  // a property of the BridgeTap plugin, and the button now lives on that plugin's own page next to
  // `Relocate` — the two things one might want to do with the same file, in the same place.
  // 只剩日志目录。"模组配置"原来也在这里，是个遗留：那个文件是 BridgeTap 插件的属性，按钮现在放在
  // 插件自己的页面上、`重新定位` 旁边——同一个文件可能想做的两件事，放在同一个地方。
  const logs = el('button', 'ghost ghost--tiny', t('injector.folders.logs'));
  logs.type = 'button';
  logs.addEventListener('click', () => actions.onOpenFolder('logs'));
  openRow.control.append(logs);
  host.append(openRow.wrap);

  // Version
  // 版本
  const versionRow = row({ key: 'version', labelKey: 'injector.version.label' });
  versionRow.control.append(el('span', 'srow__value', 'v' + (state.version || '—')));
  host.append(versionRow.wrap);

  // Uninstall: only clears this program's data under the user directory; game config and the launcher exe are untouched
  // 卸载：只清本程序在用户目录下的数据，游戏配置与入口 exe 不动
  const uninstallRow = row({ key: 'uninstall', labelKey: 'injector.uninstall.label' });
  const uninstallBtn = el('button', 'ghost ghost--tiny', t('injector.uninstall.action'));
  uninstallBtn.type = 'button';
  uninstallBtn.id = 'btnUninstall';
  uninstallBtn.addEventListener('click', () => actions.onUninstall());
  uninstallRow.control.append(uninstallBtn);
  host.append(uninstallRow.wrap);
}
