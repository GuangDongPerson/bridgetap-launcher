/**
 * Renderer strings.
 *
 * All user-visible text comes from the language pack; no hardcoded Chinese / English remains in code. Three-step usage:
 *
 *   1. Static DOM: add `data-i18n="key"` to the tag; `applyStatic()` fills it in once at startup;
 *      also `data-i18n-title` / `data-i18n-placeholder` / `data-i18n-aria`.
 *   2. Dynamic text: call `t('key', args…)` directly, write placeholders as `{0}` `{1}`.
 *   3. Args that themselves need translation: `t('key', t('another.key'))`.
 *
 * On a missing key the key name itself is returned, so the UI shows things like `mod.hudX.label` — easier to spot than a silent blank.
 *
 * 渲染层文案。
 *
 * 所有用户可见的文字都从语言包来，代码里不再出现硬编码的中文/英文。三步用法：
 *
 *   1. 静态 DOM：在标签上加 `data-i18n="key"`，启动时 `applyStatic()` 一次性填好；
 *      还有 `data-i18n-title` / `data-i18n-placeholder` / `data-i18n-aria`。
 *   2. 动态文案：直接 `t('key', 参数…)`，占位符写 `{0}` `{1}`。
 *   3. 带参数但参数本身也要翻译：`t('key', t('another.key'))`。
 *
 * 缺键时返回键名本身，界面上会直接显示 `mod.hudX.label` 这种东西——比静默显示空白更容易发现。
 */

const state = {
  code: 'zh-CN',
  requested: 'auto',
  auto: true,
  detected: '',
  defaultLocale: 'zh-CN',
  locales: [],
  dict: {}
};

/** @param {string} [code] when omitted, the main process decides per settings (may be auto) · 省略时由主进程按设置决定（可能是 auto） */
export async function initI18n(code) {
  const pack = await window.bridge.loadLocale(code);
  state.code = pack.code;
  state.requested = pack.requested || pack.code;
  state.auto = pack.auto === true;
  state.detected = pack.detected || '';
  state.defaultLocale = pack.defaultLocale;
  state.locales = pack.locales || [];
  state.dict = pack.dict || {};
  document.documentElement.lang = pack.code;
  return state;
}

/**
 * The locale actually in effect.
 *
 * 实际生效的语言。
 */
export function locale() {
  return state.code;
}

/**
 * The raw value from settings: may be auto.
 *
 * 设置里的原值：可能是 auto。
 */
export function requestedLocale() {
  return state.requested;
}

/**
 * The auto-detected system locale tag, e.g. zh-CN.
 *
 * 自动检测到的系统区域标签，例如 zh-CN。
 */
export function detectedLocale() {
  return state.detected;
}

export function locales() {
  return state.locales;
}

export function t(key, ...args) {
  const text = typeof state.dict[key] === 'string' ? state.dict[key] : key;
  if (!args.length) {
    return text;
  }
  let out = text;
  for (let i = 0; i < args.length; i += 1) {
    out = out.split('{' + i + '}').join(String(args[i]));
  }
  return out;
}

/**
 * Resolve a descriptor-supplied string into the language in effect.
 *
 * <p>A third-party plugin ships its own labels; it cannot add keys to this launcher's pack. So a
 * descriptor may write either a plain string (one language, the plugin author's choice) or an
 * object keyed by locale. Resolution order: exact tag, primary subtag (`zh-CN` ↔ `zh`), the pack's
 * default locale, then the first value — never `[object Object]`, which is what a raw object would
 * paint.
 *
 * 把描述符提供的字符串解析成当前生效的语言。
 *
 * <p>第三方插件自带文案；它没法往启动器的语言包里加键。所以描述符既可以写纯字符串（一种语言，
 * 插件作者自己选），也可以写按语言键控的对象。解析顺序：完全匹配、主语言子标签（`zh-CN` ↔ `zh`）、
 * 语言包的默认语言、最后一个值——绝不会画成 `[object Object]`，那是原样塞进去的结果。
 *
 * @param {unknown} value
 * @returns {string}
 */
function pickLocalised(value) {
  if (typeof value === 'string') {
    return value;
  }
  if (!value || typeof value !== 'object') {
    return '';
  }
  const entries = Object.entries(value)
    .filter(([, text]) => typeof text === 'string' && text.trim() !== '');
  if (entries.length === 0) {
    return '';
  }
  const wanted = String(state.code || '').toLowerCase();
  const short = wanted.split('-')[0];
  for (const [tag, text] of entries) {
    if (tag.toLowerCase() === wanted) {
      return text;
    }
  }
  for (const [tag, text] of entries) {
    if (tag.toLowerCase().split('-')[0] === short) {
      return text;
    }
  }
  for (const [tag, text] of entries) {
    if (tag.toLowerCase() === String(state.defaultLocale || '').toLowerCase()) {
      return text;
    }
  }
  return entries[0][1];
}

/**
 * For field tables: `labelKey` + optional `labelArg` (e.g. the colour slot name).
 *
 * <p>A descriptor-declared field has no key — its text is right there in `label` / `hint`, possibly
 * as a locale map. Both forms are handled, which is what lets a third-party plugin render its own
 * controls without touching the language pack.
 *
 * 供字段表使用：`labelKey` + 可选 `labelArg`（比如颜色槽的名字）。
 *
 * <p>描述符声明的字段没有键——它的文案就在 `label` / `hint` 里，可能还是个语言映射。两种形式都
 * 处理，正是这一点让第三方插件不用碰语言包就能渲染自己的控件。
 */
export function fieldText(field, kind) {
  const key = kind === 'hint' ? field.hintKey : field.labelKey;
  if (!key) {
    const text = pickLocalised(kind === 'hint' ? field.hint : field.label);
    if (text) {
      return text;
    }
    return kind === 'hint' ? '' : String(field.key);
  }
  const arg = kind === 'hint' ? field.hintArg : field.labelArg;
  return arg === undefined ? t(key) : t(key, kind === 'hint' ? arg : t(arg));
}

/**
 * Resolve any descriptor string — a plain string or a locale map — into the language in effect.
 *
 * <p>Exported for the two places that are not a label or a hint: a text field's placeholder and
 * anything else a plugin might put a locale map into. Without it those render as `[object Object]`,
 * which is what a naive `input.placeholder = field.placeholder` does to a map.
 *
 * 把任意描述符字符串——纯字符串或语言映射——解析成当前生效的语言。
 *
 * <p>导出是为了两处不属于 label / hint 的地方：文本框的 placeholder，以及插件可能塞语言映射的
 * 其他位置。没有它，那些地方会渲染成 `[object Object]`——`input.placeholder = field.placeholder`
 * 这种朴素写法对映射就是这么个结果。
 */
export function localised(value) {
  return pickLocalised(value);
}

export function optionText(option) {
  if (!option) {
    return '';
  }
  if (option.labelKey) {
    return t(option.labelKey);
  }
  return pickLocalised(option.label) || String(option.value);
}

/**
 * Spread `data-i18n*` attributes onto the DOM.
 *
 * 把 `data-i18n*` 属性铺到 DOM 上。
 * @param {ParentNode} [root] defaults to the whole document; after a partial repaint you can also refresh just one subtree · 默认整个文档；局部重画后也可以只刷一个子树
 */
export function applyStatic(root) {
  const scope = root || document;

  scope.querySelectorAll('[data-i18n]').forEach((node) => {
    node.textContent = t(node.dataset.i18n);
  });
  scope.querySelectorAll('[data-i18n-title]').forEach((node) => {
    node.title = t(node.dataset.i18nTitle);
  });
  scope.querySelectorAll('[data-i18n-placeholder]').forEach((node) => {
    node.placeholder = t(node.dataset.i18nPlaceholder);
  });
  scope.querySelectorAll('[data-i18n-aria]').forEach((node) => {
    node.setAttribute('aria-label', t(node.dataset.i18nAria));
  });
  if (scope === document) {
    document.title = t('app.title');
  }
}
