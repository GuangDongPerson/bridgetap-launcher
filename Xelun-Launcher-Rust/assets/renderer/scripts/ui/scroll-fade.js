/**
 * Bottom fade for the card lists: decide whether there is still something below.
 *
 * <p>The mask itself is CSS (`--scrollfade` in `layout.css`). What CSS cannot know is whether the
 * list actually overflows: a page short enough to fit would keep a faded bottom edge over its last
 * card, and a list scrolled to its end would keep it over the last row. This module reads the scroll
 * offset and stamps `.is-at-bottom` when there is nothing left to reveal — the class ramps the band
 * to zero, so the last row comes back to full contrast.
 *
 * <p>Three sources feed it, because the answer changes for three different reasons: scrolling, the
 * viewport resizing (or the view being shown), and the content being rebuilt (`renderMedia` replaces
 * the whole grid on every refresh).
 *
 * 卡片列表的底部淡出：判断下面还有没有东西。
 *
 * <p>遮罩本身在 CSS 里（`layout.css` 的 `--scrollfade`）。CSS 不知道的是列表到底有没有超出：一页装得
 * 下的内容会一直挂着一条淡掉的下缘，已经滚到底的列表也会把最后一行淡掉。这个模块读滚动位置和内容高度，
 * 在没东西可露出来时挂上 `.is-at-bottom`——这个 class 把那条渐变带收到零，最后一行回到全对比。
 *
 * <p>三个来源喂它，因为答案会因为三件不同的事改变：滚动、视口变化（或这一页刚被显示）、内容重建
 * （`renderMedia` 每次刷新都换掉整个网格）。
 */

// Sub-pixel slack: Chromium's scroll offsets are fractional under a non-100% zoom or a fractional
// layout, and `scrollHeight - scrollTop - clientHeight` lands on 0.5 rather than 0 at the end.
// 亚像素余量：非 100% 缩放或小数布局下，Chromium 的滚动位置是小数，滚到底时这个差值是 0.5 而不是 0。
const REACHED = 1.5;

// Hysteresis. Without it, a wheel nudge of one pixel at the end toggles the class back and forth and
// the last row flickers between full contrast and the tail of the ramp.
// 迟滞。没有它，在末尾上下挪一个像素就会来回切 class，最后一行在全对比和渐变尾巴之间闪。
const LEFT = 12;

export function startScrollFade(root = document) {
  const views = Array.from(root.querySelectorAll('.view--scrollfade'));
  if (!views.length) {
    return;
  }

  const pending = new Set();
  let frame = 0;

  const sync = (view) => {
    const rest = view.scrollHeight - view.scrollTop - view.clientHeight;
    const limit = view.classList.contains('is-at-bottom') ? LEFT : REACHED;
    const atBottom = rest <= limit;
    if (view.classList.contains('is-at-bottom') !== atBottom) {
      view.classList.toggle('is-at-bottom', atBottom);
    }
  };

  const flush = () => {
    frame = 0;
    const batch = Array.from(pending);
    pending.clear();
    for (const view of batch) {
      sync(view);
    }
  };

  // One frame per burst: a wheel can fire a dozen scroll events inside one frame, and each sync
  // reads scrollHeight, which forces layout if anything was invalidated in between.
  // 一轮一帧：一格滚轮能在一帧内打出十几个 scroll 事件，而每次 sync 都读 scrollHeight——期间只要有
  // 东西失效，这个读取就会强制一次布局。
  const schedule = (view) => {
    pending.add(view);
    if (!frame) {
      frame = requestAnimationFrame(flush);
    }
  };

  const resize = new ResizeObserver((entries) => {
    for (const entry of entries) {
      schedule(entry.target);
    }
  });

  // `childList` only: a text update replaces a text node, which is a child change on its parent, so
  // this still catches "the list grew" without listening to every attribute flip.
  // 只监听 `childList`：改文字会换掉一个文本节点，对父节点来说仍是子节点变化，所以"列表变长了"照样
  // 能被接住，又不必听每一个属性翻转。
  const mutate = new MutationObserver((records) => {
    for (const record of records) {
      const target = record.target;
      const view = target.nodeType === Node.ELEMENT_NODE
        ? target.closest('.view--scrollfade')
        : (target.parentElement && target.parentElement.closest('.view--scrollfade'));
      if (view) {
        schedule(view);
      }
    }
  });

  for (const view of views) {
    // The scroller is observed rather than its content: `display: none` → `block` changes this box
    // from 0×0 to the viewport, which is exactly the moment a stale answer has to be thrown away.
    // 观察的是滚动容器本身而不是它的内容：`display: none` → `block` 会让这个盒子从 0×0 变成整个视口，
    // 而那正是必须丢掉旧答案的那一刻。
    resize.observe(view);
    mutate.observe(view, { childList: true, subtree: true });
    // First pass, so a view that is on screen at boot is right before the first paint that matters.
    // 先跑一遍：启动时就在屏幕上的那一页，在第一次真正要紧的绘制之前就该是对的。
    sync(view);
  }

  // Scroll does not bubble, so the listener has to be in the capture phase on a common ancestor.
  // 滚动事件不冒泡，所以监听必须挂在公共祖先的捕获阶段。
  document.addEventListener('scroll', (event) => {
    const target = event.target;
    if (target instanceof Element && target.classList.contains('view--scrollfade')) {
      schedule(target);
    }
  }, { capture: true, passive: true });
}
