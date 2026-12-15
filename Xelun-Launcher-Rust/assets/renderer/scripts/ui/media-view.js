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

/**
 * Multi-select state for the replay page, kept outside the DOM.
 *
 * <p>`renderMedia` is handed a fresh list every time the folder changes and rebuilds every card from
 * scratch, so a selection stored on the nodes would not survive the next refresh. It is pruned against
 * what is actually on screen on every render: a card the user cannot see is a card they cannot mean to
 * delete, so narrowing the search drops whatever it hid.
 *
 * 回放页的多选状态，放在 DOM 之外。
 *
 * <p>目录一变 `renderMedia` 就会收到一份新列表并重建每张卡，挂在节点上的选中状态下一次刷新就没了。
 * 每次渲染都按"屏幕上实际有什么"修剪一遍：看不见的卡片，用户不可能想删，所以搜索一收窄，被筛掉的也就
 * 从选中里退出。
 */
const editState = {
  replay: { on: false, picked: new Set() },
  island: { on: false, picked: new Set() }
};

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

/**
 * The action row, inside a box whose height can be animated.
 *
 * <p>Entering edit mode folds the buttons away instead of just dimming them: the card is the control
 * there, and a row of dead buttons was half the card's height doing nothing but looking broken. The
 * wrapper exists because a flex row's own height is its content's — there is nothing to transition.
 * A grid with `grid-template-rows: 1fr` → `0fr` does animate, and it reaches zero without the markup
 * having to know how tall the row is (which changes with the language and with how many buttons fit
 * on a line).
 *
 * 动作行，外面套一层可以动画高度的盒子。
 *
 * <p>进入编辑模式时按钮是折起来而不是仅仅变暗：那时候卡片本身就是控件，而一行点不动的按钮占着卡片
 * 一半的高度，只显得坏掉了。需要这层包装，是因为 flex 行自身的高度就是内容高度——没有可以过渡的东西。
 * 一个 `grid-template-rows: 1fr` → `0fr` 的 grid 可以动画，而且不必知道那行有多高就能收到 0（高度会随
 * 语言、随一行放得下几个按钮而变）。
 */
function actionRow(tools) {
  const wrap = el('div', 'media__actions');
  wrap.append(tools);
  return wrap;
}

/* ── Reflow · 删除后的补位 ────────────────────────────────────────────────── */

/**
 * How long a card takes to slide into the space a deleted neighbour left behind.
 *
 * Slightly longer than `--dur-base` (220ms): the distance is a whole card, sometimes a whole row,
 * and 220ms for that reads as a snap. Same easing as everything else on the page, so a reflow and an
 * edit-mode collapse still feel like the same hand.
 *
 * 卡片滑进被删掉的邻居腾出的位置要多久。
 *
 * <p>比 `--dur-base`（220ms）略长：那是一整张卡的距离，有时还是一整行，220ms 走完会像"啪"一下。
 * 缓动和这一页其他动画一致，所以补位和编辑模式折叠仍然像同一只手做的。
 */
const REFLOW_MS = 260;
const REFLOW_EASE = 'cubic-bezier(0.22, 0.61, 0.36, 1)';

/** Whether the system asked for less motion. Read per reflow: a user can change it mid-session. */
function prefersReducedMotion() {
  try {
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  } catch (unavailable) {
    return false;
  }
}

/**
 * Where every card is sitting right now, keyed by file.
 *
 * <p>Taken before the page is thrown away. During a reflow that is still running, the rectangles are
 * mid-flight — `getBoundingClientRect()` reports the transformed position — which is exactly what a
 * second deletion needs: the next slide starts from where the cards actually are on screen, not from
 * where they were going to end up. That is what keeps two quick deletions from fighting.
 *
 * 每张卡此刻坐在哪，按文件索引。
 *
 * <p>在页面被扔掉之前取。如果上一次补位还没跑完，这些矩形是飞行途中的位置——`getBoundingClientRect()`
 * 报告的是变换后的位置——而这正是第二次删除需要的：下一次滑动从卡片**屏幕上实际所在**的地方出发，
 * 而不是从它本来要去的地方。两次快速删除因此不会互相打架。
 */
function measureCards(host) {
  const rects = new Map();
  if (!host) {
    return rects;
  }
  for (const card of host.querySelectorAll('.media__card[data-file]')) {
    rects.set(card.dataset.file, card.getBoundingClientRect());
  }
  return rects;
}

/**
 * Slides every card that existed before and still exists now from where it was to where it is.
 *
 * <p>The three cases that must <em>not</em> animate, and why each falls out of the two maps rather
 * than needing a flag:
 *
 * <ul>
 *   <li><b>First paint.</b> Nothing was measured, so there is nothing to compare against.</li>
 *   <li><b>A new card.</b> It has no entry in the "before" map — an import, or the first page of a
 *       search. Sliding it in from nowhere would look like a sorting mistake.</li>
 *   <li><b>The deleted card.</b> It has no entry in the new DOM, so the loop never reaches it. It is
 *       simply gone, which is what the confirmation dialog promised.</li>
 * </ul>
 *
 * <p>The animation is a transform, not a layout change: the card is put back where it was, then
 * released. Nothing reflows during it, so the grid stays put and a slide cannot push its neighbours
 * around — the thing that would make a reflow of six cards look like a wobble.
 *
 * 把「之前就在、现在还在」的每张卡从它原来的位置滑到它现在的位置。
 *
 * <p>三种**绝不能**动画的情况，每一种都由那两张表自然排除，不需要额外的标志：
 *
 * <ul>
 *   <li><b>首次绘制。</b>什么都没量过，没有可比的东西。</li>
 *   <li><b>新出现的卡。</b>它在「之前」那张表里没有条目——一次导入，或者搜索的第一页。让它从虚空滑进来
 *       会像排错了序。</li>
 *   <li><b>被删掉的卡。</b>它在新 DOM 里没有条目，循环根本走不到它。它就是消失了，这正是确认框承诺的。</li>
 * </ul>
 *
 * <p>动画是 transform 而不是布局变化：先把卡片放回原处，再松开。过程中没有任何重排，所以网格不会动，
 * 一次滑动也不会推动邻居——那才会让六张卡的补位看起来像在抖。
 */
function playReflow(host, before) {
  if (!host || !before.size || prefersReducedMotion()) {
    return;
  }
  const moved = [];
  for (const card of host.querySelectorAll('.media__card[data-file]')) {
    const was = before.get(card.dataset.file);
    if (!was) {
      continue;
    }
    const now = card.getBoundingClientRect();
    const dx = was.left - now.left;
    const dy = was.top - now.top;
    // Under a pixel is a rounding artefact, not a move; animating it would light up every card.
    // 不到一个像素是取整误差而不是位移；为它起动画会让每张卡都亮一下。
    if (Math.abs(dx) < 1 && Math.abs(dy) < 1) {
      continue;
    }
    card.style.transition = 'none';
    card.style.transform = 'translate(' + dx + 'px, ' + dy + 'px)';
    moved.push(card);
  }
  if (!moved.length) {
    return;
  }
  // One forced layout for the whole batch, not one per card: the write must land before the release,
  // or the browser coalesces both into the same style recalc and the card never appears at its old
  // position — the classic FLIP failure that looks like "no animation at all".
  // 整批只强制一次布局，不是每张卡一次：写入必须赶在松开之前落地，否则浏览器会把两次样式修改合并成
  // 同一次计算，卡片从没出现在旧位置上——FLIP 最经典的失败，表现就是"完全没有动画"。
  void host.offsetHeight;
  for (const card of moved) {
    card.style.transition = 'transform ' + REFLOW_MS + 'ms ' + REFLOW_EASE;
    card.style.transform = '';
  }
  // Clear the inline transition afterwards, so the card goes back to the stylesheet's own transition
  // for hover and for the edit-mode collapse. Without this the 260ms transform transition would also
  // apply to the next reflow's setup frame.
  // 跑完把内联 transition 清掉，让卡片回到样式表自己的过渡（hover、编辑模式折叠）。不清的话，
  // 那条 260ms 的 transform 过渡也会套到下一次补位的准备帧上。
  window.setTimeout(() => {
    for (const card of moved) {
      if (card.isConnected) {
        card.style.transition = '';
        card.style.transform = '';
      }
    }
  }, REFLOW_MS + 40);
}

/**
 * The keep/star toggle and the multi-select box, in one slot.
 *
 * <p>Both are always in the DOM and cross-fade: the star stays in flow and defines the box, the check
 * is centred on top of it. Swapping one for the other would resize the head — and with it every card
 * in the row — on every entry into edit mode.
 *
 * 保留星标与多选框，共用一个位置。
 *
 * <p>两个永远都在 DOM 里，只做交叉淡入淡出：星标在流里、决定盒子尺寸，选择框叠在它正中。用一个替换
 * 另一个会让标题行改尺寸——连带整排卡片——每进一次编辑模式都跳一次。
 */
function markSlot(item, handlers, ctx) {
  const mark = el('div', 'media__mark');

  const star = button(item.protected ? '★' : '☆', 'media__star' + (item.protected ? ' is-on' : ''),
    () => handlers.protect(item, !item.protected), t(item.protected ? 'media.unprotect' : 'media.protect'));

  // Decorative: the card is the hit target. A span that ate the click would toggle twice — once for
  // itself and once more when the event bubbles to the card.
  // 装饰性的：命中目标是卡片本身。会吃掉点击的 span 会让每次翻转两次——一次它自己，一次冒泡到卡片。
  const check = el('span', 'media__check');
  check.setAttribute('aria-hidden', 'true');
  check.setAttribute('aria-checked', ctx.picked.has(item.file) ? 'true' : 'false');

  mark.append(star, check);
  return mark;
}

function replayCard(item, game, handlers, ctx) {
  const card = el('article', 'pcard media__card');
  // The file is the card's identity across a rebuild. `renderMedia` throws the whole page away and
  // builds it again, so the only thing that can tell "this is the same card, moved" from "this is a
  // different card" is the file name — and that comparison is what the reflow animation is made of.
  // 文件名是卡片跨重建的身份。`renderMedia` 会把整页扔掉重建，所以能区分「同一张卡换了位置」和
  // 「另一张卡」的只有文件名——而补位动画正是由这个比较构成的。
  card.dataset.file = item.file;
  const ok = String(item.status).toUpperCase() === 'SUCCESS';

  const head = el('div', 'pcard__head');
  const title = el('div', 'pcard__title');
  const name = editableName(item, (value) => handlers.rename(item, value));
  title.append(name.node);
  head.append(title);
  head.append(markSlot(item, handlers, ctx));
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
  card.append(actionRow(tools));

  if (ctx.picked.has(item.file)) {
    card.dataset.picked = '1';
  }

  // In edit mode the whole card is the checkbox and the action row has folded away to nothing, so
  // nothing inside the card competes for the click. The guard is kept for the input and select, which
  // can still be reached by keyboard while the row is animating out.
  // 编辑模式下整张卡片就是选择框，动作行已经折成 0 高度，卡片内部没有东西跟点击抢。这道判断留给
  // 输入框和下拉——那行正在收起来的时候，键盘仍然够得到它们。
  card.addEventListener('click', (event) => {
    if (!ctx.edit.on) {
      return;
    }
    if (event.target.closest('input, select, a')) {
      return;
    }
    ctx.toggle(item, card);
  });
  card.addEventListener('dblclick', () => {
    if (!ctx.edit.on && live) {
      handlers.request('play ' + item.file);
    }
  });
  return card;
}

function islandCard(item, game, handlers) {
  const card = el('article', 'pcard media__card');
  // Same identity as a replay card: the island page has no edit mode, but it shares this component
  // and a rebuild there should reflow the same way.
  // 与回放卡同一个身份：岛屿页没有编辑模式，但它共用这个组件，那边的重建也应该同样补位。
  card.dataset.file = item.file;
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
  // `.select` as well as `.media__select`: the glass picker (base-select + `::picker(select)` plus
  // the 190 ms open/close) lives on `.select`, and a bare `<select>` would fall back to the system
  // list — a grey square-cornered box in the middle of a glass page.
  // 除 `.media__select` 之外还带 `.select`：玻璃下拉（base-select + `::picker(select)`，以及那 190ms
  // 展开/收起）挂在 `.select` 上，光一个 `<select>` 会退回系统列表——玻璃页面中间突然一块灰底直角。
  const rotation = el('select', 'select media__select');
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
  card.append(actionRow(tools));
  return card;
}

/* ── Marquee selection · 框选 ─────────────────────────────── */

/**
 * How far the pointer has to travel before a press counts as a drag.
 *
 * <p>Two numbers, because the two starting points mean different things. On empty grid the only thing
 * a drag can mean is a box, so it starts almost immediately. On a card the press is already a click
 * waiting to happen — in edit mode the card *is* the checkbox — so the box waits longer before taking
 * the gesture away from it. That difference is the whole point: without it, every slightly-shaky
 * click on a card would start selecting everything around it.
 *
 * 按下之后走多远才算拖动。
 *
 * <p>两个数字，因为两种起点的含义不同。在网格空白处，拖动只可能意味着画框，所以几乎立刻开始。在卡片上，
 * 这次按下本来就是一次待发生的点击——编辑模式下卡片本身就是勾选框——所以框要多等一会儿才把这次手势抢过去。
 * 这个差值就是全部意义所在：没有它的话，每一次点击卡片时手稍微抖一下，都会开始框选周围的一切。
 */
const MARQUEE_SLOP_BLANK = 4;
const MARQUEE_SLOP_CARD = 10;

/** How close to an edge the pointer has to be for the list to scroll itself, and how far per frame. */
/** 指针离边缘多近时列表自己滚，以及每帧滚多远。 */
const MARQUEE_EDGE = 56;

/**
 * Drag a rectangle across the grid: every card it touches toggles, once per card per drag.
 *
 * <p>"Once per card" is what makes a box an eraser as well as a brush: dragging over a selected card
 * un-selects it and does not flip back when the pointer wanders back over it. The set of cards this
 * drag has already touched is the whole state of that rule.
 *
 * <p>The box is fixed in the viewport, not drawn in the grid's own coordinates. The grid may be
 * scrolling itself while the pointer sits near an edge, and a box anchored to the content would slide
 * away from the cursor at exactly the moment the user is holding it against an edge.
 *
 * 在网格上拖一个矩形：它碰到的每张卡片切换一次，同一张卡在一次拖动里只切一次。
 *
 * <p>"一次只切一次"是让框既能选中也能取消的关键：拖过一张已选卡片会取消它，指针再晃回来也不会翻回去。
 * 这次拖动碰过哪些卡，就是这条规则的全部状态。
 *
 * <p>框固定在视口里，不画在网格自己的坐标里。指针停在边缘时网格可能在自动滚，锚在内容上的框会在用户正
 * 顶着边缘的那一刻从光标下滑走。
 *
 * @param {HTMLElement} grid
 * @param {{edit:{on:boolean}, toggle:(item:object, card:HTMLElement)=>void}} ctx
 */
function installMarquee(grid, ctx) {
  let drag = null;
  // When the last box closed. The click that follows a drag is the tail of that gesture; this is how
  // the capture-phase listener below tells it apart from a fresh click.
  // 上一个框是什么时候收的。拖动之后那个 click 是那次手势的尾巴；捕获阶段那个监听靠它把两者分开。
  let endedAt = 0;

  const scroller = () => grid.closest('.view');

  function rectOf(x, y) {
    return {
      left: Math.min(drag.x0, x),
      top: Math.min(drag.y0, y),
      right: Math.max(drag.x0, x),
      bottom: Math.max(drag.y0, y)
    };
  }

  function paint(rect) {
    const box = drag.box;
    box.style.left = rect.left + 'px';
    box.style.top = rect.top + 'px';
    box.style.width = Math.max(0, rect.right - rect.left) + 'px';
    box.style.height = Math.max(0, rect.bottom - rect.top) + 'px';
  }

  /** Toggle every card the rectangle overlaps that this drag has not touched yet. */
  /** 把矩形覆盖到、且这次拖动还没碰过的卡片全部切换一次。 */
  function collect(rect) {
    for (const card of grid.querySelectorAll('.media__card')) {
      const box = card.getBoundingClientRect();
      const hit = rect.left < box.right && rect.right > box.left
        && rect.top < box.bottom && rect.bottom > box.top;
      if (!hit) {
        continue;
      }
      const file = card.dataset.file;
      if (!file || drag.touched.has(file)) {
        continue;
      }
      drag.touched.add(file);
      ctx.toggle({ file }, card);
    }
  }

  /**
   * Scroll while the pointer is held near an edge, and re-collect after every step.
   *
   * <p>A frame loop rather than a scroll event: holding still against the edge has to keep scrolling,
   * and nothing is firing. Re-collecting is the part that is easy to forget — the box did not move,
   * the cards did, so what it covers changed without a single pointer event.
   *
   * 指针停在边缘时持续滚动，每滚一步重新判定一次。
   *
   * <p>用帧循环而不是滚动事件：顶着边缘不动时必须一直滚，而这时什么都没有触发。重新判定是最容易忘的
   * 那一半——框没动、卡片动了，于是它盖住的东西变了，却没有一个指针事件。
   */
  function tick() {
    if (!drag || !drag.live) {
      return;
    }
    const area = scroller();
    if (area) {
      const box = area.getBoundingClientRect();
      let step = 0;
      if (drag.y < box.top + MARQUEE_EDGE) {
        step = -Math.ceil((box.top + MARQUEE_EDGE - drag.y) / 4);
      } else if (drag.y > box.bottom - MARQUEE_EDGE) {
        step = Math.ceil((drag.y - (box.bottom - MARQUEE_EDGE)) / 4);
      }
      if (step) {
        const before = area.scrollTop;
        area.scrollTop = before + step;
        if (area.scrollTop !== before) {
          collect(rectOf(drag.x, drag.y));
        }
      }
    }
    drag.raf = requestAnimationFrame(tick);
  }

  function stop() {
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp, true);
    window.removeEventListener('pointercancel', onUp, true);
    if (!drag) {
      return;
    }
    if (drag.raf) {
      cancelAnimationFrame(drag.raf);
    }
    if (drag.box) {
      drag.box.remove();
      endedAt = performance.now();
    }
    drag = null;
  }

  function onMove(event) {
    if (!drag) {
      return;
    }
    // The page was rebuilt under the drag (a refresh arrived mid-gesture). There is nothing left to
    // select, so the drag ends here rather than writing into detached cards.
    // 拖动中途页面被重建了（刷新正好落在这时候）。已经没有可选的卡片，于是这次拖动到此为止，而不是
    // 往已经摘下来的卡片里写。
    if (!grid.isConnected) {
      stop();
      return;
    }
    drag.x = event.clientX;
    drag.y = event.clientY;
    if (!drag.live) {
      const slop = drag.fromCard ? MARQUEE_SLOP_CARD : MARQUEE_SLOP_BLANK;
      if (Math.hypot(event.clientX - drag.x0, event.clientY - drag.y0) < slop) {
        return;
      }
      drag.live = true;
      drag.box = el('div', 'media__marquee');
      document.body.append(drag.box);
      drag.raf = requestAnimationFrame(tick);
    }
    // The drag is a selection gesture now; the browser's own text selection would fight it for the
    // same pixels and leave a smear of highlighted card titles behind the box.
    // 这次拖动现在是一次选择手势；浏览器自带的文本选择会为同样的像素跟它抢，还会在框后面留下一道被选中的
    // 卡片标题。
    event.preventDefault();
    const rect = rectOf(event.clientX, event.clientY);
    paint(rect);
    collect(rect);
  }

  function onUp() {
    stop();
  }

  grid.addEventListener('pointerdown', (event) => {
    if (!ctx.edit.on || event.button !== 0) {
      return;
    }
    // Modified drags belong to whatever else wants them; a future ctrl-click or a text selection
    // should not turn into a box.
    // 带修饰键的拖动留给别的用途：将来的 ctrl 点击或一次文本选择不该变成画框。
    if (event.ctrlKey || event.metaKey || event.shiftKey) {
      return;
    }
    // Anything with a press behaviour of its own keeps it: the rename box, the island rotation
    // picker, a link, the star.
    // 自带按下行为的东西保留它自己的：改名输入框、岛屿旋转下拉、链接、星标。
    if (event.target.closest('input, select, textarea, a, .media__star')) {
      return;
    }
    drag = {
      fromCard: !!event.target.closest('.media__card'),
      x0: event.clientX,
      y0: event.clientY,
      x: event.clientX,
      y: event.clientY,
      live: false,
      box: null,
      raf: 0,
      touched: new Set()
    };
    window.addEventListener('pointermove', onMove);
    // Capture on the way down: the release has to end the drag even when it happens over a card that
    // would otherwise swallow it.
    // 释放走捕获：松手落在某张会吃掉事件的卡片上时，这次拖动仍然要在这里结束。
    window.addEventListener('pointerup', onUp, true);
    window.addEventListener('pointercancel', onUp, true);
  });

  // Capture phase, so the click never reaches the card that would toggle it a second time. The window
  // is short — a click is dispatched within a millisecond of the release it belongs to — and stopping
  // anything older would swallow the user's next real click.
  // 捕获阶段，于是这个 click 到不了那张会把它再翻一次的卡片。时间窗很短——click 在它所属的那次释放后
  // 一毫秒内就派发——而更久之后还拦截，会吞掉用户下一次真正的点击。
  grid.addEventListener('click', (event) => {
    if (performance.now() - endedAt > 60) {
      return;
    }
    event.stopPropagation();
    event.preventDefault();
  }, true);
}

/**
 * @param {HTMLElement} host
 * @param {'replay'|'island'} kind
 * @param {{installed:boolean, items:Array<object>}} data
 * @param {{running:boolean, inWorld:boolean}} game
 * @param {object} handlers request(command), rename(item,name), protect(item,on), remove(item),
 *   reveal(item?), webViewer(item), importFile(), filter (current search text), onFilter(text),
 *   protectMany(items,on), removeMany(items)
 */
export function renderMedia(host, kind, data, game, handlers) {
  const edit = editState[kind];
  const installed = !!data.installed;
  const query = (handlers.filter || '').trim().toLowerCase();
  const items = installed
    ? (data.items || []).filter((item) => !query
      || item.name.toLowerCase().includes(query)
      || String(item.server || '').toLowerCase().includes(query))
    : [];

  // A selection may only describe cards that are on screen — everything else is a way to delete a file
  // the user cannot see. Pruning here rather than in the toggle also keeps it true after a refresh
  // that removed files behind our back.
  // 选中只允许描述屏幕上的卡片——其余的都会变成"删掉一个看不见的文件"。在这里而不是在点击时修剪，也让
  // 它在一次悄悄删掉了文件的重绘之后依然成立。
  const shown = new Set(items.map((item) => item.file));
  for (const file of Array.from(edit.picked)) {
    if (!shown.has(file)) {
      edit.picked.delete(file);
    }
  }
  if (!items.length) {
    edit.on = false;
    edit.picked.clear();
  }

  // Where every card is, taken before the page is replaced. Empty on the first paint, which is what
  // makes a first paint and a fresh import silent — see playReflow.
  // 每张卡在哪，在页面被替换之前取。首次绘制时是空的，首次绘制和刚导入因此都是静默的——见 playReflow。
  const before = measureCards(host);

  host.replaceChildren();
  const page = el('div', 'plugins media' + (edit.on ? ' is-editing' : ''));

  let grid = null;
  let editBtn = null;
  let barParts = null;

  const pickedItems = () => items.filter((item) => edit.picked.has(item.file));

  /**
   * Fill (or empty) the floating bar, once per render.
   *
   * <p>The bar's visibility is a class on its host, so it survives the contents being rebuilt; the
   * buttons are made once here and then only have their label and disabled state updated, which is
   * what keeps hover from flickering on every card click.
   *
   * 填（或清空）浮动条，每次渲染一次。
   *
   * <p>条本身的显隐是宿主上的一个 class，所以内容重建不影响它的淡入淡出；按钮在这里建一次，之后只更新
   * 文案与禁用态——每次点卡片都重建的话，hover 会跟着闪。
   */
  function syncBar() {
    // Only the replay page owns this bar. The island page renders through the same component, and
    // replacing the bar's nodes from there would leave the replay page's handlers writing into a
    // detached copy - the count then freezes at whatever the island page last wrote. The replay page
    // is only hidden while the island page is shown, never rebuilt, so its nodes have to stay.
    //
    // 只有回放页拥有这条浮动条。孤岛页走的是同一个渲染函数，从那边替换条里的节点，会让回放页的回调
    // 写进一份已经摘下来的副本——计数就冻在孤岛页最后写下的那个数上。孤岛页显示时回放页只是被隐藏、
    // 没有重建，所以它那几个节点必须留着。
    if (kind !== 'replay') {
      return;
    }
    const bar = document.getElementById('mediaBar');
    if (!bar) {
      return;
    }
    if (!barParts) {
      const count = el('span', 'mediabar__count');
      const keep = button('', 'mediabar__keep', () => {
        const picked = pickedItems();
        if (picked.length) {
          handlers.protectMany(picked, !picked.every((item) => item.protected));
        }
      }, t('media.keepHint'));
      const del = button('', 'mediabar__delete ghost--danger', () => {
        const picked = pickedItems();
        if (picked.length) {
          void handlers.removeMany(picked);
        }
      });
      barParts = { count, keep, del };
      bar.replaceChildren(count, keep, del);
    }
    bar.classList.toggle('is-on', kind === 'replay' && edit.on);

    const picked = pickedItems();
    const allKept = picked.length > 0 && picked.every((item) => item.protected);
    barParts.count.textContent = t('media.picked', picked.length);
    barParts.keep.textContent = t(allKept ? 'media.unkeep' : 'media.keep');
    barParts.keep.disabled = !picked.length;
    barParts.del.textContent = t('media.deletePicked');
    barParts.del.disabled = !picked.length;
  }

  /**
   * Enter or leave edit mode. One class on the page drives the stars, the checks, the ring and the bar.
   * 进入或退出编辑模式。页面上一个 class 同时驱动星标、选择框、选中圈和浮动条。
   */
  function applyEdit(on) {
    edit.on = on;
    if (!on) {
      edit.picked.clear();
    }
    page.classList.toggle('is-editing', on);
    if (editBtn) {
      editBtn.classList.toggle('is-on', on);
      editBtn.setAttribute('aria-pressed', on ? 'true' : 'false');
    }
    if (grid) {
      for (const card of grid.querySelectorAll('.media__card')) {
        card.dataset.picked = '0';
        const check = card.querySelector('.media__check');
        if (check) {
          check.setAttribute('aria-checked', 'false');
        }
      }
    }
    syncBar();
  }

  const ctx = {
    edit,
    picked: edit.picked,
    toggle(item, card) {
      if (edit.picked.has(item.file)) {
        edit.picked.delete(item.file);
      } else {
        edit.picked.add(item.file);
      }
      const on = edit.picked.has(item.file);
      card.dataset.picked = on ? '1' : '0';
      const check = card.querySelector('.media__check');
      if (check) {
        check.setAttribute('aria-checked', on ? 'true' : 'false');
      }
      syncBar();
    }
  };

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
  // Only where there are cards to select: on a missing plugin or an empty folder this toggle would
  // open a mode with nothing in it and a bar whose two actions are both dead.
  // 只在有卡可选的地方出现：插件没装或目录空着时，这个开关打开的是一个空模式，条上两个动作都是死的。
  if (kind === 'replay' && items.length) {
    editBtn = button(t('media.edit'), 'media__edit', () => applyEdit(!edit.on), t('media.editHint'));
    editBtn.setAttribute('aria-pressed', edit.on ? 'true' : 'false');
    if (edit.on) {
      editBtn.classList.add('is-on');
    }
    actions.append(editBtn);
  }
  bar.append(actions);
  page.append(bar);

  if (!installed) {
    page.append(emptyBox(t('media.missing.title'), t('media.missing.desc')));
  } else if (!items.length) {
    page.append(kind === 'replay'
      ? emptyBox(t(query ? 'media.noMatch' : 'media.replays.empty'), query ? '' : t('media.replays.emptyDesc'))
      : emptyBox(t('media.islands.empty'), t('media.islands.emptyDesc')));
  } else {
    grid = el('div', 'plugins__grid media__grid');
    for (const item of items) {
      grid.append(kind === 'replay' ? replayCard(item, game, handlers, ctx) : islandCard(item, game, handlers));
    }
    page.append(grid);
    installMarquee(grid, ctx);
    if (!live) {
      page.append(el('p', 'plugins__hint media__foot', t('media.needGame')));
    }
  }

  host.append(page);
  playReflow(host, before);
  syncBar();
}

function emptyBox(title, desc) {
  const box = el('div', 'plugins__empty');
  box.append(el('p', 'plugins__emptyTitle', title));
  if (desc) {
    box.append(el('p', 'plugins__emptyHint', desc));
  }
  return box;
}
