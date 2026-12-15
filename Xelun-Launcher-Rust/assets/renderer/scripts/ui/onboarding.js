/**
 * First-run tour.
 *
 * <p>Four screens, one at a time: welcome → language → what the launcher does → ready. It is the
 * first thing a new install shows, so it has to do three jobs and no more: say what this is, let the
 * user pick a language while the choice is visible, and get out of the way.
 *
 * <p>The motion is one idea repeated: the outgoing step fades while sliding a short distance and
 * losing a little scale, the incoming step arrives from the opposite edge with the same fade. Both
 * run on a long ease-out tail (`cubic-bezier(.32,.72,0,1)`, the shape iOS uses for a push), so
 * nothing snaps. Going back is the same pair with the directions swapped — a pop, not a second
 * animation written from scratch.
 *
 * <p>Every piece of state lives in this module (which step, whether a transition is in flight), and
 * the module owns its own DOM. `app.js` only says "the settings file has no `onboardingDone`" and
 * gets told when the tour is over.
 *
 * 首次使用引导。
 *
 * <p>四屏，一次一屏：欢迎 → 语言 → 启动器能做什么 → 准备就绪。它是新装用户看到的第一个界面，所以
 * 只做三件事：说清这是什么、让用户在看得见效果的时候选语言、然后让开。
 *
 * <p>动效是同一个想法重复一次：旧的那一屏一边淡出一边短距离滑动并轻微缩小，新的那一屏从另一侧带着
 * 同样的淡入进来。两者共用一条长长的缓出尾巴（`cubic-bezier(.32,.72,0,1)`，iOS push 的手感），
 * 所以不会有生硬的跳变。返回是同一对动效把方向反过来——是 pop，不是另写一套动画。
 *
 * <p>所有状态（第几步、是否正在转场）都在这个模块里，DOM 也归它管。`app.js` 只负责说"设置文件里
 * 没有 `onboardingDone`"，以及在结束时被告知一声。
 */

import { applyStatic, initI18n, locales, requestedLocale, t } from '../i18n.js';
import { el } from './render.js';
import { createSwitchControl } from './switch-control.js';

/** Step ids, in order. · 步骤 id，按顺序。 */
const STEPS = ['welcome', 'settings', 'features', 'ready'];

/** How long a step transition blocks the next command. · 转场期间禁止连点的时间。 */
const TRANSITION_MS = 460;

/** Round stroke icons, 24×24, drawn at whatever size the slot asks for. · 24×24 圆头描边图标。 */
const ICON = {
  wave:
    '<path d="M2.8 16.4c3.1 0 3.1-8.8 6.2-8.8s3.1 8.8 6.2 8.8 3.1-8.8 5-8.8" stroke-width="1.9"/>',
  language:
    '<circle cx="12" cy="12" r="8.6"/><path d="M3.6 9.4h16.8M3.6 14.6h16.8"/>' +
    '<path d="M12 3.4c2.4 2.3 3.6 5.2 3.6 8.6s-1.2 6.3-3.6 8.6c-2.4-2.3-3.6-5.2-3.6-8.6s1.2-6.3 3.6-8.6Z"/>',
  drag:
    '<path d="M12 3.5v11"/><path d="m7.6 10.4 4.4 4.4 4.4-4.4"/><path d="M4.2 18.6h15.6"/>',
  inject:
    '<path d="M13.4 3.6 5.2 13.2h5.6l-1 7.2 8.2-9.6h-5.6l1-7.2Z"/>',
  shop:
    '<path d="M4.6 8.4h14.8l-1 10.8a1.7 1.7 0 0 1-1.7 1.5H7.3a1.7 1.7 0 0 1-1.7-1.5l-1-10.8Z"/>' +
    '<path d="M8.9 8.4V6.9a3.1 3.1 0 0 1 6.2 0v1.5"/>',
  check: '<path d="m5.2 12.6 4.4 4.4 9.2-9.6"/>'
};

/**
 * @param {string} markup inner SVG markup · SVG 内部标记
 * @param {string} [className] extra class on the wrapper · 外层额外 class
 */
function icon(markup, className) {
  const node = el('span', 'obart' + (className ? ' ' + className : ''));
  // Static, hand-written markup only — no user text ever reaches this string.
  // 只有手写的静态标记——任何用户文本都不会进到这个字符串里。
  node.innerHTML =
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" ' +
    'stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
    markup +
    '</svg>';
  return node;
}

function stepShell(id, { art, title, body, extra }) {
  const node = el('section', 'obstep');
  node.dataset.step = id;
  node.setAttribute('role', 'group');
  node.setAttribute('aria-roledescription', 'step');
  if (art) {
    node.append(art);
  }
  node.append(el('h2', 'obstep__title', title));
  if (body) {
    node.append(el('p', 'obstep__body', body));
  }
  if (extra) {
    node.append(extra);
  }
  return node;
}

/**
 * Segmented control: the iOS shape for two to four mutually exclusive choices.
 *
 * <p>A control, not a menu: every option stays visible, so the current state of the whole group is
 * readable without opening anything — which is the point of putting these on one screen.
 *
 * 分段控件：iOS 用来表达两到四个互斥选项的形状。
 *
 * <p>是控件，不是菜单：每个选项都摆在明面上，整组当前的状态不需要展开就能读到——把这些放进同一屏，
 * 要的就是这个。
 *
 * @param {{value:string,label:string}[]} options
 * @param {string} current
 * @param {(value:string)=>void} onPick
 */
function segmented(options, current, onPick) {
  const group = el('div', 'obseg');
  for (const option of options) {
    const on = option.value === current;
    const button = el('button', 'obseg__item' + (on ? ' is-on' : ''), option.label);
    button.type = 'button';
    button.dataset.value = option.value;
    button.setAttribute('aria-pressed', on ? 'true' : 'false');
    button.addEventListener('click', () => onPick(option.value));
    group.append(button);
  }
  return group;
}

/**
 * One row of the settings card: label (and an optional second line) on the left, control on the right.
 *
 * 设置卡片的一行：左边标签（以及可选的第二行），右边控件。
 */
function settingRow(label, hint, control, disabled) {
  const row = el('div', 'obset__row' + (disabled ? ' is-disabled' : ''));
  const text = el('div', 'obset__text');
  text.append(el('div', 'obset__label', label));
  if (hint) {
    text.append(el('div', 'obset__hint', hint));
  }
  const slot = el('div', 'obset__ctl');
  slot.append(control);
  row.append(text, slot);
  return row;
}

/** − value + , disabled while the row it belongs to is off. · − 数值 +，所属开关关闭时整体不可用。 */
function stepperControl(value, disabled, onStep) {
  const wrap = el('div', 'obnum');
  const minus = el('button', '', '\u2212');
  minus.type = 'button';
  minus.disabled = disabled || value <= 5;
  minus.addEventListener('click', () => onStep(value - 5));
  const readout = el('span', 'obnum__value', t('onboard.set.delay.value', value));
  const plus = el('button', '', '+');
  plus.type = 'button';
  plus.disabled = disabled || value >= 120;
  plus.addEventListener('click', () => onStep(value + 5));
  wrap.append(minus, readout, plus);
  return wrap;
}

/**
 * The second step: the handful of choices a first-time user actually needs.
 *
 * <p>It started as a language picker and grew into a settings screen because that is what the moment
 * is for — a new install has exactly one chance to be configured while the user is still looking at
 * it. Four things, all reversible later: theme, language, launch at logon, auto-inject (with how long
 * to wait).
 *
 * <p>Every choice applies immediately and is written through on the spot. The tour does not collect
 * answers and submit them at the end: a half-finished tour must still leave the launcher in the state
 * the user last saw.
 *
 * 第二步：新用户真正需要的那几项选择。
 *
 * <p>它一开始只是个语言选择器，后来长成了一张设置页，因为那一刻就是干这个的——一次新装只有一次机会，
 * 在用户还看着它的时候把该配的配好。四项，之后全都能改：主题、语言、开机自启、自动注入（以及等多久）。
 *
 * <p>每个选择立刻生效、当场落盘。引导不收集答案到最后一起提交：一次没走完的引导也必须把启动器留在
 * 用户最后看到的样子上。
 */
function settingsStep(api) {
  const state = api.state;
  const list = el('div', 'obset');

  list.append(
    settingRow(
      t('onboard.set.theme.label'),
      null,
      segmented(
        [
          { value: 'auto', label: t('onboard.set.theme.auto') },
          { value: 'light', label: t('onboard.set.theme.light') },
          { value: 'dark', label: t('onboard.set.theme.dark') }
        ],
        state.theme,
        (mode) => api.pickTheme(mode)
      )
    )
  );

  const languageOptions = [{ value: 'auto', label: t('onboard.lang.auto') }];
  for (const item of locales()) {
    if (item && item.code) {
      languageOptions.push({ value: item.code, label: item.name || item.code });
    }
  }
  list.append(
    settingRow(
      t('onboard.set.lang.label'),
      null,
      segmented(languageOptions, requestedLocale(), (code) => api.pickLanguage(code))
    )
  );

  list.append(
    settingRow(
      t('onboard.set.autostart.label'),
      null,
      createSwitchControl(state.launchOnStartup, (on) => api.pickAutostart(on))
    )
  );

  list.append(
    settingRow(
      t('onboard.set.autoinject.label'),
      null,
      createSwitchControl(state.autoInject, (on) => api.pickAutoInject(on))
    )
  );

  // Kept on `state` so `repaintDelayRow` can swap just this row instead of rebuilding the step.
  // 挂在 `state` 上，好让 `repaintDelayRow` 只换这一行，而不是重建整个步骤。
  const delayRow = settingRow(
    t('onboard.set.delay.label'),
    null,
    stepperControl(state.delay, !state.autoInject, (next) => api.pickDelay(next)),
    !state.autoInject
  );
  api.state.delayRow = delayRow;
  list.append(delayRow);

  return stepShell('settings', {
    title: t('onboard.setup.title'),
    body: t('onboard.setup.body'),
    extra: list
  });
}

function buildStep(id, api) {
  if (id === 'welcome') {
    return stepShell(id, {
      art: icon(ICON.wave, 'obart--logo'),
      title: t('onboard.welcome.title'),
      body: t('onboard.welcome.body')
    });
  }

  if (id === 'settings') {
    return settingsStep(api);
  }

  if (id === 'features') {
    const list = el('div', 'obfeat');
    const rows = [
      ['drag', ICON.drag],
      ['inject', ICON.inject],
      ['shop', ICON.shop]
    ];
    for (const [key, markup] of rows) {
      const row = el('div', 'obfeat__row');
      row.append(icon(markup, 'obart--small'));
      const text = el('div', 'obfeat__text');
      text.append(el('p', 'obfeat__title', t(`onboard.features.${key}.title`)));
      text.append(el('p', 'obfeat__body', t(`onboard.features.${key}.body`)));
      row.append(text);
      list.append(row);
    }
    return stepShell(id, {
      title: t('onboard.features.title'),
      extra: list
    });
  }

  return stepShell(id, {
    art: icon(ICON.check, 'obart--check'),
    title: t('onboard.ready.title'),
    body: t('onboard.ready.body')
  });
}

/**
 * Mount the tour. Returns only once the overlay is in the DOM and the first step is painted.
 *
 * @param {{
 *   root: HTMLElement, stage: HTMLElement, dots: HTMLElement,
 *   back: HTMLElement, next: HTMLElement, nextLabel: HTMLElement, skip: HTMLElement
 * }} refs
 * @param {{onDone: (skipped:boolean)=>Promise<void>|void, onLanguage: (code:string)=>Promise<void>|void}} deps
 *
 * 挂载引导。返回时遮罩已在 DOM 里、第一屏已经画好。
 */
export function startOnboarding(refs, deps) {
  let index = 0;
  /** @type {HTMLElement|null} */
  let current = null;
  let leaving = false;
  /** A transition is running: further commands are dropped, not queued. · 正在转场：后续命令直接丢弃，不排队。 */
  let busy = false;
  let languageBusy = false;
  let finished = false;
  let skipBusy = false;

  /**
   * Choices made on the settings step, kept here rather than read back from the DOM.
   *
   * <p>The step is rebuilt on every click, and a value read from a node that is about to be replaced
   * is a value that disappears with it. The tour also has to survive a language change in the middle
   * of this step, which rebuilds everything again.
   *
   * 设置步骤里做的选择，存在这里而不是从 DOM 读回来。
   *
   * <p>那一屏每点一次就要重建，而从一个即将被替换的节点上读出来的值会跟着节点一起消失。这一屏还会
   * 中途换语言，那又是一次全量重建。
   */
  const state = {
    theme: deps.themeMode === 'light' || deps.themeMode === 'dark' ? deps.themeMode : 'auto',
    launchOnStartup: !!(deps.settings && deps.settings.launchOnStartup),
    autoInject: !!(deps.settings && deps.settings.autoInject),
    delay: Math.min(120, Math.max(5, Number(deps.settings && deps.settings.autoInjectDelaySec) || 20))
  };

  async function pickTheme(mode) {
    if (busy || leaving) {
      return;
    }
    state.theme = mode;
    rebuild();
    await deps.setTheme(mode);
  }

  async function pickAutostart(on) {
    state.launchOnStartup = on === true;
    // No `rebuild()`: the switch has already flipped itself, and rebuilding would throw that node
    // away mid-transition and re-flow the whole card.
    // 不 `rebuild()`：开关已经自己翻转了，重建会在过渡途中把那个节点扔掉，还会让整张卡重新排版。
    await deps.saveSettings({ launchOnStartup: on === true });
  }

  async function pickAutoInject(on) {
    state.autoInject = on === true;
    // Only the stepper row depends on this value, so only that row is repainted.
    // 只有步进器那一行依赖这个值，所以只重画那一行。
    repaintDelayRow();
    await deps.saveSettings({ autoInject: on === true });
    deps.reschedule();
  }

  async function pickDelay(next) {
    state.delay = Math.min(120, Math.max(5, Number(next) || state.delay));
    repaintDelayRow();
    await deps.saveSettings({ autoInjectDelaySec: state.delay });
    deps.reschedule();
  }

  /**
   * Rebuild the stepper row only.
   *
   * <p>`−` and `+` carry disabled states that depend on both the value and the switch above them, so
   * the row is replaced wholesale instead of being patched. It is a single row with no transition of
   * its own, which is why replacing it does not undo the switch animation next door.
   *
   * 只重建步进器那一行。
   *
   * <p>`−` 和 `+` 的禁用态同时取决于数值与上面那个开关，所以整行替换而不是逐个改。这一行本身没有
   * 过渡，替换它不会毁掉隔壁那颗开关正在播的动画。
   */
  function repaintDelayRow() {
    const row = state.delayRow;
    if (!row) {
      return;
    }
    const slot = row.querySelector('.obset__ctl');
    if (slot) {
      slot.replaceChildren(stepperControl(state.delay, !state.autoInject, (next) => pickDelay(next)));
    }
    row.classList.toggle('is-disabled', !state.autoInject);
  }

  /** Everything the step builders may call. · 步骤构建器可以调用的一切。 */
  const api = { state, pickLanguage, pickTheme, pickAutostart, pickAutoInject, pickDelay };

  function paintChrome() {
    // Dots: one per step, the current one stretched into a capsule — the iOS page control.
    // 进度点：一步一个，当前那个拉成胶囊——就是 iOS 的 page control。
    refs.dots.replaceChildren();
    for (let i = 0; i < STEPS.length; i += 1) {
      const dot = el('span', 'obdot' + (i === index ? ' is-on' : ''));
      dot.setAttribute('aria-hidden', 'true');
      refs.dots.append(dot);
    }
    refs.back.hidden = index === 0;
    const last = index === STEPS.length - 1;
    // The two chrome labels are set here rather than through `data-i18n`, because the tour repaints
    // its own language without reloading the page: `applyStatic` would do it once, and then a later
    // language change inside the tour would leave them behind.
    // 这两个外壳按钮的文案在这里设置，而不是走 `data-i18n`：引导是不重载页面就换语言的，`applyStatic`
    // 只会刷一次，之后在引导里再换语言它们就留在原处了。
    refs.back.textContent = t('onboard.back');
    refs.skip.textContent = t('onboard.skip');
    refs.nextLabel.textContent = last ? t('onboard.start') : t('onboard.next');
    refs.skip.hidden = last;
  }

  /**
   * Show step `next`, entering from the side the direction implies.
   *
   * <p>The new node is inserted with the "off-screen" transform already applied, then forced to lay
   * out once before the transform is removed. Without that reflow the browser coalesces both class
   * changes into one style calculation and the step simply appears — the transition never runs.
   *
   * 显示第 `next` 步，按方向从对应的一侧进入。
   *
   * <p>新节点插入时已经带着"在屏幕外"的变换，随后强制一次布局再摘掉变换。少了这次重排，浏览器会把
   * 两次 class 变化合并成一次样式计算，那一屏就直接出现——过渡根本不会跑。
   */
  function show(next, direction) {
    if (busy || leaving || next === index || next < 0 || next >= STEPS.length) {
      return;
    }
    busy = true;
    const node = buildStep(STEPS[next], api);
    node.classList.add(direction > 0 ? 'is-from-right' : 'is-from-left');
    refs.stage.append(node);
    void node.offsetWidth;
    node.classList.remove('is-from-right', 'is-from-left');
    node.classList.add('is-current');

    const previous = current;
    if (previous) {
      previous.classList.remove('is-current');
      previous.classList.add(direction > 0 ? 'is-to-left' : 'is-to-right');
      // Remove on the transition's own word, with a timer as the belt: a backgrounded window
      // throttles transitions and the old node would otherwise sit on top forever.
      // 按过渡自己的说法移除，再用定时器兜底：窗口在后台时过渡会被节流，否则旧节点会永远压在上面。
      const drop = () => previous.remove();
      previous.addEventListener('transitionend', drop, { once: true });
      window.setTimeout(drop, TRANSITION_MS + 160);
    }

    current = node;
    index = next;
    paintChrome();
    window.setTimeout(() => {
      busy = false;
    }, TRANSITION_MS);
  }

  /** Rebuild the current step in place — used after the language changes, when every string moved. */
  /** 就地重建当前步骤——语言换了，每个字符串都变了。 */
  function rebuild() {
    const fresh = buildStep(STEPS[index], api);
    if (current) {
      fresh.classList.add('is-current');
      current.replaceWith(fresh);
    } else {
      fresh.classList.add('is-current');
      refs.stage.append(fresh);
    }
    current = fresh;
    paintChrome();
  }

  /**
   * Apply a language: save it, reload the dictionary, repaint everything this module owns.
   *
   * <p>This is the one place in the launcher that switches language without reloading the page. That
   * is deliberate — a reload during the tour would drop the user back on step one, which reads as a
   * bug. The trade is that every string outside the tour has to be repainted by hand; `applyStatic`
   * plus the two text painters below cover all of it.
   *
   * 应用一门语言：存下来、重新加载字典、重画这个模块拥有的全部内容。
   *
   * <p>这是启动器里唯一一处不重载页面就换语言的地方。刻意如此——引导期间重载会把用户丢回第一步，
   * 那看起来就是个 bug。代价是引导之外的每个字符串都得手动重画；`applyStatic` 加上下面两处文本绘制
   * 覆盖了全部。
   */
  async function pickLanguage(code) {
    if (languageBusy || busy || leaving) {
      return;
    }
    languageBusy = true;
    try {
      await deps.onLanguage(code);
      await initI18n(code);
      applyStatic();
      // The tour's own step is rebuilt below; the page behind it needs its hardcoded bits refreshed.
      // 引导自己的那一屏在下面重建；它背后的页面需要刷新那几处硬编码文案。
      deps.repaintPage();
      rebuild();
    } finally {
      languageBusy = false;
    }
  }

  /**
   * Ask before leaving. Skipping is final for this install and the link sits in a corner, so a stray
   * click should not decide it — the same reasoning that makes `Esc` go through here too.
   *
   * 离开之前先问一声。跳过对这次安装是最终决定，而那个入口就在角落里，一次误点不该决定它——
   * `Esc` 走同一条路也是这个理由。
   */
  async function requestSkip() {
    if (finished || skipBusy) {
      return;
    }
    skipBusy = true;
    let confirmed = false;
    try {
      confirmed = await deps.confirmSkip();
    } catch {
      confirmed = false;
    } finally {
      skipBusy = false;
    }
    if (confirmed) {
      void finish(true);
    }
  }

  function advance() {
    if (index === STEPS.length - 1) {
      void finish(false);
    } else {
      show(index + 1, 1);
    }
  }

  function back() {
    show(index - 1, -1);
  }

  /**
   * Leave: mark it done in settings, then fade the whole overlay out and hand the window back.
   *
   * <p>The overlay is not removed from the DOM — it stays hidden, so a second run in the same session
   * (there is none today) would not have to rebuild it.
   *
   * 离开：在设置里记下已完成，然后把整个遮罩淡出，把窗口交还。
   *
   * <p>遮罩不从 DOM 里删掉——它保持隐藏，这样同一次会话里再跑一遍（目前没有这种路径）不用重建。
   */
  async function finish(skipped) {
    if (finished) {
      return;
    }
    finished = true;
    leaving = true;
    refs.root.classList.add('is-leaving');
    refs.root.setAttribute('aria-hidden', 'true');
    try {
      await deps.onDone(skipped);
    } catch {
      // Settings could not be written: the tour still ends. It would come back on the next launch,
      // which is better than trapping the user on the last slide with a dead button.
      // 设置写不进去：引导照样结束。下次启动它会再来一次，这比把用户困在最后一屏、按钮又是死的要好。
    }
    window.setTimeout(() => {
      refs.root.hidden = true;
      document.body.classList.remove('is-onboarding');
      document.body.classList.add('is-revealed');
      window.setTimeout(() => document.body.classList.remove('is-revealed'), 700);
    }, TRANSITION_MS);
  }

  function onKey(event) {
    if (refs.root.hidden || finished) {
      return;
    }
    if (event.key === 'Enter') {
      event.preventDefault();
      event.stopPropagation();
      advance();
    } else if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      void requestSkip();
    } else if (event.key === 'ArrowRight') {
      event.preventDefault();
      event.stopPropagation();
      advance();
    } else if (event.key === 'ArrowLeft') {
      event.preventDefault();
      event.stopPropagation();
      back();
    }
  }

  refs.next.addEventListener('click', advance);
  refs.back.addEventListener('click', back);
  refs.skip.addEventListener('click', () => {
    void requestSkip();
  });
  // Capture phase: the tour is modal, and no other handler on the page should see these keys.
  // 捕获阶段：引导是模态的，页面上别的处理器不该看到这些键。
  window.addEventListener('keydown', onKey, true);

  // First paint: no transition, the overlay fades in as a whole.
  // 首帧：不做步骤转场，整个遮罩淡入。
  document.body.classList.add('is-onboarding');
  refs.root.hidden = false;
  refs.root.setAttribute('aria-hidden', 'false');
  rebuild();
  requestAnimationFrame(() => refs.root.classList.add('is-open'));
}

export { STEPS };
