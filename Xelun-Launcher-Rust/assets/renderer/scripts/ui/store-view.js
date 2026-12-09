/**
 * Plugin store (presentation layer).
 *
 * <p>One surface: the second-level page the "插件商店" button opens. It draws whatever the loader
 * last produced — a list, a spinner line, or the reason there is nothing to list. Keeping the four
 * states in one function is deliberate: the store's whole job is to say "here is what is published",
 * and a page that has to be pieced together from three different renderers is how a store ends up
 * with an empty-looking screen that is actually a network error.
 *
 * 插件商店（表现层）。
 *
 * <p>一块表面：插件页上「插件商店」按钮打开的那个二级页面。它只画加载器最后给出的东西——一份列表、
 * 一行等待、或者"没有东西可列"的理由。四种状态放在同一个函数里是有意的：商店的全部职责就是回答
 * "发布了什么"，而一个要靠三个渲染分支拼起来的页面，正是"看起来空的商店其实是一次网络错误"的成因。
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
 * The heading + one line of explanation used by every non-list state.
 *
 * <p>A store that cannot be read must not look like a store with nothing in it: the first is fixed by
 * checking the network or the file, the second by waiting for somebody to publish. Two sentences, and
 * the difference is the whole diagnosis.
 *
 * 每一种非列表状态共用的标题行加一句说明。
 *
 * <p>读不了的商店不能长得像一个空商店：前者靠查网络或改文件解决，后者靠等人发布。两句话，而这个
 * 区别就是全部诊断。
 */
function stateBlock(title, detail, mono) {
  const block = el('div', 'store__state');
  block.append(el('p', 'store__stateTitle', title));
  if (detail) {
    block.append(el('p', 'store__stateDetail', detail));
  }
  if (mono) {
    const pre = el('pre', 'store__sample', mono);
    block.append(pre);
  }
  return block;
}

/**
 * One catalogue entry.
 *
 * <p>The card carries exactly what a person needs before pressing install: what it is called, what it
 * does, and one button. Version and author ride on the title line in small type — they answer "am I
 * getting the new one" without taking a row of their own.
 *
 * 一条目录项。
 *
 * <p>卡片只放按下安装之前真正需要的东西：叫什么、做什么、一个按钮。版本与作者用小字跟在标题行上——
 * 它们回答的是"我拿到的是新的那个吗"，不值得各占一行。
 */
function storeCard(item, model, onInstall) {
  const card = el('article', 'scard');
  card.dataset.id = item.id;

  const head = el('div', 'scard__head');
  const title = el('div', 'scard__title');
  title.append(el('h3', 'scard__name', item.name));
  if (item.version) {
    title.append(el('span', 'scard__version', 'v' + item.version));
  }
  head.append(title);
  card.append(head);

  if (item.description) {
    card.append(el('p', 'scard__desc', item.description));
  }

  const foot = el('div', 'scard__foot');
  const meta = el('div', 'scard__meta');
  if (item.author) {
    meta.append(el('span', '', item.author));
  }
  foot.append(meta);

  const install = el('button', 'ghost ghost--tiny scard__install');
  install.type = 'button';
  const installed = model.installed.has(item.id);
  const busy = model.installingId === item.id;
  if (installed) {
    install.textContent = t('store.installedShort');
    install.disabled = true;
  } else if (!item.url) {
    // A row without a download link is still worth showing — it tells people the plugin exists — but
    // the button has to say why nothing happens instead of looking broken.
    // 没有下载地址的条目仍然值得显示（它告诉人们这个插件存在），但按钮得说明为什么按了没反应，
    // 而不是看起来坏了。
    install.textContent = t('store.noLink');
    install.disabled = true;
  } else {
    install.textContent = busy ? t('store.installing') : t('store.install');
    install.disabled = busy || model.installingId !== '';
    if (busy) {
      install.classList.add('is-busy');
    }
    install.addEventListener('click', () => onInstall(item));
  }
  foot.append(install);
  card.append(foot);
  return card;
}

/**
 * Draw the whole page body into `host`.
 *
 * @param {HTMLElement} host
 * @param {{status:string, items:object[], error:string, detail:string, sample:string,
 *          installingId:string, installed:Set<string>}} model
 * @param {{onInstall:(item:object)=>void, onRetry:()=>void}} handlers
 */
export function renderStore(host, model, handlers) {
  host.replaceChildren();

  if (model.status === 'loading') {
    const block = stateBlock(t('store.loading'));
    block.classList.add('is-loading');
    host.append(block);
    return;
  }

  if (model.status === 'error') {
    const block = stateBlock(model.error, model.detail, model.sample);
    const retry = el('button', 'ghost ghost--tiny', t('store.retry'));
    retry.type = 'button';
    retry.addEventListener('click', handlers.onRetry);
    block.append(retry);
    host.append(block);
    return;
  }

  if (!model.items.length) {
    host.append(stateBlock(t('store.empty'), t('store.emptyHint')));
    return;
  }

  const grid = el('div', 'store__grid');
  for (const item of model.items) {
    grid.append(storeCard(item, model, handlers.onInstall));
  }
  host.append(grid);
}
