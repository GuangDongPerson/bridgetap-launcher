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

import { t, localised } from '../i18n.js';
import { compareVersions, isNewer } from './plugin-version.js';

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
 * What the version slot says right now.
 *
 * <p>Three states, and they must not look alike: still asking, answered, and could not answer. The
 * last one keeps the card — the plugin exists and can still be installed, it just could not be asked
 * — and carries the reason in `title`, where it is available for a diagnostic and invisible to
 * someone who only wants to install something.
 *
 * 版本位此刻写什么。
 *
 * <p>三种状态，而且不能长成一个样：还在问、问到了、问不到。最后一种保留卡片——插件是存在的、也仍然
 * 可以安装，只是问不到——并把原因放进 `title`：需要诊断的人看得到，只想装东西的人看不到。
 */
function versionSlot(item, model) {
  if (!item.url) {
    return null;
  }
  const answer = model.versions instanceof Map ? model.versions.get(item.url) : null;
  if (!answer) {
    return { text: t('store.versionPending'), title: '' };
  }
  if (answer.version) {
    // Tags are written both ways (`v1.1.2`, `1.1.2`); the card adds the `v`, so it must not double it.
    // 标签两种写法都有（`v1.1.2`、`1.1.2`）；`v` 由卡片加，所以不能加成两个。
    const tag = String(answer.version);
    return { text: /^v/i.test(tag) ? tag : 'v' + tag, title: '' };
  }
  return { text: t('store.versionUnknown'), title: answer.error || '' };
}

/**
 * The download bar that takes the place of the author line and the button.
 *
 * <p>Rendered only for the card that is actually downloading, and absolutely positioned over the
 * foot, so the two layers occupy the same box and the card keeps its height through the swap. The
 * numbers come in pre-formatted: this file knows how to lay them out, not how large a megabyte is.
 *
 * 顶替作者行与按钮的那根下载条。
 *
 * <p>只给真正在下载的那张卡片渲染，并且绝对定位盖在那一行上，于是两层占同一个盒子，卡片在互换过程中
 * 高度不变。数字是格式化好送进来的：这个文件知道怎么摆它们，不知道一兆有多大。
 */
function progressBlock(item, model) {
  const progress = model.progress;
  if (!progress || progress.id !== item.id) {
    return null;
  }
  const box = el('div', 'scard__progress' + (progress.phase === 'done' ? ' is-done' : ''));
  const bar = el('div', 'scard__bar' + (progress.known ? '' : ' is-unknown'));
  bar.append(el('i'));
  const row = el('div', 'scard__progressRow');
  // Percentage on the left, the two byte counts on the right: three columns with the middle one empty
  // reads as a hole, and the speed is empty most of the time on a small file.
  // 百分比在左，两个字节数在右：三列而中间那个常年为空，看起来是个洞，小文件上速度多半是空的。
  const right = el('span', 'scard__progressRight');
  right.append(
    el('span', 'scard__size', progress.size || ''),
    el('span', 'scard__speed', progress.speed || '')
  );
  row.append(el('span', 'scard__pct', progress.percent || ''), right);
  box.append(bar, row);
  return box;
}

/**
 * One catalogue entry.
 *
 * <p>The card carries exactly what a person needs before pressing install: what it is called, what it
 * does, and one button. Version and author ride on the title line in small type — they answer "am I
 * getting the new one" without taking a row of their own.
 *
 * <p>The description arrives as a locale map and is resolved per paint, so switching the launcher's
 * language re-renders the whole store in the other language without fetching anything again.
 *
 * 一条目录项。
 *
 * <p>卡片只放按下安装之前真正需要的东西：叫什么、做什么、一个按钮。版本与作者用小字跟在标题行上——
 * 它们回答的是"我拿到的是新的那个吗"，不值得各占一行。
 *
 * <p>简介是以语言映射到达的，每次绘制时解析，所以切换启动器语言会把整个商店重画成另一种语言，不用再取
 * 一次数据。
 */
function storeCard(item, model, handlers) {
  const { onInstall, onUpdate, onRemove } = handlers;
  const card = el('article', 'scard');
  card.dataset.id = item.id;

  const head = el('div', 'scard__head');
  const title = el('div', 'scard__title');
  title.append(el('h3', 'scard__name', item.name));
  const version = versionSlot(item, model);
  if (version) {
    const slot = el('span', 'scard__version', version.text);
    if (version.title) {
      slot.title = version.title;
    }
    title.append(slot);
  }
  head.append(title);
  card.append(head);

  const description = localised(item.description);
  if (description) {
    card.append(el('p', 'scard__desc', description));
  }

  const foot = el('div', 'scard__foot');
  const meta = el('div', 'scard__meta');
  if (item.author) {
    meta.append(el('span', '', item.author));
  }
  // "Installed" is asked of the plugin list by entry class — the class the client loads — not by
  // name and not by the id the page happens to use for its own elements. A plugin that was removed a
  // second ago is simply absent from that list, so nothing has to be un-remembered.
  // "已安装"是拿入口类去插件列表里问的——客户端加载的就是那个类，不是名字，也不是页面自己用的那个 id。
  // 一秒前被删掉的插件就是不在那份列表里，于是没有任何东西需要"取消记忆"。
  const local = item.entry && model.installed instanceof Map
    ? model.installed.get(item.entry) || null
    : null;
  const installed = local !== null;

  // Which button this card gets is a question about two versions, not about a flag:
  //
  //   not installed            → install (the original entry point, untouched)
  //   installed, cloud newer   → remove | update
  //   installed, otherwise     → remove
  //
  // "Otherwise" covers equal, older, unknown and unparseable on purpose. An update that cannot be
  // justified by a version this card can actually read is an offer to download something over a
  // working install for no stated reason — the button simply is not there.
  //
  // 这张卡片给哪个按钮，问的是两个版本，不是一面旗子：
  //
  //   未安装           → 安装（原有的入口，不动）
  //   已安装、云端更高  → 删除 | 更新
  //   已安装、其余情况  → 删除
  //
  // "其余情况"有意包含相等、更低、未知、解析不了。一个这张卡片读不出依据的"更新"，等于毫无理由地
  // 覆盖一份能用的安装——所以那个按钮干脆不出现。
  const remote = item.url && model.versions instanceof Map
    ? String((model.versions.get(item.url) || {}).version || '')
    : '';
  const updatable = installed && remote !== '' && local.version !== ''
    && isNewer(remote, local.version);

  if (installed && local.version) {
    // The version slot answers "what is published"; this answers "what is on my machine". With the
    // install button gone (it is a remove button now) the card would otherwise not say it is
    // installed at all.
    // 版本槽回答的是"云端发布的是什么"；这一行回答"我机器上是什么"。安装按钮不在了（现在是删除），
    // 否则卡片根本不会说明它是装着的。
    meta.append(el('span', 'scard__local', t('store.installedVersion', local.version)));
  }
  foot.append(meta);

  // A catalogue entry may declare the launcher it needs. When this build is older, the card says so
  // where the button would be, and there is no button: pressing install would fetch a plugin the
  // client cannot load, and that failure shows up as "this plugin does nothing" rather than "your
  // launcher is too old" — the wrong diagnosis, at the wrong address.
  //
  // An empty requirement is no requirement (every plugin published before this field existed), and so
  // is an unreadable launcher version: a store must not lock itself because it cannot read its own
  // version number.
  //
  // 目录条目可以声明它要求的启动器版本。当前构建更旧时，卡片在按钮该在的位置说明这件事，并且没有按钮：
  // 按下去会取回一个客户端加载不了的插件，而那种失败表现为"这插件没用"而不是"你的启动器太旧"——错误
  // 的诊断，还会找错人。
  //
  // 空的要求等于没有要求（这个字段出现之前发布的插件都是这样），读不出自己的版本同理：商店不该因为
  // 读不到自己的版本号就把自己锁死。
  const required = String(item.minLauncher || '');
  const launcher = String(model.launcherVersion || '');
  const tooOld = required !== '' && launcher !== '' && compareVersions(launcher, required) < 0;

  if (tooOld) {
    foot.append(el('p', 'scard__requires', t('store.needsLauncher', required)));
  } else {
    const actions = el('div', 'scard__actions');
    const busy = model.installingId === item.id;

    if (installed) {
      const remove = el('button', 'ghost ghost--tiny scard__remove');
      remove.type = 'button';
      remove.textContent = t('store.remove');
      // Disabled while any install runs on this page, for the same reason the install button is: the
      // plugin folder is being written to, and a remove in the middle of that leaves neither state.
      // 这一页有安装在进行时禁用，理由与安装按钮相同：插件目录正在被写，中途删掉会两边都不是。
      remove.disabled = busy || model.installingId !== '';
      if (!remove.disabled) {
        remove.addEventListener('click', () => onRemove(item));
      }
      actions.append(remove);

      if (updatable) {
        const update = el('button', 'ghost ghost--tiny scard__update');
        update.type = 'button';
        update.textContent = busy ? t('store.installing') : t('store.update');
        update.disabled = busy || model.installingId !== '';
        if (busy) {
          update.classList.add('is-busy');
        } else {
          update.addEventListener('click', () => onUpdate(item));
        }
        actions.append(update);
      }
    } else if (!item.url) {
      // A row without a usable link is still worth showing — it tells people the plugin exists — but
      // the button has to say why nothing happens instead of looking broken. "No link" and "the link
      // is not a release" are different mistakes on the author's side, so they get different words.
      // 没有可用链接的条目仍然值得显示（它告诉人们这个插件存在），但按钮得说明为什么按了没反应，而不是
      // 看起来坏了。"没写链接"和"链接不是发行版"是作者的两种不同疏忽，所以用两句话。
      const stuck = el('button', 'ghost ghost--tiny scard__install');
      stuck.type = 'button';
      stuck.textContent = item.linkProblem === 'notRelease' ? t('store.badLink') : t('store.noLink');
      stuck.disabled = true;
      actions.append(stuck);
    } else {
      const install = el('button', 'ghost ghost--tiny scard__install');
      install.type = 'button';
      install.textContent = busy ? t('store.installing') : t('store.install');
      install.disabled = busy || model.installingId !== '';
      if (busy) {
        install.classList.add('is-busy');
      } else {
        install.addEventListener('click', () => onInstall(item));
      }
      actions.append(install);
    }
    foot.append(actions);
  }

  // The bar is the foot's *sibling*, laid over it: an ancestor's opacity multiplies down, so a bar
  // nested inside the row that is being hidden would be hidden with it — numbers correct, nothing on
  // screen. Same box, two layers, one decides the height.
  // 进度条是那一行的**兄弟**，盖在它上面：祖先的 opacity 是往下乘的，所以嵌在正在被隐藏的那一行里的
  // 进度条会跟着一起被隐藏——数字全对，屏幕上什么都没有。同一个盒子，两层，其中一层决定高度。
  const slot = el('div', 'scard__slot');
  slot.append(foot);
  const progress = progressBlock(item, model);
  if (progress) {
    slot.append(progress);
  }
  card.append(slot);
  return card;
}

/**
 * Draw the whole page body into `host`.
 *
 * @param {HTMLElement} host
 * @param {{status:string, items:object[], error:string, detail:string, sample:string,
 *          installingId:string, installed:Map<string,object>, launcherVersion:string}} model
 * @param {{onInstall:(item:object)=>void, onUpdate:(item:object)=>void,
 *          onRemove:(item:object)=>void, onRetry:()=>void}} handlers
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
    grid.append(storeCard(item, model, handlers));
  }
  host.append(grid);
}
