/**
 * Fold one item of the top tab bar away, or bring it back.
 *
 * <p>The bar is a flex row: dropping an item would re-lay out the whole pill in one frame, which is
 * the "it jumped" the animation has to remove. So the item is not removed first — its own box is
 * animated to zero width (and zero padding, and zero opacity), and the items to its right follow it
 * left frame by frame because that is what flex does. Only when the box is gone does the attribute
 * land, and after that the layout is identical to a bar that never had the item.
 *
 * <p>`width` is the one property that cannot be transitioned from `auto`, so the reveal measures the
 * box first and starts the animation from `0`. Both directions run on the same duration and easing as
 * the rest of the shell, so a tab that folds looks like the same material as a card that fades.
 *
 * 收或放回顶部分段栏里的一项。
 *
 * <p>分段栏是一行 flex：直接把项拿掉会让整个胶囊在一帧内重排，那就是动画要消掉的"跳"。所以不是先删
 * 后画——而是把它自己的盒子动画到零宽（连同内边距和透明度），右边的项一帧一帧跟着左移，因为 flex 本来
 * 就是这样。盒子没了之后才落属性，那之后的布局与"从来没有过这一项"完全一致。
 *
 * <p>`width` 是唯一没法从 `auto` 过渡的属性，所以展开时先量一次盒子，再从 `0` 起跑。两个方向用同一
 * 时长、同一条缓动，收起来的分段读起来才和别处淡出的卡片是同一种材质。
 */

const DURATION = 220;
const EASING = 'cubic-bezier(.32, .72, 0, 1)';

function prefersReduced() {
  return Boolean(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
}

function reset(node) {
  for (const name of ['width', 'padding-left', 'padding-right', 'overflow', 'white-space', 'opacity']) {
    node.style.removeProperty(name);
  }
}

function settle(node, animation) {
  return animation.finished.catch(() => {}).then(() => {
    animation.cancel();
    reset(node);
  });
}

/**
 * @param {HTMLElement} node a `.segmented__item`
 * @param {boolean} shown
 * @param {boolean} [animate] false writes the final state in one go (boot, reduced motion)
 * @returns {Promise<void>} resolves once the layout is final
 */
export function setSegmentShown(node, shown, animate = true) {
  if (!node) {
    return Promise.resolve();
  }
  // A fast second click must not race the first one: whatever was running is dropped, and the
  // animation below starts from whatever is on screen at this instant.
  // 快速点第二下不能和第一下抢：先把手上的动画丢掉，下面这一段就从此刻屏幕上的样子起跑。
  for (const running of node.getAnimations()) {
    running.cancel();
  }
  if (!animate || prefersReduced()) {
    node.hidden = !shown;
    reset(node);
    return Promise.resolve();
  }
  if (shown === !node.hidden) {
    return Promise.resolve();
  }

  // Clip the label while the box narrows, or it re-wraps instead of being cut and the pill changes
  // height mid-animation.
  // 盒子变窄时把文字裁掉，否则它会折行而不是被切掉，胶囊会在动画中途变高。
  node.style.overflow = 'hidden';
  node.style.whiteSpace = 'nowrap';

  if (shown) {
    node.hidden = false;
    const width = node.offsetWidth;
    const pad = parseFloat(getComputedStyle(node).paddingLeft) || 0;
    const animation = node.animate([
      { width: '0px', paddingLeft: '0px', paddingRight: '0px', opacity: 0 },
      { width: width + 'px', paddingLeft: pad + 'px', paddingRight: pad + 'px', opacity: 1 }
    ], { duration: DURATION, easing: EASING, fill: 'both' });
    return settle(node, animation);
  }

  const width = node.offsetWidth;
  const pad = parseFloat(getComputedStyle(node).paddingLeft) || 0;
  const animation = node.animate([
    { width: width + 'px', paddingLeft: pad + 'px', paddingRight: pad + 'px', opacity: 1 },
    { width: '0px', paddingLeft: '0px', paddingRight: '0px', opacity: 0 }
  ], { duration: DURATION, easing: EASING, fill: 'both' });
  // `settle` clears the inline styles, so the attribute lands right after it — in the same task, or
  // the bar would paint one frame of the item at full width before it disappears.
  // `settle` 会清掉内联样式，所以属性紧接着落——必须在同一个任务里，否则那一项会先以全宽画一帧才消失。
  return settle(node, animation).then(() => {
    node.hidden = true;
  });
}
